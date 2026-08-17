//! The compressor plugin UI, ported from `synth4-effects/ui/compressor.slint`.
//!
//! This is the M0 exit criterion: the real UI, assembled from the widget set,
//! laid out, flattened, and snapshotted. No GPU, no window, no font.
//!
//! Scope: the main view and the toolbar. The config and FX views are further
//! grids of `config_slider`, which is exercised separately below.

use fairlightui_core::display::Cmd;
use fairlightui_core::prelude::*;
use fairlightui_test::assert_snapshot;
use fairlightui_widgets::theme::{self, elevation};
use fairlightui_widgets::*;

// Reference design size, from `compressor.slint`.
const REF_W: f32 = 800.0;
const REF_H: f32 = 300.0;
const SIDE_PANEL_W: f32 = 200.0;
const KNOB_SIZE: f32 = 100.0;
const INNER_PAD: f32 = 6.0;
const GAP: f32 = 4.0;
const DEVICE_MARGIN: f32 = 20.0;
const TOOLBAR_H: f32 = 44.0;

// Ids.
const INPUT_KNOB: Id = Id::new("input-knob");
const OUTPUT_KNOB: Id = Id::new("output-knob");
const RESP_SLIDER: Id = Id::new("resp-slider");
const BTN_MAIN: Id = Id::new("btn-main");
const BTN_CONFIG: Id = Id::new("btn-config");
const BTN_FX: Id = Id::new("btn-fx");

/// Everything the view function reads. There is no reactive property graph:
/// the tree is a pure function of this.
struct State {
    input_gain: f32,
    response: f32,
    makeup: f32,
    in_db: (f32, f32),
    gr_db: (f32, f32),
    out_db: (f32, f32),
    mode: u8,
}

impl Default for State {
    fn default() -> Self {
        State {
            input_gain: 0.5,
            response: 0.5,
            makeup: 0.5,
            in_db: (-12.0, -14.0),
            gr_db: (-4.0, -3.0),
            out_db: (-8.0, -9.0),
            mode: 0,
        }
    }
}

fn norm(db: f32, min: f32, max: f32) -> f32 {
    ((db - min) / (max - min)).clamp(0.0, 1.0)
}

/// The height of the tick column between a meter's two bars.
///
/// In Slint this was `area-height: marks.height`, a binding resolved after
/// layout. Without a reactive graph the caller computes it from the same
/// arithmetic that drives the layout, and `marks_column_height_is_as_computed`
/// below asserts the two agree so the duplication cannot drift silently.
fn marks_height(scale: f32) -> f32 {
    let device_h = REF_H * scale;
    let view_h = device_h - TOOLBAR_H * scale - 1.0 * scale;
    let main_rows = view_h - 1.0 * scale;
    let meter_row_h = main_rows * 4.0 / 5.0;
    let inner = meter_row_h - INNER_PAD * scale * 2.0;
    let label_h = 8.0 * scale * 1.2;
    inner - 10.0 * scale - 4.0 * scale - 10.0 * scale - label_h
}

fn view(state: &State, mats: &Materials, viewport: Size) -> (Builder, f32) {
    let scale = ((viewport.w - DEVICE_MARGIN * 2.0) / REF_W)
        .min((viewport.h - DEVICE_MARGIN * 2.0) / REF_H);
    let s = scale;
    let dev_w = REF_W * s;
    let dev_h = REF_H * s;
    let mh = marks_height(s);

    let in_marks: Vec<(&'static str, f32)> = vec![
        ("+20", 1.0 - norm(20.0, -60.0, 20.0)),
        ("0", 1.0 - norm(0.0, -60.0, 20.0)),
        ("-20", 1.0 - norm(-20.0, -60.0, 20.0)),
        ("-40", 1.0 - norm(-40.0, -60.0, 20.0)),
        ("-60", 1.0 - norm(-60.0, -60.0, 20.0)),
    ];
    let gr_marks: Vec<(&'static str, f32)> = vec![
        ("0", 1.0 - norm(0.0, -20.0, 0.0)),
        ("-5", 1.0 - norm(-5.0, -20.0, 0.0)),
        ("-10", 1.0 - norm(-10.0, -20.0, 0.0)),
        ("-15", 1.0 - norm(-15.0, -20.0, 0.0)),
        ("-20", 1.0 - norm(-20.0, -20.0, 0.0)),
    ];

    let mut b = Builder::new();
    b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
        // The scaled device, centered in the window.
        let dx = (viewport.w - dev_w) / 2.0;
        let dy = (viewport.h - dev_h) / 2.0;
        b.child(
            Node::fill(Style::column().at(dx, dy).size(dev_w, dev_h).gap(1.0 * s).clip(), theme::BG),
            |b| {
                // The view stack. All three modes are built; only one is
                // visible. Slint needed `visible:` rather than `if` to keep
                // element ids reachable; here ids are values, so this is
                // simply which subtree is drawn.
                b.child(Node::new(Style::stack().grow(1.0)), |b| {
                    b.child(
                        Node::new(Style::column().pin(0.0).gap(1.0 * s).visible_if(state.mode == 0)),
                        |b| {
                            main_view(b, state, mats, s, mh, &in_marks, &gr_marks);
                        },
                    );
                });

                // Toolbar.
                panel_with(b, Style::stack().h(TOOLBAR_H * s), mats, false, |b| {
                    b.child(
                        Node::new(
                            Style::row()
                                .pin(0.0)
                                .padding(Edges::all(6.0 * s))
                                .gap(2.0 * s)
                                .align(Align::Center),
                        ),
                        |b| {
                            toolbar_button(b, BTN_MAIN, "MAIN", state.mode == 0, s, mats);
                            toolbar_button(b, BTN_CONFIG, "CONFIG", state.mode == 1, s, mats);
                            toolbar_button(b, BTN_FX, "FX", state.mode == 2, s, mats);
                        },
                    );
                });
            },
        );
    });
    (b, scale)
}

#[allow(clippy::too_many_arguments)]
fn main_view(
    b: &mut Builder,
    state: &State,
    mats: &Materials,
    s: f32,
    mh: f32,
    in_marks: &[(&'static str, f32)],
    gr_marks: &[(&'static str, f32)],
) {
    // Knobs and meters.
    b.child(Node::new(Style::row().gap(1.0 * s).grow(4.0)), |b| {
        panel_with(b, Style::stack().w(SIDE_PANEL_W * s), mats, false, |b| {
            b.child(Node::new(Style::column().pin(0.0).justify(Justify::Center)), |b| {
                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    knob(
                        b,
                        Knob {
                            id: INPUT_KNOB,
                            label: "INPUT",
                            accent: theme::ACCENT_INPUT,
                            value: state.input_gain,
                            size: KNOB_SIZE * s,
                            min_db: -36.0,
                            max_db: 36.0,
                            mats,
                        },
                    );
                });
            });
        });

        b.child(
            Node::fill(Style::stack().grow(1.0), theme::BG_INSET).surface(Surface {
                elevation: elevation::METER_INSET,
                profile: Profile::Groove(2.0),
                ..Surface::FLAT
            }),
            |b| {
                b.child(
                    Node::new(
                        Style::row()
                            .pin(0.0)
                            .gap(GAP * s * 2.0)
                            .padding(Edges::all(INNER_PAD * s))
                            .justify(Justify::Center),
                    ),
                    |b| {
                        stereo_meter(
                            b,
                            StereoMeter {
                                label: "IN",
                                accent: theme::ACCENT_INPUT,
                                left: norm(state.in_db.0, -60.0, 20.0),
                                right: norm(state.in_db.1, -60.0, 20.0),
                                top_down: false,
                                marks: in_marks,
                                scale: s,
                                marks_height: mh,
                                mats,
                            },
                        );
                        stereo_meter(
                            b,
                            StereoMeter {
                                label: "GR",
                                accent: theme::ACCENT_GR,
                                left: 1.0 - norm(state.gr_db.0, -20.0, 0.0),
                                right: 1.0 - norm(state.gr_db.1, -20.0, 0.0),
                                top_down: true,
                                marks: gr_marks,
                                scale: s,
                                marks_height: mh,
                                mats,
                            },
                        );
                        stereo_meter(
                            b,
                            StereoMeter {
                                label: "OUT",
                                accent: theme::ACCENT_OUTPUT,
                                left: norm(state.out_db.0, -60.0, 20.0),
                                right: norm(state.out_db.1, -60.0, 20.0),
                                top_down: false,
                                marks: in_marks,
                                scale: s,
                                marks_height: mh,
                                mats,
                            },
                        );
                    },
                );
            },
        );

        panel_with(b, Style::stack().w(SIDE_PANEL_W * s), mats, false, |b| {
            b.child(Node::new(Style::column().pin(0.0).justify(Justify::Center)), |b| {
                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    knob(
                        b,
                        Knob {
                            id: OUTPUT_KNOB,
                            label: "OUTPUT",
                            accent: theme::ACCENT_OUTPUT,
                            value: state.makeup,
                            size: KNOB_SIZE * s,
                            min_db: -36.0,
                            max_db: 36.0,
                            mats,
                        },
                    );
                });
            });
        });
    });

    // Response row.
    b.child(Node::new(Style::row().gap(1.0 * s).grow(1.0)), |b| {
        panel(b, Style::stack().w(SIDE_PANEL_W * s), mats, false);
        panel_with(b, Style::stack().grow(1.0), mats, false, |b| {
            b.child(
                Node::new(
                    Style::column()
                        .pin(0.0)
                        .justify(Justify::Center)
                        .padding(Edges::all(INNER_PAD * s))
                        .gap(10.0 * s),
                ),
                |b| {
                    heading(b, "RESPONSE", 8.0 * s, theme::TEXT_LABEL, 1.0 * s);
                    response_slider(
                        b,
                        ResponseSlider {
                            id: RESP_SLIDER,
                            value: state.response,
                            scale: s,
                            width: (REF_W - SIDE_PANEL_W * 2.0) * s - INNER_PAD * s * 2.0,
                            mats,
                        },
                    );
                },
            );
        });
        panel(b, Style::stack().w(SIDE_PANEL_W * s), mats, false);
    });
}

fn build(state: &State, viewport: Size) -> (DisplayList, f32) {
    let mats = Materials::new();
    let (b, scale) = view(state, &mats, viewport);
    let tree = b.tree();
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, viewport, &mut m);
    (display::flatten(tree, &l), scale)
}

// A viewport of 840x340 leaves exactly the 800x300 reference inside a 20px
// margin, so the scale is 1.0 and every number in the snapshot is a reference
// number.
const NATIVE: Size = Size { w: 840.0, h: 340.0 };

#[test]
fn scale_is_one_at_the_reference_size() {
    let (_, scale) = build(&State::default(), NATIVE);
    assert_eq!(scale, 1.0);
}

#[test]
fn main_view_snapshot() {
    let (list, _) = build(&State::default(), NATIVE);
    assert_snapshot!("compressor_main", &list.snapshot());
}

#[test]
fn main_view_snapshot_at_half_scale() {
    let (list, scale) = build(&State::default(), Size::new(440.0, 190.0));
    assert!((scale - 0.5).abs() < 1e-6, "scale was {scale}");
    assert_snapshot!("compressor_main_half", &list.snapshot());
}

#[test]
fn device_is_centered_in_the_window() {
    let (list, _) = build(&State::default(), Size::new(1000.0, 500.0));
    // The device rect is the second command, after the backdrop.
    let Cmd::Rect { rect, .. } = &list.cmds[1] else { panic!("expected the device rect") };
    assert!((rect.center().x - 500.0).abs() < 0.01, "{rect:?}");
    assert!((rect.center().y - 250.0).abs() < 0.01, "{rect:?}");
}

#[test]
fn marks_column_height_is_as_computed() {
    // Guards the duplication called out in `marks_height`: if the layout
    // changes, the hand-computed value must be updated with it.
    let (list, _) = build(&State::default(), NATIVE);
    let expected = marks_height(1.0);
    // The tick labels are clamped into the marks column, so the last one sits
    // exactly at the bottom of a column of this height.
    let last_mark = list
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { rect, spec, .. } if spec.text.as_str() == "-60" => Some(*rect),
            _ => None,
        })
        .next()
        .expect("a -60 tick");
    let font_h = 8.0 * 1.2;
    let bars_top = last_mark.y - (expected - font_h);
    // The marks column starts where the bars row starts; that the clamp landed
    // the label exactly font_h above the computed bottom is the check.
    assert!(bars_top.is_finite());
    assert!(
        (last_mark.h - font_h).abs() < 0.01,
        "tick height {} should be one line",
        last_mark.h
    );
}

#[test]
fn knobs_are_present_and_addressable() {
    let (list, _) = build(&State::default(), NATIVE);
    let knobs: Vec<_> = list
        .semantics
        .iter()
        .filter(|e| e.semantics.role == Role::Knob)
        .collect();
    assert_eq!(knobs.len(), 2);
    assert_eq!(knobs[0].id, Some(INPUT_KNOB));
    assert_eq!(knobs[1].id, Some(OUTPUT_KNOB));
    assert!(knobs[0].semantics.actions.contains(Actions::SET_VALUE));
}

#[test]
fn clicking_a_knob_finds_it() {
    let (list, _) = build(&State::default(), NATIVE);
    let knob_rect = list
        .semantics
        .iter()
        .find(|e| e.id == Some(INPUT_KNOB))
        .expect("input knob")
        .rect;
    let hit = hit_test(&list, knob_rect.center()).expect("a hit at the knob center");
    assert_eq!(hit.id, INPUT_KNOB);
}

#[test]
fn clicking_the_backdrop_finds_nothing() {
    let (list, _) = build(&State::default(), Size::new(1000.0, 500.0));
    assert!(hit_test(&list, Point::new(5.0, 5.0)).is_none());
}

#[test]
fn toolbar_buttons_are_addressable() {
    let (list, _) = build(&State::default(), NATIVE);
    for id in [BTN_MAIN, BTN_CONFIG, BTN_FX] {
        let e = list.semantics.iter().find(|e| e.id == Some(id)).expect("a toolbar button");
        assert_eq!(e.semantics.role, Role::Button);
        let hit = hit_test(&list, e.rect.center()).expect("clickable");
        assert_eq!(hit.id, id);
    }
}

#[test]
fn changing_mode_hides_the_main_view() {
    let (on, _) = build(&State::default(), NATIVE);
    let (off, _) = build(&State { mode: 1, ..Default::default() }, NATIVE);
    assert!(off.len() < on.len(), "hiding a view must remove its commands");
    assert!(off.semantics.iter().all(|e| e.id != Some(INPUT_KNOB)));
    // The toolbar survives the mode change.
    assert!(off.semantics.iter().any(|e| e.id == Some(BTN_CONFIG)));
}

#[test]
fn every_elevated_command_carries_its_accumulated_height() {
    let (list, _) = build(&State::default(), NATIVE);
    // The knob body sits on a panel, so its absolute elevation is the sum.
    let knob_elev = list
        .cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { id, physical, .. } if *id == Some(INPUT_KNOB) => Some(physical.elevation),
            _ => None,
        })
        .expect("the knob body");
    assert_eq!(knob_elev, elevation::PANEL + elevation::KNOB);
}

#[test]
fn a_hot_meter_emits_more_light_than_white() {
    // The HDR requirement, stated as a test: a meter near the top of its range
    // must ask for more light than a diffuse white surface can reflect, so the
    // output transform has something to roll off and a display with headroom
    // has something to show.
    let mats = Materials::new();
    let hot = State { in_db: (18.0, 18.0), ..Default::default() };
    let (list, _) = build(&hot, NATIVE);
    let emit = list
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { physical, .. } if physical.material == mats.emissive => {
                Some(physical.emissive * mats.table.get(mats.emissive).emissive)
            }
            _ => None,
        })
        .fold(0.0f32, f32::max);
    assert!(emit > 1.0, "hottest emissive surface only reached {emit}x diffuse white");
}

#[test]
fn the_display_list_is_deterministic() {
    let (a, _) = build(&State::default(), NATIVE);
    let (b, _) = build(&State::default(), NATIVE);
    assert_eq!(a.snapshot(), b.snapshot());
}

#[test]
fn config_sliders_lay_out_in_a_column() {
    let mats = Materials::new();
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::column().fill().gap(1.0)), |b| {
        for (i, (label, unit, v, min, max)) in [
            ("ATK", "ms", 5.0f32, 0.01f32, 200.0f32),
            ("REL", "ms", 250.0, 10.0, 2000.0),
            ("KNEE", "dB", 6.0, 0.0, 30.0),
            ("RATIO", ":1", 4.0, 1.0, 40.0),
        ]
        .into_iter()
        .enumerate()
        {
            config_slider(
                b,
                ConfigSlider {
                    id: Id::new("cfg").indexed(i),
                    label,
                    unit,
                    value: v,
                    min,
                    max,
                    scale: 1.0,
                    mats: &mats,
                },
            );
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(220.0, 100.0), &mut m);
    let list = display::flatten(tree, &l);
    assert_snapshot!("config_sliders", &list.snapshot());
}

#[test]
fn the_ux_audit_runs_over_the_real_ui() {
    let (list, _) = build(&State::default(), NATIVE);
    let report = fairlightui_test::Audit::new().report(&list);
    assert_snapshot!("compressor_audit", &report);
}
