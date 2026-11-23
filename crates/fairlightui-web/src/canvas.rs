//! The host: a canvas, the surface on it, and the frames it asks the browser
//! for.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Once;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::interact::{Event, EventKind, Modifiers};
use fairlightui_core::output::OutputTransform;
use fairlightui_gpu::{Frame, Renderer, drawn_format, surface_choice, surface_view_formats};
use fairlightui_host::{App, Editor, Notice, Scheme};
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{
    AddEventListenerOptions, EventTarget, HtmlCanvasElement, MediaQueryList, PointerEvent, ResizeObserver,
    WheelEvent,
};
use web_time::Instant;

use crate::input;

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

    let host = Rc::new_cyclic(|me: &Weak<Host<A>>| Host {
        gpu: RefCell::new(gpu),
        editor: RefCell::new(editor),
        canvas: canvas.clone(),
        window: window.clone(),
        start: Instant::now(),
        cursor: Cell::new(Point::new(0.0, 0.0)),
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
    cursor: Cell<Point>,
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
    /// sooner.
    ///
    /// One request is kept outstanding. An animation frame is the soonest
    /// there is, so while one is coming nothing else is asked for: the frame
    /// asks the app again when it is drawn, and the app's editor remembers the
    /// earliest frame it asked for until one is built.
    fn redraw_at(&self, at: Instant) {
        if self.raf.get().is_some() {
            return;
        }
        let now = Instant::now();
        match at.checked_duration_since(now) {
            Some(wait) if !wait.is_zero() => {
                if self.timer.get().is_some_and(|(_, due)| due <= at) {
                    return;
                }
                self.clear_timer();
                // Rounded up, so it does not wake just before the frame is due
                // and find nothing to build.
                let ms = (wait.as_secs_f64() * 1000.0).ceil().min(f64::from(i32::MAX)) as i32;
                let id = self
                    .window
                    .set_timeout_with_callback_and_timeout_and_arguments_0(self.on_timer.as_ref().unchecked_ref(), ms)
                    .expect("setTimeout");
                self.timer.set(Some((id, at)));
            }
            _ => {
                self.clear_timer();
                let id = self.window.request_animation_frame(self.on_frame.as_ref().unchecked_ref()).expect("requestAnimationFrame");
                self.raf.set(Some(id));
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
        let event = Event { kind, pos: self.cursor.get(), mods: self.mods.get(), time: self.elapsed() };
        let changed = self.editor.borrow_mut().input(event);
        if changed {
            self.redraw_at(Instant::now());
        }
        changed
    }

    /// Take the position and modifiers from a mouse event, in the canvas's
    /// physical pixels.
    fn track(&self, e: &web_sys::MouseEvent) {
        let dpr = self.window.device_pixel_ratio();
        self.cursor.set(Point::new((e.offset_x() as f64 * dpr) as f32, (e.offset_y() as f64 * dpr) as f32));
        self.mods.set(input::modifiers(e.shift_key(), e.ctrl_key(), e.alt_key(), e.meta_key()));
    }

    fn pointer(&self, kind: &str, e: &PointerEvent) {
        self.track(e);
        let kind = match kind {
            "pointermove" => EventKind::PointerMove,
            "pointerdown" => match input::button(e.button()) {
                Some(b) => EventKind::PointerDown(b),
                None => return,
            },
            "pointerup" => match input::button(e.button()) {
                Some(b) => EventKind::PointerUp(b),
                None => return,
            },
            // The pointer leaving cancels anything in progress, as it does in
            // the native hosts; so does the browser taking it for a gesture.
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
        gpu.fit_canvas(&self.canvas, self.window.device_pixel_ratio());
        let mut editor = self.editor.borrow_mut();
        if editor.build(t, now) {
            for notice in editor.app.notices() {
                say(&notice);
            }
        }
        let viewport = editor.scene().expect("built above").viewport;
        if viewport != self.viewport.get() {
            self.viewport.set(viewport);
            self.canvas
                .style()
                .set_property("aspect-ratio", &format!("{} / {}", viewport.w, viewport.h))
                .expect("style");
        }
        let fit = Fit::contain(viewport, gpu.size());
        editor.pane.ui.set_fit(fit);

        let Some(surface_tex) = gpu.acquire() else {
            drop((editor, gpu));
            self.redraw_at(now);
            return;
        };
        let format = drawn_format(gpu.config.format);
        let view =
            surface_tex.texture.create_view(&wgpu::TextureViewDescriptor { format: Some(format), ..Default::default() });

        let (scene, pane) = editor.drawing();
        let scene = scene.expect("built above");
        let display = pane.animator.present(&scene.display, t).fitted(fit);
        let frame = Frame {
            display: &display,
            materials: &scene.materials,
            lighting: scene.lighting.scaled(fit.scale),
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: pane.glyphs.update(&display),
        };
        let (width, height) = (gpu.config.width, gpu.config.height);
        gpu.renderer.render(&frame, &view, format, width, height);
        let moving = pane.animator.moving();
        gpu.renderer.queue.present(surface_tex);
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
    surface: wgpu::Surface<'static>,
    renderer: Renderer,
    config: wgpu::SurfaceConfiguration,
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
        let max = renderer.device.limits().max_texture_dimension_2d;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space,
            width: width.min(max),
            height: height.min(max),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            // Opaque, so the page does not show through the letterbox.
            alpha_mode: caps
                .alpha_modes
                .iter()
                .copied()
                .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                .unwrap_or(caps.alpha_modes[0]),
            view_formats: surface_view_formats(format),
        };
        surface.configure(&renderer.device, &config);
        Ok(Gpu { surface, renderer, config })
    }

    /// Size the canvas's drawing buffer to its size on the page, and the
    /// surface with it.
    ///
    /// Asked every frame rather than only on a resize: the pixel ratio
    /// changes with the browser's zoom, which no `ResizeObserver` reports
    /// when the CSS size stays the same.
    fn fit_canvas(&mut self, canvas: &HtmlCanvasElement, dpr: f64) {
        let max = self.renderer.device.limits().max_texture_dimension_2d;
        let (width, height) = physical(canvas, dpr);
        let (width, height) = (width.min(max), height.min(max));
        if (width, height) == (self.config.width, self.config.height) {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.renderer.device, &self.config);
    }

    fn size(&self) -> Size {
        Size::new(self.config.width as f32, self.config.height as f32)
    }

    /// The next frame's texture, reconfiguring once if the surface has none
    /// to give, as the plugin host does.
    fn acquire(&mut self) -> Option<wgpu::SurfaceTexture> {
        use wgpu::CurrentSurfaceTexture::{Suboptimal, Success};
        if let Success(tex) | Suboptimal(tex) = self.surface.get_current_texture() {
            return Some(tex);
        }
        self.surface.configure(&self.renderer.device, &self.config);
        match self.surface.get_current_texture() {
            Success(tex) | Suboptimal(tex) => Some(tex),
            _ => None,
        }
    }
}

/// The canvas's size on the page in device pixels, and never nothing.
fn physical(canvas: &HtmlCanvasElement, dpr: f64) -> (u32, u32) {
    let px = |css: i32| ((f64::from(css) * dpr).round() as u32).max(1);
    (px(canvas.client_width()), px(canvas.client_height()))
}
