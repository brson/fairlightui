//! The meter scene as a PNG, with no display.
//!
//! ```sh
//! cargo run -p fairlightui-baseview --example png -- meter.png
//! ```
//!
//! The same scene the window draws and the tests compare against, so a change
//! that moves pixels can be looked at rather than only measured.

#[path = "../tests/common/mod.rs"]
mod common;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::output::OutputTransform;

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| String::from("meter.png"));
    let level = std::env::args()
        .nth(2)
        .and_then(|n| n.parse().ok())
        .unwrap_or(0.62);

    let mut shaper = fairlightui_text::bundled::shaper();
    let scene = common::meter_scene(level, &mut shaper);
    let (w, h) = (common::WIDTH as u32, common::HEIGHT as u32);

    let mut renderer = pollster::block_on(fairlightui_gpu::Renderer::new()).expect("device");
    let fit = Fit::contain(
        Size::new(common::WIDTH, common::HEIGHT),
        fairlightui_core::window::DeviceSize::from_whole((w, h)),
    );
    let display = scene.display.fitted(fit);
    let built = fairlightui_text::atlas::build(&display, &fairlightui_text::bundled::shaper());
    let atlas = fairlightui_gpu::GlyphAtlas {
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
    };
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
    let image = renderer.render_to_image(&frame, w, h);

    let file = std::fs::File::create(&path).expect("create png");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .expect("png header")
        .write_image_data(&image.pixels)
        .expect("png data");
    println!("wrote {path}");
}
