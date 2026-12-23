//! fairlightui in a plugin window.
//!
//! `fairlightui-view` hosts an application in a window the
//! program owns. A plugin does not own its window: the host hands it one
//! through CLAP's `gui.set_parent`, and the editor is a child inside it. This
//! crate is that host -- the same renderer, the same scene, a different owner
//! of the window and a different event source.
//!
//! ```no_run
//! # use fairlightui_core::text::TextMeasure;
//! struct Editor;
//! impl fairlightui_baseview::App for Editor {
//!     fn scene(&self, _t: f64, _m: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
//!         # unimplemented!()
//!     }
//!     // One look, whatever the host's.
//!     fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}
//!     fn text_scale(&mut self, _scale: f32) {}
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
//! **No winit.** Pulling `fairlightui-view` in would put winit, its Wayland
//! stack and its X11 stack inside every plugin binary. What the hosts
//! share -- the [`App`] trait, and the [`Front`] that runs an app on a thread
//! of its own and routes input to it -- is in `fairlightui-host`, which has no window
//! library, and this crate is the window around it.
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
//! one when input produced an intent or moved the hover or press, at every
//! refresh while a transition is on its way, and otherwise when
//! [`App::next_frame`] says so.
//!
//! Drawing is not building, and they are not done on the same thread. The
//! app lives on a thread of its own, behind a [`Front`]: the scene is built
//! there, for an intent, the pointer, or a frame `next_frame` asked for, and
//! the window is woken to draw it when it is ready. The window's thread --
//! which is often the host's own UI thread -- routes input, springs the
//! animator towards the scene last built, and draws, so an expose, a resize
//! or a transition's frame never waits on a build, and neither does the
//! host.
//!
//! An editor whose state changes somewhere else -- host automation, a preset
//! load on the host's thread -- is sent it on the [`Link`] the app was made
//! with, which wakes the build thread and builds a frame after it. One that
//! reads such state for itself wakes the window with
//! [`Window::request_poll`] or a [`baseview::WindowWaker`] from
//! [`Window::waker`], and is asked again.
//! A timed frame is kept by the build thread, which asks [`App::wake`] when
//! it comes due.
//!
//! None is safe from the audio thread: a send can allocate, and waking
//! takes a lock or posts a platform message. A meter fed by the audio thread is therefore polled, by
//! answering [`NextFrame::After`] at its own rate for as long as it moves.

use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

use baseview::{
    Event as BaseviewEvent, EventStatus, HandlerError, MouseButton, MouseEvent, ScrollDelta,
    TimerHandle, Window, WindowContext, WindowEvent, WindowHandler, WindowSettings, WindowSize,
};
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::window::{DevicePoint, DeviceSize};
use fairlightui_core::interact::{Button, Event, EventKind, Modifiers, PIXELS_PER_NOTCH, Pointer};
use fairlightui_gpu::{best_adapter, surface_choice, Renderer, Swapchain};
use fairlightui_host::{Front, Held};

pub use fairlightui_host::{App, FEED_POLL, Link, Message, NextFrame, Notice, Scheme};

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
    /// to. Defaults to the scene's own, as last built, as in every host.
    pub natural: Option<Size>,
    pub title: String,
    /// The scheme the editor draws in, since neither CLAP nor baseview
    /// reports one. Dark unless set.
    pub scheme: Scheme,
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
pub struct Capture(std::sync::Arc<std::sync::Mutex<Captured>>);

#[derive(Default)]
struct Captured {
    image: Option<fairlightui_gpu::Image>,
    adapter: Option<wgpu::AdapterInfo>,
}

impl Capture {
    pub fn new() -> Self {
        Self::default()
    }

    /// The last frame, if one was captured.
    pub fn take(&self) -> Option<fairlightui_gpu::Image> {
        self.0.lock().expect("capture").image.take()
    }

    /// The adapter the frames were drawn on, once one was.
    ///
    /// For a test comparing a frame with one drawn without a window, which
    /// must be drawn on the same adapter: two drivers round differently, and
    /// a window may be able to present only on one that is not the best.
    pub fn adapter(&self) -> Option<wgpu::AdapterInfo> {
        self.0.lock().expect("capture").adapter.clone()
    }

    fn put(&self, image: fairlightui_gpu::Image, adapter: wgpu::AdapterInfo) {
        let mut captured = self.0.lock().expect("capture");
        captured.image = Some(image);
        captured.adapter = Some(adapter);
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
            scheme: Scheme::default(),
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

    pub fn with_scheme(mut self, scheme: Scheme) -> Self {
        self.scheme = scheme;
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
/// [`Window::request_poll`] asks the editor's [`App::next_frame`] again,
/// for state that changed on the host's side.
///
/// `Send` because the app is moved to the thread it is built on.
/// [`open_with`] makes an app there instead, for one that cannot move.
pub fn open<A: App + Send + 'static>(
    parent: Option<&impl raw_window_handle::HasWindowHandle>,
    options: Options,
    app: A,
) -> Result<Window, baseview::Error> {
    open_with(parent, options, move |_| app)
}

/// Open an editor whose app is made on the thread it is built on.
///
/// For an app that is not `Send`, such as a
/// `fairlightui_host::document::DocumentApp`, whose document is not. `make`
/// is called once, on the app's own thread, before the first frame, with a
/// [`Link`] to that thread, for the plugin's other threads to send the app
/// what they have for it. Otherwise the same as [`open`].
pub fn open_with<A: App + 'static>(
    parent: Option<&impl raw_window_handle::HasWindowHandle>,
    options: Options,
    make: impl FnOnce(Link) -> A + Send + 'static,
) -> Result<Window, baseview::Error> {
    let natural = options.natural;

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
    let scheme = options.scheme;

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

        let start = Instant::now();
        let waker = ctx.waker();
        let said = log.clone();
        let mut front = Front::spawn(
            make,
            start,
            scheme,
            // Neither CLAP nor baseview says what size the reader's text is.
            1.0,
            move || waker.request_redraw(),
            move |notice| report(said.as_ref(), notice.text().trim_end()),
        );
        // The first frame is drawn as the window opens, and has a scene to
        // draw: the window waits for it, as it waited for a build before
        // the build had a thread.
        front.wait();

        Ok(Host {
            // First, so it is dropped first. See the module note.
            gpu: RefCell::new(gpu),
            front: RefCell::new(front),
            cursor: Cell::new(DevicePoint::ZERO),
            mods: Cell::new(Modifiers::default()),
            held: Cell::new(Held::new()),
            frames_left: Cell::new(frames),
            capture,
            natural,
            start,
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
pub fn open_nested_for_test<A: App + Send + 'static>(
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
    swapchain: Swapchain,
    renderer: Renderer,
    adapter: wgpu::AdapterInfo,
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
            // nobody has answered. So the viewer's HDR query, white scale and
            // reconfigure-on-move are left out, and every frame is drawn with
            // `OutputTransform::Sdr` at a white scale of 1.
            let (format, color_space) = surface_choice(&caps.format_capabilities, false)
                .ok_or_else(|| String::from("surface offers no sRGB format"))?;

            let usage = match readable {
                true => wgpu::TextureUsages::COPY_SRC,
                false => wgpu::TextureUsages::empty(),
            };
            let swapchain =
                Swapchain::new(surface, &adapter, &renderer.device, (format, color_space), (width, height), usage);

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

            Ok(Gpu { swapchain, renderer, adapter: adapter.get_info() })
        })
    }

    fn size(&self) -> DeviceSize {
        DeviceSize::from_whole(self.swapchain.size())
    }

    /// Copy the swapchain image out, so a test can look at what was drawn.
    ///
    /// The surface format is whatever the platform offered, which on Linux is
    /// `Bgra8UnormSrgb`; the channels are swapped here so an `Image` always
    /// reads RGBA whatever the swapchain holds.
    fn read_back(&self, texture: &wgpu::Texture) -> Result<fairlightui_gpu::Image, String> {
        let (width, height) = self.swapchain.size();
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

        let format = self.swapchain.config().format;
        let bgra = format == wgpu::TextureFormat::Bgra8UnormSrgb || format == wgpu::TextureFormat::Bgra8Unorm;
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
struct Host {
    /// First, so it is dropped first. See the module note on drop order.
    gpu: RefCell<Gpu>,
    /// The app, on a thread of its own, and what routes input to it and
    /// draws its scenes here.
    front: RefCell<Front>,
    cursor: Cell<DevicePoint>,
    mods: Cell<Modifiers>,
    /// The mouse buttons down, so a drag goes on when the pointer leaves the
    /// window.
    held: Cell<Held>,
    /// Frames before closing, for tests.
    frames_left: Cell<Option<u64>>,
    capture: Option<Capture>,
    /// What [`Options::natural`] fixed, if it fixed anything.
    natural: Option<Size>,
    start: Instant,
    ctx: WindowContext,
}

impl Host {
    fn held<R>(&self, f: impl FnOnce(&mut Held) -> R) -> R {
        let mut held = self.held.get();
        let r = f(&mut held);
        self.held.set(held);
        r
    }

    fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Route one input event. A scroll is drawn at once; anything else the
    /// build thread wakes the window for once the scene is built.
    fn input(&self, kind: EventKind) -> EventStatus {
        let event = Event {
            kind,
            pos: self.cursor.get(),
            mods: self.mods.get(),
            time: self.elapsed(),
            pointer: Pointer::MOUSE,
        };
        let routed = self.front.borrow_mut().input(event);
        if routed.redraw {
            self.ctx.request_redraw();
        }
        match routed.changed {
            true => EventStatus::Captured,
            false => EventStatus::Ignored,
        }
    }
}

impl WindowHandler for Host {
    /// Draws a frame. baseview calls this only when one is wanted; see the
    /// module note on when it draws.
    fn draw(&self) -> Result<(), HandlerError> {
        let t = self.elapsed();
        let mut gpu = self.gpu.borrow_mut();
        let mut front = self.front.borrow_mut();
        front.take();
        let natural = self.natural.unwrap_or_else(|| front.scene().expect("waited for when opened").display.viewport);
        let fit = Fit::contain(natural, gpu.size());
        front.pane.ui.set_fit(fit);

        // No texture to draw into, which a surface mid-reconfigure can do.
        // Nothing else will ask for this frame again, so this does.
        let Some(target) = gpu.swapchain.acquire() else {
            self.ctx.request_redraw();
            return Ok(());
        };

        let size = gpu.swapchain.size();
        let moving = front.draw_sdr(&mut gpu.renderer, &target, size, t, fit);
        drop(front);

        if let Some(capture) = self.capture.as_ref()
            && gpu.swapchain.config().usage.contains(wgpu::TextureUsages::COPY_SRC)
        {
            match gpu.read_back(&target.frame.texture) {
                Ok(image) => capture.put(image, gpu.adapter.clone()),
                Err(e) => return Err(HandlerError::from_boxed(e.into())),
            }
        }

        target.present(&gpu.renderer.queue);

        if let Some(left) = self.frames_left.get() {
            let left = left.saturating_sub(1);
            self.frames_left.set(Some(left));
            if left == 0 {
                self.ctx.request_close();
                return Ok(());
            }
        }

        // A transition on its way draws again without building: the scene it
        // is moving towards is the one already built.
        if moving {
            self.ctx.request_redraw();
        }
        Ok(())
    }

    /// Asks the app again, because something woke the window or a frame is
    /// about to be drawn.
    fn poll(&self) {
        self.front.borrow_mut().poll();
    }

    /// baseview draws after a resize of its own accord.
    fn resized(&self, new_size: WindowSize) -> Result<(), HandlerError> {
        let physical: baseview::dpi::PhysicalSize<u32> = new_size.into();
        self.gpu.borrow_mut().swapchain.resize(physical.width, physical.height);
        Ok(())
    }

    fn on_event(&self, event: BaseviewEvent) -> EventStatus {
        let mouse = match event {
            BaseviewEvent::Mouse(mouse) => mouse,
            // Whatever took the focus may have taken the pointer, and the
            // release with it, so a drag is abandoned rather than left held.
            BaseviewEvent::Window(WindowEvent::Unfocused) => {
                return match self.held(Held::blur) {
                    true => self.input(EventKind::PointerLeave),
                    false => EventStatus::Ignored,
                };
            }
            _ => return EventStatus::Ignored,
        };

        match mouse {
            MouseEvent::CursorMoved { position, modifiers } => {
                // baseview reports the cursor in physical pixels.
                self.cursor.set(DevicePoint::new(position.x as f32, position.y as f32));
                self.mods.set(translate_mods(modifiers));
                self.input(EventKind::PointerMove)
            }
            MouseEvent::ButtonPressed { button, modifiers } => {
                self.mods.set(translate_mods(modifiers));
                match translate_button(button) {
                    Some(button) => {
                        self.held(|h| h.press(button));
                        self.input(EventKind::PointerDown(button))
                    }
                    None => EventStatus::Ignored,
                }
            }
            MouseEvent::ButtonReleased { button, modifiers } => {
                self.mods.set(translate_mods(modifiers));
                match translate_button(button) {
                    Some(button) => {
                        let left_outside = self.held(|h| h.release(button));
                        let status = self.input(EventKind::PointerUp(button));
                        if left_outside {
                            self.input(EventKind::PointerLeave);
                        }
                        status
                    }
                    None => EventStatus::Ignored,
                }
            }
            MouseEvent::WheelScrolled { delta, modifiers } => {
                self.mods.set(translate_mods(modifiers));
                let (dx, dy) = match delta {
                    ScrollDelta::Lines { x, y } => (x, y),
                    // A pixel delta is far finer than a notch, so scale it down
                    // or one flick sweeps a control's whole range.
                    ScrollDelta::Pixels { x, y } => (x / PIXELS_PER_NOTCH, y / PIXELS_PER_NOTCH),
                };
                self.input(EventKind::Scroll { dx, dy })
            }
            // A drag goes on outside the window, where baseview still reports
            // its moves and its release -- by capture on Windows, by the
            // implicit grab on X11 -- and the leave waits for that.
            MouseEvent::CursorLeft => {
                match self.held(Held::leave) {
                    true => self.input(EventKind::PointerLeave),
                    false => EventStatus::Ignored,
                }
            }
            MouseEvent::CursorEntered => {
                self.held(Held::enter);
                EventStatus::Ignored
            }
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

/// The toolkit's modifiers, from baseview's.
///
/// Command on a Mac, which baseview calls meta, is Control, as it is in the
/// other hosts.
fn translate_mods(mods: keyboard_types::Modifiers) -> Modifiers {
    use keyboard_types::Modifiers as Held;
    Modifiers {
        shift: mods.contains(Held::SHIFT),
        ctrl: mods.intersects(Held::CONTROL | Held::META),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_is_control() {
        use keyboard_types::Modifiers as Held;
        assert!(translate_mods(Held::META).ctrl);
        assert!(translate_mods(Held::CONTROL).ctrl);
        assert_eq!(
            translate_mods(Held::SHIFT | Held::ALT),
            Modifiers { shift: true, ctrl: false, alt: true }
        );
    }

    /// Compiled, not run: an app that cannot leave its thread still opens,
    /// made on the window's.
    #[allow(dead_code)]
    fn an_app_that_is_not_send_opens(parent: &impl raw_window_handle::HasWindowHandle) {
        struct Local(std::rc::Rc<()>);
        impl App for Local {
            fn scene(&self, _t: f64, _m: &mut dyn fairlightui_core::text::TextMeasure) -> fairlightui_core::scene::Scene {
                unimplemented!()
            }
            fn scheme(&mut self, _scheme: Scheme) {}

            fn text_scale(&mut self, _scale: f32) {}
        }
        let _ = open_with(Some(parent), Options::new(1.0, 1.0), |_| Local(std::rc::Rc::new(())));
    }
}
