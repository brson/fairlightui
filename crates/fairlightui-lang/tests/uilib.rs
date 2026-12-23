//! The components in `uilib/`, each held to what it draws and says.
//!
//! Each of these stood in for a Rust widget, and was held to it by building
//! both and comparing their display lists command for command. The widgets are
//! gone, so what each one drew is a snapshot now, recorded from the components
//! while they still matched it: `tests/snapshots/uilib_*.txt`. A snapshot that
//! moves is a control that looks or announces differently, which may be the
//! point of the change and is never an accident.

use fairlightui_core::display::DisplayList;
use fairlightui_core::node::Id;
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Value};
use fairlightui_test::assert_snapshot;

/// The path of `name` in `uilib/`, with forward slashes, as a `use` names it.
///
/// A `use` path is a string, where a backslash escapes, so Windows' own
/// separators would not survive being spliced into one.
fn uilib(name: &str) -> String {
    format!("{}/../../uilib/{name}", env!("CARGO_MANIFEST_DIR")).replace('\\', "/")
}

fn open(name: &str) -> Document {
    let path = uilib(name);
    Document::open_strict(&path).unwrap_or_else(|e| panic!("{e}"))
}

fn drawn(doc: &Document) -> DisplayList {
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}")).display
}

/// The two indicator hues the meters and the knob are lit in, which the
/// theme no longer declares, since no control asks for them by role.
const HUES: &str = "palette {\n\
    green = { albedo = #aed581 * 0.15, emission = #aed581 * 6, material = lens }\n\
    amber = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }\n\
    }\n";

/// Hold `d` to the snapshot `name`: what it draws, and what it announces.
fn held_to(name: &str, d: &DisplayList) {
    assert_snapshot!(name, &format!("{}{}\n", d.snapshot(), said(d).join("\n")));
}

#[test]
fn the_button_draws_what_the_widget_drew_lit_and_unlit_held_and_not() {
    let mut doc = open("button.fui");
    for (lit, held) in [(false, false), (true, false), (false, true), (true, true)] {
        doc.model.set("slot", Value::num(if lit { 1.0 } else { 0.0 }));
        let hit = Id::new("hit");
        doc.pointer(Some(hit), held.then_some(hit).as_slice());
        held_to(&format!("uilib_button_{lit}_{held}"), &drawn(&doc));
    }
}

#[test]
fn the_button_used_as_a_component_draws_as_the_widget_did_and_writes_the_callers_slot() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let button = uilib("button.fui");
    std::fs::write(
        &main,
        format!(
            "use \"{button}\" as lib_button\n\
             model {{ tab: number = 0 }}\n\
             scene {{ size = (60px, 28px); lib_button {{ id = two; slot = model.tab; value = 2; label = \"TWO\" }} }}\n"
        ),
    )
    .unwrap();
    let mut doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    for lit in [false, true] {
        held_to(&format!("uilib_button_used_{lit}"), &drawn(&doc));
        doc.apply(fairlightui_core::ui::Action::Activate { id: Id::new("two/hit") });
    }
    // Held, inside an instance, by its path, and drawn differently for it.
    let up = drawn(&doc).snapshot();
    doc.pointer(None, &[Id::new("two/hit")]);
    held_to("uilib_button_used_held", &drawn(&doc));
    assert_ne!(drawn(&doc).snapshot(), up);
    assert_eq!(doc.model.get("tab").and_then(Value::as_num), Some(2.0));
}

#[test]
fn the_switch_draws_what_the_widget_drew_on_and_off_held_and_not() {
    let mut doc = open("switch.fui");
    let hit = Id::new("hit");
    for (on, held) in [(false, false), (true, false), (false, true), (true, true)] {
        doc.model.set("slot", Value::Bool(on));
        doc.pointer(Some(hit), held.then_some(hit).as_slice());
        held_to(&format!("uilib_switch_{on}_{held}"), &drawn(&doc));
    }
    // And held is drawn differently from not, which is the point.
    doc.pointer(Some(hit), &[]);
    let up = drawn(&doc).snapshot();
    doc.pointer(Some(hit), &[hit]);
    assert_ne!(drawn(&doc).snapshot(), up, "a held switch should sink");
}

/// A toggle is a checkbox that flips a true-or-false slot when pressed, and
/// is lit while the slot is true, or while what the caller says is. It is
/// drawn as a switch is, and is announced as a checkbox rather than a button.
#[test]
fn a_toggle_flips_its_slot_and_is_lit_while_it_is_true() {
    let lit = |d: &DisplayList| said(d).join("\n").replace("Checkbox", "Button");
    for on in [false, true] {
        let (_dir, mut doc) = using("toggle.fui", "lib_toggle", &format!("model {{ on: bool = {on} }}"), (100.0, 20.0), "row { w = 100px; lib_toggle { id = tg; slot = model.on; label = \"ON\"; w = 74px } }");
        let d = drawn(&doc);
        let b = doc.binding_of(Id::new("tg/hit")).expect("bound");
        assert_eq!((b.slot.as_deref(), b.payload, b.toggles), (Some("on"), None, true), "it writes no value of its own");
        let hit = d.semantics.iter().find(|e| e.id == Some(Id::new("tg/hit"))).expect("drawn");
        assert_eq!(hit.rect.w, 74.0, "placed by its caller");
        assert_eq!(hit.semantics.role, fairlightui_core::semantics::Role::Checkbox);
        // Drawn as the switch is, given the same.
        let (_dir, switch) = using("switch.fui", "lib_switch", &format!("model {{ on: bool = {on} }}"), (100.0, 20.0), "row { w = 100px; lib_switch { id = tg; slot = model.on; value = not model.on; active = model.on; label = \"ON\"; w = 74px } }");
        assert_eq!(d.snapshot(), drawn(&switch).snapshot(), "on = {on}");
        assert_eq!(lit(&d), lit(&drawn(&switch)), "on = {on}");
        // Pressed, it flips; pressed again, it flips back.
        doc.apply(fairlightui_core::ui::Action::Activate { id: Id::new("tg/hit") });
        assert_eq!(doc.model.get("on"), Some(&Value::Bool(!on)));
        doc.apply(fairlightui_core::ui::Action::Activate { id: Id::new("tg/hit") });
        assert_eq!(doc.model.get("on"), Some(&Value::Bool(on)), "twice with no frame between, each from what the slot holds");
    }
    let (_dir, doc) = using("toggle.fui", "lib_toggle", "model { on: bool = false\n driven: bool = true }", (100.0, 20.0), "lib_toggle { id = tg; slot = model.on; active = model.driven }");
    let (_dir, switch) = using("switch.fui", "lib_switch", "model { on: bool = true }", (100.0, 20.0), "lib_switch { id = tg; slot = model.on; value = not model.on; active = model.on }");
    assert_eq!(drawn(&doc).snapshot(), drawn(&switch).snapshot(), "lit by what the caller says");
}

#[test]
fn the_switch_placed_by_its_caller_draws_as_the_widget_did_in_that_box() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let switch = uilib("switch.fui");
    std::fs::write(
        &main,
        format!(
            "use \"{switch}\" as lib_switch\n\
             model {{ on: bool = true }}\n\
             scene {{ size = (100px, 20px); row {{ w = 100px; lib_switch {{ id = s; slot = model.on; label = \"ON\"; grow = 1 }} }} }}\n"
        ),
    )
    .unwrap();
    let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    held_to("uilib_switch_placed", &drawn(&doc));
    let hit = drawn(&doc).semantics.into_iter().find(|e| e.id == Some(Id::new("s/hit"))).expect("drawn");
    assert_eq!(hit.rect.w, 100.0, "it took the row");
}

#[test]
fn the_cell_draws_as_the_showcase_did_at_a_width_its_caller_gives_or_a_share_of_the_line() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let cell = uilib("cell.fui");
    for (placement, name) in [("w = 120px", "fixed"), ("grow = 1", "grown")] {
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
        held_to(&format!("uilib_cell_{name}"), &drawn(&doc));
    }
}

/// A document using the uilib component `file` as `alias`, with `body` as its
/// scene's contents, and where each 40x20 tile in it was drawn.
fn tiles_in(file: &str, alias: &str, body: &str) -> Vec<fairlightui_core::geom::Rect> {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let main = dir.path().join("main.fui");
    let lib = uilib(file);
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
    let lib = uilib("bar.fui");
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
    let lib = uilib(file);
    std::fs::write(&main, format!("use \"{lib}\" as {alias}\n{top}\nscene {{ size = ({}px, {}px)\n{body}\n}}\n", size.0, size.1)).unwrap();
    let doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    (dir, doc)
}

#[test]
fn the_slider_draws_what_the_widget_drew_and_says_what_it_says() {
    for (i, (v, range, unit)) in [(0.0, "{ lo = 0, hi = 1 }", ""), (0.3, "{ lo = 0, hi = 100 }", "ms"), (0.7, "{ lo = 0, hi = 24 }", "dB"), (1.0, "{ lo = -100, hi = 100 }", "")].into_iter().enumerate() {
        let (_dir, doc) = using(
            "slider.fui",
            "lib_slider",
            &format!("model {{ x: number = {v} }}"),
            (240.0, 18.0),
            &format!("column {{ w = 240px; lib_slider {{ id = s; slot = model.x; label = \"ATK\"; unit = \"{unit}\"; range = {range} }} }}"),
        );
        held_to(&format!("uilib_slider_{i}"), &drawn(&doc));
    }
}

#[test]
fn the_meter_draws_what_the_widget_drew_up_and_down() {
    for (i, (level, down)) in [(0.0, false), (0.35, false), (0.8, true), (1.4, false)].into_iter().enumerate() {
        let (_dir, doc) = using(
            "meter.fui",
            "lib_meter",
            HUES,
            (40.0, 120.0),
            &format!("row {{ h = 120px; lib_meter {{ level = {level}; top_down = {down}; accent = green; width = 16px }} }}"),
        );
        held_to(&format!("uilib_meter_{i}"), &drawn(&doc));
    }
}

#[test]
fn the_stereo_meter_draws_what_the_widget_drew() {
    for down in [false, true] {
        let (_dir, doc) = using(
            "stereo_meter.fui",
            "lib_stereo_meter",
            HUES,
            (120.0, 200.0),
            &format!(
                "row {{ h = 200px; lib_stereo_meter {{ label = \"GR\"; accent = amber; left = 0.7; right = 0.4; top_down = {down}
                   marks = [{{ text = \"+20\", at = 0 }}, {{ text = \"-20\", at = 0.5 }}, {{ text = \"-60\", at = 1 }}] }} }}"
            ),
        );
        held_to(&format!("uilib_stereo_meter_{down}"), &drawn(&doc));
    }
}

#[test]
fn the_response_slider_draws_what_the_widget_drew_and_says_what_it_says() {
    for (i, v) in [0.0, 0.5, 0.75, 1.0].into_iter().enumerate() {
        let (_dir, doc) = using(
            "response_slider.fui",
            "lib_response_slider",
            &format!("model {{ x: number = {v} }}"),
            (200.0, 40.0),
            "column { w = 200px; lib_response_slider { id = r; slot = model.x } }",
        );
        held_to(&format!("uilib_response_slider_{i}"), &drawn(&doc));
    }
}

#[test]
fn the_knob_draws_what_the_widget_drew_and_says_what_it_says() {
    for (i, (v, size, lo, hi)) in [(0.5, 100.0, -36.0, 36.0), (0.0, 64.0, -60.0, 12.0), (0.83, 64.0, -60.0, 12.0), (0.49, 30.0, -1.0, 1.0)].into_iter().enumerate() {
        let (_dir, doc) = using(
            "knob.fui",
            "lib_knob",
            &format!("{HUES}model {{ x: number = {v} }}"),
            (200.0, 200.0),
            &format!("lib_knob {{ id = k; slot = model.x; label = \"GAIN\"; accent = green; diameter = {size}px; range = {{ lo = {lo}, hi = {hi} }} }}"),
        );
        let ours = drawn(&doc);
        // The snapshot counts a path's segments and not where they go, so the
        // pointer's points are recorded too.
        let pointer: Vec<String> = points(&ours).iter().map(|p| format!("{p:.4}")).collect();
        assert_eq!(pointer.len(), 4);
        assert_snapshot!(
            &format!("uilib_knob_{i}"),
            &format!("{}{}\npointer {}\n", ours.snapshot(), said(&ours).join("\n"), pointer.join(" "))
        );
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
        "model { x: number = 0 }",
        (240.0, 18.0),
        "column { w = 240px; lib_slider { id = s; slot = model.x; label = \"PAGE\"; range = { lo = 1, hi = 5 }; steps = 5 } }",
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

    // A third of the way is nearest the second of five stops, a quarter. The
    // router has no fit, so the window's pixels are the scene's.
    let at = |x: f32| fairlightui_core::fit::Fit::IDENTITY.point(fairlightui_core::geom::Point::new(x, y));
    let (start, third) = (at(track.x), at(track.x + track.w / 3.0));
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
fn the_panel_draws_what_the_widget_drew_raised_and_inset() {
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
        held_to(&format!("uilib_panel_{inset}"), &drawn(&doc));
    }
}

#[test]
fn the_heading_draws_what_the_widget_drew_at_its_defaults_and_given_a_size() {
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
    held_to("uilib_heading", &drawn(&doc));
}

#[test]
fn the_stacked_slider_draws_what_the_widget_drew_and_says_what_it_says() {
    for (i, (v, range, unit)) in [(0.0, "{ lo = 0, hi = 1 }", ""), (0.35, "{ lo = -180, hi = 180 }", "deg"), (1.0, "{ lo = 0, hi = 64 }", "px")].into_iter().enumerate() {
        let (_dir, doc) = using(
            "stacked_slider.fui",
            "lib_stacked_slider",
            &format!("model {{ v: number = {v} }}"),
            (200.0, 40.0),
            &format!("column {{ w = 200px\n lib_stacked_slider {{ id = s; slot = model.v; label = \"BLOOM THRESHOLD\"; unit = \"{unit}\"; range = {range} }} }}"),
        );
        held_to(&format!("uilib_stacked_slider_{i}"), &drawn(&doc));
    }
}

/// What `doc` binds the control `id` to, and writes there.
fn bound(doc: &Document, id: &str) -> (String, Option<Value>) {
    let b = doc.binding_of(Id::new(id)).unwrap_or_else(|| panic!("nothing bound to {id}"));
    (b.slot.expect("bound to a slot"), b.payload)
}

#[test]
fn the_scrollbar_draws_a_thumb_as_long_as_what_is_in_view_where_the_slot_says() {
    for (i, (top, shown)) in [(1.0, 0.25), (0.0, 0.25), (0.5, 0.6), (1.0, 1.0)].into_iter().enumerate() {
        let (_dir, doc) = using(
            "scrollbar.fui",
            "lib_scrollbar",
            &format!("model {{ top: number = {top} }}"),
            (6.0, 200.0),
            &format!("lib_scrollbar {{ id = bar; slot = model.top; shown = {shown}; track = 200px; wheel = 0.1; h = 200px }}"),
        );
        let d = drawn(&doc);
        held_to(&format!("uilib_scrollbar_{i}"), &d);
        let rects: Vec<_> = d.cmds.iter().filter_map(|c| match c {
            fairlightui_core::display::Cmd::Rect { rect, .. } => Some(*rect),
            _ => None,
        }).collect();
        if shown >= 1.0 {
            assert!(rects.is_empty(), "drawn with everything in view: {rects:?}");
            continue;
        }
        let thumb = rects[1];
        assert!((thumb.h - shown * 200.0).abs() < 0.01, "{thumb:?}");
        // At the top with the slot at 1, at the bottom at 0.
        assert!((thumb.y - (1.0 - top) * (200.0 - thumb.h)).abs() < 0.01, "{thumb:?} at {top}");
        assert_eq!(bound(&doc, "bar/hit").0, "top");
    }
}

#[test]
fn a_tree_row_writes_its_index_to_one_slot_when_pressed_and_another_from_its_chevron() {
    for (i, (open, selected)) in [(0, false), (1, false), (2, true)].into_iter().enumerate() {
        let (_dir, doc) = using(
            "tree_row.fui",
            "lib_tree_row",
            "model { sel: int = -1\n toggle: int = -1 }",
            (200.0, 16.0),
            &format!(
                "column {{ w = 200px; lib_tree_row {{ id = r; select = model.sel; toggle = model.toggle; index = 3; depth = 2; open = {open}; label = \"stack\"; note = \"#knob\"; selected = {selected} }} }}"
            ),
        );
        let d = drawn(&doc);
        held_to(&format!("uilib_tree_row_{i}"), &d);
        assert_eq!(bound(&doc, "r/hit"), ("sel".to_string(), Some(Value::int(3))));
        let chevron = doc.binding_of(Id::new("r/chevron"));
        if open == 0 {
            assert!(chevron.is_none(), "a line with nothing under it has a chevron");
        } else {
            let label = d.semantics.iter().find(|e| e.id == Some(Id::new("r/chevron"))).and_then(|e| e.semantics.label.clone());
            assert_eq!(label.as_deref(), Some(if open == 2 { "CLOSE" } else { "OPEN" }));
            assert_eq!(bound(&doc, "r/chevron"), ("toggle".to_string(), Some(Value::int(3))));
        }
    }
}

#[test]
fn a_field_row_is_a_name_and_what_it_is_or_a_heading() {
    for (i, body) in [
        "lib_field_row { name = \"gap\"; value = \"spacing * 2\"; note = \"8px\" }",
        "lib_field_row { name = \"PROPS\"; heading = true }",
    ]
    .into_iter()
    .enumerate()
    {
        let (_dir, doc) = using("field_row.fui", "lib_field_row", "", (200.0, 14.0), &format!("column {{ w = 200px; {body} }}"));
        held_to(&format!("uilib_field_row_{i}"), &drawn(&doc));
    }
}

#[test]
fn a_float_switch_writes_its_value_and_draws_nothing_but_its_icon() {
    let (_dir, doc) = using(
        "float_switch.fui",
        "lib_float_switch",
        "model { open: bool = false }",
        (18.0, 18.0),
        "lib_float_switch { id = f; slot = model.open; value = true; icon = \"panel-left-open\"; label = \"SHOW\" }",
    );
    let d = drawn(&doc);
    held_to("uilib_float_switch", &d);
    assert_eq!(bound(&doc, "f/hit"), ("open".to_string(), Some(Value::Bool(true))));
    assert!(d.cmds.iter().all(|c| !matches!(c, fairlightui_core::display::Cmd::Rect { .. })), "a box was painted");

    // Its box is its icon and the room around it, in a caller's flow as
    // much as on its own; given a bigger one, the icon is in its middle.
    let hit = |d: &DisplayList| d.semantics.iter().find(|e| e.id == Some(Id::new("f/hit"))).expect("the switch").rect;
    let icons = |d: &DisplayList| -> Vec<fairlightui_core::geom::Rect> {
        d.cmds.iter().filter_map(|c| match c {
            fairlightui_core::display::Cmd::Path { rect, .. } => Some(*rect),
            _ => None,
        }).collect()
    };
    for (body, side) in [
        ("row { at = (5px, 5px); lib_float_switch { id = f; slot = model.open; icon = \"panel-left-open\" } }", 18.0),
        ("lib_float_switch { id = f; slot = model.open; icon = \"panel-left-open\"; at = (5px, 5px); size = (30px, 30px) }", 30.0),
    ] {
        let (_dir, doc) = using("float_switch.fui", "lib_float_switch", "model { open: bool = false }", (40.0, 40.0), body);
        let d = drawn(&doc);
        let r = hit(&d);
        assert_eq!((r.x, r.y, r.w, r.h), (5.0, 5.0, side, side), "{body}");
        assert!(!icons(&d).is_empty(), "no icon drawn");
        for i in icons(&d) {
            let (cx, cy) = (i.x + i.w / 2.0, i.y + i.h / 2.0);
            assert!((cx - (5.0 + side / 2.0)).abs() < 0.01 && (cy - (5.0 + side / 2.0)).abs() < 0.01, "{i:?} in {r:?}");
        }
    }
}

#[test]
fn a_vertical_sash_is_dragged_up_and_down() {
    let (_dir, doc) = using(
        "sash.fui",
        "lib_sash",
        "model { split: number = 0.5 }",
        (200.0, 7.0),
        "lib_sash { id = s; slot = model.split; travel = 300px; vertical; w = 200px; h = 7px }",
    );
    let d = drawn(&doc);
    held_to("uilib_sash_vertical", &d);
    let e = d.semantics.iter().find(|e| e.id == Some(Id::new("s/hit"))).expect("the sash");
    assert_eq!(e.semantics.cursor, fairlightui_core::semantics::Cursor::ResizeY);
    assert!(format!("{:?}", e.semantics.control).contains("Vertical"), "{:?}", e.semantics.control);
}

/// Every control in the library, turned off, takes nothing and is dimmed by
/// `style.disabled`, everything it draws; turned on, it is not dimmed.
#[test]
fn every_control_turned_off_is_dimmed_and_takes_nothing() {
    let controls = ["button", "switch", "toggle", "float_switch", "knob", "slider", "stacked_slider", "response_slider", "sash", "scrollbar", "tree_row"];
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    for name in controls {
        let path = uilib(&format!("{name}.fui"));
        let main = dir.path().join(format!("{name}_main.fui"));
        let src = format!(
            "use \"{path}\" as c\n{HUES}model {{ on: bool = false }}\nscene {{ size = (300px, 300px); column {{ c {{ id = c; enabled = model.on }} }} }}\n"
        );
        std::fs::write(&main, src).unwrap();
        let mut doc = Document::open_strict(&main).unwrap_or_else(|e| panic!("{name}: {e}"));
        let off = drawn(&doc);
        let controls: Vec<_> = off.semantics.iter().filter(|e| e.id.is_some() && !e.semantics.actions.is_empty()).collect();
        assert!(!controls.is_empty(), "{name} has a control");
        assert!(controls.iter().all(|e| e.semantics.disabled && !e.semantics.accepts_pointer()), "{name}: every control is off");
        let dims: Vec<f32> = off.cmds.iter().filter_map(|c| c.physical()).map(|p| p.dim).collect();
        assert!(!dims.is_empty() && dims.iter().all(|d| *d <= 0.4 + 1e-6), "{name}: everything is dimmed, {dims:?}");

        doc.model.set("on", Value::Bool(true));
        let on = drawn(&doc);
        assert!(on.semantics.iter().all(|e| !e.semantics.disabled), "{name}: on again");
        let max = on.cmds.iter().filter_map(|c| c.physical()).map(|p| p.dim).fold(0.0, f32::max);
        assert!(max > 0.4 + 1e-6, "{name}: not dimmed when on, {max}");
    }
}

/// Every component, and the sheet that places them all, at a reader's larger
/// text: no text taller than its box, or wider without eliding.
///
/// Opened alone, a component shows its own default label; `switch_face` is
/// left out, as a part of `switch` and `toggle` that is only placed inside
/// them, and the two definitions modules draw nothing.
#[test]
fn no_component_spills_its_text_at_a_larger_text_scale() {
    use fairlightui_test::Audit;
    let dir = uilib("");
    let mut paths: Vec<String> = std::fs::read_dir(&dir)
        .expect("uilib")
        .map(|e| e.expect("an entry").file_name().into_string().expect("a name"))
        .filter(|n| n.ends_with(".fui") && !["prelude.fui", "style.fui", "switch_face.fui"].contains(&n.as_str()))
        .map(|n| uilib(&n))
        .collect();
    paths.sort();
    assert!(paths.len() >= 15, "{paths:?}");
    paths.push(format!("{}/../../swatches/library.fui", env!("CARGO_MANIFEST_DIR")));
    let mut spilt = Vec::new();
    for path in &paths {
        for text in [1.0, 1.3, 2.0] {
            let mut doc = Document::open_strict(path).unwrap_or_else(|e| panic!("{e}"));
            doc.set_text_scale(text);
            let mut m = fairlightui_text::bundled::shaper();
            let scene = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
            for f in Audit::spills(&scene.display, &mut m) {
                spilt.push(format!("{path} at {text}: {f}"));
            }
        }
    }
    assert!(spilt.is_empty(), "{}", spilt.join("\n"));
}
