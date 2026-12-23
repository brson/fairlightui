//! The hosts that need no window: `--check`, `--dump` and `--png`.

use fairlightui_core::color::Color;
use fairlightui_core::fit::Fit;
use fairlightui_core::output::OutputTransform;
use fairlightui_core::window::{DeviceRect, DeviceSize};
use fairlightui_gpu::{Frame, Renderer};

use crate::{App, Args, Dress, Notice, Placement, text};

/// Run `app` as `args` asks, which is one of `--check`, `--dump` and `--png`.
pub fn run(args: &Args, dress: &Dress, mut app: impl App) {
    let mut metrics = fairlightui_text::bundled::shaper();
    if args.check {
        let said = crate::check(&mut app, &mut metrics);
        for n in &said {
            eprint!("{n}");
        }
        if said.iter().any(Notice::is_fault) {
            std::process::exit(1);
        }
        println!("{}: fine", app.title());
        return;
    }

    app.scheme(args.scheme.unwrap_or_default());
    app.text_scale(args.text_scale());
    if let Some(window) = args.window() {
        app.window(Some(window));
    }
    let scene = app.scene(0.0, &mut metrics);
    // On stderr, because what was written is reported on stdout.
    for n in app.notices() {
        eprint!("{n}");
    }

    if let Some(path) = &args.dump {
        crate::scenefile::write(path, &scene).expect("write scene");
        println!("wrote {path}: {} commands, {} materials", scene.display.len(), scene.materials.len());
        return;
    }

    let path = args.png.as_deref().expect("a window unless `--check`, `--dump` or `--png`");
    let natural = scene.display.viewport;
    let (w, h) = args.target(natural);
    // Fit before building the atlas: glyph outlines are placed at the size
    // they will be drawn, which is what keeps text sharp under zoom. In
    // pixel mode they are drawn at 1:1, and the enlarging comes after.
    // A file has no display to scale for: its pixels are device pixels.
    let target = DeviceSize::from_whole((w, h));
    let fit = Fit::contain(natural, target);
    let place = Placement::new(natural, fit, DeviceRect::from_size(target), args.pixels);
    let display = scene.display.fitted(place.drawn);
    let atlas = text::atlas_for(&display);
    let mut r = pollster::block_on(Renderer::new()).expect("no graphics adapter");
    let frame = Frame {
        display: &display,
        materials: &scene.materials,
        // The chrome is a live instrument and has no business in a picture
        // of a panel, so a PNG is the scene alone -- lit as the host was
        // dressed to light it, which is what makes a look reproducible
        // without a display to dial it in on.
        lighting: dress.relit(scene.lighting).scaled(place.drawn.scale),
        // A file is not a display, so there is no headroom to spend and
        // nothing to anchor to.
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: args.gamma,
        glyphs: &atlas,
        view: args.view,
    };
    let img = r.render_magnified_to_image(&frame, place.size, place.magnify, w, h);
    write_png(path, &img).expect("write png");
    println!("wrote {path} ({w}x{h}) from a {}x{} scene", natural.w, natural.h);
}

/// The border a fitted scene sits on.
///
/// Black rather than the scene's own backdrop, so it reads as "outside the UI"
/// and not as part of it.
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
///
/// Two things it used to get wrong, which are the same two the GPU's
/// [`Compose::Over`](fairlightui_gpu::Compose) had to answer, so they agree
/// here by construction:
///
/// - **The colour is already premultiplied**, so the source term is the pixel
///   itself and not the pixel times its coverage. `deferred_fs` applies
///   coverage to the radiance once, at the end, and `output_fs` carries that
///   alpha through untouched. Multiplying again drew a fitted scene's outline
///   at coverage squared -- a half-covered edge at a quarter strength.
/// - **The readback is sRGB-encoded**, so the two terms have to meet in linear
///   light rather than in the bytes. Adding encoded values is adding in the
///   wrong space.
///
/// Both were invisible because [`LETTERBOX`] is black, which makes the
/// background term zero and the first error an outline a shade too dark. They
/// are fixed rather than documented as harmless because the constant is a
/// constant and not a law.
fn composited(pixels: &[u8]) -> Vec<u8> {
    let linear = |c: [u8; 3]| {
        Color::hex(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32)
    };
    let bg = linear(LETTERBOX);
    let mut out = pixels.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        let src = linear([px[0], px[1], px[2]]);
        let k = 1.0 - px[3] as f32 / 255.0;
        let c = Color::linear(src.r + bg.r * k, src.g + bg.g * k, src.b + bg.b * k, 1.0);
        px.copy_from_slice(&c.to_srgb8());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(px: [u8; 4]) -> [u8; 4] {
        composited(&px).try_into().expect("four channels back")
    }

    #[test]
    fn a_covered_pixel_comes_through_untouched() {
        assert_eq!(one([0x9f, 0x40, 0x20, 255]), [0x9f, 0x40, 0x20, 255]);
    }

    #[test]
    fn a_partly_covered_pixel_is_not_attenuated_a_second_time() {
        // The colour arrives premultiplied, so compositing it onto a black
        // letterbox is the identity. Multiplying by coverage here as well is
        // what drew an outline at coverage squared.
        assert_eq!(one([0x9f, 0x40, 0x20, 128])[..3], [0x9f, 0x40, 0x20]);
    }

    #[test]
    fn an_uncovered_pixel_is_the_letterbox() {
        assert_eq!(one([0, 0, 0, 0])[..3], LETTERBOX);
    }

    #[test]
    fn nothing_leaves_here_transparent() {
        // A PNG with a hole in it is at the mercy of whatever opens it, which
        // is white in most viewers and misleading in all of them.
        for a in [0u8, 1, 128, 254, 255] {
            assert_eq!(one([0x30, 0x30, 0x30, a])[3], 255);
        }
    }
}
