//! Every capability the toolkit has, on four pages, in one window.
//!
//!     cargo run --release -p fairlightui-view --example showcase
//!     cargo run --release -p fairlightui-view --example showcase -- --zoom 2
//!     cargo run --release -p fairlightui-view --example showcase -- --png /tmp/s.png
//!
//! Written to be *read* as much as run: each page is one function, and each
//! group inside it is the smallest thing that demonstrates one feature. Where a
//! feature has a non-obvious rule, the group is arranged so the rule is visible
//! rather than described -- an elided cell next to one that overflows, a dimmed
//! row next to the same row undimmed, a column series next to the same data as
//! a stroked path.
//!
//! The window opens on the first page and the tabs switch between them.
//! `SHOWCASE_PAGE=2` picks the starting page and `SHOWCASE_LAYERS=101010` the
//! shading switches, which is what makes `--png` able to capture any state of
//! it without a display.
//!
//! The SHADING row switches each layer of the chain off on its own. Every one
//! is a field of the rig rather than something this demo invented, so it is a
//! control surface for the renderer rather than a set of hooks put in for a
//! screenshot.
//!
//! Note what happens with **all six off**: the frame goes dark rather than
//! flat, because with no key and no ambient there is no light to return and
//! only the things that make their own are left. The row goes dark with it --
//! hit-testing reads the semantics plane and does not care how lit a control
//! is, so the buttons still work, but they cannot be seen. That is a fair
//! picture of the thing being demonstrated rather than a bug to design around.
//!
//! `demo.rs` remains the compressor; this is the reference sheet.

use std::sync::Arc;

use fairlightui_core::prelude::*;
use fairlightui_core::node::Paint;
use fairlightui_core::text::TextMeasure;
use fairlightui_io::Scene;
use fairlightui_widgets::{theme, Build, ConfigSlider, Knob, StereoMeter};

const W: f32 = 900.0;
const H: f32 = 560.0;
const PAGES: [&str; 4] = ["SHAPES", "SURFACE", "LAYOUT", "CONTROLS"];

/// The layers of the shading chain, each switchable on its own.
///
/// Every one of them is a field of the rig rather than something this demo
/// invented, so the row is a control surface for the renderer and not a set of
/// hooks put in for a screenshot. Turning them all off leaves flat paint --
/// which is what a UI toolkit without any of this draws, and the shortest
/// argument for the rest of the toolkit.
const LAYERS: [(&str, &str); 6] = [
    ("KEY", "the directional light"),
    ("AMB", "the fill that stops a face going black"),
    ("SPEC", "the sheen every dielectric has"),
    ("RELIEF", "normals from the elevation field"),
    ("AO", "occlusion in the creases"),
    ("BLOOM", "glow past diffuse white"),
];

struct Showcase {
    page: usize,
    /// One flag per entry in [`LAYERS`], all on to begin with.
    layers: [bool; LAYERS.len()],
    /// One knob and four sliders, so the interaction half is real rather than
    /// painted: dragging any of them changes what the next frame draws.
    gain: f32,
    sliders: [f32; 4],
    detent: f32,
}

impl Default for Showcase {
    fn default() -> Self {
        let page = std::env::var("SHOWCASE_PAGE")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|p| *p < PAGES.len())
            .unwrap_or(0);
        // One character per switch, so a state can be captured without a
        // display: `SHOWCASE_LAYERS=100000` is the key light and nothing else.
        let mut layers = [true; LAYERS.len()];
        if let Ok(mask) = std::env::var("SHOWCASE_LAYERS") {
            for (flag, c) in layers.iter_mut().zip(mask.chars()) {
                *flag = c != '0';
            }
        }
        Showcase {
            page,
            layers,
            gain: 0.5,
            sliders: [0.3, 0.55, 0.7, 0.45],
            detent: 0.5,
        }
    }
}

fn page_id(i: usize) -> Id {
    Id::new("page").indexed(i)
}

fn slider_id(i: usize) -> Id {
    Id::new("slider").indexed(i)
}

fn layer_id(i: usize) -> Id {
    Id::new("layer").indexed(i)
}

/// Materials the theme has no reason to carry, so that the grain row can show
/// a whole axis rather than the one point on it the theme needs.
///
/// A table is just a `Vec`, so a demo extends it by pushing. Ids continue from
/// where `standard_materials` stopped, and nothing has to be reserved for them:
/// the renderer resolves an id to its numbers when it builds instances, so what
/// a material is worth no longer depends on where it sits.
mod demo_material {
    use fairlightui_core::material::{Grain, Material, MaterialId, MaterialTable};
    use fairlightui_core::text::Str;
    use fairlightui_widgets::theme;

    /// Brushed lightly, to show that the grain is a range and not a switch.
    pub const GRAIN_WEAK: MaterialId = MaterialId(13);
    /// The same brushing at full strength.
    ///
    /// Both of these run up the screen rather than across it, which is the
    /// quarter turn from `theme::material::BRUSHED_METAL`. With the key
    /// overhead a dome's highlight is already a band across the top, so a grain
    /// that runs the same way lengthens something the eye has nothing to
    /// compare against; one at right angles pulls it down the face instead.
    pub const GRAIN_STRONG: MaterialId = MaterialId(14);

    pub fn table() -> MaterialTable {
        let mut t = theme::standard_materials();
        let weak = Material {
            name: Str::Static("grain_weak"),
            roughness: 0.3,
            metallic: 1.0,
            specular: 0.5,
            anisotropy: 0.45,
            grain: Grain::Linear(std::f32::consts::FRAC_PI_2),
        };
        let strong = Material {
            name: Str::Static("grain_strong"),
            anisotropy: 0.85,
            ..weak.clone()
        };
        assert_eq!(t.push(weak), GRAIN_WEAK);
        assert_eq!(t.push(strong), GRAIN_STRONG);
        t
    }
}

impl Showcase {
    /// The rig with the switched-off layers zeroed.
    ///
    /// Zero rather than a separate flag, because every one of these is already
    /// a magnitude: there is nothing to add to the renderer to make them
    /// switchable, which is the point.
    fn rig(&self) -> Lighting {
        let on = |i: usize, v: f32| if self.layers[i] { v } else { 0.0 };
        let base = Lighting::STUDIO;
        Lighting {
            key_intensity: on(0, base.key_intensity),
            ambient: on(1, base.ambient),
            specular: on(2, base.specular),
            relief: on(3, base.relief),
            ao_strength: on(4, base.ao_strength),
            bloom_strength: on(5, base.bloom_strength),
            ..base
        }
    }
}

impl fairlightui_view::App for Showcase {
    fn title(&self) -> &str {
        "fairlightui — showcase"
    }

    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
            b.child(Node::new(Style::column().pin(12.0).gap(10.0)), |b| {
                tab_bar(b, self.page);
                layer_bar(b, &self.layers);
                b.child(Node::new(Style::stack().grow(1.0)), |b| match self.page {
                    0 => shapes(b, t),
                    1 => surface(b, t),
                    2 => layout_page(b),
                    _ => controls(b, self, t),
                });
                footer(b);
            });
        });
        let l = layout::solve(tree, Size::new(W, H), metrics);
        Scene::new(display::flatten(tree, &l), demo_material::table(), self.rig())
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Activate { id } => {
                if let Some(i) = (0..PAGES.len()).find(|i| page_id(*i) == id) {
                    self.page = i;
                } else if let Some(i) = (0..LAYERS.len()).find(|i| layer_id(*i) == id) {
                    self.layers[i] = !self.layers[i];
                }
            }
            Action::SetValue { id, normalized } => {
                if id == Id::new("gain") {
                    self.gain = normalized;
                } else if id == Id::new("detent") {
                    self.detent = normalized;
                } else if let Some(i) = (0..4).find(|i| slider_id(*i) == id) {
                    self.sliders[i] = normalized;
                }
            }
            _ => {}
        }
    }
}

// --- chrome ----------------------------------------------------------------

fn tab_bar(b: Build<'_>, page: usize) {
    fairlightui_widgets::panel_with(b, Style::stack().h(34.0), false, |b| {
        b.child(
            Node::new(Style::row().pin(5.0).gap(5.0).align(Align::Stretch)),
            |b| {
                for (i, name) in PAGES.iter().enumerate() {
                    fairlightui_widgets::toolbar_button(b, page_id(i), *name, i == page, 1.0);
                }
            },
        );
    });
}

/// One button per shading layer, plus what is left when they are all off.
fn layer_bar(b: Build<'_>, layers: &[bool; LAYERS.len()]) {
    fairlightui_widgets::panel_with(b, Style::stack().h(30.0), false, |b| {
        b.child(Node::new(Style::row().pin(5.0).gap(5.0).align(Align::Center)), |b| {
            b.leaf(Node::text(
                Style::stack().w(52.0),
                TextSpec {
                    text: "SHADING".into(),
                    font: theme::label_font(7.0).weight(700).tracking(0.8),
                    valign: TextValign::Center,
                    ..Default::default()
                },
                theme::TEXT_LABEL,
            ));
            for (i, (name, _)) in LAYERS.iter().enumerate() {
                toggle(b, layer_id(i), name, layers[i]);
            }
            b.leaf(Node::new(Style::stack().grow(1.0)));
            // Says what is missing, using the descriptions the table already
            // carries. All off is not "flat paint" -- with no key and no
            // ambient there is no light at all, and what is left is only the
            // things that make their own.
            let off: Vec<usize> = (0..LAYERS.len()).filter(|i| !layers[*i]).collect();
            let caption: Str = match off.as_slice() {
                [] => "switch a layer off to see what it was doing".into(),
                [i] => format!("without {}", LAYERS[*i].1).into(),
                _ if off.len() == LAYERS.len() => {
                    "no light at all; only what makes its own".into()
                }
                _ => format!("{} layers off", off.len()).into(),
            };
            b.leaf(Node::text(
                Style::stack().w(280.0),
                TextSpec {
                    text: caption,
                    font: theme::label_font(7.0),
                    align: TextAlign::Right,
                    valign: TextValign::Center,
                    ..Default::default()
                },
                theme::TEXT_LABEL,
            ));
        });
    });
}

/// A quieter `toolbar_button`.
///
/// Six lit accents in a row is a lot of glare from something that is chrome
/// rather than content -- with bloom on they wash the top of the frame, and the
/// eye reads them as the subject. An indicator says "this is happening"; these
/// say "this is switched on", which wants far less light.
fn toggle(b: Build<'_>, id: Id, text: &'static str, on: bool) {
    let face: Finish = if on {
        theme::indicator(theme::ACCENT_INPUT.at(0.55))
    } else {
        theme::reflective(theme::BG_INSET, theme::material::PLASTIC)
    };
    let surf = Relief { elevation: 1.0, profile: Profile::Bevel(1.5), ..Relief::FLAT };
    b.child(
        Node::rounded(Style::stack().size(58.0, 20.0), face, 3.0)
            .id(id)
            .relief(surf)
            .semantics(Semantics::new(Role::Button).label(text).actions(Actions::ACTIVATE)),
        |b| {
            b.leaf(Node::text(
                Style::inset_fill(0.0),
                TextSpec {
                    text: text.into(),
                    font: theme::label_font(7.0).weight(700).tracking(0.5),
                    align: TextAlign::Center,
                    valign: TextValign::Center,
                    ..Default::default()
                },
                if on { theme::TEXT_ON_LIT } else { theme::TEXT_LABEL },
            ));
        },
    );
}

fn footer(b: Build<'_>) {
    b.child(Node::new(Style::row().h(16.0).gap(8.0).align(Align::Center)), |b| {
        label(b, "drag a knob or slider, click a tab, wheel over a control", 8.0);
    });
}

// --- shared helpers --------------------------------------------------------

fn label(b: Build<'_>, text: &'static str, size: f32) {
    b.leaf(Node::text(
        Style::stack(),
        TextSpec {
            text: text.into(),
            font: theme::label_font(size),
            valign: TextValign::Center,
            ..Default::default()
        },
        theme::TEXT_LABEL,
    ));
}

/// A titled cell. Every group on every page is one of these, so the pages read
/// as a grid of claims rather than as a picture.
fn cell(b: Build<'_>, title: &'static str, w: f32, body: impl FnOnce(Build<'_>)) {
    b.child(Node::new(Style::column().w(w).gap(6.0)), |b| {
        b.leaf(Node::text(
            Style::stack().h(10.0),
            TextSpec {
                text: title.into(),
                font: theme::label_font(7.0).weight(700).tracking(0.8),
                ..Default::default()
            },
            theme::TEXT_LABEL,
        ));
        fairlightui_widgets::panel_with(b, Style::stack().grow(1.0), true, |b| {
            b.child(Node::new(Style::column().pin(8.0).gap(6.0)), body);
        });
    });
}

/// The same, but taking the leftover width rather than a fixed one.
fn cell_flex(b: Build<'_>, title: &'static str, body: impl FnOnce(Build<'_>)) {
    b.child(Node::new(Style::column().grow(1.0).gap(6.0)), |b| {
        b.leaf(Node::text(
            Style::stack().h(10.0),
            TextSpec {
                text: title.into(),
                font: theme::label_font(7.0).weight(700).tracking(0.8),
                ..Default::default()
            },
            theme::TEXT_LABEL,
        ));
        fairlightui_widgets::panel_with(b, Style::stack().grow(1.0), true, |b| {
            b.child(Node::new(Style::column().pin(8.0).gap(6.0)), body);
        });
    });
}

fn row(b: Build<'_>, gap: f32, body: impl FnOnce(Build<'_>)) {
    b.child(Node::new(Style::row().gap(gap).align(Align::Center)), body);
}

/// A deterministic stand-in for a signal, used by both the column series and
/// the stroked path so the two can be compared on the same data.
fn sample(i: usize, n: usize, t: f32) -> f32 {
    let x = i as f32 / n as f32;
    let env = (x * std::f32::consts::PI).sin();
    let a = (x * 220.0 + t).sin() * 0.6 + (x * 37.0 - t * 0.5).sin() * 0.4;
    0.5 + a * env * 0.45
}

// --- page 1: shapes --------------------------------------------------------

fn shapes(b: Build<'_>, t: f32) {
    b.child(Node::new(Style::column().pin(0.0).gap(10.0)), |b| {
        b.child(Node::new(Style::row().gap(10.0).h(150.0)), |b| {
            cell(b, "RECTANGLES", 200.0, |b| {
                row(b, 8.0, |b| {
                    // Raised, because a panel-coloured shape on a panel is
                    // invisible until something lights its edges -- which is
                    // the argument for the whole toolkit, so it may as well be
                    // the first thing on the page.
                    let lift = Relief::raised(3.0).with_profile(Profile::Bevel(2.0));
                    b.leaf(
                        Node::fill(Style::stack().size(40.0, 40.0), theme::BG_PANEL)
                            .relief(lift),
                    );
                    b.leaf(
                        Node::rounded(Style::stack().size(40.0, 40.0), theme::BG_PANEL, 8.0)
                            .relief(lift),
                    );
                    b.leaf(
                        Node::rounded(
                            Style::stack().size(40.0, 40.0),
                            theme::reflective(theme::KNOB_SURFACE, theme::material::ANODISED),
                            20.0,
                        )
                        .relief(Relief::dome(4.0)),
                    );
                });
                label(b, "square, rounded, circle", 7.0);
                row(b, 8.0, |b| {
                    // Per-corner radii and a border, which `Node::rounded` does
                    // not reach: the paint is built directly.
                    let mut n = Node::rounded(Style::stack().size(88.0, 26.0), theme::BG, 0.0);
                    if let Paint::Fill { radius, .. } = &mut n.paint {
                        *radius = Corners { tl: 12.0, tr: 2.0, br: 12.0, bl: 2.0 };
                    }
                    b.leaf(n.border(1.0, theme::TEXT_LABEL));
                });
                label(b, "per-corner radii, border", 7.0);
            });

            cell(b, "GRADIENT", 150.0, |b| {
                for angle in [180.0f32, 90.0] {
                    b.leaf(Node::fill(
                        Style::stack().size(120.0, 30.0),
                        Brush::Linear {
                            angle_deg: angle,
                            from: theme::TEXT_LABEL.color(),
                            to: theme::BG_INSET.color(),
                        },
                    ));
                }
                label(b, "two stops; rims are computed, not painted", 7.0);
            });

            cell(b, "TEXT", 200.0, |b| {
                b.leaf(Node::text(
                    Style::stack(),
                    TextSpec {
                        text: "Weights 400 / 700".into(),
                        font: theme::label_font(11.0),
                        ..Default::default()
                    },
                    theme::TEXT_LABEL,
                ));
                b.leaf(Node::text(
                    Style::stack(),
                    TextSpec {
                        text: "TRACKED CAPS".into(),
                        font: theme::label_font(9.0).weight(700).tracking(2.0),
                        ..Default::default()
                    },
                    theme::TEXT_LABEL,
                ));
                // The elision rule: a cell that may elide must also be allowed
                // to shrink, or it simply demands its full width.
                b.child(Node::new(Style::row().gap(4.0)), |b| {
                    b.leaf(Node::text(
                        Style::stack().grow(1.0).shrink(1.0),
                        TextSpec {
                            text: "BD_808_Punchy_Long.wav".into(),
                            font: theme::label_font(8.0),
                            overflow: Overflow::Elide,
                            ..Default::default()
                        },
                        theme::TEXT_LABEL,
                    ));
                    b.leaf(Node::text(
                        Style::stack().w(34.0),
                        TextSpec {
                            text: "156K".into(),
                            font: theme::label_font(8.0),
                            align: TextAlign::Right,
                            ..Default::default()
                        },
                        theme::TEXT_LABEL,
                    ));
                });
                label(b, "elided against a fixed column", 7.0);
            });

            cell(b, "PATHS", 260.0, |b| {
                row(b, 10.0, |b| {
                    // Stroked, filled, and both on one path.
                    let tri: Arc<[PathCmd]> = Arc::from(
                        [
                            PathCmd::MoveTo(0.5, 0.05),
                            PathCmd::LineTo(0.95, 0.9),
                            PathCmd::LineTo(0.05, 0.9),
                            PathCmd::Close,
                        ]
                        .as_slice(),
                    );
                    b.leaf(Node::path(
                        Style::stack().size(50.0, 50.0),
                        tri.clone(),
                        Stroke::new(theme::TEXT_LABEL.color(), 2.0).cap(LineCap::Round),
                    ));
                    b.leaf(Node::filled_path(
                        Style::stack().size(50.0, 50.0),
                        tri.clone(),
                        theme::KNOB_SURFACE,
                    ));
                    b.leaf(
                        Node::filled_path(Style::stack().size(50.0, 50.0), tri, theme::KNOB_SURFACE)
                            .stroked(Stroke::new(theme::lens(theme::ACCENT_OUTPUT), 1.5)),
                    );
                    // A curve, to show flattening happens after the fit.
                    b.leaf(Node::path(
                        Style::stack().size(80.0, 50.0),
                        [
                            PathCmd::MoveTo(0.02, 0.85),
                            PathCmd::CubicTo(0.35, 0.85, 0.3, 0.1, 0.6, 0.15),
                            PathCmd::CubicTo(0.85, 0.2, 0.8, 0.8, 0.98, 0.6),
                        ]
                        .as_slice(),
                        Stroke::new(theme::ACCENT_INPUT.chroma, 2.0).cap(LineCap::Round),
                    ));
                });
                label(b, "stroke, fill, both, and a cubic", 7.0);
            });
        });

        b.child(Node::new(Style::row().gap(10.0).grow(1.0)), |b| {
            cell(b, "COLUMN SERIES — 2048 SAMPLES, ONE COMMAND", 520.0, |b| {
                let n = 2048;
                let values: Vec<Column> = (0..n)
                    .map(|i| {
                        let a = sample(i, n, t);
                        Column::new(a.min(1.0 - a), a.max(1.0 - a))
                    })
                    .collect();
                b.leaf(
                    // A series is not its own primitive by the time it reaches
                    // the GPU: it expands into one rect instance per column,
                    // each carrying this surface. So it emits and blooms
                    // exactly as a rect does, which
                    // `a_column_series_emits_and_blooms_like_a_rect` pins.
                    Node::columns(
                        Style::stack().grow(1.0),
                        values,
                        theme::indicator(theme::ACCENT_INPUT.at(1.8)),
                    ),
                );
                label(b, "the engine picks the count from the width it is given", 7.0);
            });

            cell(b, "THE SAME DATA AS A PATH", 300.0, |b| {
                let n = 256;
                let mut cmds = Vec::with_capacity(n);
                cmds.push(PathCmd::MoveTo(0.0, sample(0, n, t)));
                for i in 1..n {
                    cmds.push(PathCmd::LineTo(i as f32 / (n - 1) as f32, sample(i, n, t)));
                }
                // A stroke is a surface like any other: emission goes to the
                // channel a rect's does, and bloom reads the lit result, which
                // has no idea what drew it.
                //
                // 2.5 where the column series next door needs only 1.8 for a
                // matching halo, and the difference is the mip chain rather
                // than taste. Bloom halves the frame five or six times and a
                // 1.5px stroke is gone after two, so almost none of its light
                // survives to the tight levels and the glow has to come from
                // the broad ones. At 1.2 this lifted the panel 12px away by
                // nothing measurable at all. Past about 4 it stops being a glow
                // and becomes a wash.
                //
                // The two halos are the same size and a different *shape*, and
                // that is the same fact seen twice: measured 8px and 48px above
                // each waveform the series falls off 108 to 65 while the stroke
                // barely falls at all, 91 to 75. A comb of bulk still has light
                // in the tight levels to make a halo that hugs it; a hairline
                // has only the broad ones, so what it gets is closer to a wash
                // that happens to be centred on the line.
                //
                // The extra costs no brightness on an SDR panel: emission above
                // 1.3 is refused as intensity and spent on area instead, which
                // is the whole point of bloom here. Same line, wider halo.
                b.leaf(
                    Node::path(
                        Style::stack().grow(1.0),
                        Arc::from(cmds),
                        // The line is its own surface, so its window and its
                        // light are one value on the stroke rather than a
                        // colour here and an emission on the node.
                        Stroke::new(theme::indicator(theme::ACCENT_OUTPUT.at(2.5)), 1.5),
                    ),
                );
                label(b, "right for a curve, wrong for a waveform", 7.0);
            });
        });
    });
}

// --- page 2: surface -------------------------------------------------------

fn surface(b: Build<'_>, t: f32) {
    let pulse = 0.5 + 0.5 * (t * 1.6).sin();
    b.child(Node::new(Style::column().pin(0.0).gap(10.0)), |b| {
        b.child(Node::new(Style::row().gap(10.0).h(190.0)), |b| {
            cell(b, "PROFILE", 300.0, |b| {
                row(b, 8.0, |b| {
                    // The fourth and fifth are the same profile at opposite
                    // signs, because that is what decides whether a thing reads
                    // as raised or sunk: a bevel's ramp rises inward when the
                    // elevation is positive and falls inward when it is
                    // negative, and the eye reads a lit top edge as a recess.
                    let shapes: [(Profile, f32); 5] = [
                        (Profile::Flat, 3.0),
                        (Profile::Dome(None), 6.0),
                        (Profile::Bevel(4.0), 4.0),
                        (Profile::Bevel(4.0), -4.0),
                        (Profile::Groove(2.0), -1.0),
                    ];
                    for (profile, elevation) in shapes {
                        let radius = if profile == Profile::Dome(None) { 22.0 } else { 5.0 };
                        b.leaf(
                            Node::rounded(
                                Style::stack().size(44.0, 44.0),
                                theme::reflective(theme::KNOB_SURFACE, theme::material::ANODISED),
                                radius,
                            )
                            .relief(Relief { elevation, profile, ..Relief::FLAT }),
                        );
                    }
                });
                label(b, "flat, dome, bevel up, bevel down, groove", 7.0);
            });

            cell(b, "MATERIAL", 320.0, |b| {
                // Two rows, because the interesting axis is not the same in
                // both. A dielectric's colour is its diffuse albedo, so it is
                // half the appearance and drawing every one at the same grey
                // hides most of what a material does. A metal's colour *is* its
                // specular reflectance, so the metals differ by colour and the
                // material only says how polished each is.
                let dielectrics = [
                    (theme::material::RUBBER, 0x2f2f31u32),
                    (theme::material::PLASTIC, 0x4a5568),
                    (theme::material::ANODISED, 0x6b6b6b),
                    (theme::material::GLOSS_LACQUER, 0x8a3f3a),
                    (theme::material::GLASS, 0x2b3a3f),
                ];
                row(b, 6.0, |b| {
                    for (m, hex) in dielectrics {
                        b.leaf(
                            Node::rounded(
                                Style::stack().size(36.0, 36.0),
                                theme::reflective(Color::hex(hex), m),
                                18.0,
                            )
                            .relief(Relief::dome(4.0)),
                        );
                    }
                });
                label(b, "rubber, plastic, anodised, lacquer, glass", 7.0);
                let metals = [
                    (theme::material::CAST_METAL, theme::BARE_METAL),
                    (theme::material::BARE_ALUMINIUM, theme::BARE_METAL),
                    (theme::material::POLISHED_METAL, theme::STEEL_METAL),
                    (theme::material::POLISHED_METAL, theme::GOLD_METAL),
                    (theme::material::POLISHED_METAL, theme::COPPER_METAL),
                ];
                row(b, 6.0, |b| {
                    for (m, colour) in metals {
                        b.leaf(
                            Node::rounded(
                                Style::stack().size(36.0, 36.0),
                                theme::reflective(colour, m),
                                18.0,
                            )
                            .relief(Relief::dome(4.0)),
                        );
                    }
                });
                label(b, "cast, bare, polished steel, gold, copper", 7.0);

                // The grain. Every swatch here is the same metal at the same
                // roughness, so the only thing that differs is how the lobe is
                // spent: `anisotropy` trades width across the grain for width
                // along it, which turns the round highlight into a streak
                // without making the surface any brighter overall.
                //
                // The last two are the point of carrying a direction at all. A
                // linear grain gives a straight streak that runs the way the
                // brush went; a radial one is resolved per fragment about the
                // shape's centre, so the streak closes into the arc a lathe
                // leaves on a knob cap.
                let grains = [
                    theme::material::BARE_ALUMINIUM,
                    demo_material::GRAIN_WEAK,
                    demo_material::GRAIN_STRONG,
                    theme::material::BRUSHED_METAL,
                    theme::material::TURNED_METAL,
                ];
                row(b, 6.0, |b| {
                    // Chromium rather than the aluminium the row above uses.
                    // A grain moves light around without adding any, so on a
                    // metal bright enough to clip its own highlight the whole
                    // effect happens inside the flat top of the curve.
                    for m in grains {
                        b.leaf(
                            Node::rounded(
                                Style::stack().size(36.0, 36.0),
                                theme::reflective(theme::STEEL_METAL, m),
                                18.0,
                            )
                            .relief(Relief::dome(4.0)),
                        );
                    }
                });
                label(b, "grain: none, weak, strong, at right angles, turned", 7.0);
            });

            cell(b, "EMISSION — HDR", 240.0, |b| {
                // The *named* strengths, which is what an author writes. On an
                // SDR panel the tone curve flattens everything past 1.0, so
                // these three used to arrive as the same swatch and this cell
                // had to be drawn at 0.2/0.5/1/2 to show a ramp at all. Bloom
                // is what gives them back: the light the display refuses to pay
                // as intensity it spends on area, so the alarm has a wider halo
                // than the indicator.
                row(b, 6.0, |b| {
                    for strength in [Emission::DIM, 2.0, Emission::INDICATOR, Emission::ALARM] {
                        b.leaf(
                            // The face is the accent's own hue rather than a
                            // dark window, which is what makes this a swatch
                            // of the light and not of an indicator.
                            Node::rounded(
                                Style::stack().size(38.0, 30.0),
                                theme::emissive(
                                    theme::ACCENT_INPUT.chroma,
                                    theme::ACCENT_INPUT.at(strength),
                                ),
                                4.0,
                            ),
                        );
                    }
                });
                label(b, "dim, 2x, indicator, alarm — 0.5, 2, 6, 12", 7.0);
                // Driven from the clock, which is what a meter fill does.
                b.leaf(
                    Node::rounded(
                        Style::stack().h(14.0),
                        theme::emissive(
                            theme::ACCENT_OUTPUT.chroma,
                            theme::ACCENT_OUTPUT.at(0.3 + pulse * 8.0),
                        ),
                        3.0,
                    ),
                );
                label(b, "driven from the clock; the halo carries the top half", 7.0);
            });
        });

        b.child(Node::new(Style::row().gap(10.0).grow(1.0)), |b| {
            cell(b, "ELEVATION ACCUMULATES", 260.0, |b| {
                // Each box is raised relative to its parent, so the innermost
                // sits at the sum. Occlusion is what makes that legible.
                b.child(
                    Node::rounded(Style::stack().grow(1.0), theme::BG.color(), 4.0)
                        .relief(Relief::raised(2.0).with_profile(Profile::Bevel(3.0))),
                    |b| {
                        b.child(
                            Node::rounded(Style::inset_fill(14.0), theme::BG_PANEL.color(), 4.0)
                                .relief(Relief::raised(3.0).with_profile(Profile::Bevel(3.0))),
                            |b| {
                                b.leaf(
                                    Node::rounded(
                                        Style::inset_fill(14.0),
                                        theme::KNOB_SURFACE.color(),
                                        4.0,
                                    )
                                    .relief(
                                        Relief::raised(4.0).with_profile(Profile::Bevel(3.0)),
                                    ),
                                );
                            },
                        );
                    },
                );
                label(b, "2 + 3 + 4 px, and the shadows each casts", 7.0);
            });

            cell(b, "SUBTREE DIMMING", 300.0, |b| {
                for (i, d) in [1.0f32, 0.55, 0.3].iter().enumerate() {
                    b.child(
                        Node::rounded(Style::stack().h(28.0), theme::BG_PANEL.color(), 4.0)
                            .relief(
                                Relief::raised(1.5)
                                    .with_profile(Profile::Bevel(2.0))
                                    .dimmed(*d),
                            ),
                        |b| {
                            b.child(
                                Node::new(Style::row().pin(5.0).gap(8.0).align(Align::Center)),
                                |b| {
                                    b.leaf(
                                        Node::rounded(
                                            Style::stack().size(18.0, 18.0),
                                            theme::reflective(
                                                theme::KNOB_SURFACE,
                                                theme::material::ANODISED,
                                            ),
                                            9.0,
                                        )
                                        .relief(Relief::dome(3.0)),
                                    );
                                    b.leaf(
                                        Node::rounded(
                                            Style::stack().size(40.0, 10.0),
                                            theme::emissive(
                                                theme::ACCENT_INPUT.chroma,
                                                theme::ACCENT_INPUT,
                                            ),
                                            2.0,
                                        ),
                                    );
                                    label(
                                        b,
                                        ["ACTIVE", "MUTED", "DISABLED"][i],
                                        8.0,
                                    );
                                },
                            );
                        },
                    );
                }
                label(b, "one call dims the row, its knob and its lamp", 7.0);
            });

            cell(b, "OCCLUSION", 260.0, |b| {
                // Steps of increasing height against a flat ground, so the
                // shadow lengthens with what casts it.
                b.child(
                    Node::new(
                        Style::row()
                            .grow(1.0)
                            .gap(16.0)
                            .justify(Justify::Center)
                            .align(Align::Center),
                    ),
                    |b| {
                        for h in [1.0f32, 3.0, 7.0, 12.0] {
                            b.leaf(
                                Node::rounded(
                                    Style::stack().size(38.0, 76.0),
                                    theme::BG_PANEL,
                                    3.0,
                                )
                                .relief(Relief::raised(h)),
                            );
                        }
                    },
                );
                label(b, "shadow length follows the step, and the key", 7.0);
            });
        });
    });
}

// --- page 3: layout --------------------------------------------------------

fn layout_page(b: Build<'_>) {
    // Raised and bevelled, because a panel-coloured block on a panel is
    // invisible until its edges catch the key. The first version of this page
    // was four cells of nothing.
    let lift = Relief::raised(2.5).with_profile(Profile::Bevel(2.0));
    let block = move |b: Build<'_>, w: f32, h: f32| {
        b.leaf(
            Node::rounded(Style::stack().size(w, h), theme::BG_PANEL, 2.0).relief(lift),
        );
    };
    b.child(Node::new(Style::column().pin(0.0).gap(10.0)), |b| {
        b.child(Node::new(Style::row().gap(10.0).h(150.0)), |b| {
            cell(b, "GROW", 200.0, |b| {
                b.child(Node::new(Style::row().gap(4.0).h(24.0)), |b| {
                    b.leaf(Node::rounded(Style::stack().w(30.0), theme::BG, 2.0).relief(lift));
                    b.leaf(Node::rounded(Style::stack().grow(1.0), theme::BG_PANEL, 2.0).relief(lift));
                    b.leaf(Node::rounded(Style::stack().grow(2.0), theme::BG_PANEL, 2.0).relief(lift));
                });
                label(b, "fixed, 1fr, 2fr", 7.0);
            });

            cell(b, "SHRINK", 200.0, |b| {
                // Default is 0, unlike CSS: a control that asks for a size
                // means it. The first box gives way; the second does not.
                b.child(Node::new(Style::row().gap(4.0).h(24.0)), |b| {
                    b.leaf(
                        Node::rounded(Style::stack().w(140.0).shrink(1.0), theme::BG_PANEL, 2.0)
                            .relief(lift),
                    );
                    b.leaf(
                        Node::rounded(Style::stack().w(70.0), theme::BG, 2.0).relief(lift),
                    );
                });
                label(b, "only what offers to shrink does", 7.0);
            });

            cell(b, "WRAP", 200.0, |b| {
                b.child(Node::new(Style::row().wrap().gap(4.0)), |b| {
                    for _ in 0..9 {
                        block(b, 50.0, 18.0);
                    }
                });
                label(b, "a new line rather than an overflow", 7.0);
            });

            cell(b, "ASPECT", 200.0, |b| {
                row(b, 8.0, |b| {
                    b.leaf(
                        Node::rounded(Style::stack().w(46.0).square(), theme::BG_PANEL, 3.0)
                            .relief(lift),
                    );
                    b.leaf(
                        Node::rounded(Style::stack().h(30.0).aspect(2.5), theme::BG_PANEL, 3.0)
                            .relief(lift),
                    );
                });
                label(b, "one dimension given, the other derived", 7.0);
            });
        });

        b.child(Node::new(Style::row().gap(10.0).grow(1.0)), |b| {
            cell(b, "ANCHOR — CENTRED ON A FRACTION, CLAMPED", 260.0, |b| {
                // The tick-column idiom: the engine knows the parent's height
                // and the label's, so the caller declares neither.
                b.child(Node::new(Style::stack().grow(1.0)), |b| {
                    for (text, frac) in
                        [("0", 0.0f32), ("-12", 0.25), ("-24", 0.5), ("-48", 0.8), ("-inf", 1.0)]
                    {
                        let mut st =
                            Style::stack().at(0.0, 0.0).place_y(Anchor::at(frac).clamped());
                        st.width = Dim::Pct(1.0);
                        b.leaf(Node::text(
                            st,
                            TextSpec {
                                text: text.into(),
                                font: theme::label_font(8.0),
                                align: TextAlign::Center,
                                ..Default::default()
                            },
                            theme::TEXT_LABEL,
                        ));
                    }
                });
                label(b, "the ends sit flush, not half outside", 7.0);
            });

            cell(b, "ALIGN AND JUSTIFY", 300.0, |b| {
                for j in [Justify::Start, Justify::Center, Justify::SpaceBetween] {
                    b.child(
                        Node::rounded(Style::stack().h(24.0), theme::BG_BACKDROP, 2.0),
                        |b| {
                            b.child(
                                Node::new(
                                    Style::row()
                                        .pin(3.0)
                                        .gap(4.0)
                                        .justify(j)
                                        .align(Align::Center),
                                ),
                                |b| {
                                    for _ in 0..3 {
                                        block(b, 30.0, 12.0);
                                    }
                                },
                            );
                        },
                    );
                }
                label(b, "start, centre, space-between", 7.0);
            });

            cell(b, "CLIP", 260.0, |b| {
                b.child(
                    Node::rounded(Style::stack().grow(1.0).clip(), theme::BG_BACKDROP, 4.0),
                    |b| {
                        // Deliberately larger than its parent.
                        b.leaf(
                            Node::rounded(
                                Style::stack().at(30.0, 12.0).size(300.0, 40.0),
                                theme::emissive(
                                    theme::ACCENT_OUTPUT.chroma,
                                    theme::ACCENT_OUTPUT.at(1.5),
                                ),
                                6.0,
                            ),
                        );
                    },
                );
                label(b, "clipped to the box, and hit-tested to it too", 7.0);
            });
        });
    });
}

// --- page 4: controls ------------------------------------------------------

fn controls(b: Build<'_>, s: &Showcase, t: f32) {
    let level = |phase: f32| (0.5 + 0.42 * (t * 1.1 + phase).sin()).clamp(0.0, 1.0);
    b.child(Node::new(Style::row().pin(0.0).gap(10.0)), |b| {
        cell(b, "KNOB", 170.0, |b| {
            b.child(Node::new(Style::row().grow(1.0).justify(Justify::Center)), |b| {
                fairlightui_widgets::knob(
                    b,
                    Knob {
                        id: Id::new("gain"),
                        label: "INPUT".into(),
                        accent: theme::indicator(theme::ACCENT_INPUT),
                        value: s.gain,
                        size: 96.0,
                        min_db: -36.0,
                        max_db: 36.0,
                    },
                );
            });
            label(b, "drag, shift for fine, wheel to nudge", 7.0);
        });

        cell(b, "SLIDERS", 250.0, |b| {
            b.child(Node::new(Style::column().grow(1.0).gap(2.0)), |b| {
                for (i, (name, unit, max)) in
                    [("ATK", "ms", 100.0f32), ("REL", "ms", 500.0), ("KNEE", "dB", 24.0), ("RATIO", ":1", 20.0)]
                        .into_iter()
                        .enumerate()
                {
                    fairlightui_widgets::config_slider(
                        b,
                        ConfigSlider {
                            // Normalized, with `min`/`max` only labelling it --
                            // the widget maps the one to the other itself. This
                            // scaled by `max` first, which clamped every slider
                            // to the top of its range and drew four full tracks.
                            id: slider_id(i),
                            label: name.into(),
                            unit: unit.into(),
                            value: s.sliders[i],
                            min: 0.0,
                            max,
                            scale: 1.0,
                        },
                    );
                }
            });
            label(b, "the whole track is the target, not the thumb", 7.0);
        });

        cell(b, "DETENTED", 170.0, |b| {
            b.child(Node::new(Style::column().grow(1.0).justify(Justify::Center)), |b| {
                fairlightui_widgets::response_slider(
                    b,
                    fairlightui_widgets::ResponseSlider {
                        id: Id::new("detent"),
                        value: s.detent,
                        scale: 1.0,
                    },
                );
            });
            label(b, "dots are nodes with ids, not painted marks", 7.0);
        });

        cell_flex(b, "METERS — DRIVEN, NOT PAINTED", |b| {
            b.child(Node::new(Style::row().grow(1.0).gap(4.0)), |b| {
                let marks: Vec<(Str, f32)> =
                    vec![("+20".into(), 0.0), ("-20".into(), 0.5), ("-60".into(), 1.0)];
                for (label_text, accent, phase, top_down) in [
                    ("IN", theme::indicator(theme::ACCENT_INPUT), 0.0, false),
                    ("GR", theme::indicator(theme::ACCENT_GR), 2.1, true),
                    ("OUT", theme::indicator(theme::ACCENT_OUTPUT), 4.2, false),
                ] {
                    fairlightui_widgets::stereo_meter(
                        b,
                        StereoMeter {
                            label: label_text.into(),
                            accent,
                            left: level(phase),
                            right: level(phase + 0.4),
                            top_down,
                            marks: marks.clone(),
                            scale: 1.0,
                        },
                    );
                }
            });
        });
    });
}

fn main() {
    fairlightui_view::run(Showcase::default())
}
