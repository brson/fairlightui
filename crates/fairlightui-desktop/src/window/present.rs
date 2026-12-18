//! The window's half of a frame: the swapchain and the renderer, what the
//! display can show, and drawing scenes already built into it.

use std::sync::Arc;

use fairlightui_core::display::DisplayList;
use fairlightui_core::fit::Fit;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::material::MaterialTable;
use fairlightui_core::output::{DisplayInfo, OutputTransform};
use fairlightui_gpu::{Frame, Renderer, Swapchain, View, connect_surface, surface_choice};
use web_time::Instant;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use fairlightui_host::layers::Drawing;

use super::stats::{Stages, Startup};
use crate::{Placement, text};

/// The window and what draws into it.
///
/// **Field order is drop order, and it is the whole fix.** Measured: with
/// `window` declared first this segfaults on exit 40 runs out of 40; with the
/// surface first, 0 out of 20. The surface is the swapchain's, which declares
/// it first too.
///
/// The surface holds its own `Arc<Window>`, so declaring `window` first drops
/// only our handle - and then the *surface* teardown drops the last
/// reference, destroying the window and its Wayland objects part-way through
/// EGL's own shutdown. `eglTerminate` marshals onto a connection being
/// dismantled underneath it and the process dies inside libwayland-client.
///
/// wgpu makes this reachable at all because its instance brings up *every*
/// backend, so a GLES/EGL instance exists and must be terminated on Linux even
/// when the Vulkan adapter is the one in use.
///
/// Neither Rust nor wgpu can express the constraint: it runs through two C
/// libraries with no type connecting them.
pub struct State {
    pub swapchain: Swapchain,
    pub renderer: Renderer,
    pub window: Arc<Window>,
    /// Kept to re-ask the display what it can do.
    ///
    /// Nothing else needs it.
    adapter: wgpu::Adapter,
    present: Present,
    /// Whether the window has been made visible, which it is once the first
    /// frame has been tried.
    pub shown: bool,
    /// The size the window was last resized to, in physical pixels, until
    /// the next frame configures the swapchain for it.
    resized: Option<(u32, u32)>,
}

/// Everything about presentation that depends on which display we are on.
///
/// Held rather than recomputed per frame: asking costs a DXGI enumeration and
/// a `QueryDisplayConfig`, and the answer changes when the window moves or the
/// user touches a slider, not sixty times a second.
struct Present {
    info: DisplayInfo,
    format: wgpu::TextureFormat,
    color_space: wgpu::SurfaceColorSpace,
    transform: OutputTransform,
    white_scale: f32,
}

impl State {
    /// Bring up the GPU for `window`, marking each step in `startup`, and
    /// say what was found.
    pub fn open(event_loop: &ActiveEventLoop, window: Arc<Window>, sdr: bool, timing: bool, startup: &mut Startup) -> State {
        let desc = crate::gpu::window_instance_descriptor(event_loop);
        let connection = pollster::block_on(connect_surface(desc, |i| i.create_surface(window.clone())))
            .expect("no adapter for this window");
        let (adapter, surface) = (connection.adapter, connection.surface.expect("made for the window"));
        startup.mark("adapter");

        let caps = surface.get_capabilities(&adapter);
        let present = Present::query(&surface, &adapter, &caps, sdr);
        startup.mark("display");
        let size = window.inner_size();
        // The scale factor, because how big the chrome comes out depends on
        // it and it is otherwise invisible: a compositor reporting 1 on a
        // HiDPI panel and one reporting 2 are indistinguishable from a
        // screenshot of the result.
        println!("window: {}x{} physical at {:.2}x", size.width, size.height, window.scale_factor());
        println!("adapter: {} on {:?}", adapter.get_info().name, adapter.get_info().backend);
        println!("display: {:?}", present.info);
        println!("surface: {:?} in {:?}", present.format, present.color_space);
        println!("output transform: {:?}, diffuse white at {:.2}x", present.transform, present.white_scale);

        let mut renderer = pollster::block_on(Renderer::with_adapter(&adapter)).expect("device");
        renderer.measure(timing);
        startup.mark("renderer");
        let swapchain = Swapchain::new(
            surface,
            &adapter,
            &renderer.device,
            (present.format, present.color_space),
            (size.width, size.height),
            wgpu::TextureUsages::empty(),
        );
        startup.mark("swapchain");
        State { swapchain, renderer, window, adapter, present, shown: false, resized: None }
    }

    /// The window was resized to `width` by `height` physical pixels: the
    /// next frame is drawn at that size.
    ///
    /// Noted rather than done, since configuring a swapchain waits for the
    /// GPU, and a drag delivers resizes faster than frames: one each, and
    /// the events wait behind them.
    pub fn resize(&mut self, width: u32, height: u32) {
        self.resized = Some((width, height));
    }

    /// Configure the swapchain for the last resize, if there was one since
    /// the last frame, and ask the display again, since a window resized
    /// may now be on another.
    pub fn resized(&mut self, force_sdr: bool) {
        if let Some((width, height)) = self.resized.take() {
            self.swapchain.resize(width, height);
            self.refresh_display(force_sdr);
        }
    }

    /// Re-ask the display and adopt the answer.
    ///
    /// Returns whether the surface itself changed, which it has then been
    /// reconfigured for. Turning HDR on in Settings while the window is open
    /// moves us from an eight-bit surface to a float one, and that is a new
    /// swapchain rather than a new uniform.
    pub fn refresh_display(&mut self, force_sdr: bool) -> bool {
        let surface = self.swapchain.surface();
        let caps = surface.get_capabilities(&self.adapter);
        let next = Present::query(surface, &self.adapter, &caps, force_sdr);
        let moved = self.swapchain.present_in(next.format, next.color_space);
        if moved {
            println!("surface: {:?} in {:?}", next.format, next.color_space);
        }
        if next.transform != self.present.transform || next.white_scale != self.present.white_scale {
            println!("output transform: {:?}, diffuse white at {:.2}x", next.transform, next.white_scale);
        }
        self.present = next;
        moved
    }

    /// The compositor's half of a frame: draw scenes already built, where
    /// the host placed them, and present.
    ///
    /// `scene` is drawn as `place` says, its fit ignored for `place.drawn`,
    /// and seen as `view`; each of `overlays` is drawn over it, lit. Nothing
    /// is evaluated or laid out here, so a frame that only moves, zooms or
    /// relights the canvas costs this and no more. Returns whether a frame
    /// was presented, which it is not when the surface has no texture to
    /// give.
    pub fn compose(
        &mut self,
        gamma: f32,
        view: View,
        scene: Drawing,
        place: &Placement,
        overlays: Vec<Drawing>,
        stages: &mut Stages,
    ) -> bool {
        let acquiring = Instant::now();
        // Suboptimal still holds a usable texture, and the frame after a
        // resize is routinely suboptimal; drawing it is better than dropping
        // it. Everything else -- timed out, occluded, outdated, lost -- has
        // no texture to draw into.
        let Some(target) = self.swapchain.acquire() else { return false };
        stages.acquire += acquiring.elapsed();

        let Drawing { list, materials, lighting, glyphs, .. } = scene;
        let (display, atlas) = placed(&list, place.drawn, glyphs, stages);
        let frame = self.frame(&display, materials, lighting.scaled(place.drawn.scale), atlas, gamma, view);
        self.renderer.render_magnified(&frame, place.size, place.magnify, &target.view, target.format);

        let (width, height) = self.swapchain.size();
        for Drawing { list, materials, lighting, fit, glyphs } in overlays {
            let (display, atlas) = placed(&list, fit, glyphs, stages);
            let frame = self.frame(&display, materials, lighting.scaled(fit.scale), atlas, gamma, View::Lit);
            self.renderer.render_over(&frame, &target.view, target.format, width, height);
        }
        // On Wayland a FIFO present does not block: Mesa queues the commit
        // in the compositor, which applies one a refresh, and a resize hands
        // the swapchain free images, so nothing stops frames queueing there
        // during a drag. Mutter sends the next configure only once the last
        // is committed, which then waits behind the queue, and the window
        // falls seconds behind the pointer. Told a frame is coming, winit
        // asks for a frame callback with it, and holds the next redraw until
        // the compositor has taken this frame.
        self.window.pre_present_notify();
        target.present(&self.renderer.queue);
        true
    }

    fn frame<'a>(
        &self,
        display: &'a DisplayList,
        materials: &'a MaterialTable,
        lighting: Lighting,
        glyphs: &'a fairlightui_gpu::GlyphAtlas,
        gamma: f32,
        view: View,
    ) -> Frame<'a> {
        Frame {
            display,
            materials,
            lighting,
            transform: self.present.transform,
            white_scale: self.present.white_scale,
            gamma,
            glyphs,
            view,
        }
    }
}

/// `list` scaled to the target by `fit`, and its glyphs placed for it.
///
/// Scaled first, then the atlas: glyphs are placed at the size they are
/// drawn, so zooming sharpens text rather than magnifying it.
fn placed<'g>(
    list: &DisplayList,
    fit: Fit,
    glyphs: &'g mut text::Glyphs,
    stages: &mut Stages,
) -> (DisplayList, &'g fairlightui_gpu::GlyphAtlas) {
    let fitting = Instant::now();
    let display = list.fitted(fit);
    let placing = Instant::now();
    stages.fit += placing - fitting;
    let atlas = glyphs.update(&display);
    stages.atlas += placing.elapsed();
    (display, atlas)
}

impl Present {
    /// Ask the display, then decide the surface and the transform together.
    ///
    /// They are one decision. The anchor only applies on an extended-linear
    /// surface -- an `*Srgb` one already calls 1.0 the display's white and the
    /// OS lifts SDR content itself, so applying it there would correct twice
    /// -- and whether we take that surface depends on there being headroom
    /// worth its bandwidth.
    fn query(
        surface: &wgpu::Surface<'static>,
        adapter: &wgpu::Adapter,
        caps: &wgpu::SurfaceCapabilities,
        force_sdr: bool,
    ) -> Present {
        let info = if force_sdr { DisplayInfo::Sdr } else { display_info(&surface.display_hdr_info(adapter)) };
        let (format, color_space) =
            surface_choice(&caps.format_capabilities, info.is_hdr_capable()).expect("no presentable surface format");
        let white_scale = match color_space {
            wgpu::SurfaceColorSpace::ExtendedSrgbLinear => info.scrgb_white_scale(),
            _ => 1.0,
        };
        Present { info, format, color_space, transform: OutputTransform::select(&info), white_scale }
    }
}

/// What wgpu reports about the display, in the shape the toolkit decides on.
///
/// The three shapes are disjoint because the platforms are. Apple reports
/// relative multipliers and no nits; Windows reports nits and no multiplier;
/// everything else -- Linux through either WSI, and the web -- reports nothing
/// at all, which is not the same as reporting an SDR display but leads to the
/// same place.
fn display_info(hdr: &wgpu::DisplayHdrInfo) -> DisplayInfo {
    if let Some(h) = hdr.headroom
        && let (Some(potential), Some(current)) = (h.potential, h.current)
    {
        return DisplayInfo::Edr { potential, current };
    }
    if let Some(l) = hdr.luminance
        && let (Some(max_nits), Some(max_full_frame_nits), Some(sdr_white_nits)) =
            (l.max_nits, l.max_full_frame_nits, l.sdr_white_nits)
    {
        return DisplayInfo::Windows {
            max_nits,
            max_full_frame_nits,
            sdr_white_nits,
            // Windows derives this from the output's current colour space, so
            // it is the live mode and not merely what the panel could do.
            hdr_active: hdr.coarse.and_then(|c| c.high_dynamic_range).unwrap_or(false),
        };
    }
    DisplayInfo::Sdr
}
