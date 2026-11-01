//! A scene worth looking at, until a UI description format exists.
//!
//! Hardcoded on purpose. `fairlightui-io` is a transport for a rendered scene;
//! the format for *describing* a GUI sits above the widget layer and has not
//! been designed yet, so for now a demo is Rust.

use fairlightui_core::prelude::*;
use fairlightui_core::ui::Action;
use fairlightui_core::text::TextMeasure;
use fairlightui_widgets::theme::{self, elevation, material};
use fairlightui_widgets::{ConfigSlider, Knob, ResponseSlider, StereoMeter};

pub const WIDTH: f32 = 840.0;
/// The compressor itself.
pub const DEVICE_H: f32 = 340.0;
/// A band beneath it for the reference swatches, which are not part of the
/// device and should not sit on top of it.
pub const SWATCH_H: f32 = 68.0;
pub const HEIGHT: f32 = DEVICE_H + SWATCH_H;

/// Everything the user can change.
///
/// The application's state, and the only thing `view` reads. Values are
/// normalized 0..1 because that is what an [`Action`] carries and what the
/// widgets declare; mapping to dB or milliseconds is this layer's job, not the
/// toolkit's. In a plugin this struct is the parameter store, and `apply`
/// becomes a lookup by id rather than a written-out match.
#[derive(Clone, Debug)]
pub struct Model {
    pub input: f32,
    pub attack: f32,
    pub release: f32,
    pub knee: f32,
    pub ratio: f32,
    pub response: f32,
    pub tab: usize,
    /// The value a gesture started from, so [`Action::Cancel`] can restore it.
    /// This is why cancel is a separate intent rather than an early end.
    pending: Option<(Id, f32)>,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            input: 0.5,
            attack: 0.12,
            release: 0.12,
            knee: 0.2,
            ratio: 0.08,
            response: 0.5,
            tab: 0,
            pending: None,
        }
    }
}

/// Ids the demo's controls are addressed by. Stable across frames, which is
/// what lets a gesture outlive the display list it started on.
pub const ID_INPUT: Id = Id::new("input");
pub const ID_CFG: Id = Id::new("cfg");
pub const ID_RESP: Id = Id::new("resp");
pub const ID_BTN: Id = Id::new("btn");

impl Model {
    fn slot(&mut self, id: Id) -> Option<&mut f32> {
        if id == ID_INPUT {
            return Some(&mut self.input);
        }
        if id == ID_RESP {
            return Some(&mut self.response);
        }
        for (i, field) in [0, 1, 2, 3].into_iter().enumerate() {
            if id == ID_CFG.indexed(i) {
                return Some(match field {
                    0 => &mut self.attack,
                    1 => &mut self.release,
                    2 => &mut self.knee,
                    _ => &mut self.ratio,
                });
            }
        }
        None
    }

    /// Apply one intent. The toolkit never does this itself.
    pub fn apply(&mut self, action: Action) {
        match action {
            Action::Begin { id } => {
                let before = self.slot(id).map(|v| *v);
                self.pending = before.map(|v| (id, v));
            }
            Action::SetValue { id, normalized } => {
                if let Some(v) = self.slot(id) {
                    *v = normalized;
                }
            }
            Action::End { .. } => self.pending = None,
            Action::Cancel { id } => {
                if let Some((pid, before)) = self.pending.take()
                    && pid == id
                    && let Some(v) = self.slot(id)
                {
                    *v = before;
                }
            }
            Action::Activate { id } => {
                for i in 0..3 {
                    if id == ID_BTN.indexed(i) {
                        self.tab = i;
                    }
                }
            }
            // Nothing here has a second meaning.
            Action::AltActivate { .. } | Action::StrokeOver { .. } => {}
        }
    }
}

/// The demo as something the viewer can host.
///
/// Three lines, and they are the three things an application is: what a frame
/// looks like, what an intent means, and what to call the window.
impl crate::App for Model {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        scene_with(self, t, metrics)
    }

    fn apply(&mut self, action: Action) {
        Model::apply(self, action);
    }

    fn title(&self) -> &str {
        "fairlightui - compressor"
    }
}

/// Build the demo display list at its natural size.
///
/// There is no size parameter: the scene has one size it is designed for, and
/// presenting it in a window of another size is [`Fit`]'s job, not layout's.
///
/// Measures with `metrics`, which must be the same font that renders the
/// glyphs: laying out with one set of advances and drawing with another puts
/// the text somewhere other than the box reserved for it.
pub fn scene_with(m: &Model, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
    // Meters are outputs, not controls, so they still run off the clock. The
    // controls come from the model and move only when the user moves them.
    let level = (t * 0.6).sin() * 0.5 + 0.5;

    let size = Size::new(WIDTH, HEIGHT);
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
        b.child(
            Node::fill(Style::row().size(WIDTH, DEVICE_H).gap(1.0).clip(), theme::BG),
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
                                        id: ID_INPUT,
                                        label: "INPUT".into(),
                                        accent: theme::indicator(theme::ACCENT_INPUT),
                                        value: m.input,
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
                    Node::fill(Style::stack().grow(1.0), theme::BG_INSET).relief(Relief {
                        elevation: elevation::METER_INSET,
                        profile: Profile::Groove(2.0),
                        ..Relief::FLAT
                    }),
                    |b| {
                        b.child(
                            Node::new(
                                Style::row().pin(0.0).gap(8.0).padding(Edges::all(6.0)).justify(Justify::Center),
                            ),
                            |b| {
                                let marks: Vec<(Str, f32)> = vec![
                                    ("+20".into(), 0.0),
                                    ("0".into(), 0.25),
                                    ("-20".into(), 0.5),
                                    ("-40".into(), 0.75),
                                    ("-60".into(), 1.0),
                                ];
                                for (label, accent, level) in [
                                    ("IN", theme::indicator(theme::ACCENT_INPUT), level),
                                    ("GR", theme::indicator(theme::ACCENT_GR), 1.0 - level * 0.6),
                                    ("OUT", theme::indicator(theme::ACCENT_OUTPUT), level * 0.85 + 0.1),
                                ] {
                                    fairlightui_widgets::stereo_meter(
                                        b,
                                        StereoMeter {
                                            label: label.into(),
                                            accent,
                                            left: level,
                                            right: (level * 0.92).clamp(0.0, 1.0),
                                            top_down: label == "GR",
                                            marks: marks.clone(),
                                            scale: 1.0,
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
                            for (i, (label, unit, n, lo, hi)) in [
                                ("ATK", "ms", m.attack, 0.01f32, 200.0f32),
                                ("REL", "ms", m.release, 10.0, 2000.0),
                                ("KNEE", "dB", m.knee, 0.0, 30.0),
                                ("RATIO", ":1", m.ratio, 1.0, 40.0),
                            ]
                            .into_iter()
                            .enumerate()
                            {
                                fairlightui_widgets::config_slider(
                                    b,
                                    ConfigSlider {
                                        id: ID_CFG.indexed(i),
                                        label: label.into(),
                                        unit: unit.into(),
                                        value: n,
                                        min: lo,
                                        max: hi,
                                        scale: 1.0,
                                    },
                                );
                            }
                            fairlightui_widgets::response_slider(
                                b,
                                ResponseSlider { id: ID_RESP, value: m.response, scale: 1.0 },
                            );
                        },
                    );
                });
            },
        );

        // A row of buttons along the bottom, one lit.
        b.child(
            Node::new(Style::row().at(6.0, DEVICE_H - 40.0).gap(4.0)),
            |b| {
                for (i, name) in ["MAIN", "CONFIG", "FX"].into_iter().enumerate() {
                    fairlightui_widgets::toolbar_button(b, ID_BTN.indexed(i), name, i == m.tab, false, 1.0);
                }
            },
        );

        // Reference swatches, in a band of their own below the device.
        //
        // These are not part of the compressor. They are here because this
        // toolkit's whole premise is physical shading, and a number in a test
        // cannot show what emission drive or a material actually looks like on
        // a GPU. They used to be dropped on top of the meters, unlabelled,
        // which made them read as a rendering fault rather than a reference.
        b.child(
            Node::new(
                Style::row()
                    .at(0.0, DEVICE_H)
                    .size(WIDTH, SWATCH_H)
                    .padding(Edges::all(8.0))
                    .gap(28.0)
                    .align(Align::Center),
            ),
            |b| {
                b.child(Node::new(Style::column().gap(4.0)), |b| {
                    fairlightui_widgets::heading(b, "EMISSION 0.25x - 2x", 7.0, theme::TEXT_LABEL, 1.0);
                    b.child(Node::new(Style::row().gap(3.0)), |b| {
                        for i in 0..8 {
                            let k = (i as f32 + 1.0) / 4.0;
                            b.leaf(
                                // Multiples of diffuse white, straddling what
                                // SDR can pay for. Sweeping multiples of
                                // INDICATOR instead put every swatch far above
                                // the clamp, so all eight came out identical --
                                // truthful, but it read as a broken gradient.
                                Node::rounded(
                                    Style::stack().size(22.0, 22.0),
                                    theme::indicator(theme::ACCENT_INPUT.at(k)),
                                    4.0,
                                )
                                .relief(Relief {
                                    elevation: elevation::BUTTON,
                                    profile: Profile::Bevel(2.0),
                                    ..Relief::FLAT
                                }),
                            );
                        }
                    });
                });

                b.child(Node::new(Style::column().gap(4.0)), |b| {
                    fairlightui_widgets::heading(b, "MATERIALS", 7.0, theme::TEXT_LABEL, 1.0);
                    b.child(Node::new(Style::row().gap(3.0)), |b| {
                        // One shape, four materials, so roughness and metalness
                        // are comparable side by side.
                        for (albedo, mat) in [
                            (theme::BG_PANEL, material::PLASTIC),
                            (theme::KNOB_SURFACE, material::ANODISED),
                            (theme::TEXT_LABEL, material::PAINT),
                            (Albedo::unchecked(theme::BARE_METAL), material::BARE_ALUMINIUM),
                        ] {
                            b.leaf(
                                Node::rounded(
                                    Style::stack().size(22.0, 22.0),
                                    theme::reflective(albedo, mat),
                                    11.0,
                                )
                                .relief(Relief::dome(elevation::KNOB)),
                            );
                        }
                    });
                });
            },
        );
    });

    let layout = layout::solve(tree, size, metrics);
    let display = display::flatten(tree, &layout);
    fairlightui_io::Scene::new(display, theme::standard_materials(), Lighting::STUDIO)
}


/// The demo, measured with the bundled font.
///
/// No fallback: the font is compiled in, so this lays out the same way on
/// every machine and there is no branch where it does not.
pub fn scene(m: &Model, t: f32) -> fairlightui_io::Scene {
    scene_with(m, t, &mut fairlightui_text::bundled::shaper())
}
