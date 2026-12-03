//! What the window path draws, against what the offscreen path draws.
//!
//! The offscreen renderer is already covered by `fairlightui-gpu`'s own tests
//! and is what `--png` uses, so it is the reference here. If a window and an
//! image disagree, the disagreement is this crate's: same scene, same
//! renderer, different owner of the target.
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

struct Meter;

impl fairlightui_baseview::App for Meter {
    fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}

    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        common::meter_scene(LEVEL, metrics)
    }
}

/// Render the scene without a window, the way `--png` does.
fn offscreen() -> Image {
    offscreen_at(common::WIDTH as u32, common::HEIGHT as u32)
}

/// The same, fitted to `w` by `h`.
fn offscreen_at(w: u32, h: u32) -> Image {
    let mut shaper = fairlightui_text::bundled::shaper();
    let scene = common::meter_scene(LEVEL, &mut shaper);

    let mut renderer = pollster::block_on(fairlightui_gpu::Renderer::new()).expect("device");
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

/// Render the scene through a window, and hand back the last frame.
fn in_a_window(nested: bool) -> Image {
    let options =
        fairlightui_baseview::Options::new(f64::from(common::WIDTH), f64::from(common::HEIGHT))
            .with_natural(Size::new(common::WIDTH, common::HEIGHT));
    capture(nested, options)
}

/// Render the scene through a window opened with `options`, and hand back the
/// last frame.
fn capture(nested: bool, options: fairlightui_baseview::Options) -> Image {
    let capture = fairlightui_baseview::Capture::new();
    let options = options.with_frames(4).with_capture(capture.clone());

    let window = if nested {
        fairlightui_baseview::open_nested_for_test(options, Meter)
    } else {
        fairlightui_baseview::open(None::<&Never>, options, Meter)
    }
    .expect("window");
    window.run_until_closed().expect("run");

    capture.take().expect("a captured frame")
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
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let reference = offscreen();
    assert_not_uniform(&reference, "the offscreen render");

    let windowed = in_a_window(false);
    assert_not_uniform(&windowed, "the windowed render");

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
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let (w, h) = (common::WIDTH as u32 * 2, common::HEIGHT as u32 * 2);
    let reference = offscreen_at(w, h);
    let windowed = capture(false, fairlightui_baseview::Options::new(f64::from(w), f64::from(h)));
    let worst = worst_difference(&reference, &windowed);
    assert!(worst <= 2, "the window and the image fitted to it differ by {worst}");
}

/// The configuration a CLAP editor is in.
#[test]
fn a_parented_window_draws_the_same() {
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let reference = offscreen();
    let nested = in_a_window(true);
    assert_not_uniform(&nested, "the nested render");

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
    let window = fairlightui_baseview::open_with(None::<&Never>, options, move || {
        DocumentApp::open(&path).expect("the document opens")
    })
    .expect("window");
    window.run_until_closed().expect("run");

    assert!(capture.take().is_some(), "nothing was drawn");
    let heard = heard.lock().unwrap();
    assert!(heard.iter().any(|l| l.contains("plugin-editor.fui")), "the frame's mistake went unsaid: {heard:?}");
}
