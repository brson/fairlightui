//! A scene must render the same whether it came from memory or from a file.
//!
//! This is the test that would have caught a dumped file rendering as
//! something else. It did not exist, because the dump lived in a different
//! program carrying its own placeholder scene. There is one demo now, and this
//! pins the round trip.

use fairlightui_core::output::OutputTransform;
use fairlightui_gpu::{Frame, Renderer};

// Each user takes what it needs of the fixture.
#[allow(dead_code)]
#[path = "common/compressor.rs"]
mod compressor;

// The demo's own size: smaller and the device is centred off-screen and
// culled, which is correct behaviour and makes a poor test subject.
const W: u32 = compressor::WIDTH as u32;
const H: u32 = compressor::HEIGHT as u32;

fn renderer() -> Option<Renderer> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
        Renderer::with_adapter(&adapter).await.ok()
    })
}

#[test]
fn a_dumped_scene_renders_identically_to_the_original() {
    let original = compressor::scene(0.0);
    let bytes = fairlightui_desktop::scenefile::to_bytes(&original).expect("encode");
    let decoded = fairlightui_desktop::scenefile::from_bytes(&bytes).expect("decode");

    assert_eq!(original.display.len(), decoded.display.len(), "the file lost commands");
    assert_eq!(
        original.display.snapshot(),
        decoded.display.snapshot(),
        "the file changed the scene"
    );

    let Some(mut r) = renderer() else {
        eprintln!("no graphics adapter; comparing the scenes only");
        return;
    };
    let mut shoot = |s: &fairlightui_core::scene::Scene| {
        r.render_to_image(
            &Frame {
                display: &s.display,
                materials: &s.materials,
                lighting: s.lighting,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: 1.0,
                glyphs: &Default::default(),
                view: fairlightui_gpu::View::Lit,
            },
            W,
            H,
        )
        .pixels
    };
    let a = shoot(&original);
    let b = shoot(&decoded);
    let differing = a.iter().zip(&b).filter(|(x, y)| x != y).count();
    assert_eq!(differing, 0, "{differing} bytes differ between the two renders");
}

#[test]
fn the_demo_is_not_a_near_empty_scene() {
    // The failure that prompted this file looked like a working renderer with
    // an almost blank picture, so assert the scene has substance.
    let s = compressor::scene(0.0);
    assert!(
        s.display.len() > 40,
        "the demo has only {} commands; the placeholder that caused the bug had seven",
        s.display.len()
    );
    // And the table its knobs and lit meters are made of, not an empty one.
    for name in ["anodised_aluminium", "lens"] {
        assert!(s.materials.find(name).is_some(), "the scene has no `{name}`");
    }
}
