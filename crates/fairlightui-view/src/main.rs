//! Look at a fairlightui scene.
//!
//! ```text
//! fairlightui-view                        open a window on the demo scene
//! fairlightui-view scene.flui             open a window on a scene file
//! fairlightui-view --png out.png          render once, write a PNG, exit
//! fairlightui-view --dump out.flui        write the scene as a file, exit
//! fairlightui-view --caps                 report what this display can do
//! ```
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
use fairlightui_core::geom::Size;
use fairlightui_gpu::{Frame, Renderer};

struct Args {
    scene: Option<String>,
    png: Option<String>,
    dump: Option<String>,
    caps: bool,
    width: u32,
    height: u32,
    /// Exit cleanly after this many frames. Exists so the shutdown path can be
    /// exercised without a human closing a window.
    frames: Option<u32>,
}

fn parse() -> Args {
    let mut a =
        Args { scene: None, png: None, dump: None, caps: false, width: 840, height: 340, frames: None };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--png" => a.png = it.next(),
            "--dump" => a.dump = it.next(),
            "--caps" => a.caps = true,
            "--frames" => a.frames = it.next().and_then(|v| v.parse().ok()),
            "--size" => {
                if let Some(s) = it.next()
                    && let Some((w, h)) = s.split_once('x')
                {
                    a.width = w.parse().unwrap_or(840);
                    a.height = h.parse().unwrap_or(340);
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

fn load(args: &Args, t: f32) -> fairlightui_io::Scene {
    match &args.scene {
        Some(path) => fairlightui_io::read(path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            std::process::exit(1);
        }),
        None => demo::scene(Size::new(args.width as f32, args.height as f32), t),
    }
}

fn write_png(path: &str, img: &fairlightui_gpu::Image) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    w.write_image_data(&img.pixels)?;
    Ok(())
}

fn main() {
    let args = parse();

    if args.caps {
        report_capabilities();
        return;
    }

    if let Some(path) = args.dump.clone() {
        let scene = load(&args, 0.0);
        fairlightui_io::write(&path, &scene).expect("write scene");
        println!("wrote {path}: {} commands, {} materials", scene.display.len(), scene.materials.len());
        return;
    }

    if let Some(path) = args.png.clone() {
        let scene = load(&args, 0.0);
        let atlas = text::atlas_for(&scene.display);
        let mut r = pollster::block_on(Renderer::new()).expect("no graphics adapter");
        let frame = Frame {
            display: &scene.display,
            materials: &scene.materials,
            lighting: scene.lighting,
            // A file is not a display, so there is no headroom to spend.
            transform: OutputTransform::Sdr,
            glyphs: &atlas,
        };
        let img = r.render_to_image(&frame, args.width, args.height);
        write_png(&path, &img).expect("write png");
        println!("wrote {path} ({}x{})", args.width, args.height);
        return;
    }

    window::run(args);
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
        renderer: Renderer,
        window: Arc<Window>,
        config: wgpu::SurfaceConfiguration,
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
            let attrs = Window::default_attributes()
                .with_title("fairlightui")
                .with_inner_size(winit::dpi::LogicalSize::new(self.args.width, self.args.height));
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
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![],
            };
            surface.configure(&renderer.device, &config);
            self.state = Some(State { surface, renderer, window, config });
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            let Some(state) = self.state.as_mut() else { return };
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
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
                    let size =
                        Size::new(state.config.width as f32, state.config.height as f32);
                    let scene = match &self.args.scene {
                        Some(p) => fairlightui_io::read(p).unwrap_or_else(|_| demo::scene(size, t)),
                        None => demo::scene(size, t),
                    };
                    let Ok(surface_tex) = state.surface.get_current_texture() else {
                        return;
                    };
                    let view = surface_tex.texture.create_view(&Default::default());
                    let atlas = text::atlas_for(&scene.display);
                    let frame = Frame {
                        display: &scene.display,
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

    pub fn run(args: Args) {
        let event_loop = EventLoop::new().expect("event loop");
        event_loop.set_control_flow(ControlFlow::Poll);
        let mut app = App { args, start: std::time::Instant::now(), state: None, drawn: 0 };
        event_loop.run_app(&mut app).expect("run");
    }
}
