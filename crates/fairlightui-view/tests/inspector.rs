//! The sidebar over the scene, composited as the window composites it.
//!
//! `fairlightui-gpu` proves that a second frame can be drawn over a first, and
//! `inspector.rs`'s unit tests prove the geometry. What is left is the join:
//! that the sidebar really is opaque where it is drawn, really is absent over
//! the canvas, and really is lit by its own rig when the scene's has been
//! switched off entirely. None of that is visible from either half alone.
//!
//! Set `FAIRLIGHTUI_SHOT=/tmp/shot.ppm` to write what these render, which is
//! the only way to *look* at the sidebar without opening a window.

use fairlightui_core::geom::Size;
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_core::prelude::*;
use fairlightui_gpu::{Frame, GlyphAtlas, Image, Renderer};
use fairlightui_text::bundled;

use fairlightui_view::demo;
use fairlightui_view::inspector::{Inspector, SIDEBAR_W, Source, Tab};

fn renderer() -> Option<Renderer> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
        Renderer::with_adapter(&adapter).await.ok()
    })
}

fn atlas_for(list: &DisplayList) -> GlyphAtlas {
    let built = fairlightui_text::atlas::build(list, &bundled::shaper());
    GlyphAtlas {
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
            })
            .collect(),
    }
}

/// The window as the host draws it: the demo scene, then the sidebar over it.
///
/// One logical pixel per physical one, which is what makes a pixel assertion
/// here mean what it says.
fn window(insp: &Inspector, w: u32, h: u32) -> Option<Image> {
    let mut r = renderer()?;
    let size = Size::new(w as f32, h as f32);
    let natural = Size::new(demo::WIDTH, demo::HEIGHT);
    let scene = demo::scene(&demo::Model::default(), 0.0);

    let fit = insp.fit(natural, insp.canvas(size), 1.0);
    let scene_list = scene.display.fitted(fit);
    let scene_atlas = atlas_for(&scene_list);

    let chrome = insp.chrome(size, &mut bundled::shaper());
    let chrome_atlas = atlas_for(&chrome.display);

    fn frame<'a>(
        list: &'a DisplayList,
        materials: &'a MaterialTable,
        lighting: Lighting,
        glyphs: &'a GlyphAtlas,
    ) -> Frame<'a> {
        Frame {
            display: list,
            materials,
            lighting,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs,
        }
    }
    let img = r.render_layers_to_image(
        &[
            frame(
                &scene_list,
                &scene.materials,
                insp.lighting().scaled(fit.scale),
                &scene_atlas,
            ),
            frame(&chrome.display, &chrome.materials, chrome.lighting, &chrome_atlas),
        ],
        w,
        h,
    );
    if let Ok(path) = std::env::var("FAIRLIGHTUI_SHOT") {
        img.write_ppm(&path).expect("write the shot");
        eprintln!("wrote {path}");
    }
    Some(img)
}

macro_rules! shot {
    ($img:ident, $insp:expr, $w:expr, $h:expr, $body:block) => {
        let Some($img) = window(&$insp, $w, $h) else {
            eprintln!("no graphics adapter; skipping");
            return;
        };
        $body
    };
}

const W: u32 = 1088;
const H: u32 = 420;

fn lum(img: &Image, x: u32, y: u32) -> u32 {
    let p = img.pixel(x, y);
    (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3
}

#[test]
fn the_sidebar_is_opaque_and_the_canvas_is_the_scene() {
    let insp = Inspector::default();
    shot!(img, insp, W, H, {
        // Every pixel of the sidebar is covered. It has to be: the scene is
        // drawn into the whole window rather than into the canvas, so an
        // overflowing zoom runs underneath the controls and it is the
        // sidebar's own opacity that hides it.
        for y in [2, H / 2, H - 3] {
            for x in [W - SIDEBAR_W as u32 + 2, W - 40, W - 2] {
                assert_eq!(img.pixel(x, y)[3], 255, "the sidebar is see-through at {x},{y}");
            }
        }
        // And the canvas is the scene, which at this size fills it.
        assert!(lum(&img, 40, H / 2) > 8, "the canvas is dark at 40,{}", H / 2);
    });
}

#[test]
fn the_sidebar_stays_lit_when_the_scene_has_no_light_at_all() {
    // The whole reason the chrome is a second scene with a rig of its own:
    // with all six layers off there is no light in the scene and only what
    // makes its own is left, and the controls that would switch them back on
    // must not go with it.
    let dark = Inspector { layers: [false; 6], ..Inspector::default() };
    let lit = Inspector::default();
    let Some(a) = window(&dark, W, H) else {
        eprintln!("no graphics adapter; skipping");
        return;
    };
    let Some(b) = window(&lit, W, H) else { return };

    let at = (W - SIDEBAR_W as u32 / 2, 8);
    assert!(
        lum(&a, at.0, at.1) > 10,
        "the sidebar went dark with the scene: {}",
        a.hex(at.0, at.1)
    );
    assert_eq!(
        a.pixel(at.0, at.1),
        b.pixel(at.0, at.1),
        "the sidebar changed when only the scene's rig did"
    );
    // The scene itself really did go dark, or the test above proved nothing.
    assert!(
        lum(&a, 40, H / 2) + 4 < lum(&b, 40, H / 2),
        "the scene did not darken: {} then {}",
        lum(&a, 40, H / 2),
        lum(&b, 40, H / 2)
    );
}

#[test]
fn hiding_the_sidebar_gives_the_whole_window_to_the_scene() {
    let hidden = Inspector { shown: false, ..Inspector::default() };
    shot!(img, hidden, W, H, {
        // Nothing is drawn over the canvas, so the far right is whatever the
        // scene put there -- which at this width is the letterbox, since the
        // demo is 840 wide and centred.
        let insp = Inspector { shown: false, ..Inspector::default() };
        let canvas = insp.canvas(Size::new(W as f32, H as f32));
        assert_eq!(canvas.w, W as f32);
        let content = insp.fit(Size::new(demo::WIDTH, demo::HEIGHT), canvas, 1.0);
        let c = content.content(Size::new(demo::WIDTH, demo::HEIGHT));
        assert!(c.x > 100.0, "the scene should be centred in the whole window");
        assert_eq!(img.pixel(2, H / 2)[3], 0, "the letterbox is uncovered");
    });
}

#[test]
fn every_tab_draws_and_lays_out_inside_the_sidebar() {
    // A page that overflows its column would spill over the canvas, and the
    // clip is what stops it. This is the cheaper half of that claim: every
    // page fits, so the clip is a guard rather than the thing holding the
    // layout together.
    let mut metrics = bundled::shaper();
    let size = Size::new(W as f32, H as f32);
    for tab in Tab::ALL {
        for source in [Source::Scene, Source::Viewer] {
            let insp = Inspector { tab, source, ..Inspector::default() };
            let chrome = insp.chrome(size, &mut metrics);
            let left = W as f32 - SIDEBAR_W;
            assert!(!chrome.display.cmds.is_empty(), "{} drew nothing", tab.name());
            for c in &chrome.display.cmds {
                let Some(r) = c.rect() else { continue };
                assert!(
                    r.x >= left - 0.01 && r.max_y() <= size.h + 0.01,
                    "{} put {r:?} outside the sidebar",
                    tab.name()
                );
            }
        }
    }
}
