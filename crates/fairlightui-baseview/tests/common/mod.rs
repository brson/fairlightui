//! The scene both the example and the tests draw.
//!
//! Shared by `#[path]` from the example rather than living in the library,
//! because a window host has no business depending on the widget set: this is
//! a *use* of fairlightui-baseview, and uses belong outside it.

use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;
use fairlightui_widgets::theme;
use fairlightui_widgets::StereoMeter;

/// The size the scene is laid out at.
pub const WIDTH: f32 = 240.0;
pub const HEIGHT: f32 = 320.0;

/// A stereo loudness meter: the scene synth4's plugin wants.
///
/// `level` is a bar fill in 0..1, which in the plugin comes from `MeterState`.
pub fn meter_scene(level: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
    let marks: Vec<(Str, f32)> = vec![
        ("0".into(), 0.0),
        ("-6".into(), 0.25),
        ("-18".into(), 0.5),
        ("-36".into(), 0.75),
    ];

    let size = Size::new(WIDTH, HEIGHT);
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
        fairlightui_widgets::panel_with(b, Style::stack().fill(), true, |b| {
            b.child(
                Node::new(
                    Style::row()
                        .pin(0.0)
                        .padding(Edges::all(8.0))
                        .gap(8.0)
                        .justify(Justify::Center),
                ),
                |b| {
                    fairlightui_widgets::stereo_meter(
                        b,
                        StereoMeter {
                            label: "LUFS".into(),
                            accent: theme::indicator(theme::ACCENT_INPUT),
                            left: level,
                            right: (level * 0.92).clamp(0.0, 1.0),
                            top_down: false,
                            marks: marks.clone(),
                            scale: 1.0,
                        },
                    );
                },
            );
        });
    });

    let layout = layout::solve(tree, size, metrics);
    let display = display::flatten(tree, &layout);
    fairlightui_io::Scene::new(display, theme::standard_materials(), Lighting::STUDIO)
}
