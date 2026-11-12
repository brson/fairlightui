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
//!
//! # When it draws
//!
//! Only when there is something new to show. baseview calls
//! [`WindowHandler::draw`] when the window is first shown, exposed or resized,
//! and when the handler asks for a frame; it does not tick. This crate asks for
//! one when input produced an intent, and otherwise when
//! [`PluginApp::next_frame`] says so. An editor whose state changes somewhere
//! else -- host automation, a preset load on the host's thread -- wakes the
//! window with [`Window::request_poll`] or a [`baseview::WindowWaker`] from
//! [`Window::waker`], and is asked again.
//!
//! Neither is safe from the audio thread: waking takes a lock or posts a
//! platform message. A meter fed by the audio thread is therefore polled, by
//! answering [`NextFrame::After`] at its own rate for as long as it moves.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use baseview::{
    Event as BaseviewEvent, EventStatus, HandlerError, MouseButton, MouseEvent, ScrollDelta,
    TimerHandle, Window, WindowContext, WindowHandler, WindowSettings, WindowSize,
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

    /// When the editor next needs a frame that nothing else will ask for.
    ///
    /// Input that produced an intent, a resize and an expose are drawn
    /// regardless; this is for everything else, at time `t`. Asked after every
    /// frame, and whenever the window is woken (see the module note on when it
    /// draws).
    ///
    /// The default is [`NextFrame::Now`], a frame at every display refresh:
    /// correct for anything and wasteful for most, because an editor that does
    /// not answer should still draw. An editor whose meters move ten times a
    /// second should answer `After` a tenth of a second while they move and
    /// [`NextFrame::Idle`] once they rest, and leave the GPU to the audio
    /// thread it shares a machine with.
    fn next_frame(&self, t: f32) -> NextFrame {
        let _ = t;
        NextFrame::Now
    }
}

/// When an editor next needs drawing, by its own account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextFrame {
    /// At the next display refresh.
    Now,
    /// Once this long has passed, for something that moves at its own rate.
    After(Duration),
    /// Not until something wakes the window.
    Idle,
}

/// How to open the editor.
pub struct Options {
    /// Size of the window, in **physical** pixels.
    ///
    /// Physical rather than logical because that is what a CLAP host works in
    /// on X11 and Win32: `clap_plugin_gui.get_size` is answered in device
    /// pixels, and a window opened at a different size from the one the host
    /// was told is a window the host has allocated the wrong space for.
    ///
    /// The scene is laid out at [`natural`](Self::natural) and fitted to this,
    /// so asking for more pixels draws the same design larger and sharper
    /// rather than showing more of it.
    pub width: f64,
    pub height: f64,
    /// The size the scene is designed at, which the window's contents are fitted
    /// to. Defaults to the window size, which means no scaling.
    pub natural: Option<Size>,
    pub title: String,
    /// What the platform's scale factor is, if the host has said.
    ///
    /// Passed to baseview as its fallback, so that the toolkit and the host
    /// agree on how many physical pixels a logical one is. Without it baseview
    /// reads `Xft.dpi` and may reach a different answer from the host's, and
    /// the window comes out a fraction of the size the host reserved.
    pub scale: f64,
    /// Close after this many frames.
    ///
    /// For tests and CI, which need a window that goes away on its own.
    /// `fairlightui-view` has `--frames` for the same reason. Only frames that
    /// are drawn count, so an editor that goes [`NextFrame::Idle`] stays open.
    pub frames: Option<u64>,
    /// Where a line of diagnostics goes.
    ///
    /// Defaults to stderr, which a plugin does not reliably have: a host runs
    /// it inside its own process and may route stderr into a log of its own,
    /// into a dialog, or nowhere. A host application that knows better -- a
    /// file, its own logger -- passes one.
    pub log: Option<Logger>,
    /// Keep a copy of the last frame's pixels.
    ///
    /// Costs the surface a `COPY_SRC` usage and a readback per frame, so it is
    /// off unless a test asks. The pixels land in [`Capture`].
    pub capture: Option<Capture>,
}

/// Where a line of diagnostics goes.
pub type Logger = std::sync::Arc<dyn Fn(&str) + Send + Sync>;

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
            scale: 1.0,
            log: None,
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

    /// The platform scale factor the host reported.
    pub fn with_scale(mut self, scale: f64) -> Self {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
        self
    }

    /// Send diagnostics somewhere other than stderr.
    pub fn with_log(mut self, log: Logger) -> Self {
        self.log = Some(log);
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
///
/// The handle is also how the host's side reaches the editor. A plugin's
/// window is a child of its host's, and resizing the parent does not resize
/// the child: the host says so out of band, with CLAP's `gui.set_size`, and the
/// plugin passes it on with [`Window::resize`] in physical pixels. That does
/// not echo back to the host as a resize request. A host confirms a size it
/// accepted by setting it, so most such calls change nothing; skip those
/// rather than make the display server resize a window to its own size.
/// [`Window::request_poll`] asks the editor's [`PluginApp::next_frame`] again,
/// for state that changed on the host's side.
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
        .with_size(baseview::dpi::PhysicalSize::new(
            options.width.max(1.0) as u32,
            options.height.max(1.0) as u32,
        ))
        // The host's, so that baseview's idea of a logical pixel and the
        // host's are the same one.
        .with_fallback_scale_factor(options.scale);
    if let Some(parent) = parent {
        settings = settings.with_parent(Some(parent));
    }

    let capture = options.capture.clone();
    let frames = options.frames;
    let log = options.log.clone();

    let host_scale = options.scale;

    Window::create(settings, move |ctx: WindowContext| {
        let physical: baseview::dpi::PhysicalSize<u32> = ctx.size().into();

        // Reported rather than acted on. A caller that sizes its window by a
        // scale factor needs it *before* the window exists -- a host has
        // already been told how big the editor is by then -- so this is a
        // check on whatever the caller worked out, not the source of it.
        // Correcting the size from here means asking the host to resize,
        // which measured against Bitwig costs a visible jump and a
        // destroy-and-recreate of the editor.
        let found = ctx.scale_factor();
        report(
            log.as_ref(),
            &format!(
                "fairlightui-baseview: platform scale {found:.3}, sized for {host_scale:.3}"
            ),
        );
        let gpu = Gpu::new(
            ctx.platform_handle(),
            physical.width,
            physical.height,
            capture.is_some(),
            log.as_ref(),
        )
        .map_err(|e| {
            report(log.as_ref(), &format!("fairlightui-baseview: {e}"));
            HandlerError::from_boxed(e.into())
        })?;

        Ok(Host {
            // First, so it is dropped first. See the module note.
            gpu: RefCell::new(gpu),
            app: RefCell::new(app),
            shaper: RefCell::new(bundled::shaper()),
            ui: RefCell::new(Ui::new()),
            last: RefCell::new(None),
            cursor: Cell::new(Point::new(0.0, 0.0)),
            mods: Cell::new(Modifiers::default()),
            due: Cell::new(None),
            frames_left: Cell::new(frames),
            capture,
            natural,
            start: Instant::now(),
            ctx,
        })
    })
    .inspect(|window| {
        // Creating a window does not map it: baseview maps on `show`, and
        // without this the editor is only ever on screen when the host
        // happens to map the child it was handed -- which some do, some do
        // not, and some do late enough to race the first frames. The Slint
        // path in synth4 has always called this.
        let _ = window.show();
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
            // Not drawn into, so nothing asks for frames; the timer is what
            // notices the child closing.
            let watch = ctx
                .create_timer(Duration::from_millis(50))
                .map_err(|e| HandlerError::from_boxed(Box::new(e)))?;
            Ok(NestHost { child: Some(child), ctx, _watch: watch })
        },
    )
}

/// A window whose only job is to be a parent.
struct NestHost {
    child: Option<Window>,
    ctx: WindowContext,
    /// Kept because on X11 a timer whose handle is dropped keeps running but
    /// stops calling [`WindowHandler::on_timer`], whatever baseview's docs
    /// say about the handle having no effect on the timer.
    _watch: TimerHandle,
}

impl WindowHandler for NestHost {
    fn draw(&self) -> Result<(), HandlerError> {
        Ok(())
    }

    fn on_timer(&self, _timer: &TimerHandle) {
        if !self.child.as_ref().is_some_and(Window::is_open) {
            self.ctx.request_close();
        }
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
        log: Option<&Logger>,
    ) -> Result<Self, String> {
        // **Not `Backends::all()`, and this is the whole reason.**
        //
        // wgpu's instance brings up every backend it was asked for, so
        // `all()` constructs a GLES/EGL instance even when Vulkan is the
        // adapter in use -- and on Linux that instance must be terminated on
        // drop. `eglTerminate` runs against whatever display EGL bound at
        // startup, which with `WAYLAND_DISPLAY` set is a Wayland connection
        // this process does not own: a host's. Tearing the editor down then
        // dismantles a connection the host is still using, and in a host that
        // runs plugins inside its own engine process that is the host's crash.
        //
        // `fairlightui-view` reaches the same fault from the other direction
        // and fixes it by drop order; a plugin cannot, because the window
        // belongs to the host and goes away first. Not creating the EGL
        // instance is the fix available here.
        //
        // `PRIMARY` is Vulkan on Linux, Metal on macOS and DX12 on Windows.
        let mut instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::PRIMARY,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let mut surface = instance.create_surface(handle.clone());

        if surface.is_err() {
            // No primary backend here. GL is better than no editor, and the
            // caller is told which one it got so that a crash on teardown has
            // a first suspect.
            report(log, "fairlightui-baseview: no primary backend, falling back to GL");
            instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::all(),
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            surface = instance.create_surface(handle);
        }

        let surface = surface.map_err(|e| format!("create_surface: {e}"))?;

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

            // Once per editor. A plugin runs inside somebody else's process
            // with no console of its own, and when a window comes up black the
            // first things worth knowing are which adapter, which backend,
            // which format and what size it thought it had.
            report(
                log,
                &format!(
                    "fairlightui-baseview: {width}x{height} on {} ({:?}), {:?} {:?}",
                    adapter.get_info().name,
                    adapter.get_info().backend,
                    format,
                    color_space,
                ),
            );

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

    /// The next frame, reconfiguring once if the swapchain has gone stale.
    ///
    /// **A surface that hands back no texture has to be reconfigured**, and an
    /// earlier version of this simply skipped the frame. That is a black
    /// window that never recovers: a host mapping or moving the window it
    /// parented leaves the swapchain outdated, nothing here notices, and every
    /// subsequent frame is skipped for the same reason. Reconfiguring costs a
    /// swapchain rebuild on a frame that was not going to draw anyway.
    fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        use wgpu::CurrentSurfaceTexture::{Suboptimal, Success};
        // Suboptimal still holds a usable texture, and the frame after a
        // resize is routinely suboptimal; drawing it beats dropping it.
        if let Success(tex) | Suboptimal(tex) = self.surface.get_current_texture() {
            return Some(tex);
        }
        self.surface.configure(&self.renderer.device, &self.config);
        match self.surface.get_current_texture() {
            Success(tex) | Suboptimal(tex) => Some(tex),
            _ => None,
        }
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
    /// When the frame already asked of baseview is due, if one is.
    due: Cell<Option<Instant>>,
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
        self.redraw_at(Instant::now());
        EventStatus::Captured
    }

    /// Ask the app when it next wants a frame, and see that one comes by then.
    fn schedule(&self) {
        let next = self.app.borrow().next_frame(self.elapsed());
        let now = Instant::now();
        match next {
            NextFrame::Now => self.redraw_at(now),
            // Too far off to represent is never.
            NextFrame::After(wait) => {
                if let Some(at) = now.checked_add(wait) {
                    self.redraw_at(at);
                }
            }
            NextFrame::Idle => {}
        }
    }

    /// Ask baseview for a frame at `at`, unless one is already coming sooner.
    ///
    /// Each delayed request arms a timer of its own, and the app is asked on
    /// every frame and every poll. Asking baseview each time would start a new
    /// chain of frames on every wake and never retire the old ones, so one
    /// request is kept outstanding and a later one is folded into it. A request
    /// already due is made again: it may have been dropped, since baseview
    /// discards one made in the poll just before a frame, and asking for an
    /// immediate frame twice arms nothing.
    fn redraw_at(&self, at: Instant) {
        let now = Instant::now();
        if let Some(due) = self.due.get()
            && due > now
            && due <= at
        {
            return;
        }
        self.due.set(Some(at));
        match at.checked_duration_since(now) {
            Some(wait) if !wait.is_zero() => self.ctx.request_redraw_after(wait),
            _ => self.ctx.request_redraw(),
        }
    }
}

impl<A: PluginApp> WindowHandler for Host<A> {
    /// Draws a frame. baseview calls this only when one is wanted; see the
    /// module note on when it draws.
    fn draw(&self) -> Result<(), HandlerError> {
        if self.due.get().is_some_and(|due| due <= Instant::now()) {
            self.due.set(None);
        }

        let t = self.elapsed();
        let mut gpu = self.gpu.borrow_mut();
        let target = gpu.size();

        // No texture to draw into, which a surface mid-reconfigure can do.
        // Nothing else will ask for this frame again, so this does.
        let Some(surface_tex) = gpu.acquire() else {
            self.redraw_at(Instant::now());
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
                return Ok(());
            }
        }

        self.schedule();
        Ok(())
    }

    /// Asks the app again, because something woke the window or a frame is
    /// about to be drawn.
    fn poll(&self) {
        self.schedule();
    }

    /// baseview draws after a resize of its own accord.
    fn resized(&self, new_size: WindowSize) -> Result<(), HandlerError> {
        let physical: baseview::dpi::PhysicalSize<u32> = new_size.into();
        self.gpu.borrow_mut().resize(physical.width, physical.height);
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

/// Send one line wherever the caller asked, or to stderr.
fn report(log: Option<&Logger>, line: &str) {
    match log {
        Some(log) => log(line),
        None => eprintln!("{line}"),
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
                color: p.color,
            })
            .collect(),
    }
}
