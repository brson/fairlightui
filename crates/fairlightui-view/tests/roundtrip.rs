//! A scene must render the same whether it came from memory or from a file.
//!
//! This is the test that would have caught a dumped file rendering as
//! something else. It did not exist, because the dump lived in a different
//! program carrying its own placeholder scene. There is one demo now, and this
//! pins the round trip.

use fairlightui_core::geom::Size;
use fairlightui_core::output::OutputTransform;
use fairlightui_gpu::{Frame, Renderer};

#[path = "../src/demo.rs"]
mod demo;

// The demo's own size: smaller and the device is centred off-screen and
// culled, which is correct behaviour and makes a poor test subject.
const W: u32 = demo::WIDTH as u32;
const H: u32 = demo::HEIGHT as u32;

fn renderer() -> Option<Renderer> {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        Renderer::with_adapter(&adapter).await.ok()
    })
}

#[test]
fn a_dumped_scene_renders_identically_to_the_original() {
    let original = demo::scene(Size::new(W as f32, H as f32), 0.0);
    let bytes = fairlightui_io::to_bytes(&original).expect("encode");
    let decoded = fairlightui_io::from_bytes(&bytes).expect("decode");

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
    let mut shoot = |s: &fairlightui_io::Scene| {
        r.render_to_image(
            &Frame {
                display: &s.display,
                materials: &s.materials,
                lighting: s.lighting,
                transform: OutputTransform::Sdr,
                glyphs: &Default::default(),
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
    let s = demo::scene(Size::new(W as f32, H as f32), 0.0);
    assert!(
        s.display.len() > 40,
        "the demo has only {} commands; the placeholder that caused the bug had seven",
        s.display.len()
    );
    assert!(s.materials.len() >= 5);
}
