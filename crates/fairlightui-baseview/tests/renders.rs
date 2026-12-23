//! What the window path draws, against what the offscreen path draws.
//!
//! The offscreen renderer is already covered by `fairlightui-gpu`'s own tests
//! and is what `--png` uses, so it is the reference here. If a window and an
//! image disagree, the disagreement is this crate's: same scene, same
//! renderer, same adapter, different owner of the target.
//!
//! The same adapter because a window may be able to present only on one that
//! is not the best: under Xvfb on a machine with a GPU, the window draws on
//! llvmpipe while an image would draw on the GPU, and two drivers round
//! differently by more than the tolerance here.
//!
//! Needs an X server. `cargo test` without one says so and passes rather than
//! failing for a reason that has nothing to do with the code.
//!
//! ```sh
//! xvfb-run -a cargo test -p fairlightui-baseview
//! ```

mod common;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::output::OutputTransform;
use fairlightui_core::text::TextMeasure;
use fairlightui_gpu::Image;

/// The level both paths draw, fixed so the two frames are comparable.
const LEVEL: f32 = 0.62;

/// baseview's Linux backend is X11 through `x11rb` and has no Wayland path, so
/// a forwarded `WAYLAND_DISPLAY` is not a display this can use.
fn has_display() -> bool {
    std::env::var_os("DISPLAY").is_some()
}

/// Hold for the length of a test, so one window is open at a time.
///
/// Each window makes a Vulkan device of its own, and several alive at once
/// in one process segfaulted inside the Vulkan loader now and then, as
/// `fairlightui-view`'s tests found; the test harness runs tests on threads
/// side by side. Poisoning is ignored: a failed assertion in one test says
/// nothing about the next.
fn one_window() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

struct Meter;

impl fairlightui_baseview::App for Meter {
    fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}

    fn text_scale(&mut self, _scale: f32) {}

    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        common::meter_scene(LEVEL, metrics)
    }
}

/// Render the scene without a window, the way `--png` does, on `adapter`.
fn offscreen(adapter: &wgpu::AdapterInfo) -> Image {
    offscreen_at(common::WIDTH as u32, common::HEIGHT as u32, adapter)
}

/// The same, fitted to `w` by `h`.
fn offscreen_at(w: u32, h: u32, adapter: &wgpu::AdapterInfo) -> Image {
    let mut shaper = fairlightui_text::bundled::shaper();
    let scene = common::meter_scene(LEVEL, &mut shaper);

    let mut renderer = pollster::block_on(renderer_on(adapter));
    let fit = Fit::contain(
        Size::new(common::WIDTH, common::HEIGHT),
        fairlightui_core::window::DeviceSize::from_whole((w, h)),
    );
    let display = scene.display.fitted(fit);
    let atlas = fairlightui_host::text::atlas_for(&display);
    let frame = fairlightui_gpu::Frame {
        display: &display,
        materials: &scene.materials,
        lighting: scene.lighting.scaled(fit.scale),
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: 1.0,
        glyphs: &atlas,
        view: fairlightui_gpu::View::Lit,
    };
    renderer.render_to_image(&frame, w, h)
}

/// A renderer on the adapter `info` describes, made afresh.
async fn renderer_on(info: &wgpu::AdapterInfo) -> fairlightui_gpu::Renderer {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = info.backend.into();
    let instance = wgpu::Instance::new(desc);
    let adapter = instance
        .enumerate_adapters(info.backend.into())
        .await
        .into_iter()
        .find(|a| {
            let i = a.get_info();
            i.name == info.name && i.device == info.device && i.driver == info.driver
        })
        .unwrap_or_else(|| panic!("the window's adapter, {} ({:?}), is not found again", info.name, info.backend));
    fairlightui_gpu::Renderer::with_adapter(&adapter).await.expect("device")
}

/// Render the scene through a window, and hand back the last frame and the
/// adapter it was drawn on.
fn in_a_window(nested: bool) -> (Image, wgpu::AdapterInfo) {
    let options =
        fairlightui_baseview::Options::new(f64::from(common::WIDTH), f64::from(common::HEIGHT))
            .with_natural(Size::new(common::WIDTH, common::HEIGHT));
    capture(nested, options)
}

/// Render the scene through a window opened with `options`, and hand back the
/// last frame and the adapter it was drawn on.
fn capture(nested: bool, options: fairlightui_baseview::Options) -> (Image, wgpu::AdapterInfo) {
    let capture = fairlightui_baseview::Capture::new();
    let options = options.with_frames(4).with_capture(capture.clone());

    let window = if nested {
        fairlightui_baseview::open_nested_for_test(options, Meter)
    } else {
        fairlightui_baseview::open(None::<&Never>, options, Meter)
    }
    .expect("window");
    window.run_until_closed().expect("run");

    (capture.take().expect("a captured frame"), capture.adapter().expect("the adapter of a captured frame"))
}

/// How far apart two renders are, as the worst channel difference.
fn worst_difference(a: &Image, b: &Image) -> u8 {
    assert_eq!((a.width, a.height), (b.width, b.height), "different sizes");
    a.pixels
        .iter()
        .zip(&b.pixels)
        .map(|(x, y)| x.abs_diff(*y))
        .max()
        .unwrap_or(0)
}

/// A frame that is all one colour is a clear, not a scene.
fn assert_not_uniform(image: &Image, what: &str) {
    let first = image.pixel(0, 0);
    let varied = (0..image.height)
        .step_by(7)
        .any(|y| (0..image.width).step_by(7).any(|x| image.pixel(x, y) != first));
    assert!(varied, "{what} is a single colour: {first:?}");
}

#[test]
fn a_window_draws_what_an_image_draws() {
    let _one = one_window();
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let (windowed, adapter) = in_a_window(false);
    assert_not_uniform(&windowed, "the windowed render");

    let reference = offscreen(&adapter);
    assert_not_uniform(&reference, "the offscreen render");

    // Not bit-exact: the two targets are different textures and, on a
    // swapchain, a different format. A couple of levels is the encode
    // rounding; anything more is a difference in what was drawn.
    let worst = worst_difference(&reference, &windowed);
    assert!(worst <= 2, "the window and the image differ by {worst}");
}

/// With no natural size given, the scene's own is the one fitted to the
/// window: a window twice the size draws the design twice the size, rather
/// than the design at its size in a corner.
#[test]
fn a_scene_is_fitted_at_its_own_size_by_default() {
    let _one = one_window();
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let (w, h) = (common::WIDTH as u32 * 2, common::HEIGHT as u32 * 2);
    let (windowed, adapter) = capture(false, fairlightui_baseview::Options::new(f64::from(w), f64::from(h)));
    let reference = offscreen_at(w, h, &adapter);
    let worst = worst_difference(&reference, &windowed);
    assert!(worst <= 2, "the window and the image fitted to it differ by {worst}");
}

/// The configuration a CLAP editor is in.
#[test]
fn a_parented_window_draws_the_same() {
    let _one = one_window();
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let (nested, adapter) = in_a_window(true);
    assert_not_uniform(&nested, "the nested render");
    let reference = offscreen(&adapter);

    let worst = worst_difference(&reference, &nested);
    assert!(worst <= 2, "the nested window and the image differ by {worst}");
}

/// An uninhabited window type, so `None::<&Never>` picks the unparented path.
enum Never {}

impl raw_window_handle::HasWindowHandle for Never {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        match *self {}
    }
}

/// A `.fui` editor in a plugin window: made on the thread it is built on,
/// since a document cannot leave the thread it was made on, and saying what
/// is wrong with it to the plugin's log rather than to a stderr it may not
/// have.
///
/// One frame: a document standing still is drawn again only when its file
/// changes, so a second would never come.
#[test]
fn a_document_draws_in_a_plugin_window_and_says_what_is_wrong_to_its_log() {
    let _one = one_window();
    use fairlightui_host::document::DocumentApp;
    use std::sync::{Arc, Mutex};
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugin-editor.fui");
    std::fs::write(
        &path,
        "palette { p = { albedo = #202020 } }\n\
         scene { size = (120px, 80px); finish = theme.bg_panel; stack { size = 4px; finish = p * \"x\" } }",
    )
    .unwrap();
    DocumentApp::open(&path).expect("the document opens");

    let heard = Arc::new(Mutex::new(Vec::<String>::new()));
    let log = {
        let heard = heard.clone();
        Arc::new(move |line: &str| heard.lock().unwrap().push(line.to_string()))
    };
    let capture = fairlightui_baseview::Capture::new();
    let options = fairlightui_baseview::Options::new(120.0, 80.0)
        .with_frames(1)
        .with_log(log)
        .with_capture(capture.clone());
    let window = fairlightui_baseview::open_with(None::<&Never>, options, move |_| {
        DocumentApp::open(&path).expect("the document opens")
    })
    .expect("window");
    window.run_until_closed().expect("run");

    assert!(capture.take().is_some(), "nothing was drawn");
    let heard = heard.lock().unwrap();
    assert!(heard.iter().any(|l| l.contains("plugin-editor.fui")), "the frame's mistake went unsaid: {heard:?}");
}
