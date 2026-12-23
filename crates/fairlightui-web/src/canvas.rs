//! The host: a canvas, the surface on it, and the frames it asks the browser
//! for.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Once;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::window::{DevicePoint, DeviceSize, LogicalPoint, LogicalSize, ScaleFactor};
use fairlightui_core::interact::{Event, EventKind, Modifiers, Pointer};
use fairlightui_gpu::{Renderer, Swapchain, surface_choice};
use fairlightui_host::{App, Editor, Notice, Scheme};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    AddEventListenerOptions, EventTarget, HtmlCanvasElement, MediaQueryList, PointerEvent, ResizeObserver,
    WheelEvent,
};
use web_time::Instant;

use crate::input;
use crate::schedule::{self, Ask};

/// An app drawing into a canvas, until this is dropped.
///
/// Dropping it removes its listeners and cancels the frames it asked for,
/// leaving the canvas as the last frame drew it. An application that runs for
/// the page's life [`forget`](Running::forget)s it.
pub struct Running {
    host: Rc<dyn Stop>,
    listeners: Vec<Listener>,
    resize: ResizeObserver,
    _on_resize: Closure<dyn FnMut()>,
}

impl Running {
    /// Run for as long as the page does.
    pub fn forget(self) {
        std::mem::forget(self);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.resize.disconnect();
        self.listeners.clear();
        self.host.stop();
    }
}

/// Start `app` drawing into `canvas`.
///
/// The canvas is sized by the page, in CSS, and drawn at that size times the
/// device's pixel ratio. Its `aspect-ratio` is set to the scene's, so a canvas
/// given only a width comes out the scene's shape; one given both is
/// letterboxed. Its `touch-action` is set to `none`, or a finger dragging a
/// knob would scroll the page instead.
///
/// The app draws in `scheme`, or with `None` in the page's
/// `prefers-color-scheme`, and is told again when that changes. A page whose
/// own colours do not follow the reader's setting says which it is.
///
/// Draws with WebGPU where the browser has it and WebGL2 where it does not.
/// Fails where it has neither, which is the error to show in place of the
/// canvas.
pub async fn start<A: App + 'static>(
    canvas: HtmlCanvasElement,
    app: A,
    scheme: Option<Scheme>,
) -> Result<Running, String> {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| web_sys::console::error_1(&info.to_string().into())));
    });

    let window = web_sys::window().ok_or("no window")?;
    let dark = window
        .match_media("(prefers-color-scheme: dark)")
        .map_err(|e| format!("matchMedia: {e:?}"))?
        .ok_or("matchMedia answered nothing")?;
    let dpr = window.device_pixel_ratio();
    let gpu = Gpu::new(canvas.clone(), dpr).await?;

    let style = canvas.style();
    style.set_property("touch-action", "none").map_err(|e| format!("style: {e:?}"))?;
    style.set_property("user-select", "none").map_err(|e| format!("style: {e:?}"))?;

    let mut editor = Editor::new(app);
    editor.scheme(scheme.unwrap_or_else(|| scheme_of(&dark)));
    editor.text_scale(text_scale());

    let host = Rc::new_cyclic(|me: &Weak<Host<A>>| Host {
        gpu: RefCell::new(gpu),
        editor: RefCell::new(editor),
        canvas: canvas.clone(),
        window: window.clone(),
        start: Instant::now(),
        cursor: Cell::new(DevicePoint::ZERO),
        cursor_css: Cell::new("default"),
        mods: Cell::new(Modifiers::default()),
        raf: Cell::new(None),
        timer: Cell::new(None),
        viewport: Cell::new(Size::default()),
        on_frame: {
            let me = me.clone();
            Closure::new(move |_: f64| {
                if let Some(h) = me.upgrade() {
                    h.frame();
                }
            })
        },
        on_timer: {
            let me = me.clone();
            Closure::new(move || {
                if let Some(h) = me.upgrade() {
                    h.woken();
                }
            })
        },
    });

    let mut listeners = Vec::new();
    let target: &EventTarget = canvas.as_ref();
    for kind in ["pointermove", "pointerdown", "pointerup", "pointerleave", "pointercancel"] {
        let me = Rc::downgrade(&host);
        listeners.push(Listener::new(target, kind, false, move |e| {
            if let Some(h) = me.upgrade() {
                h.pointer(kind, e.unchecked_ref());
            }
        })?);
    }
    // Not passive: a wheel turned over a control is the control's, and the
    // page must not scroll too. One that changed nothing is left to scroll it.
    let me = Rc::downgrade(&host);
    listeners.push(Listener::new(target, "wheel", true, move |e| {
        if let Some(h) = me.upgrade() {
            h.wheel(e.unchecked_ref());
        }
    })?);
    if scheme.is_none() {
        let me = Rc::downgrade(&host);
        listeners.push(Listener::new(dark.as_ref(), "change", false, move |e| {
            if let Some(h) = me.upgrade() {
                h.scheme(scheme_of(e.unchecked_ref()));
            }
        })?);
    }

    let me = Rc::downgrade(&host);
    let on_resize = Closure::<dyn FnMut()>::new(move || {
        if let Some(h) = me.upgrade() {
            h.redraw_at(Instant::now());
        }
    });
    let resize = ResizeObserver::new(on_resize.as_ref().unchecked_ref()).map_err(|e| format!("ResizeObserver: {e:?}"))?;
    resize.observe(&canvas);

    host.redraw_at(Instant::now());
    Ok(Running { host, listeners, resize, _on_resize: on_resize })
}

/// The reader's text size, as the page's root font size has it, where the
/// app may ask; one where it may not.
fn text_scale() -> f32 {
    #[cfg(feature = "system")]
    let said = fairlightui_system::text_scale();
    #[cfg(not(feature = "system"))]
    let said = None;
    said.unwrap_or(1.0)
}

fn scheme_of(dark: &MediaQueryList) -> Scheme {
    match dark.matches() {
        true => Scheme::Dark,
        false => Scheme::Light,
    }
}

/// One event listener, removed when dropped.
struct Listener {
    target: EventTarget,
    kind: &'static str,
    f: Closure<dyn FnMut(web_sys::Event)>,
}

impl Listener {
    fn new(
        target: &EventTarget,
        kind: &'static str,
        cancels: bool,
        f: impl FnMut(web_sys::Event) + 'static,
    ) -> Result<Listener, String> {
        let f = Closure::<dyn FnMut(web_sys::Event)>::new(f);
        let options = AddEventListenerOptions::new();
        options.set_passive(!cancels);
        target
            .add_event_listener_with_callback_and_add_event_listener_options(kind, f.as_ref().unchecked_ref(), &options)
            .map_err(|e| format!("addEventListener {kind}: {e:?}"))?;
        Ok(Listener { target: target.clone(), kind, f })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = self.target.remove_event_listener_with_callback(self.kind, self.f.as_ref().unchecked_ref());
    }
}

trait Stop {
    fn stop(&self);
}

/// Everything mutable is behind a cell, as in the plugin host: the browser
/// calls back through shared references, one at a time.
struct Host<A: App> {
    /// Declared first so it is dropped first, before the canvas it is on.
    gpu: RefCell<Gpu>,
    editor: RefCell<Editor<A>>,
    canvas: HtmlCanvasElement,
    window: web_sys::Window,
    start: Instant,
    /// Where the pointer is, in the canvas's physical pixels.
    cursor: Cell<DevicePoint>,
    /// The CSS cursor last set on the canvas.
    cursor_css: Cell<&'static str>,
    mods: Cell<Modifiers>,
    /// The animation frame asked for and not yet drawn.
    raf: Cell<Option<i32>>,
    /// The timer set for a frame further off, and when that frame is due.
    timer: Cell<Option<(i32, Instant)>>,
    /// The scene size the canvas's `aspect-ratio` was last set to.
    viewport: Cell<Size>,
    on_frame: Closure<dyn FnMut(f64)>,
    on_timer: Closure<dyn FnMut()>,
}

impl<A: App + 'static> Stop for Host<A> {
    fn stop(&self) {
        if let Some(id) = self.raf.take() {
            let _ = self.window.cancel_animation_frame(id);
        }
        self.clear_timer();
    }
}

impl<A: App + 'static> Host<A> {
    fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// See that a frame is drawn at `at`, unless one is already coming
    /// sooner; [`schedule::ask`] decides.
    fn redraw_at(&self, at: Instant) {
        let now = Instant::now();
        let timer = self.timer.get().map(|(_, due)| due);
        match schedule::ask(at, now, self.raf.get().is_some(), timer) {
            Ask::Nothing => {}
            Ask::Frame => {
                self.clear_timer();
                let id = self.window.request_animation_frame(self.on_frame.as_ref().unchecked_ref()).expect("requestAnimationFrame");
                self.raf.set(Some(id));
            }
            Ask::Timer => {
                self.clear_timer();
                // Rounded up, so it does not wake just before the frame is due
                // and find nothing to build.
                let wait = at.duration_since(now);
                let ms = (wait.as_secs_f64() * 1000.0).ceil().min(f64::from(i32::MAX)) as i32;
                let id = self
                    .window
                    .set_timeout_with_callback_and_timeout_and_arguments_0(self.on_timer.as_ref().unchecked_ref(), ms)
                    .expect("setTimeout");
                self.timer.set(Some((id, at)));
            }
        }
    }

    fn clear_timer(&self) {
        if let Some((id, _)) = self.timer.take() {
            self.window.clear_timeout_with_handle(id);
        }
    }

    /// A timed frame's time has come: draw it, unless the app says there is
    /// nothing new, and then look again after the same wait.
    fn woken(&self) {
        self.timer.set(None);
        let now = Instant::now();
        let at = self.editor.borrow_mut().woken(now);
        self.redraw_at(at.unwrap_or(now));
    }

    /// Ask the app when it next wants a scene built, and see that a frame
    /// comes by then.
    fn schedule(&self) {
        let at = self.editor.borrow_mut().schedule(self.elapsed(), Instant::now());
        if let Some(at) = at {
            self.redraw_at(at);
        }
    }

    fn scheme(&self, scheme: Scheme) {
        if self.editor.borrow_mut().scheme(scheme) {
            self.redraw_at(Instant::now());
        }
    }

    /// Route one input event, and draw if it changed anything. Says whether it
    /// did.
    fn input(&self, kind: EventKind) -> bool {
        let event = Event { kind, pos: self.cursor.get(), mods: self.mods.get(), time: self.elapsed(), pointer: Pointer::MOUSE };
        let changed = self.editor.borrow_mut().input(event);
        self.show_cursor();
        if changed {
            self.redraw_at(Instant::now());
        }
        changed
    }

    /// Show the cursor of the control the pointer was last routed to, as
    /// the canvas's CSS `cursor`.
    fn show_cursor(&self) {
        use fairlightui_core::semantics::Cursor;
        let editor = self.editor.borrow();
        let cursor = editor.scene().map_or(Cursor::Arrow, |s| editor.pane.ui.cursor(&s.display));
        let css = match cursor {
            Cursor::Arrow => "default",
            Cursor::Pointer => "pointer",
            Cursor::Text => "text",
            Cursor::ResizeX => "ew-resize",
            Cursor::ResizeY => "ns-resize",
        };
        if self.cursor_css.get() != css {
            self.cursor_css.set(css);
            self.canvas.style().set_property("cursor", css).expect("style");
        }
    }

    /// Take the position and modifiers from a mouse event, in the canvas's
    /// physical pixels.
    fn track(&self, e: &web_sys::MouseEvent) {
        let dpr = ScaleFactor(self.window.device_pixel_ratio() as f32);
        self.cursor.set(LogicalPoint::new(e.offset_x() as f32, e.offset_y() as f32).to_device(dpr));
        self.mods.set(input::modifiers(e.shift_key(), e.ctrl_key(), e.alt_key(), e.meta_key()));
    }

    fn pointer(&self, kind: &str, e: &PointerEvent) {
        self.track(e);
        let kind = match kind {
            "pointermove" => EventKind::PointerMove,
            "pointerdown" => match input::button(e.button()) {
                Some(b) => {
                    // Captured, the canvas has the pointer's moves and its
                    // release wherever it goes, and the browser holds its
                    // leave back until the release, so a drag goes on
                    // outside the canvas. The capture ends with the release.
                    self.canvas.set_pointer_capture(e.pointer_id()).expect("a pointer just pressed is active");
                    EventKind::PointerDown(b)
                }
                None => return,
            },
            "pointerup" => match input::button(e.button()) {
                Some(b) => EventKind::PointerUp(b),
                None => return,
            },
            // A leave comes during a drag only once it has been let go, so
            // cancelling is for what the browser took for a gesture of its
            // own.
            "pointerleave" | "pointercancel" => EventKind::PointerLeave,
            other => unreachable!("not listened for: {other}"),
        };
        self.input(kind);
    }

    fn wheel(&self, e: &WheelEvent) {
        self.track(e);
        let (dx, dy) = input::wheel(e.delta_x(), e.delta_y(), e.delta_mode());
        if self.input(EventKind::Scroll { dx, dy }) {
            e.prevent_default();
        }
    }

    /// Draw a frame: build the scene if anything it is built from changed,
    /// then draw it, or the transition towards it, into the canvas.
    fn frame(&self) {
        self.raf.set(None);
        let now = Instant::now();
        let t = self.elapsed();

        let mut gpu = self.gpu.borrow_mut();
        let ratio = self.window.device_pixel_ratio();
        gpu.fit_canvas(&self.canvas, ratio);
        let mut editor = self.editor.borrow_mut();
        // In CSS pixels, for a scene that fills the canvas.
        editor.window(gpu.size().to_logical(ScaleFactor(ratio as f32)).as_scene());
        if editor.build(t, now) {
            for notice in editor.app.notices() {
                say(&notice);
            }
        }
        let viewport = editor.scene().expect("built above").viewport();
        if viewport != self.viewport.get() {
            self.viewport.set(viewport);
            self.canvas
                .style()
                .set_property("aspect-ratio", &format!("{} / {}", viewport.w, viewport.h))
                .expect("style");
        }
        let fit = Fit::contain(viewport, gpu.size());
        editor.pane.ui.set_fit(fit);

        let Some(target) = gpu.swapchain.acquire() else {
            drop((editor, gpu));
            self.redraw_at(now);
            return;
        };

        let size = gpu.swapchain.size();
        let moving = editor.draw_sdr(&mut gpu.renderer, &target, size, t, fit);
        target.present(&gpu.renderer.queue);
        drop((editor, gpu));

        self.schedule();
        if moving {
            self.redraw_at(Instant::now());
        }
    }
}

/// A notice, to the console.
fn say(notice: &Notice) {
    let text = notice.text().trim_end().into();
    match notice.is_fault() {
        true => web_sys::console::warn_1(&text),
        false => web_sys::console::log_1(&text),
    }
}

/// The surface on the canvas, and the renderer that draws into it.
struct Gpu {
    /// Declared first so it is dropped first.
    swapchain: Swapchain,
    renderer: Renderer,
}

impl Gpu {
    /// The device, without blocking: a browser hands out adapters and devices
    /// only through promises, so this is the whole reason `start` is async.
    ///
    /// WebGPU if the browser can give an adapter for it, and WebGL2
    /// otherwise. Having `navigator.gpu` is not enough: Chromium on Linux
    /// has it, and no adapter behind it.
    async fn new(canvas: HtmlCanvasElement, dpr: f64) -> Result<Gpu, String> {
        let instance = wgpu::util::new_instance_with_webgpu_detection(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        })
        .await;
        let (width, height) = physical(&canvas, dpr);
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
            .map_err(|e| {
                // The detail is wgpu's, for whoever opens the console; the
                // page shows the sentence.
                web_sys::console::warn_1(&format!("fairlightui: {e}").into());
                String::from("This browser can draw with neither WebGPU nor WebGL2.")
            })?;
        // Asked for, not chosen: a browser offers one adapter, and WebGL makes
        // one only for the surface it will draw to, so `best_adapter`'s
        // enumeration finds nothing there.
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await
            .map_err(|e| format!("this browser can draw neither WebGPU nor WebGL2: {e}"))?;
        let renderer = Renderer::with_adapter(&adapter).await.map_err(|e| format!("request_device: {e}"))?;
        // Once per canvas: when a demo draws wrong, which API it drew with is
        // the first thing worth knowing.
        let info = adapter.get_info();
        web_sys::console::log_1(&format!("fairlightui: {:?} on {}", info.backend, info.name).into());

        // SDR. A canvas's extended range is encoded, not the linear light
        // this renderer writes; see `surface_choice`.
        let caps = surface.get_capabilities(&adapter);
        let (format, color_space) = surface_choice(&caps.format_capabilities, false)
            .ok_or_else(|| format!("the canvas offers no format this can draw: {:?}", caps.format_capabilities))?;
        let swapchain = Swapchain::new(
            surface,
            &adapter,
            &renderer.device,
            (format, color_space),
            (width, height),
            wgpu::TextureUsages::empty(),
        );
        Ok(Gpu { swapchain, renderer })
    }

    /// Size the canvas's drawing buffer to its size on the page, and the
    /// surface with it.
    ///
    /// Asked every frame rather than only on a resize: the pixel ratio
    /// changes with the browser's zoom, which no `ResizeObserver` reports
    /// when the CSS size stays the same.
    fn fit_canvas(&mut self, canvas: &HtmlCanvasElement, dpr: f64) {
        let (width, height) = physical(canvas, dpr);
        self.swapchain.resize(width, height);
    }

    fn size(&self) -> DeviceSize {
        DeviceSize::from_whole(self.swapchain.size())
    }
}

/// The canvas's size on the page in device pixels, and never nothing.
fn physical(canvas: &HtmlCanvasElement, dpr: f64) -> (u32, u32) {
    let css = LogicalSize::new(canvas.client_width() as f32, canvas.client_height() as f32);
    css.to_device(ScaleFactor(dpr as f32)).whole()
}
