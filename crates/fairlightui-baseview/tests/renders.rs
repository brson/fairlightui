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

impl fairlightui_baseview::PluginApp for Meter {
    fn scene(&self, _t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        common::meter_scene(LEVEL, metrics)
    }
}

/// Render the scene without a window, the way `--png` does.
fn offscreen() -> Image {
    let mut shaper = fairlightui_text::bundled::shaper();
    let scene = common::meter_scene(LEVEL, &mut shaper);
    let (w, h) = (common::WIDTH as u32, common::HEIGHT as u32);

    let mut renderer = pollster::block_on(fairlightui_gpu::Renderer::new()).expect("device");
    let fit = Fit::contain(
        Size::new(common::WIDTH, common::HEIGHT),
        Size::new(w as f32, h as f32),
    );
    let display = scene.display.fitted(fit);
    let atlas = atlas_for(&display);
    let frame = fairlightui_gpu::Frame {
        display: &display,
        materials: &scene.materials,
        lighting: scene.lighting.scaled(fit.scale),
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: 1.0,
        glyphs: &atlas,
    };
    renderer.render_to_image(&frame, w, h)
}

fn atlas_for(list: &fairlightui_core::display::DisplayList) -> fairlightui_gpu::GlyphAtlas {
    let built = fairlightui_text::atlas::build(list, &fairlightui_text::bundled::shaper());
    fairlightui_gpu::GlyphAtlas {
        curves: built.curves,
        placements: built
            .placements
            .iter()
            .map(|p| fairlightui_gpu::GlyphPlacement {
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

/// Render the scene through a window, and hand back the last frame.
fn in_a_window(nested: bool) -> Image {
    let capture = fairlightui_baseview::Capture::new();
    let options =
        fairlightui_baseview::Options::new(f64::from(common::WIDTH), f64::from(common::HEIGHT))
            .with_natural(Size::new(common::WIDTH, common::HEIGHT))
            .with_frames(4)
            .with_capture(capture.clone());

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
