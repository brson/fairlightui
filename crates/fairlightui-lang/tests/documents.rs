//! The two complete documents from `botdocs/fairlightui-language.md`, end to
//! end: parse, evaluate, lay out, and drive with gestures.
//!
//! These are the exit criteria for L0 through L4. They are checked in as
//! `examples/*.fui` rather than inlined so the viewer can open the same files.

use fairlightui_core::geom::Point;
use fairlightui_core::interact::Event;
use fairlightui_core::node::Id;
use fairlightui_core::semantics::{Actions, Role};
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::ui::{Action, Ui};
use fairlightui_lang::{Document, Value};

fn open(name: &str) -> Document {
    let path = format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"));
    Document::open(&path).unwrap_or_else(|e| panic!("{e}"))
}

fn scene(doc: &Document, t: f32) -> fairlightui_io::Scene {
    let mut m = FixedMetrics::default();
    doc.scene(t, &mut m).unwrap_or_else(|e| panic!("{e}"))
}

// ---------------------------------------------------------------------------
// L0: the materials and lighting sheet, which has no model at all
// ---------------------------------------------------------------------------

#[test]
fn the_swatch_sheet_renders() {
    let doc = open("swatches.fui");
    let s = scene(&doc, 0.0);
    assert_eq!(s.display.viewport.w, 560.0);
    assert_eq!(s.display.viewport.h, 300.0);
    // Three headings, six finishes and four profiles with a label each, and
    // two rows of eight emission swatches.
    assert_eq!(s.display.len(), 3 + 6 * 2 + 4 * 2 + 8 + 8 + 1);
}

#[test]
fn the_rig_comes_from_the_document() {
    let doc = open("swatches.fui");
    assert_eq!(doc.lighting().key_azimuth_deg, -25.0);
    assert_eq!(doc.lighting().key_elevation_deg, 55.0);
    assert_eq!(doc.lighting().ambient, 0.14);
}

#[test]
fn a_document_material_joins_the_standard_table() {
    let doc = open("swatches.fui");
    let t = doc.materials();
    let machined = t.find("machined").expect("the document's own material");
    assert_eq!(t.get(machined).metallic, 1.0);
    assert_eq!(t.get(machined).anisotropy, 0.6);
    // And the standard ones are still there.
    assert!(t.find("matte-plastic").is_some());
}

#[test]
fn dim_turns_a_whole_subtree_down() {
    // The second emission row is `dim:0.4`, and `dim` multiplies down the
    // tree, so the swatches inside it inherit it.
    let doc = open("swatches.fui");
    let s = scene(&doc, 0.0);
    let dimmed = s.display.cmds.iter().filter(|c| c.physical().map(|p| p.dim < 1.0).unwrap_or(false));
    assert_eq!(dimmed.count(), 8, "the dimmed row is eight swatches");
}

// ---------------------------------------------------------------------------
// L1 to L3: the compressor, with widgets, expressions, `for` and `if`
// ---------------------------------------------------------------------------

#[test]
fn the_compressor_renders_at_its_declared_size() {
    let doc = open("compressor.fui");
    let s = scene(&doc, 0.0);
    assert_eq!(s.display.viewport.w, 840.0);
    assert_eq!(s.display.viewport.h, 340.0);
}

#[test]
fn a_for_loop_builds_the_four_config_sliders_and_three_tabs() {
    let doc = open("compressor.fui");
    let s = scene(&doc, 0.0);
    for i in 0..4 {
        let id = Id::new("cfg").indexed(i);
        assert!(
            s.display.semantics.iter().any(|e| e.id == Some(id)),
            "config slider {i} is missing"
        );
    }
    for i in 0..3 {
        let id = Id::new("btn").indexed(i);
        assert!(s.display.semantics.iter().any(|e| e.id == Some(id)), "tab {i} is missing");
    }
}

#[test]
fn the_meters_animate_while_the_controls_hold_still() {
    // `let level = sin(t * 0.6) * ...` is re-evaluated every frame, which is
    // what `let` being a binding rather than a variable means.
    let doc = open("compressor.fui");
    let a = scene(&doc, 0.0);
    let b = scene(&doc, 1.0);
    assert_ne!(a.display.snapshot(), b.display.snapshot(), "nothing animates");

    let knob_of = |s: &fairlightui_io::Scene| {
        s.display
            .semantics
            .iter()
            .find(|e| e.id == Some(Id::new("input")))
            .and_then(|e| e.semantics.value.as_ref().map(|v| v.normalized))
    };
    assert_eq!(knob_of(&a), knob_of(&b), "the knob moved without being touched");
}

#[test]
fn a_bound_control_declares_its_value_and_a_role() {
    let doc = open("compressor.fui");
    let s = scene(&doc, 0.0);
    let e = s
        .display
        .semantics
        .iter()
        .find(|e| e.id == Some(Id::new("input")))
        .expect("the input knob");
    assert_eq!(e.semantics.role, Role::Knob);
    assert!(e.semantics.actions.contains(Actions::SET_VALUE));
    assert_eq!(e.semantics.value.as_ref().unwrap().normalized, 0.5);
}

// ---------------------------------------------------------------------------
// L4: writes. The document is interactive with no Rust at all.
// ---------------------------------------------------------------------------

fn centre_of(doc: &Document, id: Id) -> Point {
    let s = scene(doc, 0.0);
    let e = s
        .display
        .semantics
        .iter()
        .find(|e| e.id == Some(id))
        .unwrap_or_else(|| panic!("{id:?} is not in the document"));
    Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
}

fn gesture(doc: &mut Document, ui: &mut Ui, events: &[Event]) -> Vec<Action> {
    let mut all = Vec::new();
    for ev in events {
        let s = scene(doc, 0.0);
        let actions = ui.event(*ev, &s.display);
        for a in &actions {
            doc.apply(*a);
        }
        all.extend(actions);
    }
    all
}

fn slot(doc: &Document, name: &str) -> f32 {
    doc.model.get(name).and_then(|v| v.as_num()).unwrap_or_else(|| panic!("no slot {name}"))
}

#[test]
fn dragging_the_knob_writes_the_model_and_the_next_frame_follows() {
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("input"));
    assert_eq!(slot(&doc, "input"), 0.5);

    // 20px up against the knob's 200px travel is a tenth of the range.
    let up = Point::new(p.x, p.y - 20.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);
    assert!((slot(&doc, "input") - 0.6).abs() < 1e-5, "{}", slot(&doc, "input"));

    let after = scene(&doc, 0.0);
    let e = after.display.semantics.iter().find(|e| e.id == Some(Id::new("input"))).unwrap();
    assert!((e.semantics.value.as_ref().unwrap().normalized - 0.6).abs() < 1e-5);
}

#[test]
fn a_computed_slot_name_routes_the_write() {
    // `bind:model[p.slot]` inside a `for`: the fourth slider must write
    // `ratio` and nothing else.
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    let id = Id::new("cfg").indexed(3);
    let before: Vec<f32> =
        ["attack", "release", "knee"].iter().map(|s| slot(&doc, s)).collect();

    let p = centre_of(&doc, id);
    let to = Point::new(p.x + 20.0, p.y);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1)]);

    assert!(slot(&doc, "ratio") > 0.08, "ratio did not move");
    let after: Vec<f32> = ["attack", "release", "knee"].iter().map(|s| slot(&doc, s)).collect();
    assert_eq!(before, after, "a sibling slider moved too");
}

#[test]
fn a_tab_row_is_three_buttons_one_slot_and_an_index_each() {
    // §3.5's claim: `bind:model.tab value:i` is the entire mechanism, with no
    // callback anywhere.
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    assert_eq!(slot(&doc, "tab"), 0.0);

    let p = centre_of(&doc, Id::new("btn").indexed(1));
    let out = gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert!(matches!(out.last(), Some(Action::Activate { .. })), "{out:?}");
    assert_eq!(slot(&doc, "tab"), 1.0, "CONFIG did not become the selected tab");
}

#[test]
fn the_selected_tab_is_the_lit_one() {
    // "looks pressed" is `bind == value`, not a separate property.
    let lit_count = |doc: &Document| {
        let s = scene(doc, 0.0);
        s.display
            .cmds
            .iter()
            .filter(|c| c.id().is_some_and(|i| (0..3).any(|k| i == Id::new("btn").indexed(k))))
            .filter(|c| c.physical().is_some_and(|p| p.emissive > 0.0))
            .count()
    };
    let mut doc = open("compressor.fui");
    assert_eq!(lit_count(&doc), 1);

    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("btn").indexed(2));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(slot(&doc, "tab"), 2.0);
    assert_eq!(lit_count(&doc), 1, "exactly one tab is lit at a time");
}

#[test]
fn cancelling_restores_the_value_the_gesture_started_from() {
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("input"));
    let before = slot(&doc, "input");

    let up = Point::new(p.x, p.y - 50.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1)]);
    assert_ne!(slot(&doc, "input"), before, "the drag should have moved it first");

    gesture(
        &mut doc,
        &mut ui,
        &[Event {
            kind: fairlightui_core::interact::EventKind::PointerLeave,
            pos: up,
            mods: Default::default(),
            time: 0.2,
        }],
    );
    assert_eq!(slot(&doc, "input"), before, "cancel did not restore");
}

#[test]
fn an_unbound_control_cannot_be_dragged() {
    // Interactivity follows from bindability: a read-only knob is not a
    // special widget, it is a knob that was not bound.
    let doc = Document::parse(
        "t.fui",
        r#"
model { a: 0.25 }
scene 200 x 200 {
    column pin:0 {
        knob id:shown value:(model.a * 2) label:"SHOWN"
    }
}
"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("shown"))).unwrap();
    assert!(!e.semantics.actions.contains(Actions::SET_VALUE));
    assert!(!e.semantics.accepts_pointer());
}

#[test]
fn a_document_survives_the_audit_it_would_be_held_to() {
    let doc = open("compressor.fui");
    let s = scene(&doc, 0.0);
    // §10's claim is that a document inherits the harness the moment it can
    // produce a scene. What that requires is that the audit can read roles and
    // labels a document declared -- so the check is that it names the
    // document's own controls, not that the findings are few. They are the
    // same findings the Rust demo has, since it is the same widget set.
    let report = fairlightui_test::Audit::new().report(&s.display);
    assert!(report.contains(r#"Button "MAIN""#), "{report}");

    // The knob draws no finding, so the same point is made against the
    // semantics plane the audit walks: role and label both came from the
    // document, not from Rust.
    let knob = s
        .display
        .semantics
        .iter()
        .find(|e| e.semantics.role == Role::Knob)
        .expect("the audit harness can see a knob");
    assert_eq!(knob.semantics.label.as_ref().map(|l| l.as_str()), Some("INPUT"));
}

// ---------------------------------------------------------------------------
// Diagnostics: a document is only usable if its errors point somewhere
// ---------------------------------------------------------------------------

fn error(src: &str) -> String {
    match Document::parse("t.fui", src) {
        Err(e) => e,
        Ok(doc) => {
            let mut m = FixedMetrics::default();
            doc.scene(0.0, &mut m).err().unwrap_or_else(|| panic!("expected an error"))
        }
    }
}

#[test]
fn an_albedo_outside_the_physical_range_is_a_diagnostic_not_a_panic() {
    // The one place the language must refuse to be convenient, and the reason
    // `Albedo::checked_hex` exists.
    let e = error("scene 100 x 100 { stack albedo:#ff8a65 }");
    assert!(e.contains("brighter than any real material"), "{e}");
    assert!(e.contains("wants Emission"), "{e}");
    assert!(e.contains("t.fui:1:32"), "{e}");
    assert!(e.contains("^^^^^^^"), "{e}");
}

#[test]
fn an_unknown_property_names_the_element_and_lists_the_real_ones() {
    let e = error(r#"scene 100 x 100 { knob id:k bind:model.x unit:"ms" }"#);
    assert!(e.contains("no model slot named `x`") || e.contains("has no property"), "{e}");
    let e = error("model { x: 0.5 }\nscene 100 x 100 { knob id:k bind:model.x nope:1 }");
    assert!(e.contains("`knob` has no property `nope`"), "{e}");
    assert!(e.contains("available:"), "{e}");
}

#[test]
fn a_misspelled_slot_suggests_the_real_one() {
    let e = error("model { attack: 0.1 }\nscene 100 x 100 { slider id:s bind:model.attak }");
    assert!(e.contains("no model slot named `attak`"), "{e}");
    assert!(e.contains("did you mean `attack`?"), "{e}");
}

#[test]
fn a_misspelled_element_suggests_the_real_one() {
    let e = error("scene 100 x 100 { colunm { } }");
    assert!(e.contains("`colunm` is not an element"), "{e}");
    assert!(e.contains("did you mean `column`?"), "{e}");
}

#[test]
fn a_control_without_an_id_says_why_it_needs_one() {
    let e = error("model { x: 0.5 }\nscene 100 x 100 { knob bind:model.x }");
    assert!(e.contains("`knob` needs an `id`"), "{e}");
    assert!(e.contains("holds onto"), "{e}");
}

// ---------------------------------------------------------------------------
// The hosted wrapper: a broken document is a normal state
// ---------------------------------------------------------------------------

#[test]
fn a_broken_frame_keeps_the_last_good_picture() {
    // A document that evaluates cleanly at t=0 and runs off the end of its
    // list later, which is a genuine mid-frame failure rather than a
    // simulated one.
    use fairlightui_lang::Hosted;
    let host = Hosted::new(
        Document::parse(
            "t.fui",
            r#"
let xs = ["a", "b"]
scene 100 x 100 {
    stack size:(10, 10) albedo:#3f3f3f
    text "{xs[floor(t)]}"
}
"#,
        )
        .unwrap(),
    );
    let mut m = FixedMetrics::default();

    let good = host.frame(0.0, &mut m);
    assert!(host.error().is_none(), "{:?}", host.error());
    assert!(!good.display.is_empty());

    let after = host.frame(9.0, &mut m);
    let msg = host.error().expect("the failure should be reported");
    assert!(msg.contains("past the end"), "{msg}");
    // In an edit-look loop a broken document is a normal state, so the last
    // good picture stays on screen rather than the window going blank.
    assert_eq!(after.display.snapshot(), good.display.snapshot(), "the picture should hold");

    // And it recovers, rather than latching.
    let recovered = host.frame(1.0, &mut m);
    assert!(host.error().is_none());
    assert_ne!(recovered.display.snapshot(), good.display.snapshot());
}

#[test]
fn the_model_holds_what_the_document_declared() {
    let doc = open("compressor.fui");
    assert!(matches!(doc.model.get("tab"), Some(Value::Num(n, _)) if *n == 0.0));
    assert!(matches!(doc.model.get("input"), Some(Value::Num(n, _)) if *n == 0.5));
    assert!(doc.model.get("nope").is_none());
}

#[test]
fn a_palette_names_colours_and_keeps_their_kind() {
    // §3.4: the value's kind is declared, because that is the distinction the
    // toolkit is built on. A named albedo paints; a named emission lights.
    let doc = Document::parse(
        "t.fui",
        r#"
palette {
    chassis: albedo #343434
    warning: emission #ff8a65
}
scene 100 x 100 albedo:chassis {
    stack size:(10, 10) emission:warning elevation:1px
}
"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let lit = s.display.cmds.iter().filter(|c| c.physical().is_some_and(|p| p.emissive > 0.0));
    assert_eq!(lit.count(), 1, "the named emission should light");
}

#[test]
fn a_palette_entry_declared_as_paint_but_written_as_light_is_refused() {
    let e = error("palette { oops: albedo #ff8a65 }\nscene 10 x 10 { }");
    assert!(e.contains("brighter than any real material"), "{e}");
    assert!(e.contains("declare it `emission`"), "{e}");
}

#[test]
fn size_on_text_is_the_type_not_the_box() {
    // `size` is genuinely overloaded: §3.3 lists it under Layout and then uses
    // it for type in every `text` example. Reading it as a box gave every
    // label a square the size of its font, so they all overflowed and the
    // swatch sheet's finish names ran into each other.
    let doc = Document::parse(
        "t.fui",
        r#"scene 400 x 100 { text "anodised-aluminium" size:6px }"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let r = s.display.cmds.iter().find_map(|c| match c {
        fairlightui_core::display::Cmd::Text { rect, .. } => Some(*rect),
        _ => None,
    })
    .expect("the label");
    assert!(r.w > 40.0, "the label was laid out {}px wide, so it was never measured", r.w);
    assert!(r.h < 10.0, "the box took the font size for a height: {}", r.h);
}

#[test]
fn a_column_of_swatches_is_as_wide_as_its_widest_label() {
    // What the overloading broke, at the level it broke it: every label sits
    // inside its own column and none of them overlap a neighbour.
    let doc = open("swatches.fui");
    let s = scene(&doc, 0.0);
    // Grouped by row: the finish names and the relief names sit at different
    // heights and are allowed to share an x.
    let labels: Vec<(f32, f32, f32, String)> = s
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            fairlightui_core::display::Cmd::Text { rect, spec, .. } if spec.font.size == 6.0 => {
                Some((rect.y, rect.x, rect.x + rect.w, spec.text.as_str().to_string()))
            }
            _ => None,
        })
        .collect();
    assert!(labels.len() >= 10, "only {} labels", labels.len());

    let rows: Vec<f32> = {
        let mut ys: Vec<f32> = labels.iter().map(|l| l.0).collect();
        ys.sort_by(f32::total_cmp);
        ys.dedup();
        ys
    };
    assert_eq!(rows.len(), 2, "the sheet has a finish row and a relief row");

    for y in rows {
        let mut row: Vec<&(f32, f32, f32, String)> =
            labels.iter().filter(|l| l.0 == y).collect();
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
        for pair in row.windows(2) {
            let (_, _, end, a) = pair[0];
            let (_, start, _, b) = pair[1];
            assert!(end <= start, "`{a}` runs into `{b}`: {end} > {start}");
        }
    }
}

/// How far right and how far down anything is *visibly* drawn.
///
/// The backdrop is skipped, since it is the viewport by construction, and each
/// rect is measured through the clips in force over it: a block deliberately
/// larger than the box it is clipped to has not overflowed anything.
fn reach(s: &fairlightui_io::Scene) -> (f32, f32) {
    use fairlightui_core::display::Cmd;
    let mut clips: Vec<fairlightui_core::geom::Rect> = Vec::new();
    let mut out = (0.0f32, 0.0f32);
    for c in s.display.cmds.iter().skip(1) {
        match c {
            Cmd::PushClip(r) => {
                let r = clips.last().map(|c| c.intersect(r)).unwrap_or(*r);
                clips.push(r);
            }
            Cmd::PopClip => {
                clips.pop();
            }
            _ => {
                let Some(r) = c.rect() else { continue };
                let r = clips.last().map(|c| c.intersect(&r)).unwrap_or(r);
                if !r.is_empty() {
                    out = (out.0.max(r.max_x()), out.1.max(r.max_y()));
                }
            }
        }
    }
    out
}

#[test]
fn the_checked_in_documents_fit_the_size_they_declare() {
    // A scene's declared viewport is the size it was designed for, and the
    // host opens it at exactly that. Content past the edge is simply lost, so
    // it is worth a guard: `swatches.fui` declared 260 before it had ever been
    // laid out, and its last row hung 12px off the bottom.
    for name in ["swatches.fui", "compressor.fui", "showcase.fui"] {
        let doc = open(name);
        let s = scene(&doc, 0.0);
        let r = reach(&s);
        assert!(r.0 <= s.display.viewport.w, "{name} overflows to the right: {r:?}");
        assert!(r.1 <= s.display.viewport.h, "{name} overflows the bottom: {r:?}");
    }
}

// ---------------------------------------------------------------------------
// The showcase: the reference sheet, four pages behind one `if`
// ---------------------------------------------------------------------------

/// Click a tab, which is the only way a document changes page.
fn turn_to(doc: &mut Document, ui: &mut Ui, page: usize) {
    let p = centre_of(doc, Id::new("page").indexed(page));
    gesture(doc, ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(slot(doc, "page"), page as f32, "tab {page} did not take");
}

#[test]
fn every_page_of_the_showcase_fits_the_size_it_declares() {
    // The guard above only ever sees the page the document opens on, and a
    // page nobody has laid out is exactly where content hangs off the edge.
    let mut doc = open("showcase.fui");
    let mut ui = Ui::new();
    for page in 0..4 {
        if page > 0 {
            turn_to(&mut doc, &mut ui, page);
        }
        let s = scene(&doc, 0.0);
        let r = reach(&s);
        assert!(r.0 <= s.display.viewport.w, "page {page} overflows to the right: {r:?}");
        assert!(r.1 <= s.display.viewport.h, "page {page} overflows the bottom: {r:?}");
    }
}

#[test]
fn a_page_is_an_if_on_the_slot_the_tabs_write() {
    // Four buttons, one slot, one index each, and an `if` on the slot. That is
    // the whole of what a Rust demo spends a `match` and an `apply` on.
    let mut doc = open("showcase.fui");
    let mut ui = Ui::new();
    let showing = |d: &Document, id: Id| {
        scene(d, 0.0).display.semantics.iter().any(|e| e.id == Some(id))
    };
    assert!(!showing(&doc, Id::new("gain")), "the knob belongs to the fourth page");

    turn_to(&mut doc, &mut ui, 3);
    assert!(showing(&doc, Id::new("gain")), "the fourth page did not arrive");
    for i in 0..4 {
        assert!(showing(&doc, Id::new("cfg").indexed(i.min(3))), "slider {i} is missing");
    }
    // And the tabs are still there to come back on.
    turn_to(&mut doc, &mut ui, 0);
    assert!(!showing(&doc, Id::new("gain")));
}

#[test]
fn a_baseline_series_straddles_its_baseline() {
    // A flat list of numbers is a series about the centre line, so a positive
    // sample draws above it and a negative below. Written the other way round
    // every positive column asked for a negative height and collapsed to
    // `MIN_COLUMN_SPAN`, which made half of a waveform a hairline.
    let src = "scene 100 x 100 albedo:theme.bg { \
               columns data:[0.8, -0.8] w:80px h:80px albedo:theme.text_label }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let mut m = FixedMetrics::default();
    let s = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
    let values = s
        .display
        .cmds
        .iter()
        .find_map(|c| match c {
            fairlightui_core::display::Cmd::Columns { values, .. } => Some(values.clone()),
            _ => None,
        })
        .expect("the series");
    assert_eq!(values.len(), 2);
    for v in values.iter() {
        assert!(v.hi > v.lo, "a column is drawn from lo to hi: {v:?}");
    }
    assert!(values[0].lo < 0.5 && values[0].hi <= 0.5, "a positive sample is above the line");
    assert!(values[1].lo >= 0.5 && values[1].hi > 0.5, "a negative sample is below it");
}

#[test]
fn align_on_a_text_is_where_the_glyphs_sit() {
    // `align` is overloaded: on a container it places the children, on a leaf
    // it can only mean the text. Read as a layout property, `align:right` was
    // an error offering `stretch start center end` on an element that cannot
    // have children.
    let src = r#"scene 100 x 40 albedo:theme.bg { text "156K" w:34px align:right }"#;
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let mut m = FixedMetrics::default();
    let s = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
    let align = s
        .display
        .cmds
        .iter()
        .find_map(|c| match c {
            fairlightui_core::display::Cmd::Text { spec, .. } => Some(spec.align),
            _ => None,
        })
        .expect("the text");
    assert_eq!(align, fairlightui_core::text::TextAlign::Right);
}
