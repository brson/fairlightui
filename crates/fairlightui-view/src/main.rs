//! Look at a fairlightui scene.
//!
//! ```text
//! fairlightui-view                        open a window on the demo scene
//! fairlightui-view scene.flui             open a window on a scene file
//! fairlightui-view --zoom 3               open it at three times its size
//! fairlightui-view --png out.png          render once, write a PNG, exit
//! fairlightui-view --dump out.flui        write the scene as a file, exit
//! fairlightui-view --caps                 report what this display can do
//! ```
//!
//! A scene declares the size it was designed for and the window opens at
//! exactly that, so what you see first is the design at its intended scale.
//! Resizing scales the whole scene uniformly and centres it, so the leftover
//! is a border and never a reflow -- what is on screen stays the thing that
//! was authored. `--zoom` starts larger for inspecting small elements; glyphs
//! come from outlines, so that costs no sharpness.
//!
//! There is one definition of the demo scene, in `demo.rs`, and every mode
//! uses it. An earlier build had a separate `dump` example carrying its own
//! placeholder scene, so a dumped file rendered as something else entirely.
//!
//! The PNG path needs no display server, which is what makes it usable over
//! ssh and in CI. The window path is the one that can show HDR, since that
//! needs a real surface.

mod demo;
mod text;

use fairlightui_core::output::{DisplayInfo, OutputTransform};
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::geom::Point;
use fairlightui_core::interact::{Button, Event, EventKind, Modifiers};
use fairlightui_core::ui::Ui;
use fairlightui_gpu::{Frame, Renderer};

/// How much larger than its natural size a scene opens by default.
///
/// 1:1. A scene's declared viewport is the size it was designed for, so that
/// is what it opens at; anything else would show the design at a scale nobody
/// chose. Use `--zoom` to inspect small elements.
const DEFAULT_ZOOM: f32 = 1.0;

struct Args {
    scene: Option<String>,
    png: Option<String>,
    dump: Option<String>,
    caps: bool,
    /// Multiple of the scene's natural size. Ignored when `size` is given.
    zoom: f32,
    /// An explicit target size, overriding `zoom`.
    size: Option<(u32, u32)>,
    /// Exit cleanly after this many frames. Exists so the shutdown path can be
    /// exercised without a human closing a window.
    frames: Option<u32>,
}

fn parse() -> Args {
    let mut a = Args {
        scene: None,
        png: None,
        dump: None,
        caps: false,
        zoom: DEFAULT_ZOOM,
        size: None,
        frames: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--png" => a.png = it.next(),
            "--dump" => a.dump = it.next(),
            "--caps" => a.caps = true,
            "--frames" => a.frames = it.next().and_then(|v| v.parse().ok()),
            "--zoom" => {
                if let Some(z) = it.next().and_then(|v| v.parse::<f32>().ok())
                    && z > 0.0
                {
                    a.zoom = z;
                }
            }
            "--size" => {
                if let Some(s) = it.next()
                    && let Some((w, h)) = s.split_once('x')
                    && let (Ok(w), Ok(h)) = (w.parse(), h.parse())
                {
                    a.size = Some((w, h));
                }
            }
            "-h" | "--help" => {
                println!("{}", include_str!("usage.txt"));
                std::process::exit(0);
            }
            other => a.scene = Some(other.to_string()),
        }
    }
    a
}

fn load(args: &Args, model: &demo::Model, t: f32) -> fairlightui_io::Scene {
    match &args.scene {
        Some(path) => fairlightui_io::read(path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            std::process::exit(1);
        }),
        None => demo::scene(model, t),
    }
}

impl Args {
    /// The target size for a scene of natural size `natural`.
    fn target(&self, natural: Size) -> (u32, u32) {
        match self.size {
            Some(wh) => wh,
            None => (
                (natural.w * self.zoom).round().max(1.0) as u32,
                (natural.h * self.zoom).round().max(1.0) as u32,
            ),
        }
    }
}

/// The border a fitted scene sits on. Black rather than the scene's own
/// backdrop, so it reads as "outside the UI" and not as part of it.
const LETTERBOX: [u8; 3] = [0, 0, 0];

fn write_png(path: &str, img: &fairlightui_gpu::Image) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    w.write_image_data(&composited(&img.pixels))?;
    Ok(())
}

/// Flatten the renderer's coverage alpha onto the letterbox colour.
///
/// The renderer leaves alpha at zero where nothing was drawn, which is the
/// border left over when a scene is fitted to a window of another shape. A
/// file has nothing to composite against, so it is resolved here: without
/// this, the border takes on whatever colour the image viewer happens to use,
/// which is white in most of them and misleading in all of them.
fn composited(pixels: &[u8]) -> Vec<u8> {
    let mut out = pixels.to_vec();
    for px in out.chunks_exact_mut(4) {
        let a = px[3] as u32;
        for i in 0..3 {
            px[i] = ((px[i] as u32 * a + LETTERBOX[i] as u32 * (255 - a)) / 255) as u8;
        }
        px[3] = 255;
    }
    out
}

fn main() {
    let args = parse();

    if args.caps {
        report_capabilities();
        return;
    }

    if let Some(path) = args.dump.clone() {
        let scene = load(&args, &demo::Model::default(), 0.0);
        fairlightui_io::write(&path, &scene).expect("write scene");
        println!("wrote {path}: {} commands, {} materials", scene.display.len(), scene.materials.len());
        return;
    }

    if let Some(path) = args.png.clone() {
        let scene = load(&args, &demo::Model::default(), 0.0);
        let natural = scene.display.viewport;
        let (w, h) = args.target(natural);
        // Fit before building the atlas: glyph outlines are placed at the size
        // they will be drawn, which is what keeps text sharp under zoom.
        let display = scene.display.fitted(Fit::contain(natural, Size::new(w as f32, h as f32)));
        let atlas = text::atlas_for(&display);
        let mut r = pollster::block_on(Renderer::new()).expect("no graphics adapter");
        let frame = Frame {
            display: &display,
            materials: &scene.materials,
            lighting: scene.lighting,
            // A file is not a display, so there is no headroom to spend.
            transform: OutputTransform::Sdr,
            glyphs: &atlas,
        };
        let img = r.render_to_image(&frame, w, h);
        write_png(&path, &img).expect("write png");
        println!("wrote {path} ({w}x{h}) from a {}x{} scene", natural.w, natural.h);
        return;
    }

    // Load once up front for the natural size, which decides how big the
    // window opens. The render loop reloads per frame so the demo can animate.
    let natural = load(&args, &demo::Model::default(), 0.0).display.viewport;
    window::run(args, natural);
}

/// What the adapters and, where we can ask, the display report.
fn report_capabilities() {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    println!("adapters:");
    for a in instance.enumerate_adapters(wgpu::Backends::all()) {
        let i = a.get_info();
        println!("  {:?}  {}  ({:?})", i.backend, i.name, i.device_type);
    }
    println!();
    println!("display: this build cannot query headroom without a surface.");
    println!("         Open a window and it will report what the surface offers.");
    let t = OutputTransform::select(&DisplayInfo::SDR);
    println!("         With no headroom the transform is {t:?}.");
}

mod window {
    use super::*;
    use std::sync::Arc;
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    struct App {
        args: Args,
        model: demo::Model,
        ui: Ui,
        cursor: Point,
        mods: Modifiers,
        /// The size the scene was designed for. Every fit is relative to it,
        /// and the window opens at it.
        natural: Size,
        start: std::time::Instant,
        state: Option<State>,
        drawn: u32,
    }

    /// **Field order is drop order, and it is the whole fix.** Measured: with
    /// `window` declared first this segfaults on exit 40 runs out of 40; with
    /// `surface` first, 0 out of 20.
    ///
    /// The surface holds its own `Arc<Window>`, so declaring `window` first
    /// drops only our handle - and then the *surface* teardown drops the last
    /// reference, destroying the window and its Wayland objects part-way
    /// through EGL's own shutdown. `eglTerminate` marshals onto a connection
    /// being dismantled underneath it and the process dies inside
    /// libwayland-client.
    ///
    /// wgpu makes this reachable at all because its instance brings up *every*
    /// backend, so a GLES/EGL instance exists and must be terminated on Linux
    /// even when the Vulkan adapter is the one in use.
    ///
    /// Neither Rust nor wgpu can express the constraint: it runs through two C
    /// libraries with no type connecting them.
    struct State {
        surface: wgpu::Surface<'static>,
        /// What was last drawn. Events hit-test against the list the user was
        /// actually looking at, not one rebuilt at event time.
        last: Option<fairlightui_core::display::DisplayList>,
        renderer: Renderer,
        window: Arc<Window>,
        config: wgpu::SurfaceConfiguration,
    }

    impl App {
        /// One input event: route it, then apply whatever the user asked for.
        ///
        /// This is the whole loop. The toolkit decides *what was asked*; the
        /// application decides *what that means*. A plugin swaps the body of
        /// `Model::apply` for parameter writes bracketed as host gestures and
        /// changes nothing else.
        fn input(&mut self, kind: EventKind) {
            let Some(list) = self.state.as_ref().and_then(|s| s.last.as_ref()) else { return };
            let ev = Event {
                kind,
                pos: self.cursor,
                mods: self.mods,
                time: self.start.elapsed().as_secs_f64(),
            };
            for action in self.ui.event(ev, list) {
                self.model.apply(action);
            }
        }
    }

    impl ApplicationHandler for App {
        /// Release the graphics stack while winit's connection is still live.
        ///
        /// Belt and braces, not the fix: [`State`]'s field order is what stops
        /// the crash, and this was measured to be neither necessary nor
        /// sufficient on its own. Kept because it makes the teardown point
        /// explicit rather than incidental to where `run` returns.
        fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
            self.state = None;
        }

        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.state.is_some() {
                return;
            }
            let (w, h) = self.args.target(self.natural);
            let attrs = Window::default_attributes()
                .with_title("fairlightui")
                .with_inner_size(winit::dpi::LogicalSize::new(w, h));
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));

            let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
            let surface = instance.create_surface(window.clone()).expect("create surface");
            let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: Some(&surface),
            }))
            .expect("no adapter for this surface");

            let caps = surface.get_capabilities(&adapter);
            println!("adapter: {}", adapter.get_info().name);
            println!("surface formats: {:?}", caps.formats);
            // wgpu 24 has no colour-space selection, so this build is SDR only.
            // When it lands, this is where headroom would be queried and the
            // transform chosen from it.
            println!("output transform: Sdr (this build has no HDR surface path)");

            let renderer = pollster::block_on(Renderer::with_adapter(&adapter)).expect("device");
            let size = window.inner_size();
            let format = caps
                .formats
                .iter()
                .copied()
                .find(|f| f.is_srgb())
                .unwrap_or(caps.formats[0]);
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                // Opaque where offered. The renderer leaves alpha at zero on
                // uncovered pixels, so a compositing alpha mode would let the
                // desktop show through the letterbox instead of a border.
                alpha_mode: caps
                    .alpha_modes
                    .iter()
                    .copied()
                    .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                    .unwrap_or(caps.alpha_modes[0]),
                view_formats: vec![],
            };
            surface.configure(&renderer.device, &config);
            self.state = Some(State { surface, last: None, renderer, window, config });
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            let Some(state) = self.state.as_mut() else { return };
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::CursorMoved { position, .. } => {
                    self.cursor = Point::new(position.x as f32, position.y as f32);
                    self.input(EventKind::PointerMove);
                }
                WindowEvent::MouseInput { state: btn_state, button, .. } => {
                    let button = match button {
                        winit::event::MouseButton::Left => Button::Left,
                        winit::event::MouseButton::Right => Button::Right,
                        _ => Button::Middle,
                    };
                    self.input(match btn_state {
                        winit::event::ElementState::Pressed => EventKind::PointerDown(button),
                        winit::event::ElementState::Released => EventKind::PointerUp(button),
                    });
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let (dx, dy) = match delta {
                        winit::event::MouseScrollDelta::LineDelta(x, y) => (x, y),
                        // A pixel delta is far finer than a notch, so scale it
                        // down or one flick sweeps the whole range.
                        winit::event::MouseScrollDelta::PixelDelta(p) => {
                            (p.x as f32 / 50.0, p.y as f32 / 50.0)
                        }
                    };
                    self.input(EventKind::Scroll { dx, dy });
                }
                WindowEvent::CursorLeft { .. } => self.input(EventKind::PointerLeave),
                WindowEvent::ModifiersChanged(m) => {
                    let st = m.state();
                    self.mods = Modifiers {
                        shift: st.shift_key(),
                        ctrl: st.control_key(),
                        alt: st.alt_key(),
                    };
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    if event.state.is_pressed()
                        && event.logical_key
                            == winit::keyboard::Key::Named(winit::keyboard::NamedKey::Escape)
                    {
                        event_loop.exit();
                    }
                }
                WindowEvent::Resized(size) => {
                    state.config.width = size.width.max(1);
                    state.config.height = size.height.max(1);
                    state.surface.configure(&state.renderer.device, &state.config);
                }
                WindowEvent::RedrawRequested => {
                    let t = self.start.elapsed().as_secs_f32();
                    let target = Size::new(state.config.width as f32, state.config.height as f32);
                    let scene = match &self.args.scene {
                        Some(p) => fairlightui_io::read(p)
                            .unwrap_or_else(|_| demo::scene(&self.model, t)),
                        None => demo::scene(&self.model, t),
                    };
                    let Ok(surface_tex) = state.surface.get_current_texture() else {
                        return;
                    };
                    let view = surface_tex.texture.create_view(&Default::default());
                    // Scale to the window, then build the atlas: glyphs are
                    // placed at the size they are drawn, so zooming sharpens
                    // text rather than magnifying it.
                    let fit = Fit::contain(self.natural, target);
                    self.ui.set_fit(fit);
                    state.last = Some(scene.display.clone());
                    let display = scene.display.fitted(fit);
                    let atlas = text::atlas_for(&display);
                    let frame = Frame {
                        display: &display,
                        materials: &scene.materials,
                        lighting: scene.lighting,
                        transform: OutputTransform::Sdr,
                        glyphs: &atlas,
                    };
                    state.renderer.render(
                        &frame,
                        &view,
                        state.config.format,
                        state.config.width,
                        state.config.height,
                    );
                    surface_tex.present();
                    self.drawn += 1;
                    if self.args.frames.is_some_and(|n| self.drawn >= n) {
                        event_loop.exit();
                        return;
                    }
                    state.window.request_redraw();
                }
                _ => {}
            }
        }
    }

    pub fn run(args: Args, natural: Size) {
        let event_loop = EventLoop::new().expect("event loop");
        event_loop.set_control_flow(ControlFlow::Poll);
        let mut app = App {
            args,
            model: demo::Model::default(),
            ui: Ui::new(),
            cursor: Point::new(0.0, 0.0),
            mods: Modifiers::default(),
            natural,
            start: std::time::Instant::now(),
            state: None,
            drawn: 0,
        };
        event_loop.run_app(&mut app).expect("run");
    }
}
