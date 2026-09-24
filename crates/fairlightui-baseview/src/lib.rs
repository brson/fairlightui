//! fairlightui in a plugin window.
//!
//! [`fairlightui-view`](fairlightui_view) hosts an application in a window the
//! program owns. A plugin does not own its window: the host hands it one
//! through CLAP's `gui.set_parent`, and the editor is a child inside it. This
//! crate is that host -- the same renderer, the same scene, a different owner
//! of the window and a different event source.
//!
//! ```no_run
//! # use fairlightui_core::text::TextMeasure;
//! # use fairlightui_core::ui::Action;
//! struct Editor;
//! impl fairlightui_baseview::PluginApp for Editor {
//!     fn scene(&self, _t: f32, _m: &mut dyn TextMeasure) -> fairlightui_io::Scene {
//!         # unimplemented!()
//!     }
//! }
//!
//! # fn open(parent: &impl raw_window_handle::HasWindowHandle) {
//! let window = fairlightui_baseview::open(
//!     Some(parent),
//!     fairlightui_baseview::Options::new(480.0, 320.0),
//!     Editor,
//! );
//! # }
//! ```
//!
//! # Why it is not `fairlightui-view` with a flag
//!
//! Three things differ, and the third is the one that decides it.
//!
//! **The window is somebody else's.** `Options::parent` is the handle a host
//! passed in; there is no event loop to run and no window to close, because
//! both belong to the DAW.
//!
//! **baseview's [`WindowHandler`] takes `&self`.** winit's handler takes
//! `&mut self`, so the viewer keeps its state in plain fields and mutates them
//! in place. Here everything mutable is behind a [`RefCell`], which is a
//! difference in every line that touches state rather than a flag.
//!
//! **No winit.** Pulling `fairlightui-view` in for its [`App`] trait would put
//! winit, its Wayland stack and its X11 stack inside every plugin binary, for
//! a trait with two methods. [`PluginApp`] is that trait, declared here.
//!
//! # Drop order
//!
//! The surface is declared before anything else that refers to the window, and
//! that is deliberate: `fairlightui-view`'s own note records a segfault on exit
//! in 40 runs out of 40 when a window handle was dropped before the surface
//! built on it. The shape is different here -- wgpu owns a *weak*
//! [`PlatformHandle`](baseview::PlatformHandle) rather than an `Arc<Window>`,
//! so it cannot be the last owner -- but the ordering costs nothing to get
//! right and a great deal to get wrong.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use baseview::{
    Event as BaseviewEvent, EventStatus, HandlerError, MouseButton, MouseEvent, ScrollDelta,
    Window, WindowContext, WindowHandler, WindowSettings, WindowSize,
};
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::interact::{Button, Event, EventKind, Modifiers};
use fairlightui_core::output::OutputTransform;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::{Action, Ui};
use fairlightui_gpu::{best_adapter, surface_choice, Frame, GlyphAtlas, GlyphPlacement, Renderer};
use fairlightui_io::Scene;
use fairlightui_text::bundled;

/// An editor this crate can host.
///
/// The same shape as `fairlightui-view`'s `App`, minus the window title that a
/// plugin has no say over.
///
/// `Send` because baseview builds the handler on the window's own thread,
/// which on Windows and macOS is not the one that asked for the window.
pub trait PluginApp: Send + 'static {
    /// Build the frame for time `t`, in seconds since the editor opened.
    ///
    /// Measure with `metrics` rather than a shaper of your own: layout is
    /// computed from font metrics, so measuring with one font and drawing with
    /// another puts the text somewhere other than the box reserved for it.
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Scene;

    /// Apply one intent. The toolkit never touches application state itself.
    fn apply(&mut self, action: Action) {
        let _ = action;
    }

    /// Whether the editor needs redrawing.
    ///
    /// Returning `true` every time is correct and wasteful; the default is
    /// that, because an editor that does not answer should still draw. An
    /// editor whose meters move ten times a second and whose controls move
    /// only under the pointer should say so, and save sixty frames a second of
    /// a GPU the audio thread is sharing a machine with.
    ///
    /// Called once per frame. The host redraws when this returns true, when an
    /// event produced an intent, or when the window was resized.
    fn needs_redraw(&self, t: f32) -> bool {
        let _ = t;
        true
    }
}

/// How to open the editor.
pub struct Options {
    /// Logical size of the window the host is being asked for.
    pub width: f64,
    pub height: f64,
    /// The size the scene is designed at, which the window's contents are fitted
    /// to. Defaults to the window size, which means no scaling.
    pub natural: Option<Size>,
    pub title: String,
    /// Close after this many frames.
    ///
    /// For tests and CI, which need a window that goes away on its own.
    /// `fairlightui-view` has `--frames` for the same reason.
    pub frames: Option<u64>,
    /// Keep a copy of the last frame's pixels.
    ///
    /// Costs the surface a `COPY_SRC` usage and a readback per frame, so it is
    /// off unless a test asks. The pixels land in [`Capture`].
    pub capture: Option<Capture>,
}

/// Somewhere for a test to find the last frame that was drawn.
#[derive(Clone, Default)]
pub struct Capture(std::sync::Arc<std::sync::Mutex<Option<fairlightui_gpu::Image>>>);

impl Capture {
    pub fn new() -> Self {
        Self::default()
    }

    /// The last frame, if one was captured.
    pub fn take(&self) -> Option<fairlightui_gpu::Image> {
        self.0.lock().expect("capture").take()
    }

    fn put(&self, image: fairlightui_gpu::Image) {
        *self.0.lock().expect("capture") = Some(image);
    }
}

impl Options {
    /// Options for a window of this logical size.
    pub fn new(width: f64, height: f64) -> Self {
        Self {
            width,
            height,
            natural: None,
            title: String::from("fairlightui"),
            frames: None,
            capture: None,
        }
    }

    /// The size the scene is laid out at, if it differs from the window's.
    pub fn with_natural(mut self, natural: Size) -> Self {
        self.natural = Some(natural);
        self
    }

    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Close after `frames` frames.
    pub fn with_frames(mut self, frames: u64) -> Self {
        self.frames = Some(frames);
        self
    }

    /// Keep the last frame's pixels where a test can read them.
    pub fn with_capture(mut self, capture: Capture) -> Self {
        self.capture = Some(capture);
        self
    }
}

/// Open an editor, optionally parented to a host's window.
///
/// Returns baseview's handle. Dropping it destroys the window, which is what a
/// CLAP `gui.destroy` does with it.
pub fn open<A: PluginApp>(
    parent: Option<&impl raw_window_handle::HasWindowHandle>,
    options: Options,
    app: A,
) -> Result<Window, baseview::Error> {
    let natural = options
        .natural
        .unwrap_or_else(|| Size::new(options.width as f32, options.height as f32));

    let mut settings = WindowSettings::new()
        .with_title(options.title)
        .with_size(baseview::dpi::LogicalSize::new(options.width, options.height))
        .with_fallback_scale_factor(1.0);
    if let Some(parent) = parent {
        settings = settings.with_parent(Some(parent));
    }

    let capture = options.capture.clone();
    let frames = options.frames;

    Window::create(settings, move |ctx: WindowContext| {
        let physical: baseview::dpi::PhysicalSize<u32> = ctx.size().into();
        let gpu = Gpu::new(
            ctx.platform_handle(),
            physical.width,
            physical.height,
            capture.is_some(),
        )
        .map_err(|e| HandlerError::from_boxed(e.into()))?;

        Ok(Host {
            // First, so it is dropped first. See the module note.
            gpu: RefCell::new(gpu),
            app: RefCell::new(app),
            shaper: RefCell::new(bundled::shaper()),
            ui: RefCell::new(Ui::new()),
            last: RefCell::new(None),
            cursor: Cell::new(Point::new(0.0, 0.0)),
            mods: Cell::new(Modifiers::default()),
            dirty: Cell::new(true),
            frames_left: Cell::new(frames),
            capture,
            natural,
            start: Instant::now(),
            ctx,
        })
    })
}

/// Open an editor inside a window this function also creates.
///
/// For testing the parented path without a DAW. The outer window stands in for
/// the host's, so the editor's surface comes from the handle of a window that
/// is somebody else's child -- which is the only configuration a real editor is
/// ever in, and a different one from a top-level window on every platform.
///
/// The outer window closes when the editor does. Blocking; run it on a thread
/// of its own if that matters.
pub fn open_nested_for_test<A: PluginApp>(
    options: Options,
    app: A,
) -> Result<Window, baseview::Error> {
    let (width, height) = (options.width, options.height);
    let mut app = Some(app);
    let mut options = Some(options);

    Window::create(
        WindowSettings::new()
            .with_title("fairlightui - host stand-in")
            .with_size(baseview::dpi::LogicalSize::new(width, height))
            .with_fallback_scale_factor(1.0),
        move |ctx: WindowContext| {
            let parent = ctx.platform_handle();
            let child = open(
                Some(&parent),
                options.take().expect("built once"),
                app.take().expect("built once"),
            )
            .map_err(|e| HandlerError::from_boxed(Box::new(e)))?;
            let _ = child.show();
            Ok(NestHost { child: Some(child), ctx })
        },
    )
}

/// A window whose only job is to be a parent.
struct NestHost {
    child: Option<Window>,
    ctx: WindowContext,
}

impl WindowHandler for NestHost {
    fn on_frame(&self) -> Result<(), HandlerError> {
        if !self.child.as_ref().is_some_and(Window::is_open) {
            self.ctx.request_close();
        }
        Ok(())
    }

    fn resized(&self, _new_size: WindowSize) -> Result<(), HandlerError> {
        Ok(())
    }

    fn on_event(&self, _event: BaseviewEvent) -> EventStatus {
        EventStatus::Ignored
    }
}

/// The swapchain, and the renderer that draws into it.
struct Gpu {
    /// Declared first so it is dropped first.
    surface: wgpu::Surface<'static>,
    renderer: Renderer,
    config: wgpu::SurfaceConfiguration,
}

impl Gpu {
    fn new(
        handle: baseview::PlatformHandle,
        width: u32,
        height: u32,
        readable: bool,
    ) -> Result<Self, String> {
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(handle)
            .map_err(|e| format!("create_surface: {e}"))?;

        pollster::block_on(async {
            let adapter = best_adapter(&instance, Some(&surface))
                .await
                .ok_or_else(|| String::from("no adapter can present to this surface"))?;
            let renderer = Renderer::with_adapter(&adapter)
                .await
                .map_err(|e| format!("request_device: {e}"))?;

            let caps = surface.get_capabilities(&adapter);
            // SDR. An editor inside a DAW has no display query worth making:
            // the window is a child of somebody else's, and what the host's
            // own compositing does with a wide-gamut child is a question
            // nobody has answered. See the investigation note in synth4.
            let (format, color_space) = surface_choice(&caps.format_capabilities, false)
                .ok_or_else(|| String::from("surface offers no sRGB format"))?;

            let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
            if readable && caps.usages.contains(wgpu::TextureUsages::COPY_SRC) {
                usage |= wgpu::TextureUsages::COPY_SRC;
            }
            let config = wgpu::SurfaceConfiguration {
                usage,
                format,
                color_space,
                width: width.max(1),
                height: height.max(1),
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                // Opaque where offered: the renderer leaves alpha at zero on
                // uncovered pixels, and a compositing alpha mode would let the
                // host's window show through the letterbox.
                alpha_mode: caps
                    .alpha_modes
                    .iter()
                    .copied()
                    .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                    .unwrap_or(caps.alpha_modes[0]),
                view_formats: vec![],
            };
            surface.configure(&renderer.device, &config);

            Ok(Gpu { surface, renderer, config })
        })
    }

    fn resize(&mut self, width: u32, height: u32) {
        self.config.width = width.max(1);
        self.config.height = height.max(1);
        self.surface.configure(&self.renderer.device, &self.config);
    }

    fn size(&self) -> Size {
        Size::new(self.config.width as f32, self.config.height as f32)
    }

    /// Copy the swapchain image out, so a test can look at what was drawn.
    ///
    /// The surface format is whatever the platform offered, which on Linux is
    /// `Bgra8UnormSrgb`; the channels are swapped here so an `Image` always
    /// reads RGBA whatever the swapchain holds.
    fn read_back(&self, texture: &wgpu::Texture) -> Result<fairlightui_gpu::Image, String> {
        let (width, height) = (self.config.width, self.config.height);
        // 256-byte row alignment is a wgpu copy requirement.
        let row = (width * 4).div_ceil(256) * 256;
        let buffer = self.renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut encoder = self
            .renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("readback") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.renderer.queue.submit([encoder.finish()]);

        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.renderer
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| format!("poll: {e}"))?;

        let bgra = self.config.format == wgpu::TextureFormat::Bgra8UnormSrgb
            || self.config.format == wgpu::TextureFormat::Bgra8Unorm;
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        {
            let data = slice
                .get_mapped_range()
                .map_err(|e| format!("get_mapped_range: {e}"))?;
            for y in 0..height {
                let start = (y * row) as usize;
                for x in 0..width {
                    let p = start + (x * 4) as usize;
                    if bgra {
                        pixels.extend_from_slice(&[data[p + 2], data[p + 1], data[p], data[p + 3]]);
                    } else {
                        pixels.extend_from_slice(&data[p..p + 4]);
                    }
                }
            }
        }
        buffer.unmap();

        Ok(fairlightui_gpu::Image { width, height, pixels })
    }
}

/// Everything the window owns while it is open.
struct Host<A: PluginApp> {
    /// First, so it is dropped first. See the module note on drop order.
    gpu: RefCell<Gpu>,
    app: RefCell<A>,
    shaper: RefCell<fairlightui_text::Shaper>,
    ui: RefCell<Ui>,
    /// The display list the user is looking at.
    ///
    /// Events hit-test against what was drawn rather than against a list
    /// rebuilt at event time, which would be a different frame.
    last: RefCell<Option<fairlightui_core::display::DisplayList>>,
    cursor: Cell<Point>,
    mods: Cell<Modifiers>,
    /// Set when something happened that the next frame should show.
    dirty: Cell<bool>,
    /// Frames before closing, for tests.
    frames_left: Cell<Option<u64>>,
    capture: Option<Capture>,
    natural: Size,
    start: Instant,
    ctx: WindowContext,
}

impl<A: PluginApp> Host<A> {
    fn elapsed(&self) -> f32 {
        self.start.elapsed().as_secs_f32()
    }

    /// Route one input event, and apply whatever intents it produced.
    fn input(&self, kind: EventKind) -> EventStatus {
        let event = Event {
            kind,
            pos: self.cursor.get(),
            mods: self.mods.get(),
            time: self.start.elapsed().as_secs_f64(),
        };

        let Some(list) = self.last.borrow().clone() else {
            // Nothing has been drawn, so there is nothing to hit. Not an error:
            // a pointer can be inside the window before the first frame.
            return EventStatus::Ignored;
        };

        let actions = self.ui.borrow_mut().event(event, &list);
        if actions.is_empty() {
            return EventStatus::Ignored;
        }
        let mut app = self.app.borrow_mut();
        for action in actions {
            app.apply(action);
        }
        self.dirty.set(true);
        EventStatus::Captured
    }
}

impl<A: PluginApp> WindowHandler for Host<A> {
    fn on_frame(&self) -> Result<(), HandlerError> {
        let t = self.elapsed();
        if !self.dirty.replace(false) && !self.app.borrow().needs_redraw(t) {
            return Ok(());
        }

        let mut gpu = self.gpu.borrow_mut();
        let target = gpu.size();

        // Suboptimal still holds a usable texture, and the frame after a
        // resize is routinely suboptimal; drawing it beats dropping it.
        use wgpu::CurrentSurfaceTexture::{Suboptimal, Success};
        let (Success(surface_tex) | Suboptimal(surface_tex)) = gpu.surface.get_current_texture()
        else {
            return Ok(());
        };
        let view = surface_tex.texture.create_view(&Default::default());

        let scene = {
            let mut shaper = self.shaper.borrow_mut();
            self.app.borrow().scene(t, &mut *shaper)
        };

        let fit = Fit::contain(self.natural, target);
        self.ui.borrow_mut().set_fit(fit);
        *self.last.borrow_mut() = Some(scene.display.clone());

        let display = scene.display.fitted(fit);
        let atlas = atlas_for(&display);
        let frame = Frame {
            display: &display,
            materials: &scene.materials,
            lighting: scene.lighting.scaled(fit.scale),
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &atlas,
        };

        let (format, width, height) = (gpu.config.format, gpu.config.width, gpu.config.height);
        gpu.renderer.render(&frame, &view, format, width, height);

        if let Some(capture) = self.capture.as_ref()
            && gpu.config.usage.contains(wgpu::TextureUsages::COPY_SRC)
        {
            match gpu.read_back(&surface_tex.texture) {
                Ok(image) => capture.put(image),
                Err(e) => return Err(HandlerError::from_boxed(e.into())),
            }
        }

        gpu.renderer.queue.present(surface_tex);

        if let Some(left) = self.frames_left.get() {
            let left = left.saturating_sub(1);
            self.frames_left.set(Some(left));
            if left == 0 {
                self.ctx.request_close();
            }
        }
        Ok(())
    }

    fn resized(&self, new_size: WindowSize) -> Result<(), HandlerError> {
        let physical: baseview::dpi::PhysicalSize<u32> = new_size.into();
        self.gpu.borrow_mut().resize(physical.width, physical.height);
        self.dirty.set(true);
        Ok(())
    }

    fn on_event(&self, event: BaseviewEvent) -> EventStatus {
        let BaseviewEvent::Mouse(mouse) = event else {
            return EventStatus::Ignored;
        };

        match mouse {
            MouseEvent::CursorMoved { position, modifiers } => {
                self.cursor.set(Point::new(position.x as f32, position.y as f32));
                self.mods.set(translate_mods(modifiers));
                self.input(EventKind::PointerMove)
            }
            MouseEvent::ButtonPressed { button, modifiers } => {
                self.mods.set(translate_mods(modifiers));
                match translate_button(button) {
                    Some(button) => self.input(EventKind::PointerDown(button)),
                    None => EventStatus::Ignored,
                }
            }
            MouseEvent::ButtonReleased { button, modifiers } => {
                self.mods.set(translate_mods(modifiers));
                match translate_button(button) {
                    Some(button) => self.input(EventKind::PointerUp(button)),
                    None => EventStatus::Ignored,
                }
            }
            MouseEvent::WheelScrolled { delta, modifiers } => {
                self.mods.set(translate_mods(modifiers));
                let (dx, dy) = match delta {
                    ScrollDelta::Lines { x, y } => (x, y),
                    // A pixel delta is far finer than a notch, so scale it down
                    // or one flick sweeps a control's whole range.
                    ScrollDelta::Pixels { x, y } => (x / 50.0, y / 50.0),
                };
                self.input(EventKind::Scroll { dx, dy })
            }
            // The pointer leaving cancels anything in progress, which is what
            // a user who drags off a knob and lets go expects.
            MouseEvent::CursorLeft => self.input(EventKind::PointerLeave),
            _ => EventStatus::Ignored,
        }
    }
}

/// Not every button is one the toolkit has.
fn translate_button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Right),
        _ => None,
    }
}

fn translate_mods(mods: keyboard_types::Modifiers) -> Modifiers {
    use keyboard_types::Modifiers as Held;
    Modifiers {
        shift: mods.contains(Held::SHIFT),
        ctrl: mods.contains(Held::CONTROL),
        alt: mods.contains(Held::ALT),
    }
}

/// Shape and extract outlines for a display list.
///
/// The same twenty lines as `fairlightui-view`'s, because the conversion
/// between `fairlightui-text`'s atlas and `fairlightui-gpu`'s sits between two
/// crates that do not depend on each other and so has nowhere better to live
/// yet. Worth consolidating when a third host wants it.
fn atlas_for(list: &fairlightui_core::display::DisplayList) -> GlyphAtlas {
    let built = fairlightui_text::atlas::build(list, &bundled::shaper());
    GlyphAtlas {
        curves: built.curves,
        placements: built
            .placements
            .iter()
            .map(|p| GlyphPlacement {
                cmd: p.cmd,
                origin: p.origin,
                font_size: p.font_size,
                bounds: p.bounds,
                first_curve: p.first_curve,
                curve_count: p.curve_count,
            })
            .collect(),
    }
}
