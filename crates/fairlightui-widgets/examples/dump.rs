//! Write a scene file for the viewer to render.
//!
//!     cargo run -p fairlightui-widgets --example dump -- /tmp/scene.flui
//!
//! Producing a scene and rendering one are separate programs. This is the
//! producing half, and it needs no GPU, no window and no font.

use fairlightui_core::prelude::*;
use fairlightui_widgets::{Knob, knob, panel_with, theme};

fn main() {
    let path = std::env::args().nth(1).unwrap_or_else(|| "scene.flui".to_string());
    let size = Size::new(840.0, 340.0);

    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
        b.child(Node::fill(Style::stack().at(20.0, 20.0).size(800.0, 300.0), theme::BG), |b| {
            panel_with(b, Style::stack().at(0.0, 0.0).size(200.0, 200.0), false, |b| {
                b.child(Node::new(Style::row().pin(0.0).justify(Justify::Center)), |b| {
                    knob(
                        b,
                        Knob {
                            id: Id::new("input"),
                            label: "INPUT",
                            accent: theme::ACCENT_INPUT,
                            value: 0.5,
                            size: 100.0,
                            min_db: -36.0,
                            max_db: 36.0,
                        },
                    );
                });
            });
        });
    });

    let mut metrics = FixedMetrics::default();
    let layout = layout::solve(tree, size, &mut metrics);
    let display = display::flatten(tree, &layout);

    let scene = fairlightui_io::Scene::new(display, theme::standard_materials(), Lighting::STUDIO);
    let bytes = fairlightui_io::to_bytes(&scene).expect("encode");
    std::fs::write(&path, &bytes).expect("write");
    println!(
        "wrote {path}: {} commands, {} materials, {} bytes",
        scene.display.len(),
        scene.materials.len(),
        bytes.len()
    );
}
