//! A scene worth looking at, until a UI description format exists.
//!
//! Hardcoded on purpose. `fairlightui-io` is a transport for a rendered scene;
//! the format for *describing* a GUI sits above the widget layer and has not
//! been designed yet, so for now a demo is Rust.

use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;
use fairlightui_widgets::theme::{self, elevation, material};
use fairlightui_widgets::{ConfigSlider, Knob, ResponseSlider, StereoMeter};

pub const WIDTH: f32 = 840.0;
pub const HEIGHT: f32 = 340.0;

/// Build the demo display list at the given viewport size.
///
/// Measures with `metrics`, which should be the same font stack that renders
/// the glyphs: laying out with one set of advances and drawing with another
/// puts the text somewhere other than the box reserved for it.
pub fn scene_with(size: Size, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
    // A slow sweep so a viewer shows the lighting and the meters moving.
    let sweep = (t * 0.6).sin() * 0.5 + 0.5;

    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
        let dx = (size.w - WIDTH) / 2.0;
        let dy = (size.h - HEIGHT) / 2.0;
        b.child(
            Node::fill(Style::row().at(dx, dy).size(WIDTH, HEIGHT).gap(1.0).clip(), theme::BG),
            |b| {
                // Left: a knob on a panel.
                fairlightui_widgets::panel_with(b, Style::stack().w(200.0), false, |b| {
                    b.child(
                        Node::new(Style::column().pin(0.0).justify(Justify::Center)),
                        |b| {
                            b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                                fairlightui_widgets::knob(
                                    b,
                                    Knob {
                                        id: Id::new("input"),
                                        label: "INPUT",
                                        accent: theme::ACCENT_INPUT,
                                        value: sweep,
                                        size: 100.0,
                                        min_db: -36.0,
                                        max_db: 36.0,
                                    },
                                );
                            });
                        },
                    );
                });

                // Middle: meters in a recess.
                b.child(
                    Node::fill(Style::stack().grow(1.0), theme::BG_INSET).surface(Surface {
                        elevation: elevation::METER_INSET,
                        profile: Profile::Groove(2.0),
                        ..Surface::FLAT
                    }),
                    |b| {
                        b.child(
                            Node::new(
                                Style::row().pin(0.0).gap(8.0).padding(Edges::all(6.0)).justify(Justify::Center),
                            ),
                            |b| {
                                let marks: Vec<(&'static str, f32)> =
                                    vec![("+20", 0.0), ("0", 0.25), ("-20", 0.5), ("-40", 0.75), ("-60", 1.0)];
                                for (label, accent, level) in [
                                    ("IN", theme::ACCENT_INPUT, sweep),
                                    ("GR", theme::ACCENT_GR, 1.0 - sweep * 0.6),
                                    ("OUT", theme::ACCENT_OUTPUT, sweep * 0.85 + 0.1),
                                ] {
                                    fairlightui_widgets::stereo_meter(
                                        b,
                                        StereoMeter {
                                            label,
                                            accent,
                                            left: level,
                                            right: (level * 0.92).clamp(0.0, 1.0),
                                            top_down: label == "GR",
                                            marks: &marks,
                                            scale: 1.0,
                                            marks_height: 158.0,
                                        },
                                    );
                                }
                            },
                        );
                    },
                );

                // Right: a panel of sliders.
                fairlightui_widgets::panel_with(b, Style::stack().w(200.0), false, |b| {
                    b.child(
                        Node::new(
                            Style::column().pin(0.0).padding(Edges::all(8.0)).gap(4.0).justify(Justify::Center),
                        ),
                        |b| {
                            fairlightui_widgets::heading(
                                b,
                                "RESPONSE",
                                9.0,
                                theme::TEXT_LABEL,
                                1.0,
                            );
                            for (i, (label, unit, v, lo, hi)) in [
                                ("ATK", "ms", 5.0f32 + sweep * 40.0, 0.01f32, 200.0f32),
                                ("REL", "ms", 250.0, 10.0, 2000.0),
                                ("KNEE", "dB", 6.0, 0.0, 30.0),
                                ("RATIO", ":1", 4.0 + sweep * 8.0, 1.0, 40.0),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                fairlightui_widgets::config_slider(
                                    b,
                                    ConfigSlider {
                                        id: Id::new("cfg").indexed(i),
                                        label,
                                        unit,
                                        value: v,
                                        min: lo,
                                        max: hi,
                                        scale: 1.0,
                                    },
                                );
                            }
                            fairlightui_widgets::response_slider(
                                b,
                                ResponseSlider { id: Id::new("resp"), value: sweep, scale: 1.0 },
                            );
                        },
                    );
                });
            },
        );

        // A row of buttons along the bottom, one lit.
        b.child(
            Node::new(Style::row().at(dx + 6.0, dy + HEIGHT - 40.0).gap(4.0)),
            |b| {
                for (i, name) in ["MAIN", "CONFIG", "FX"].into_iter().enumerate() {
                    fairlightui_widgets::toolbar_button(
                        b,
                        Id::new("btn").indexed(i),
                        name,
                        i == 0,
                        1.0,
                    );
                }
            },
        );

        // A swatch strip: the same accent at rising drive, so the effect of
        // headroom is visible at a glance.
        b.child(Node::new(Style::row().at(dx + 240.0, dy + HEIGHT - 34.0).gap(3.0)), |b| {
            for i in 0..8 {
                let k = (i as f32 + 1.0) / 4.0;
                b.leaf(
                    Node::rounded(
                        Style::stack().size(22.0, 22.0),
                        theme::ACCENT_INPUT,
                        4.0,
                    )
                    .surface(theme::emissive(
                        theme::ACCENT_INPUT.strength * k,
                        elevation::BUTTON,
                        Profile::Bevel(2.0),
                    )),
                );
            }
        });

        // And a material strip: one colour, four materials, so roughness and
        // metalness are comparable side by side.
        b.child(Node::new(Style::row().at(dx + 460.0, dy + HEIGHT - 34.0).gap(3.0)), |b| {
            for (albedo, mat) in [
                (theme::BG_PANEL, material::PLASTIC),
                (theme::KNOB_SURFACE, material::ANODISED),
                (theme::TEXT_LABEL, material::PAINT),
                (Albedo::unchecked(theme::BARE_METAL), material::BARE_ALUMINIUM),
            ] {
                b.leaf(
                    Node::rounded(Style::stack().size(22.0, 22.0), albedo, 11.0).surface(
                        theme::reflective(mat, elevation::KNOB, Profile::Dome),
                    ),
                );
            }
        });
    });

    let layout = layout::solve(tree, size, metrics);
    let display = display::flatten(tree, &layout);
    fairlightui_io::Scene::new(display, theme::standard_materials(), Lighting::STUDIO)
}


/// The demo, measured with whatever font stack is available.
///
/// Falls back to [`FixedMetrics`] when no font is found, so the layout is
/// still exercised even where nothing can be drawn.
pub fn scene(size: Size, t: f32) -> fairlightui_io::Scene {
    match fairlightui_text::system::shaper() {
        Some(mut s) => scene_with(size, t, &mut s),
        None => scene_with(size, t, &mut FixedMetrics::default()),
    }
}
