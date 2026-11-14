//! The components in `uilib/`, each held to the Rust widget it stands in for.
//!
//! A component replaces a widget only once it draws what the widget draws, so
//! each test here builds both and compares their display lists command for
//! command. See `botdocs/proposal-components.md`.

use fairlightui_core::build::Builder;
use fairlightui_core::display::{self, DisplayList};
use fairlightui_core::geom::Size;
use fairlightui_core::layout;
use fairlightui_core::node::{Id, Node, Style};
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Value};

fn open(name: &str) -> Document {
    let path = format!("{}/../../uilib/{name}", env!("CARGO_MANIFEST_DIR"));
    Document::open_strict(&path).unwrap_or_else(|e| panic!("{e}"))
}

fn drawn(doc: &Document) -> DisplayList {
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}")).display
}

/// What `build` puts in a viewport of `size`.
fn widget(size: Size, build: impl FnOnce(&mut Builder)) -> DisplayList {
    let mut b = Builder::new();
    b.build(Node::new(Style::stack().fill()), build);
    let tree = b.tree();
    let solved = layout::solve(tree, size, &mut FixedMetrics::default());
    display::flatten(tree, &solved)
}

#[test]
fn the_button_draws_what_the_widget_draws_lit_and_unlit_held_and_not() {
    let mut doc = open("button.fui");
    let size = Size::new(60.0, 28.0);
    for (lit, held) in [(false, false), (true, false), (false, true), (true, true)] {
        doc.model.set("slot", Value::num(if lit { 1.0 } else { 0.0 }));
        let hit = Id::new("hit");
        doc.pointer(Some(hit), held.then_some(hit));
        let ours = drawn(&doc);
        let theirs = widget(size, |b| {
            fairlightui_widgets::button(b, hit, "OK", lit, held, 1.0);
        });
        // The snapshot form, which rounds: the document turns a lamp down
        // after making it and the widget before, which differs in the last bit.
        assert_eq!(ours.snapshot(), theirs.snapshot(), "lit = {lit}, held = {held}");
        assert_eq!(ours.semantics.len(), theirs.semantics.len(), "lit = {lit}");
        for (a, b) in ours.semantics.iter().zip(&theirs.semantics) {
            assert_eq!((a.rect, a.id, a.semantics.role, &a.semantics.label), (b.rect, b.id, b.semantics.role, &b.semantics.label));
        }
    }
}

#[test]
fn the_button_used_as_a_component_is_the_widget_and_writes_the_callers_slot() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let button = format!("{}/../../uilib/button.fui", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(
        &main,
        format!(
            "use \"{button}\" as lib_button\n\
             model {{ tab = 0 }}\n\
             scene {{ size = (60px, 28px); lib_button {{ id = two; slot = model.tab; value = 2; label = \"TWO\" }} }}\n"
        ),
    )
    .unwrap();
    let mut doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    for lit in [false, true] {
        let ours = drawn(&doc);
        let theirs = widget(Size::new(60.0, 28.0), |b| {
            fairlightui_widgets::button(b, Id::new("two/hit"), "TWO", lit, false, 1.0);
        });
        assert_eq!(ours.snapshot(), theirs.snapshot(), "lit = {lit}");
        doc.apply(fairlightui_core::ui::Action::Activate { id: Id::new("two/hit") });
    }
    // Held, inside an instance, by its path, and drawn differently for it.
    let up = drawn(&doc).snapshot();
    doc.pointer(None, Some(Id::new("two/hit")));
    let theirs = widget(Size::new(60.0, 28.0), |b| {
        fairlightui_widgets::button(b, Id::new("two/hit"), "TWO", true, true, 1.0);
    });
    assert_eq!(drawn(&doc).snapshot(), theirs.snapshot());
    assert_ne!(drawn(&doc).snapshot(), up);
    assert_eq!(doc.model.get("tab").and_then(Value::as_num), Some(2.0));
}

/// What the Rust `switch` draws in a box of `style`.
fn switch_widget(size: Size, style: Style, on: bool, pressed: bool) -> DisplayList {
    widget(size, |b| {
        fairlightui_widgets::switch(
            b,
            fairlightui_widgets::Switch { id: Id::new("hit"), text: "ON".into(), on, pressed, style, scale: 1.0 },
        );
    })
}

#[test]
fn the_switch_draws_what_the_widget_draws_on_and_off_held_and_not() {
    let mut doc = open("switch.fui");
    let hit = Id::new("hit");
    for (on, held) in [(false, false), (true, false), (false, true), (true, true)] {
        doc.model.set("slot", Value::Bool(on));
        doc.pointer(Some(hit), held.then_some(hit));
        let theirs = switch_widget(Size::new(58.0, 20.0), Style::stack().size(58.0, 20.0), on, held);
        assert_eq!(drawn(&doc).snapshot(), theirs.snapshot(), "on = {on}, held = {held}");
    }
    // And held is drawn differently from not, which is the point.
    doc.pointer(Some(hit), None);
    let up = drawn(&doc).snapshot();
    doc.pointer(Some(hit), Some(hit));
    assert_ne!(drawn(&doc).snapshot(), up, "a held switch should sink");
}

#[test]
fn the_switch_placed_by_its_caller_is_the_widget_given_that_box() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let switch = format!("{}/../../uilib/switch.fui", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(
        &main,
        format!(
            "use \"{switch}\" as lib_switch\n\
             model {{ on = true }}\n\
             scene {{ size = (100px, 20px); row {{ w = 100px; lib_switch {{ id = s; slot = model.on; label = \"ON\"; grow = 1 }} }} }}\n"
        ),
    )
    .unwrap();
    let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    let theirs = widget(Size::new(100.0, 20.0), |b| {
        b.child(Node::new(Style::row().w(100.0)), |b| {
            fairlightui_widgets::switch(
                b,
                fairlightui_widgets::Switch {
                    id: Id::new("s/hit"),
                    text: "ON".into(),
                    on: true,
                    pressed: false,
                    style: Style::stack().size(58.0, 20.0).grow(1.0),
                    scale: 1.0,
                },
            );
        });
    });
    assert_eq!(drawn(&doc).snapshot(), theirs.snapshot());
    let hit = drawn(&doc).semantics.into_iter().find(|e| e.id == Some(Id::new("s/hit"))).expect("drawn");
    assert_eq!(hit.rect.w, 100.0, "it took the row");
}

/// The captioned cell the Rust showcase built before it was a document, in a row of `w`, with a
/// 40px square inside: fixed at `fixed` wide, or growing when that is `None`.
fn rust_cell(w: f32, fixed: Option<f32>) -> DisplayList {
    use fairlightui_core::text::TextSpec;
    use fairlightui_widgets::theme;
    widget(Size::new(w, 100.0), |b| {
        b.child(Node::new(Style::row().w(w).h(100.0)), |b| {
            let outer = match fixed {
                Some(px) => Style::column().w(px).gap(6.0),
                None => Style::column().grow(1.0).gap(6.0),
            };
            b.child(Node::new(outer), |b| {
                b.leaf(Node::text(
                    Style::stack().h(10.0),
                    TextSpec::new("PROFILE", theme::label_font(7.0).weight(700).tracking(0.8)),
                    theme::reflective(theme::TEXT_LABEL, theme::material::PAINT),
                ));
                fairlightui_widgets::panel_with(b, Style::stack().grow(1.0), true, |b| {
                    b.child(Node::new(Style::column().pin(8.0).gap(6.0)), |b| {
                        b.leaf(Node::fill(Style::stack().size(40.0, 40.0), theme::reflective(theme::BG_PANEL, theme::material::PLASTIC)));
                    });
                });
            });
        });
    })
}

#[test]
fn the_cell_is_the_showcases_at_a_width_its_caller_gives_or_a_share_of_the_line() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let cell = format!("{}/../../uilib/cell.fui", env!("CARGO_MANIFEST_DIR"));
    for (placement, fixed) in [("w = 120px", Some(120.0)), ("grow = 1", None)] {
        std::fs::write(
            &main,
            format!(
                "use \"{cell}\" as lib_cell\n\
                 scene {{ size = (300px, 100px); row {{ w = 300px; h = 100px\n\
                   lib_cell {{ caption = \"PROFILE\"; {placement}; stack {{ size = (40px, 40px); finish = theme.bg_panel }} }}\n\
                 }} }}\n"
            ),
        )
        .unwrap();
        let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(drawn(&doc).snapshot(), rust_cell(300.0, fixed).snapshot(), "{placement}");
    }
}

/// A document using the uilib component `file` as `alias`, with `body` as its
/// scene's contents, and where each 40x20 tile in it was drawn.
fn tiles_in(file: &str, alias: &str, body: &str) -> Vec<fairlightui_core::geom::Rect> {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let lib = format!("{}/../../uilib/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(&main, format!("use \"{lib}\" as {alias}\nscene {{ size = (300px, 120px)\n{body}\n}}\n")).unwrap();
    let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    drawn(&doc)
        .cmds
        .iter()
        .filter_map(|c| c.rect())
        .filter(|r| (r.w, r.h) == (40.0, 20.0))
        .collect()
}

const TWO_TILES: &str = "stack { size = (40px, 20px); finish = theme.bg_panel }; stack { size = (40px, 20px); finish = theme.bg_panel }";

#[test]
fn a_cell_lays_its_contents_down_or_across() {
    let down = tiles_in("cell.fui", "lib_cell", &format!("lib_cell {{ w = 200px; h = 100px; {TWO_TILES} }}"));
    assert_eq!(down[1].x, down[0].x);
    assert_eq!(down[1].y, down[0].y + 20.0 + 6.0, "a column, 6px apart");

    let across = tiles_in(
        "cell.fui",
        "lib_cell",
        &format!("lib_cell {{ w = 200px; h = 100px; across; pad = 10px; gap = 4px; align = start; {TWO_TILES} }}"),
    );
    assert_eq!(across[1].y, across[0].y);
    assert_eq!(across[1].x, across[0].x + 40.0 + 4.0, "a row, `gap` apart");
    assert_eq!(across[0].x, 10.0, "`pad` from the panel's edge");
}

#[test]
fn a_bar_holds_a_row_across_its_middle() {
    let t = tiles_in("bar.fui", "lib_bar", &format!("lib_bar {{ w = 300px; h = 34px; gap = 6px; {TWO_TILES} }}"));
    assert_eq!((t[0].x, t[0].y), (5.0, 7.0), "5px in, and centred in 34");
    assert_eq!(t[1].x, 5.0 + 40.0 + 6.0);
}

#[test]
fn a_bar_is_as_tall_as_what_it_holds() {
    // The 20px tiles and 5px either side, with no height given: nothing in a
    // bar can hang off its edge, because the bar is sized from what it holds.
    let t = tiles_in("bar.fui", "lib_bar", &format!("lib_bar {{ {TWO_TILES} }}"));
    assert_eq!((t[0].x, t[0].y), (5.0, 5.0));
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let lib = format!("{}/../../uilib/bar.fui", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(&main, format!("use \"{lib}\" as lib_bar\nscene {{ size = (300px, 120px)\ncolumn {{ w = 300px; lib_bar {{ {TWO_TILES} }} }}\n}}\n")).unwrap();
    let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    let bar = drawn(&doc).cmds.iter().filter_map(|c| c.rect()).find(|r| r.w == 300.0).expect("the bar is drawn");
    assert_eq!(bar.h, 30.0);
}

/// The semantics of a list, as the uilib tests compare them: where, what, and
/// what it says.
fn said(d: &DisplayList) -> Vec<String> {
    d.semantics
        .iter()
        .map(|e| {
            let label = e.semantics.label.as_ref().map(|l| l.as_str().to_string());
            let value = e.semantics.value.as_ref().map(|v| (v.normalized, v.display.as_str().to_string()));
            format!("{:?} {:?} {:?} {label:?} {value:?} {:?} {:?}", e.rect, e.id, e.semantics.role, e.semantics.actions, e.semantics.control)
        })
        .collect()
}

/// A document using `uilib/{file}` as `alias` with `body` as its scene's
/// contents, opened strictly.
fn using(file: &str, alias: &str, top: &str, size: (f32, f32), body: &str) -> (rmx::tempfile::TempDir, Document) {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let lib = format!("{}/../../uilib/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::write(&main, format!("use \"{lib}\" as {alias}\n{top}\nscene {{ size = ({}px, {}px)\n{body}\n}}\n", size.0, size.1)).unwrap();
    let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    (dir, doc)
}

/// What `build` draws inside a column `w` wide, as a document's column would
/// stretch a control to.
fn in_column(w: f32, h: f32, build: impl FnOnce(&mut Builder)) -> DisplayList {
    widget(Size::new(w, h), |b| {
        b.child(Node::new(Style::column().w(w)), build);
    })
}

#[test]
fn the_slider_draws_what_the_widget_draws_and_says_what_it_says() {
    for (v, range, unit, min, max) in [(0.0, "0 .. 1", "", 0.0, 1.0), (0.3, "0 .. 100", "ms", 0.0, 100.0), (0.7, "0 .. 24", "dB", 0.0, 24.0), (1.0, "-100 .. 100", "", -100.0, 100.0)] {
        let (_dir, doc) = using(
            "slider.fui",
            "lib_slider",
            &format!("model {{ x = {v} }}"),
            (240.0, 18.0),
            &format!("column {{ w = 240px; lib_slider {{ id = s; slot = model.x; label = \"ATK\"; unit = \"{unit}\"; range = {range} }} }}"),
        );
        let ours = drawn(&doc);
        let theirs = in_column(240.0, 18.0, |b| {
            fairlightui_widgets::config_slider(
                b,
                fairlightui_widgets::ConfigSlider { id: Id::new("s/hit"), label: "ATK".into(), unit: unit.into(), value: v, min, max, scale: 1.0 },
            );
        });
        assert_eq!(ours.snapshot(), theirs.snapshot(), "value = {v}");
        assert_eq!(said(&ours), said(&theirs), "value = {v}");
    }
}

#[test]
fn the_meter_draws_what_the_widget_draws_up_and_down() {
    for (level, down) in [(0.0, false), (0.35, false), (0.8, true), (1.4, false)] {
        let (_dir, doc) = using(
            "meter.fui",
            "lib_meter",
            "",
            (40.0, 120.0),
            &format!("row {{ h = 120px; lib_meter {{ level = {level}; top_down = {down}; accent = theme.accent_output; width = 16px }} }}"),
        );
        let theirs = widget(Size::new(40.0, 120.0), |b| {
            b.child(Node::new(Style::row().h(120.0)), |b| {
                fairlightui_widgets::meter_bar(b, fairlightui_widgets::theme::indicator(fairlightui_widgets::theme::ACCENT_OUTPUT), level, down, 16.0);
            });
        });
        assert_eq!(drawn(&doc).snapshot(), theirs.snapshot(), "level = {level}, down = {down}");
    }
}

#[test]
fn the_stereo_meter_draws_what_the_widget_draws() {
    for down in [false, true] {
        let (_dir, doc) = using(
            "stereo_meter.fui",
            "lib_stereo_meter",
            "",
            (120.0, 200.0),
            &format!(
                "row {{ h = 200px; lib_stereo_meter {{ label = \"GR\"; accent = theme.accent_gr; left = 0.7; right = 0.4; top_down = {down}
                   marks = [{{ text = \"+20\", at = 0 }}, {{ text = \"-20\", at = 0.5 }}, {{ text = \"-60\", at = 1 }}] }} }}"
            ),
        );
        let theirs = widget(Size::new(120.0, 200.0), |b| {
            b.child(Node::new(Style::row().h(200.0)), |b| {
                fairlightui_widgets::stereo_meter(
                    b,
                    fairlightui_widgets::StereoMeter {
                        label: "GR".into(),
                        accent: fairlightui_widgets::theme::indicator(fairlightui_widgets::theme::ACCENT_GR),
                        left: 0.7,
                        right: 0.4,
                        top_down: down,
                        marks: vec![("+20".into(), 0.0), ("-20".into(), 0.5), ("-60".into(), 1.0)],
                        scale: 1.0,
                    },
                );
            });
        });
        assert_eq!(drawn(&doc).snapshot(), theirs.snapshot(), "down = {down}");
    }
}

#[test]
fn the_response_slider_draws_what_the_widget_draws_and_says_what_it_says() {
    for v in [0.0, 0.5, 0.75, 1.0] {
        let (_dir, doc) = using(
            "response_slider.fui",
            "lib_response_slider",
            &format!("model {{ x = {v} }}"),
            (200.0, 40.0),
            "column { w = 200px; lib_response_slider { id = r; slot = model.x } }",
        );
        let ours = drawn(&doc);
        let theirs = in_column(200.0, 40.0, |b| {
            fairlightui_widgets::response_slider(b, fairlightui_widgets::ResponseSlider { id: Id::new("r/hit"), value: v, scale: 1.0 });
        });
        assert_eq!(ours.snapshot(), theirs.snapshot(), "value = {v}");
        assert_eq!(said(&ours), said(&theirs), "value = {v}");
    }
}

#[test]
fn the_knob_draws_what_the_widget_draws_and_says_what_it_says() {
    for (v, size, lo, hi) in [(0.5, 100.0, -36.0, 36.0), (0.0, 64.0, -60.0, 12.0), (0.83, 64.0, -60.0, 12.0), (0.49, 30.0, -1.0, 1.0)] {
        let (_dir, doc) = using(
            "knob.fui",
            "lib_knob",
            &format!("model {{ x = {v} }}"),
            (200.0, 200.0),
            &format!("lib_knob {{ id = k; slot = model.x; label = \"GAIN\"; accent = theme.accent_output; diameter = {size}px; range = {lo}db .. {hi}db }}"),
        );
        let ours = drawn(&doc);
        let theirs = widget(Size::new(200.0, 200.0), |b| {
            fairlightui_widgets::knob(
                b,
                fairlightui_widgets::Knob {
                    id: Id::new("k/hit"),
                    label: "GAIN".into(),
                    accent: fairlightui_widgets::theme::indicator(fairlightui_widgets::theme::ACCENT_OUTPUT),
                    value: v,
                    size,
                    min_db: lo,
                    max_db: hi,
                },
            );
        });
        assert_eq!(ours.snapshot(), theirs.snapshot(), "value = {v}, size = {size}");
        assert_eq!(said(&ours), said(&theirs), "value = {v}, size = {size}");
        // The snapshot counts a path's segments and not where they go, so the
        // pointer is compared point by point. The document writes it to six
        // places, which is all of an f32's worth here.
        assert_eq!(points(&ours).len(), 4);
        for (a, b) in points(&ours).iter().zip(points(&theirs)) {
            assert!((a - b).abs() < 1e-5, "the pointer differs at value = {v}: {:?} against {:?}", points(&ours), points(&theirs));
        }
    }
}

/// Every coordinate of every path in a list, in order.
fn points(d: &DisplayList) -> Vec<f32> {
    use fairlightui_core::display::Cmd;
    use fairlightui_core::node::PathCmd;
    d.cmds
        .iter()
        .flat_map(|c| match c {
            Cmd::Path { cmds, .. } => cmds.to_vec(),
            _ => Vec::new(),
        })
        .flat_map(|p| match p {
            PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => vec![x, y],
            PathCmd::QuadTo(a, b, c, d) => vec![a, b, c, d],
            PathCmd::CubicTo(a, b, c, d, e, f) => vec![a, b, c, d, e, f],
            PathCmd::Close => Vec::new(),
        })
        .collect()
}

#[test]
fn a_stepped_slider_stops_on_its_steps_under_a_drag_and_the_wheel() {
    use fairlightui_core::interact::Event;
    use fairlightui_core::ui::Ui;
    let (_dir, mut doc) = using(
        "slider.fui",
        "lib_slider",
        "model { x = 0 }",
        (240.0, 18.0),
        "column { w = 240px; lib_slider { id = s; slot = model.x; label = \"PAGE\"; range = 1 .. 5; steps = 5 } }",
    );
    let x = |doc: &Document| doc.model.get("x").and_then(Value::as_num).unwrap();
    let track = drawn(&doc).semantics.iter().find(|e| e.id == Some(Id::new("s/hit"))).expect("drawn").rect;
    let y = track.y + track.h / 2.0;
    let mut ui = Ui::new();
    let mut run = |doc: &mut Document, ev: Event| {
        let d = drawn(doc);
        for a in ui.event(ev, &d) {
            doc.apply(a);
        }
    };

    // A third of the way is nearest the second of five stops, a quarter.
    let start = fairlightui_core::geom::Point::new(track.x, y);
    let third = fairlightui_core::geom::Point::new(track.x + track.w / 3.0, y);
    for ev in [Event::down(start, 0.0), Event::moved(third, 0.1), Event::up(third, 0.2)] {
        run(&mut doc, ev);
    }
    assert_eq!(x(&doc), 0.25);
    assert!(drawn(&doc).snapshot().contains("\"2\""), "the readout says the step, not a fraction of it");

    // One notch of the wheel is one step, not a hundredth rounded back.
    run(&mut doc, Event::scroll(third, 0.0, 1.0, 0.3));
    assert!(x(&doc) == 0.5 || x(&doc) == 0.0, "a notch moved it to {}", x(&doc));
}

#[test]
fn the_panel_draws_what_the_widget_draws_raised_and_inset() {
    use fairlightui_widgets::theme;
    for inset in [false, true] {
        let flag = if inset { "inset; " } else { "" };
        let (_dir, doc) = using(
            "panel.fui",
            "lib_panel",
            "",
            (200.0, 100.0),
            &format!(
                "row {{ w = 200px; h = 100px\n\
                   lib_panel {{ {flag}w = 120px; stack {{ pin = 8px; finish = theme.bg_inset }} }}\n\
                 }}"
            ),
        );
        let theirs = widget(Size::new(200.0, 100.0), |b| {
            b.child(Node::new(Style::row().w(200.0).h(100.0)), |b| {
                fairlightui_widgets::panel_with(b, Style::stack().w(120.0), inset, |b| {
                    b.leaf(Node::fill(
                        Style::stack().pin(8.0),
                        theme::reflective(theme::BG_INSET, theme::material::PLASTIC),
                    ));
                });
            });
        });
        assert_eq!(drawn(&doc).snapshot(), theirs.snapshot(), "inset = {inset}");
    }
}

#[test]
fn the_heading_draws_what_the_widget_draws_at_its_defaults_and_given_a_size() {
    use fairlightui_widgets::theme;
    let (_dir, doc) = using(
        "heading.fui",
        "lib_heading",
        "",
        (200.0, 60.0),
        "column { w = 200px\n\
           lib_heading { content = \"RESPONSE\" }\n\
           lib_heading { content = \"NONOGRAM\"; type_size = 14px; tracking = 3px }\n\
         }",
    );
    let label = theme::reflective(theme::TEXT_LABEL, theme::material::PAINT);
    let theirs = widget(Size::new(200.0, 60.0), |b| {
        b.child(Node::new(Style::column().w(200.0)), |b| {
            fairlightui_widgets::heading(b, "RESPONSE", 9.0, label, 1.0);
            fairlightui_widgets::heading(b, "NONOGRAM", 14.0, label, 3.0);
        });
    });
    assert_eq!(drawn(&doc).snapshot(), theirs.snapshot());
}

#[test]
fn the_stacked_slider_draws_what_the_widget_draws_and_says_what_it_says() {
    for (v, range, unit, min, max) in [(0.0, "0 .. 1", "", 0.0, 1.0), (0.35, "-180 .. 180", "deg", -180.0, 180.0), (1.0, "0 .. 64", "px", 0.0, 64.0)] {
        let (_dir, doc) = using(
            "stacked_slider.fui",
            "lib_stacked_slider",
            &format!("model {{ v = {v} }}"),
            (200.0, 40.0),
            &format!("column {{ w = 200px\n lib_stacked_slider {{ id = s; slot = model.v; label = \"BLOOM THRESHOLD\"; unit = \"{unit}\"; range = {range} }} }}"),
        );
        let theirs = in_column(200.0, 40.0, |b| {
            fairlightui_widgets::stacked_slider(
                b,
                fairlightui_widgets::StackedSlider {
                    id: Id::new("s/hit"),
                    label: "BLOOM THRESHOLD".into(),
                    unit: unit.into(),
                    value: v,
                    min,
                    max,
                    scale: 1.0,
                },
            );
        });
        let ours = drawn(&doc);
        assert_eq!(ours.snapshot(), theirs.snapshot(), "at {v} of {range}");
        assert_eq!(said(&ours), said(&theirs), "at {v} of {range}");
    }
}
