//! Presenting a scene in a window that is not its size.
//!
//! `fairlightui-core` proves the arithmetic. What is left to check is that the
//! viewer actually reaches the renderer with it: that a zoomed scene really
//! puts more ink on more pixels, that the border is border-coloured rather
//! than a hole, and that text gains detail instead of being magnified. None of
//! that is visible from the transform alone.

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::window::{DeviceRect, DeviceSize};
use fairlightui_core::output::OutputTransform;
use fairlightui_gpu::{Frame, Renderer};
use fairlightui_text::bundled;

// Each user takes what it needs of the fixture.
#[allow(dead_code)]
#[path = "common/compressor.rs"]
mod compressor;

fn natural() -> Size {
    Size::new(compressor::WIDTH, compressor::HEIGHT)
}

/// The suite's one renderer, locked for the calling test.
///
/// A device per test meant several Vulkan devices alive at once in one
/// process, and that segfaulted a few runs in a hundred inside the Vulkan
/// loader's `vkSetDebugUtilsObjectNameEXT`. `fairlightui-gpu`'s render tests
/// share one device for the same reason.
///
/// Poisoning is ignored: a failed assertion in one test says nothing about the
/// device.
fn renderer() -> Option<std::sync::MutexGuard<'static, Renderer>> {
    static SHARED: std::sync::OnceLock<Option<std::sync::Mutex<Renderer>>> =
        std::sync::OnceLock::new();
    let shared = SHARED.get_or_init(|| {
        pollster::block_on(async {
            let instance = wgpu::Instance::default();
            let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
            Renderer::with_adapter(&adapter).await.ok()
        })
        .map(std::sync::Mutex::new)
    });
    Some(shared.as_ref()?.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Render the compressor fitted into `w` by `h`, as the viewer does.
fn shoot(r: &mut Renderer, w: u32, h: u32) -> Vec<u8> {
    let scene = compressor::scene(0.0);
    let fit = Fit::contain(natural(), DeviceSize::from_whole((w, h)));
    let display = scene.display.fitted(fit);
    let built = fairlightui_text::atlas::build(&display, &bundled::shaper());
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
    r.render_to_image(
        &Frame {
            display: &display,
            materials: &scene.materials,
            // Scaled with the fit, exactly as the host does: `ao_radius` and
            // `bloom_radius` are lengths in logical pixels and travel outside
            // the display list, so nothing else would scale them.
            lighting: scene.lighting.scaled(fit.scale),
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &atlas,
            view: fairlightui_gpu::View::Lit,
        },
        w,
        h,
    )
    .pixels
}

/// Fraction of pixels the scene covers, by the renderer's coverage alpha.
fn covered(px: &[u8]) -> f32 {
    let n = px.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
    n as f32 / (px.len() / 4) as f32
}

#[test]
fn a_proportional_window_has_no_border() {
    let Some(mut r) = renderer() else {
        eprintln!("no graphics adapter; skipping");
        return;
    };
    // Exactly 2x, so the scene fills the target and every pixel is covered.
    let px = shoot(&mut r, compressor::WIDTH as u32 * 2, compressor::HEIGHT as u32 * 2);
    assert!(covered(&px) > 0.99, "a proportional window should have no border");
}

#[test]
fn a_taller_window_letterboxes_rather_than_stretching() {
    let Some(mut r) = renderer() else { return };
    // Derived from the compressor rather than hardcoded: the scene's own width and
    // twice its height, so "exactly half covered" holds by construction
    // whatever the compressor grows into.
    let (w, h) = (compressor::WIDTH as u32, compressor::HEIGHT as u32 * 2);
    let px = shoot(&mut r, w, h);

    // Scale 1, centred, so exactly half the height is content.
    let f = Fit::contain(natural(), DeviceSize::from_whole((w, h)));
    assert_eq!(f.scale, 1.0);
    let c = covered(&px);
    assert!((c - 0.5).abs() < 0.02, "expected about half covered, got {c}");

    // The border is at the top and bottom, not the sides.
    let row_covered = |y: u32| {
        (0..w).filter(|x| px[((y * w + x) * 4 + 3) as usize] > 0).count() as f32 / w as f32
    };
    assert!(row_covered(2) < 0.01, "the top row should be border");
    assert!(row_covered(h - 3) < 0.01, "the bottom row should be border");
    assert!(row_covered(h / 2) > 0.99, "the middle row should be content");
}

#[test]
fn a_wider_window_pillarboxes() {
    let Some(mut r) = renderer() else { return };
    let (w, h) = (compressor::WIDTH as u32 * 2, compressor::HEIGHT as u32);
    let px = shoot(&mut r, w, h);
    let col_covered = |x: u32| {
        (0..h).filter(|y| px[((y * w + x) * 4 + 3) as usize] > 0).count() as f32 / h as f32
    };
    assert!(col_covered(2) < 0.01, "the left column should be border");
    assert!(col_covered(w - 3) < 0.01, "the right column should be border");
    assert!(col_covered(w / 2) > 0.99, "the middle column should be content");
}

#[test]
fn a_zoomed_render_is_the_same_picture_at_higher_resolution() {
    // The whole claim of this feature, stated as a measurement: shrink the 2x
    // render back down and it should land on the 1x render. That holds only if
    // *every* length scaled together. Miss one -- font size is the easy one to
    // forget, and would leave 7 px labels in a double-size window -- and the
    // two images stop agreeing.
    let Some(mut r) = renderer() else {
        eprintln!("no graphics adapter; skipping");
        return;
    };
    let (w, h) = (compressor::WIDTH as u32, compressor::HEIGHT as u32);
    let one = shoot(&mut r, w, h);
    let two = shoot(&mut r, w * 2, h * 2);

    let lum = |px: &[u8], i: usize| {
        let p = &px[i * 4..];
        0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32
    };
    // Box-filter the 2x down to 1x and count badly disagreeing pixels.
    //
    // Counting, not averaging. A mean over the whole frame is useless here:
    // text is about 1% of these pixels and the flat panels around it match
    // perfectly, so an unscaled font size moved the mean from 0.37 to 0.67 and
    // sailed under any sane threshold. Measured with the font left unscaled,
    // the count of badly-wrong pixels goes 390 -> 1569, which discriminates.
    let mut bad = 0u32;
    for y in 0..h as usize {
        for x in 0..w as usize {
            let mut s = 0.0;
            for (dy, dx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                s += lum(&two, (y * 2 + dy) * (w as usize * 2) + x * 2 + dx);
            }
            if (s / 4.0 - lum(&one, y * w as usize + x)).abs() > 32.0 {
                bad += 1;
            }
        }
    }
    // Antialiasing genuinely differs between the two renders, so a few hundred
    // edge pixels disagree even when everything is right. 0.14% measured
    // correct, 0.55% with the font unscaled; the line sits between them.
    let fraction = bad as f32 / (w * h) as f32;
    assert!(fraction < 0.003, "{bad} pixels ({:.3}%) disagree after downsampling", fraction * 100.0);
}

#[test]
fn the_scene_is_centred_in_the_window() {
    let Some(mut r) = renderer() else { return };
    let (w, h) = (1200, 900);
    let px = shoot(&mut r, w, h);
    let rows: Vec<u32> = (0..h)
        .filter(|y| (0..w).any(|x| px[((y * w + x) * 4 + 3) as usize] > 0))
        .collect();
    let (top, bottom) = (rows[0], h - 1 - rows[rows.len() - 1]);
    assert!(top.abs_diff(bottom) <= 2, "border is {top} above and {bottom} below");
}

#[test]
fn a_degenerate_window_does_not_panic() {
    let Some(mut r) = renderer() else { return };
    // One pixel: the scale underflows to almost nothing but must stay finite.
    let px = shoot(&mut r, 1, 1);
    assert_eq!(px.len(), 4);
}

/// Total brightness of one line of white text at `weight`, on black.
fn ink(r: &mut Renderer, weight: u16) -> f32 {
    use fairlightui_core::prelude::*;
    let (w, h) = (320u32, 48u32);
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::BLACK), |b| {
        b.leaf(Node::text(
            Style::inset_fill(4.0),
            TextSpec::new("HAMBURGEFONSTIV", fairlightui_core::text::Font::new(28.0).weight(weight)),
            Color::WHITE,
        ));
    });
    let mut m = bundled::shaper();
    let l = layout::solve(tree, Size::new(w as f32, h as f32), &mut m);
    let display = display::flatten(tree, &l);
    let built = fairlightui_text::atlas::build(&display, &m);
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
    let img = r.render_to_image(
        &Frame {
            display: &display,
            materials: &fairlightui_core::material::MaterialTable::new(),
            lighting: Lighting::STUDIO,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &atlas,
            view: fairlightui_gpu::View::Lit,
        },
        w,
        h,
    );
    img.pixels.as_chunks::<4>().0.iter().map(|p| p[1] as f32 / 255.0).sum()
}

#[test]
fn a_heavier_weight_puts_more_ink_on_the_screen() {
    // End to end: the weight reaches the shaper, the outlines and the GPU.
    let Some(mut r) = renderer() else { return };
    let (thin, regular, bold, black) = (ink(&mut r, 100), ink(&mut r, 400), ink(&mut r, 700), ink(&mut r, 900));
    assert!(thin < regular && regular < bold && bold < black, "{thin} {regular} {bold} {black}");
    // Not a rounding difference: measured, black has about a third more
    // ink than regular at this size.
    assert!(black > regular * 1.2, "{regular} {black}");
}

/// The compressor drawn as the viewer draws it, into a `w` by `h` window
/// whose whole area is canvas.
fn placed(r: &mut Renderer, fit: Fit, w: u32, h: u32, pixels: bool) -> fairlightui_gpu::Image {
    let scene = compressor::scene(0.0);
    let area = DeviceRect::from_size(DeviceSize::from_whole((w, h)));
    let place = fairlightui_desktop::Placement::new(natural(), fit, area, pixels);
    let display = scene.display.fitted(place.drawn);
    let built = fairlightui_text::atlas::build(&display, &bundled::shaper());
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
    let frame = Frame {
        display: &display,
        materials: &scene.materials,
        lighting: scene.lighting.scaled(place.drawn.scale),
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: 1.0,
        glyphs: &atlas,
        view: fairlightui_gpu::View::Lit,
    };
    r.render_magnified_to_image(&frame, place.size, place.magnify, w, h)
}

#[test]
fn one_to_one_is_the_same_picture_in_any_window_and_in_pixel_mode() {
    // Bloom is on in the compressor, and bloom is what made the window
    // matter: its mip chain is built from whatever the scene is drawn into.
    // Odd margins, so centring lands on a half pixel and has to be rounded.
    let Some(mut r) = renderer() else {
        eprintln!("no graphics adapter; skipping");
        return;
    };
    let (nw, nh) = (compressor::WIDTH as u32, compressor::HEIGHT as u32);
    let alone = placed(&mut r, Fit::IDENTITY, nw, nh, false);
    for (w, h) in [(nw + 101, nh + 61), (nw + 340, nh + 7)] {
        let fit = Fit::centred(natural(), DeviceSize::from_whole((w, h)), 1.0);
        for pixels in [false, true] {
            let img = placed(&mut r, fit, w, h, pixels);
            let (ox, oy) = (fit.dx.round() as u32, fit.dy.round() as u32);
            for y in 0..nh {
                for x in 0..nw {
                    assert_eq!(
                        img.pixel(x + ox, y + oy),
                        alone.pixel(x, y),
                        "at ({x}, {y}) in a {w}x{h} window, pixels {pixels}"
                    );
                }
            }
        }
    }
}
