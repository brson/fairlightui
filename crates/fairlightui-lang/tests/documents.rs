//! The complete documents in `examples/`, which
//! `botdocs/fairlightui-language.md` describes, end to end: parse, evaluate,
//! lay out, and drive with gestures.
//!
//! They are checked in as `examples/*.fui` rather than inlined so the viewer
//! can open the same files.

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Point;
use fairlightui_core::window::DevicePoint;
use fairlightui_core::interact::{Button, Event};
use fairlightui_core::node::Id;
use fairlightui_core::semantics::{Actions, Role};
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::ui::{Action, Ui};
use fairlightui_core::color::{Brush, Color};
use fairlightui_lang::{Document, Value};

/// The showcase lives with the Rust that writes its waveform, and is reached
/// from here the way the others are, as a path under `examples/`.
const SHOWCASE: &str = "../../fairlightui-view/examples/showcase/showcase.fui";

/// The sheets under `swatches/` at the top of the tree, reached the same way.
const SHEETS: [&str; 14] = [
    "../../../swatches/controls.fui",
    "../../../swatches/cylinders.fui",
    "../../../swatches/edges.fui",
    "../../../swatches/carve.fui",
    "../../../swatches/elevation.fui",
    "../../../swatches/library.fui",
    "../../../swatches/motion.fui",
    "../../../swatches/appear.fui",
    "../../../swatches/mobile.fui",
    "../../../swatches/fields.fui",
    "../../../swatches/colors.fui",
    "../../../swatches/grays.fui",
    "../../../swatches/emissives.fui",
    "../../../swatches/materials.fui",
];

fn open(name: &str) -> Document {
    let path = format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"));
    Document::open(&path).unwrap_or_else(|e| panic!("{e}"))
}

fn scene(doc: &Document, t: f64) -> fairlightui_core::scene::Scene {
    let mut m = FixedMetrics::default();
    doc.scene(t, &mut m).unwrap_or_else(|e| panic!("{e}"))
}

// ---------------------------------------------------------------------------
// The materials and lighting sheet, which has no model at all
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
    let l = doc.lighting();
    assert_eq!(l.key_azimuth_deg, -25.0);
    assert_eq!(l.key_elevation_deg, 55.0);
    // The sheet says `normalize`, which rebalances the key against the ambient
    // so a flat surface returns its albedo unchanged. The numbers it was
    // written with are already within a thousandth of that, so what is worth
    // asserting is the property rather than either number.
    assert!((l.flat_irradiance() - 1.0).abs() < 1e-6, "{}", l.flat_irradiance());
    assert!((l.ambient - 0.14).abs() < 1e-3, "{}", l.ambient);
}

#[test]
fn a_document_material_joins_the_standard_table() {
    let doc = open("swatches.fui");
    let t = doc.materials();
    let machined = t.find("machined").expect("the document's own material");
    assert_eq!(t.get(machined).metallic, 1.0);
    assert_eq!(t.get(machined).anisotropy, 0.6);
    // And the standard ones are still there.
    assert!(t.find("matte_plastic").is_some());
}

#[test]
fn dim_turns_a_whole_subtree_down() {
    // The second emission row is `dim = 0.4`, and `dim` multiplies down the
    // tree, so the swatches inside it inherit it.
    let doc = open("swatches.fui");
    let s = scene(&doc, 0.0);
    let dimmed = s.display.cmds.iter().filter(|c| c.physical().map(|p| p.dim < 1.0).unwrap_or(false));
    assert_eq!(dimmed.count(), 8, "the dimmed row is eight swatches");
}

// ---------------------------------------------------------------------------
// The compressor, with components, expressions, `for` and `if`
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
        let id = Id::new(&format!("cfg[{}]/hit", i));
        assert!(
            s.display.semantics.iter().any(|e| e.id == Some(id)),
            "config slider {i} is missing"
        );
    }
    for i in 0..3 {
        let id = Id::new(&format!("btn[{}]/hit", i));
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

    let knob_of = |s: &fairlightui_core::scene::Scene| {
        s.display
            .semantics
            .iter()
            .find(|e| e.id == Some(Id::new("input/hit")))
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
        .find(|e| e.id == Some(Id::new("input/hit")))
        .expect("the input knob");
    assert_eq!(e.semantics.role, Role::Knob);
    assert!(e.semantics.actions.contains(Actions::SET_VALUE));
    assert_eq!(e.semantics.value.as_ref().unwrap().normalized, 0.5);
}

// ---------------------------------------------------------------------------
// Writes. The document is interactive with no Rust at all.
// ---------------------------------------------------------------------------

/// Where `id` is drawn, in the window's pixels, which with no fit are the
/// scene's.
fn centre_of(doc: &Document, id: Id) -> DevicePoint {
    let s = scene(doc, 0.0);
    let e = s
        .display
        .semantics
        .iter()
        .find(|e| e.id == Some(id))
        .unwrap_or_else(|| panic!("{id:?} is not in the document"));
    Fit::IDENTITY.point(e.rect.center())
}

fn gesture(doc: &mut Document, ui: &mut Ui, events: &[Event]) -> Vec<Action> {
    let mut all = Vec::new();
    for ev in events {
        let s = scene(doc, 0.0);
        let actions = ui.event(*ev, &s.display);
        for a in &actions {
            doc.apply(a.clone());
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
    let p = centre_of(&doc, Id::new("input/hit"));
    assert_eq!(slot(&doc, "input"), 0.5);

    // 20px up against the knob's 200px travel is a tenth of the range.
    let up = p.offset(0.0, -20.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);
    assert!((slot(&doc, "input") - 0.6).abs() < 1e-5, "{}", slot(&doc, "input"));

    let after = scene(&doc, 0.0);
    let e = after.display.semantics.iter().find(|e| e.id == Some(Id::new("input/hit"))).unwrap();
    assert!((e.semantics.value.as_ref().unwrap().normalized - 0.6).abs() < 1e-5);
}

#[test]
fn a_computed_slot_name_routes_the_write() {
    // `bind = model[p.slot]` inside a `for`: the fourth slider must write
    // `ratio` and nothing else.
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    let id = Id::new(&format!("cfg[{}]/hit", 3));
    let before: Vec<f32> =
        ["attack", "release", "knee"].iter().map(|s| slot(&doc, s)).collect();

    let p = centre_of(&doc, id);
    let to = p.offset(20.0, 0.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1)]);

    assert!(slot(&doc, "ratio") > 0.08, "ratio did not move");
    let after: Vec<f32> = ["attack", "release", "knee"].iter().map(|s| slot(&doc, s)).collect();
    assert_eq!(before, after, "a sibling slider moved too");
}

#[test]
fn a_tab_row_is_three_buttons_one_slot_and_an_index_each() {
    // The language doc's claim: `bind = model.tab` and `value = i` is the
    // entire mechanism, with no callback anywhere.
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    assert_eq!(slot(&doc, "tab"), 0.0);

    let p = centre_of(&doc, Id::new(&format!("btn[{}]/hit", 1)));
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
            .filter(|c| c.id().is_some_and(|i| (0..3).any(|k| i == Id::new(&format!("btn[{}]/hit", k)))))
            .filter(|c| c.finishes().any(|f| f.emits()))
            .count()
    };
    let mut doc = open("compressor.fui");
    assert_eq!(lit_count(&doc), 1);

    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new(&format!("btn[{}]/hit", 2)));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(slot(&doc, "tab"), 2.0);
    assert_eq!(lit_count(&doc), 1, "exactly one tab is lit at a time");
}

#[test]
fn cancelling_restores_the_value_the_gesture_started_from() {
    let mut doc = open("compressor.fui");
    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("input/hit"));
    let before = slot(&doc, "input");

    let up = p.offset(0.0, -50.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1)]);
    assert_ne!(slot(&doc, "input"), before, "the drag should have moved it first");

    gesture(
        &mut doc,
        &mut ui,
        &[Event::new(fairlightui_core::interact::EventKind::PointerLeave, up, 0.2)],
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
model { a: number = 0.25 }
scene {
    size = (200px, 200px)
    column {
        pin = 0px
        stack { id = shown; size = 40px; role = knob; travel = vertical(100px); label = "SHOWN" }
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
    // The language doc claims a document inherits the harness the moment it
    // can produce a scene. What that requires is that the audit can read roles and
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

/// Whatever a document is refused for.
///
/// Strict, because most local mistakes are repaired and reported now: a
/// property the element does not have is dropped and the element drawn
/// without it, which is the right answer for someone editing and no answer at
/// all for a test asking whether it was noticed. `--strict` is what gives the
/// suite its teeth back, and this is the helper that holds it.
fn error(src: &str) -> String {
    match Document::parse_strict("t.fui", src) {
        Err(e) => e,
        Ok(doc) => {
            let mut m = FixedMetrics::default();
            doc.scene(0.0, &mut m).err().unwrap_or_else(|| panic!("expected an error"))
        }
    }
}

#[test]
fn a_finish_is_not_lit_below_none() {
    for scaled in ["theme.accent * -0.5", "-1 * theme.accent", "theme.accent * (1 / 0)"] {
        let e = error(&format!("scene {{ size = (10px, 10px); stack {{ size = (4px, 4px); finish = {scaled} }} }}"));
        assert!(e.contains("scales by a factor that is not less than 0 and is finite"), "{scaled}: {e}");
    }
}

/// The scene, plus whatever the evaluator had to repair to draw it.
fn warnings(src: &str) -> String {
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let mut m = FixedMetrics::default();
    doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
    doc.take_warnings().concat()
}

/// The checker says at load what the evaluator refuses: a colour scaled
/// by a length.
#[test]
fn a_colour_scaled_by_a_length_is_reported_at_load() {
    let ok = warnings("let c = #4fc3f7 * 6\nscene { size = (10px, 10px) }");
    assert_eq!(ok, "", "a factor is fine");
    let src = "let c = #4fc3f7 * 6px\nscene { size = (10px, 10px) }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let said = doc.take_warnings().concat();
    assert!(said.contains("cannot apply `*` to a colour"), "{said}");
    // And the frame, which the `let` costs, refuses it.
    assert!(doc.scene(0.0, &mut FixedMetrics::default()).is_err());
    assert!(Document::parse_strict("t.fui", src).is_err());
}

#[test]
fn an_albedo_outside_the_physical_range_is_repaired_and_reported() {
    // The range still holds -- an impossible colour never reaches the display
    // list -- but the frame draws, because a document under edit is worth more
    // than a strict refusal.
    let src = "scene { size = (100px, 100px); stack { finish = { albedo = #ff8a65 } } }";
    let w = warnings(src);
    assert!(w.contains("more than fell on it"), "{w}");
    // The span is the finish the colour was written in, which is where the
    // author edits. Naming the column is the point; the frame around it is
    // `bct::render`'s and is asserted there.
    let col = src.rfind('{').unwrap() + 1;
    assert!(w.contains(&format!("t.fui:1:{col}")), "{w}");
    assert!(w.contains('^'), "the run is not underlined: {w}");
    assert!(w.to_lowercase().contains("warning"), "{w}");
}

#[test]
fn an_out_of_range_albedo_names_the_hex_that_would_have_worked() {
    // The author's next act is to edit the number, so the number is in the
    // message and pasting it back in has to leave nothing to warn about.
    let w = warnings("scene { size = (100px, 100px); stack { finish = { albedo = #ff8a65 } } }");
    assert!(w.contains("lightest hex that passes"), "{w}");
    let at = w.find("passes at this hue is #").expect("a suggestion") + "passes at this hue is #".len();
    let hex = &w[at..at + 6];
    let fixed =
        format!("scene {{ size = (100px, 100px); stack {{ finish = {{ albedo = #{hex} }} }} }}");
    assert_eq!(warnings(&fixed), "", "#{hex} was suggested but is not itself accepted");
}

#[test]
fn a_black_albedo_is_drawn_as_black_and_says_nothing() {
    // No floor: what is authored is what reaches the display list, all the way
    // down. The tone curve is the identity here, so this is also the pixel.
    let doc = Document::parse("t.fui", "scene { size = (100px, 100px); stack { size = (10px, 10px); finish = { albedo = #000000 } } }")
        .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let painted = s.display.cmds.iter().filter(|c| c.physical().is_some()).count();
    assert!(painted > 0, "a black surface drew nothing");
    assert!(doc.take_warnings().is_empty(), "black is a finish, not a mistake");
}

#[test]
fn a_repaired_albedo_still_paints_the_element() {
    // The point of the warning over the error: the scene is there to look at.
    let doc = Document::parse("t.fui", "scene { size = (100px, 100px); stack { size = (10px, 10px); finish = { albedo = #ff8a65 } } }")
        .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let painted = s.display.cmds.iter().filter(|c| c.physical().is_some()).count();
    assert!(painted > 0, "a document with one impossible colour drew nothing");
}

#[test]
fn a_repaired_albedo_is_reported_once_however_many_frames_it_survives() {
    let doc =
        Document::parse("t.fui", "scene { size = (100px, 100px); stack { finish = { albedo = #ff8a65 } } }")
        .unwrap_or_else(|e| panic!("{e}"));
    let mut m = FixedMetrics::default();
    for _ in 0..3 {
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
    }
    let first = doc.take_warnings();
    assert_eq!(first.len(), 1, "{first:?}");
    doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
    assert!(doc.take_warnings().is_empty(), "a taken warning came back");
}

#[test]
fn the_rig_has_no_gamma_because_gamma_is_not_the_documents_business() {
    // The OOTF is a property of the room the screen is in. A document that
    // could set it would carry its author's desk to every other machine, so
    // it lives on the viewer (`--gamma`) and the rig refuses to know about it.
    let e = error("lighting { gamma = 1.2 }\nscene { size = (10px, 10px) }");
    assert!(e.contains("the rig has no `gamma`"), "{e}");
    // And not under the other name it might plausibly be reached for.
    let e = error("lighting { ootf = 1.2 }\nscene { size = (10px, 10px) }");
    assert!(e.contains("the rig has no `ootf`"), "{e}");
}

#[test]
fn a_surface_can_be_both_paint_and_light() {
    const LIT_STACK: &str = "scene { size = (40px, 40px)
        stack { pin = 0px; finish = { albedo = #0a0a0a, emission = #4fc3f7 * 6 } } }";
    // It could not be, for as long as emission was a scalar multiplying the
    // node's one colour: there was a single slot and two claimants, so the
    // language refused the pair. They are separate terms of the rendering
    // equation now and both are read, which is what a dark window with a lamp
    // behind it needs.
    for src in [
        LIT_STACK,
        "scene { size = (40px, 40px)
                 stack { pin = 0px; finish = { emission = #4fc3f7 * 6, albedo = #0a0a0a } } }",
        "scene { size = (40px, 40px)
                 text { content = \"hi\"; finish = { albedo = #0a0a0a, emission = #4fc3f7 * 6 } } }",
    ] {
        Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{src}\n{e}"));
    }

    // And the two are independent: the window is what it is with the lamp off.
    let mut m = FixedMetrics::default();
    let mut of = |src: &str| {
        let d = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
        let s = d.scene(0.0, &mut m).unwrap();
        s.display.cmds.iter().find_map(|c| c.finishes().next()).expect("a surface")
    };
    let lit = of(LIT_STACK);
    let dark =
        of("scene { size = (40px, 40px); stack { pin = 0px; finish = { albedo = #0a0a0a } } }");
    assert!(lit.emission.b > 1.0, "the lamp is not lit: {:?}", lit.emission);
    assert_eq!(dark.emission.b, 0.0, "an unlit window should make no light");
    // And the paint is untouched by the light, which is what two terms means.
    assert_eq!(lit.solid(), dark.solid());
}

#[test]
fn albedo_on_a_path_is_refused_rather_than_ignored() {
    // A path is coloured by `fill` and `stroke`, so an albedo had nowhere to
    // go and was accepted and dropped -- which looks exactly like working.
    let e = error(
        r#"scene { size = (40px, 40px)
                 path { pin = 0px; d = "M 0,0 L 1,1"
                        stroke = (2px, { albedo = #808080 }); finish = { albedo = #802020 } } }"#,
    );
    assert!(e.contains("painted by `fill` and `stroke`"), "{e}");
    assert!(e.contains("^^^^^^^"), "it should point at the colour: {e}");
}

#[test]
fn an_emission_hue_on_a_path_is_the_colour_it_glows() {
    // It was not, and could not be: a path is coloured by `fill` and
    // `stroke`, so the one emission slot could carry a strength and nothing
    // else, and the hue an author wrote was read and discarded. Emission is a
    // term of its own now, so a grey line can glow cyan.
    let mut m = FixedMetrics::default();
    let mut of = |hue: &str| {
        let src = format!(
            r#"scene {{ size = (40px, 40px)
                     path {{ pin = 0px; d = "M 0,0.5 L 1,0.5"
                             stroke = (6px, {{ albedo = #808080, emission = {hue} * 6 }}) }} }}"#
        );
        let d = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
        let s = d.scene(0.0, &mut m).unwrap();
        s.display.cmds.iter().find_map(|c| c.finishes().next()).expect("a surface").emission
    };
    let red = of("#ff0000");
    let cyan = of("#4fc3f7");
    assert!(red.r > red.b, "the red lamp is not red: {red:?}");
    assert!(cyan.b > cyan.r, "the cyan lamp is not cyan: {cyan:?}");
}

/// A document with a lit finish in its palette and one shape drawn from it.
fn lit_outline(shape: &str) -> Vec<fairlightui_core::display::Cmd> {
    let src = format!(
        "palette {{\n\
         \x20   em_ring = {{ albedo = #4fc3f7 * 0.15, emission = #4fc3f7 * 6, material = lens }}\n\
         }}\n\
         scene {{ size = (40px, 40px)\n{shape}\n}}"
    );
    let d = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let mut m = FixedMetrics::default();
    d.scene(0.0, &mut m).unwrap().display.cmds.clone()
}

#[test]
fn a_stroke_can_glow_while_the_path_it_outlines_does_not() {
    // Two surfaces on one node, so two finishes: the third element of the
    // tuple is the stroke's own light, and the interior stays as dark as it
    // was painted.
    use fairlightui_core::display::Cmd;
    let cmds = lit_outline(
        r#"path { pin = 0px; d = "M 0.1,0.5 L 0.9,0.5"; fill = { albedo = #202020 }
                  stroke = (6px, { albedo = #aaaaaa, emission = em_ring.emission }) }"#,
    );
    let (fill, stroke) = cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Path { fill, stroke, .. } => {
                Some((fill.expect("a fill"), stroke.expect("a stroke")))
            }
            _ => None,
        })
        .expect("a path");
    assert!(stroke.finish.emission.b > 1.0, "the line is not lit: {:?}", stroke.finish.emission);
    assert_eq!(fill.emission, Color::BLACK, "the interior lit up with it");
    // And the light did not become the paint: the line is grey with a cyan
    // lamp behind it, which is two colours and the point of the pair.
    assert_eq!(stroke.finish.solid(), Color::hex(0xaaaaaa));
}

#[test]
fn a_border_can_glow_while_the_panel_it_rings_does_not() {
    // The same case on a rect, and it has to be the same answer.
    use fairlightui_core::display::Cmd;
    let cmds =
        lit_outline(
            "stack { pin = 0px; finish = { albedo = #202020 }
                     border = (2px, { albedo = #4a4a4a, emission = em_ring.emission }) }",
        );
    let (face, border) = cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { finish, border, .. } => Some((*finish, border.expect("a border"))),
            _ => None,
        })
        .expect("a rect");
    assert!(border.finish.emission.b > 1.0, "the ring is not lit");
    assert_eq!(face.emission, Color::BLACK, "the panel lit up with it");
}

#[test]
fn an_elements_emission_covers_every_surface_it_draws() {
    // The common case and the one that has to keep working: a lamp is lit all
    // over, and an emitter with a border must not grow a dark rim now that the
    // band has a finish of its own.
    use fairlightui_core::display::Cmd;
    let cmds = lit_outline("stack { pin = 0px; finish = em_ring; border = (2px, em_ring) }");
    let (face, border) = cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { finish, border, .. } => Some((*finish, border.expect("a border"))),
            _ => None,
        })
        .expect("a rect");
    assert!(face.emission.b > 1.0);
    assert_eq!(border.finish.emission, face.emission, "the band was left dark");
    // Material travels the same way, so a lit panel's rim is the same lens.
    assert_eq!(border.finish.material, face.material);
}

#[test]
fn an_outline_can_state_that_it_does_not_glow() {
    // The other half of the pair: a matte ring around a lit panel. The
    // outline's own light is read after the element's, so the more specific
    // one wins -- and `#000000` in a light position is a lamp that is off.
    use fairlightui_core::display::Cmd;
    let cmds =
        lit_outline("stack { pin = 0px; finish = em_ring; border = (2px, { albedo = #4a4a4a }) }");
    let (face, border) = cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { finish, border, .. } => Some((*finish, border.expect("a border"))),
            _ => None,
        })
        .expect("a rect");
    assert!(face.emission.b > 1.0, "the panel should still be lit");
    assert_eq!(border.finish.emission, Color::BLACK, "the ring should be matte");
}

#[test]
fn a_bare_colour_cannot_paint_a_stroke_either() {
    // The rule holds in every slot, which is the point of having one: a colour
    // says nothing about what it is for, and a line is a surface like any
    // other. `stroke = (1.5px, #ffffff)` was the one paint colour in the
    // language that reached the display list above the albedo ceiling, because
    // it was never read as an albedo at all.
    let e = error(
        r#"scene { size = (40px, 40px)
                 path { pin = 0px; d = "M 0,0 L 1,1"; stroke = (1.5px, #ffffff) } }"#,
    );
    assert!(e.contains("bare colour"), "{e}");

    // Said as a finish, it is paint, and paint has a ceiling.
    let w = warnings(
        r#"scene { size = (40px, 40px)
                 path { pin = 0px; d = "M 0,0 L 1,1"; stroke = (1.5px, { albedo = #ffffff }) } }"#,
    );
    assert!(w.contains("more than fell on it"), "{w}");
    let quiet = warnings(
        r#"scene { size = (40px, 40px)
                 path { pin = 0px; d = "M 0,0 L 1,1"; stroke = (1.5px, { albedo = #aaaaaa }) } }"#,
    );
    assert!(quiet.is_empty(), "a real reflectance was complained about: {quiet}");
}

#[test]
fn an_outline_that_is_not_a_width_and_a_colour_says_what_it_takes() {
    for src in [
        r#"scene { size = (40px, 40px)
                 stack { pin = 0px; finish = { albedo = #202020 }; border = (1px) } }"#,
        r#"scene { size = (40px, 40px)
                 stack { pin = 0px; finish = { albedo = #202020 }
                         border = (1px, { albedo = #4a4a4a }, 2) } }"#,
    ] {
        let e = error(src);
        assert!(e.contains("`border` is a width and a finish"), "{e}");
        assert!(e.contains("albedo ="), "the written-out form should be shown: {e}");
    }
}

#[test]
fn a_finish_names_the_three_things_a_surface_is() {
    // The same three words an element uses, so the long form needs nothing new
    // learned. A band can be a different substance from the face it rims.
    use fairlightui_core::display::Cmd;
    let cmds = lit_outline(
        "stack { pin = 0px; finish = { albedo = #202020, material = matte_plastic }
                 border = (2px, { albedo = #4a4a4a, material = anodised_aluminium,
                                  emission = em_ring.emission }) }",
    );
    let (face, border) = cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { finish, border, .. } => Some((*finish, border.expect("a border"))),
            _ => None,
        })
        .expect("a rect");
    assert_ne!(border.finish.material, face.material, "the rim is the same substance as the face");
    assert!(border.finish.emission.b > 1.0);
    assert_eq!(face.emission, Color::BLACK);
}

#[test]
fn a_finish_takes_what_it_does_not_name_from_its_element() {
    // Each field, not the whole thing: a band that states only its light is
    // still made of whatever the element is made of.
    use fairlightui_core::display::Cmd;
    let cmds = lit_outline(
        "stack { pin = 0px; finish = { albedo = #202020, material = anodised_aluminium }
                 border = (2px, { albedo = #4a4a4a, material = anodised_aluminium,
                                  emission = em_ring.emission }) }",
    );
    let (face, border) = cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Rect { finish, border, .. } => Some((*finish, border.expect("a border"))),
            _ => None,
        })
        .expect("a rect");
    assert_eq!(border.finish.material, face.material, "the rim lost the element's material");
}

#[test]
fn a_finish_field_that_is_not_one_of_the_three_says_which_are() {
    let e = error(
        r#"scene { size = (40px, 40px)
                 stack { pin = 0px; finish = { albedo = #202020 }
                         border = (1px, { albedo = #4a4a4a, glow = #4fc3f7 }) } }"#,
    );
    assert!(e.contains("a finish has no `glow`"), "{e}");
    assert!(e.contains("`albedo`, `emission` and `material`"), "{e}");
}

#[test]
fn a_misspelled_material_is_repaired_and_reported() {
    let w = warnings(
        "scene { size = (100px, 100px)
                 stack { size = (10px, 10px)
                         finish = { albedo = #3f3f3f, material = anodized_aluminium } } }",
    );
    assert!(w.contains("no material named `anodized_aluminium`"), "{w}");
    assert!(w.contains("did you mean `anodised_aluminium`"), "{w}");
    assert!(w.to_lowercase().contains("warning"), "{w}");
    assert!(w.contains("in scope:"), "{w}");
}

#[test]
fn a_misspelled_material_shades_as_though_none_were_asked_for() {
    // A typo should cost the author the material they named and nothing else,
    // so the surface falls back to what a finish that named none gets.
    let named = "scene { size = (100px, 100px)
                 stack { size = (10px, 10px); finish = { albedo = #0a0a0a } } }";
    let typo = "scene { size = (100px, 100px)
                 stack { size = (10px, 10px); finish = { albedo = #0a0a0a, material = lense } } }";
    let of = |src: &str| {
        let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
        let s = scene(&doc, 0.0);
        s.display.cmds.iter().find_map(|c| c.finishes().next().map(|f| f.material)).expect("a surface")
    };
    assert_eq!(of(typo), of(named), "a misspelled material did not fall back");
}

#[test]
fn an_unknown_property_names_the_element_and_lists_the_real_ones() {
    let e = error(r#"scene { size = (100px, 100px); stack { id = k; role = slider; bind = model.x; unit = "ms" } }"#);
    assert!(e.contains("no model slot named `x`") || e.contains("has no property"), "{e}");
    let e = error(
        "model { x: number = 0.5 }\nscene { size = (100px, 100px); stack { id = k; role = slider; bind = model.x; nope = 1 } }",
    );
    assert!(e.contains("`stack` has no property `nope`"), "{e}");
    assert!(e.contains("available:"), "{e}");
}

#[test]
fn a_misspelled_slot_suggests_the_real_one() {
    let e = error(
        "model { attack: number = 0.1 }\nscene { size = (100px, 100px); stack { id = s; role = slider; bind = model.attak } }",
    );
    assert!(e.contains("no model slot named `attak`"), "{e}");
    assert!(e.contains("did you mean `attack`?"), "{e}");
}

#[test]
fn a_misspelled_element_suggests_the_real_one() {
    let e = error("scene { size = (100px, 100px); colunm { } }");
    assert!(e.contains("`colunm` is not an element"), "{e}");
    assert!(e.contains("did you mean `column`?"), "{e}");
}

#[test]
fn a_control_without_an_id_says_why_it_needs_one() {
    let e = error("model { x: number = 0.5 }\nscene { size = (100px, 100px); stack { bind = model.x; role = knob } }");
    assert!(e.contains("`stack` is bound, and needs an `id`"), "{e}");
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
    // The scene's own `size`, because the set of things that cost a frame has
    // shrunk twice over: an element that will not build is a placeholder now,
    // and a rig field that will not read is left at its default. What is left
    // is the parts no subtree owns and nothing can stand in for -- the
    // viewport the host opens at is one, and running off the end of a list
    // while computing it is a genuine mid-frame failure rather than a
    // simulated one.
    use fairlightui_lang::Hosted;
    let mut host = Hosted::new(
        Document::parse(
            "t.fui",
            r#"
let xs = [100px, 120px]
scene {
    size = (xs[floor(t)], 100px)
    stack { size = (10px, 10px); finish = { albedo = #3f3f3f } }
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
    assert_eq!(recovered.display.viewport.w, 120.0);
    assert_eq!(good.display.viewport.w, 100.0);
}

#[test]
fn the_model_holds_what_the_document_declared() {
    let doc = open("compressor.fui");
    assert!(matches!(doc.model.get("tab"), Some(Value::Int(0))));
    assert!(matches!(doc.model.get("input"), Some(Value::Num(n, _)) if *n == 0.5));
    assert!(doc.model.get("nope").is_none());
}

#[test]
fn a_palette_names_surfaces_rather_than_colours() {
    // A palette entry is a finish, because what a design system names is a
    // surface: the panel colour and the plastic it is made of are one
    // decision, and an accent is a window with a lamp behind it.
    let doc = Document::parse(
        "t.fui",
        r#"
palette {
    chassis = { albedo = #343434, material = matte_plastic }
    warning = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
}
scene {
    size = (100px, 100px)
    finish = chassis
    stack { size = (10px, 10px); finish = warning; elevation = 1px }
}
"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let lit = s.display.cmds.iter().filter(|c| c.finishes().any(|f| f.emits()));
    assert_eq!(lit.count(), 1, "the named lamp should light");
    // And the chassis carries its material, which is the half of a palette
    // entry that had nowhere to live before.
    let mats: Vec<_> = s.display.cmds.iter().flat_map(|c| c.finishes()).map(|f| f.material).collect();
    let plastic = doc.materials().find("matte_plastic").expect("the prelude's");
    assert!(mats.contains(&plastic), "{mats:?}");
}

#[test]
fn a_palette_colour_that_is_not_paint_is_corrected_where_it_is_written() {
    // Once, not at each use: the entry is resolved when the palette binds, so
    // an impossible reflectance is reported at the line that wrote it.
    let w = warnings("palette { oops = { albedo = #ff8a65 } }\nscene { size = (10px, 10px) }");
    assert!(w.contains("more than fell on it"), "{w}");
    assert!(w.contains("`emission`"), "{w}");
    assert!(w.to_lowercase().contains("warning"), "{w}");
    // The same colour as a light is not a mistake at all: there is no ceiling
    // on how bright a lamp is.
    assert_eq!(
        warnings("palette { ok = { emission = #ff8a65 * 6 } }\nscene { size = (10px, 10px) }"),
        ""
    );
}

#[test]
fn size_on_text_is_the_type_not_the_box() {
    // `size` is genuinely overloaded: a box's size elsewhere, the type's on a
    // `text`. Reading it as a box gave every
    // label a square the size of its font, so they all overflowed and the
    // swatch sheet's finish names ran into each other.
    let doc = Document::parse(
        "t.fui",
        r#"scene { size = (400px, 100px); text { content = "anodised_aluminium"; size = 6px } }"#,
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
fn text_takes_a_face_and_defaults_to_sans() {
    use fairlightui_core::text::Face;
    let doc = Document::parse(
        "t.fui",
        r#"scene { size = (400px, 100px); column {
            text { content = "-12.0 dB"; face = mono }
            text { content = "RATIO" }
        } }"#,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let faces: Vec<(String, Face)> = s
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            fairlightui_core::display::Cmd::Text { spec, .. } => {
                Some((spec.text.as_str().to_string(), spec.font.face))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        faces,
        [("-12.0 dB".to_string(), Face::Mono), ("RATIO".to_string(), Face::Sans)]
    );
}

#[test]
fn emoji_in_content_reach_the_display_list_whole() {
    // The text faces fall back to the emoji face when drawn, so all a
    // document must do is carry the characters, joiners and all.
    let doc = Document::parse(
        "t.fui",
        "scene { size = (400px, 100px); column {\n\
            text { content = \"REC \u{1F534} \u{1F469}\u{200D}\u{1F4BB}\" }\n\
            text { content = \"\u{1F680}\"; face = emoji }\n\
        } }",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let texts: Vec<String> = s
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            fairlightui_core::display::Cmd::Text { spec, .. } => Some(spec.text.as_str().to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(texts, ["REC \u{1F534} \u{1F469}\u{200D}\u{1F4BB}", "\u{1F680}"]);
}

/// The one text command in a scene: its spec and its box.
fn the_text(s: &fairlightui_core::scene::Scene) -> (fairlightui_core::text::TextSpec, fairlightui_core::geom::Rect) {
    s.display
        .cmds
        .iter()
        .find_map(|c| match c {
            fairlightui_core::display::Cmd::Text { spec, rect, .. } => Some((spec.clone(), *rect)),
            _ => None,
        })
        .expect("a text")
}

#[test]
fn wrap_on_text_wraps_the_text_and_lines_caps_it() {
    let doc = |props: &str| {
        Document::parse(
            "t.fui",
            format!(
                r#"scene {{ size = (400px, 200px); column {{ w = 60px
                    text {{ content = "one two three four five six seven"; {props} }}
                }} }}"#
            ),
        )
        .unwrap_or_else(|e| panic!("{e}"))
    };
    let (plain, plain_box) = the_text(&scene(&doc(""), 0.0));
    assert!(!plain.wrap);
    let (wrapped, wrapped_box) = the_text(&scene(&doc("wrap = true"), 0.0));
    assert!(wrapped.wrap);
    assert_eq!(wrapped.max_lines, None);
    assert!(wrapped_box.h > plain_box.h * 2.0, "a narrow column should make it several lines");
    assert!(wrapped_box.w <= 60.0);

    let (capped, capped_box) = the_text(&scene(&doc("lines = 2"), 0.0));
    assert!(capped.wrap, "a cap on lines wraps on its own");
    assert_eq!(capped.max_lines, Some(2));
    assert_eq!(capped.overflow, fairlightui_core::text::Overflow::Elide, "a cap is marked where it cuts");
    assert!((capped_box.h - plain_box.h * 2.0).abs() < 0.01, "{} vs two lines of {}", capped_box.h, plain_box.h);
}

#[test]
fn overflow_says_how_a_text_that_does_not_fit_is_cut() {
    use fairlightui_core::text::Overflow;
    let overflow = |props: &str| {
        let doc = Document::parse(
            "t.fui",
            format!(r#"scene {{ size = (100px, 20px); text {{ content = "BD_808_Punchy_Long_Tail_Room.wav"; w = 60px; {props} }} }}"#),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        the_text(&scene(&doc, 0.0)).0.overflow
    };
    // Unsaid, a single line clips at its box and a capped one elides.
    assert_eq!(overflow(""), Overflow::Clip);
    assert_eq!(overflow("lines = 1"), Overflow::Elide);
    assert_eq!(overflow("overflow = elide"), Overflow::Elide);
    assert_eq!(overflow("lines = 1; overflow = clip"), Overflow::Clip);
    let e = error(r#"scene { size = (10px, 10px); text { content = "x"; overflow = fade } }"#);
    assert!(e.contains("elide"), "the message should say what is allowed: {e}");
}

/// The one rect a one-element document draws.
fn the_rect(src: &str) -> (fairlightui_core::geom::Corners, fairlightui_core::finish::Finish) {
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    scene(&doc, 0.0)
        .display
        .cmds
        .iter()
        .find_map(|c| match c {
            fairlightui_core::display::Cmd::Rect { radius, finish, .. } => Some((*radius, *finish)),
            _ => None,
        })
        .expect("a rect")
}

#[test]
fn a_radius_is_one_for_every_corner_or_four_round_from_the_top_left() {
    use fairlightui_core::geom::Corners;
    let (one, _) = the_rect("scene { size = (100px, 50px); stack { size = (88px, 26px); finish = theme.bg_panel; radius = 6px } }");
    assert_eq!(one, Corners::uniform(6.0));
    let (four, _) = the_rect("scene { size = (100px, 50px); stack { size = (88px, 26px); finish = theme.bg_panel; radius = (12px, 2px, 12px, 2px) } }");
    assert_eq!(four, Corners { tl: 12.0, tr: 2.0, br: 12.0, bl: 2.0 });
    let e = error("scene { size = (10px, 10px); stack { finish = theme.bg_panel; radius = (1px, 2px, 3px) } }");
    assert!(e.contains("one length or four, given 3"), "{e}");
}

#[test]
fn an_albedo_may_be_a_gradient_between_two() {
    let (_, f) = the_rect(
        "scene { size = (100px, 50px); stack { size = (60px, 20px); finish = { albedo = linear(90deg, theme.text_label.albedo, #2b2b31) } } }",
    );
    let Brush::Linear { angle_deg, from, to } = f.albedo else { panic!("not a gradient: {:?}", f.albedo) };
    assert!((angle_deg - 90.0).abs() < 1e-4);
    assert_eq!(from.to_srgb8(), [0x98, 0x98, 0xa8, 0xff]);
    assert_eq!(to.to_srgb8(), [0x2b, 0x2b, 0x31, 0xff]);
    // Both ends are paint, held to the ceiling as one colour alone is.
    let e = error("scene { size = (10px, 10px); stack { finish = { albedo = linear(90deg, #ffffff, #000000) } } }");
    assert!(e.contains("albedo"), "{e}");
    let e = error("scene { size = (10px, 10px); stack { finish = { albedo = linear(#ffffff, #000000) } } }");
    assert!(e.contains("linear(angle, from, to)"), "{e}");
}

#[test]
fn lines_must_be_a_whole_count() {
    for bad in ["0", "1.5", "-2"] {
        let e = error(&format!(r#"scene {{ size = (10px, 10px); text {{ content = "x"; lines = {bad} }} }}"#));
        assert!(e.contains("lines"), "{bad}: {e}");
    }
}

#[test]
fn a_face_outside_the_bundled_ones_is_an_error() {
    let e = error(r#"scene { size = (10px, 10px); text { content = "x"; face = inter } }"#);
    assert!(e.contains("face"), "{e}");
    assert!(e.contains("mono"), "the message should say what is allowed: {e}");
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
fn reach(s: &fairlightui_core::scene::Scene) -> (f32, f32) {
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
    for name in ["swatches.fui", "compressor.fui", SHOWCASE].into_iter().chain(SHEETS) {
        let doc = open(name);
        let s = scene(&doc, 0.0);
        let r = reach(&s);
        assert!(r.0 <= s.display.viewport.w, "{name} overflows to the right: {r:?}");
        assert!(r.1 <= s.display.viewport.h, "{name} overflows the bottom: {r:?}");
    }
}

// ---------------------------------------------------------------------------
// The showcase: the reference sheet, five pages behind one `if`
// ---------------------------------------------------------------------------

/// Click a tab, which is the only way a document changes page.
fn turn_to(doc: &mut Document, ui: &mut Ui, page: usize) {
    let p = centre_of(doc, Id::new(&format!("page[{page}]/hit")));
    gesture(doc, ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(slot(doc, "page"), page as f32, "tab {page} did not take");
}

#[test]
fn every_page_of_the_showcase_fits_the_size_it_declares() {
    // The guard above only ever sees the page the document opens on, and a
    // page nobody has laid out is exactly where content hangs off the edge.
    let mut doc = open(SHOWCASE);
    let mut ui = Ui::new();
    for page in 0..5 {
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
    let mut doc = open(SHOWCASE);
    let mut ui = Ui::new();
    let showing = |d: &Document, id: Id| {
        scene(d, 0.0).display.semantics.iter().any(|e| e.id == Some(id))
    };
    assert!(!showing(&doc, Id::new("gain/hit")), "the knob belongs to the fourth page");

    turn_to(&mut doc, &mut ui, 3);
    assert!(showing(&doc, Id::new("gain/hit")), "the fourth page did not arrive");
    for i in 0..4 {
        assert!(showing(&doc, Id::new(&format!("cfg[{}]/hit", i.min(3)))), "slider {i} is missing");
    }
    // And the tabs are still there to come back on.
    turn_to(&mut doc, &mut ui, 0);
    assert!(!showing(&doc, Id::new("gain/hit")));
}

// ---------------------------------------------------------------------------
// The rig is a frame's, not a document's
// ---------------------------------------------------------------------------

#[test]
fn a_rig_field_may_read_the_model() {
    // Which is the whole of what the SHADING row needs, and a read rather than
    // a write: the model still has exactly one writer.
    let src = r#"
model { key: bool = true }
lighting { key_intensity = if model.key { 1.05 } else { 0 } }
scene {
    size = (100px, 40px)
    finish = theme.bg_panel
    stack { id = sw; size = (60px, 20px); bind = model.key; value = not model.key; role = button }
}
"#;
    let mut doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(scene(&doc, 0.0).lighting.key_intensity, 1.05);
    assert_eq!(doc.lighting().key_intensity, 1.05, "the seed is what it opened on");

    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("sw"));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(scene(&doc, 0.0).lighting.key_intensity, 0.0, "the key did not go out");
    // The seed does not move with it. It is the rig the document opened on,
    // and what a scene that never evaluated is lit by.
    assert_eq!(doc.lighting().key_intensity, 1.05);
}

#[test]
fn a_rig_typo_is_still_caught_at_load() {
    // The rig is evaluated per frame, so without the pass over it a misspelled
    // field would wait until the first frame to say so. It is a field-scope
    // repair now -- the frame is lit as though the line were not there -- so
    // it is strict that turns it back into a refusal.
    let src = "lighting { ambeint = 0.2 }\nscene { size = (10px, 10px) }";
    let Err(e) = Document::parse_strict("t.fui", src) else {
        panic!("a misspelled rig field should not load under strict");
    };
    assert!(e.contains("the rig has no `ambeint`"), "{e}");
    assert!(e.contains("ambient"), "it should suggest the real one: {e}");

    // And lax draws, with the rig it had.
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc.lighting().ambient, fairlightui_core::lighting::Lighting::STUDIO.ambient);
}

#[test]
fn a_frame_says_whether_it_read_the_clock() {
    let read = |src: &str| {
        let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
        doc.scene(1.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
        doc.reads_clock()
    };
    assert!(!read("scene { size = (10px, 10px); stack { w = 4px } }"));
    assert!(read("scene { size = (10px, 10px); stack { w = 4px + sin(t) * 1px } }"));
    // And in the rig, which is evaluated with the frame.
    assert!(read("lighting { key_azimuth = t * 1deg }\nscene { size = (10px, 10px) }"));
}

#[test]
fn a_dark_metal_is_reported_and_a_bright_one_is_not() {
    let warned = |albedo: &str| {
        let src = format!(
            "materials {{ steel = {{ roughness = 0.3, metallic = 1 }} }}\n\
             scene {{ size = (10px, 10px); stack {{ size = (4px, 4px); finish = {{ albedo = {albedo}, material = steel }} }} }}\n"
        );
        warnings(&src).contains("darker than any metal")
    };
    assert!(warned("#424648"), "a dark grey is no metal");
    assert!(!warned("#c8c8c8"), "a light grey is aluminium");
}

#[test]
fn the_key_takes_a_colour() {
    let rig = |src: &str| {
        Document::parse("t.fui", format!("lighting {{ {src} }}\nscene {{ size = (10px, 10px) }}"))
            .unwrap_or_else(|e| panic!("{e}"))
    };
    assert_eq!(rig("").lighting().key_color, Color::WHITE, "the prelude's key is white");
    assert_eq!(rig("key_color = #ffc890").lighting().key_color, Color::hex(0xffc890));

    // Black is no colour of light; it is reported and the key stays white,
    // rather than going out or failing the frame.
    let black = rig("key_color = #000000");
    assert_eq!(black.lighting().key_color, Color::WHITE);
    assert!(black.take_warnings().iter().any(|w| w.contains("the colour of a light")));

    let number = rig("key_color = 0.5");
    assert_eq!(number.lighting().key_color, Color::WHITE);
    assert!(number.take_warnings().iter().any(|w| w.contains("`key_color` is a colour")));
}

#[test]
fn normalize_rebalances_the_key_against_the_ambient() {
    // It used to be a no-op that confirmed the default, which was harmless
    // while a rig was fixed. A rig that reads the model is not fixed, and then
    // it is the difference between switching the key off and going dark, and
    // switching it off while the ambient takes over the exposure.
    let rig = |src: &str| {
        Document::parse("t.fui", format!("lighting {{ {src} }}\nscene {{ size = (10px, 10px) }}"))
            .unwrap_or_else(|e| panic!("{e}"))
    };
    let on = rig("key_intensity = 2; ambient = 0.5; normalize");
    assert!((on.lighting().flat_irradiance() - 1.0).abs() < 1e-6);

    let off = rig("key_intensity = 3; ambient = 0.5");
    assert!(off.lighting().flat_irradiance() > 1.5, "{}", off.lighting().flat_irradiance());
    assert_eq!(off.lighting().ambient, 0.5, "left alone, the numbers are the ones written");

    // A value that is not true or false is reported and normalizes nothing,
    // rather than meaning true.
    let bad = rig("key_intensity = 3; ambient = 0.5; normalize = 5");
    assert!(bad.lighting().flat_irradiance() > 1.5, "{}", bad.lighting().flat_irradiance());
    assert!(bad.take_warnings().iter().any(|w| w.contains("`normalize` is true or false")));
}

#[test]
fn the_shading_row_switches_the_rig_the_showcase_declares() {
    let mut doc = open(SHOWCASE);
    let mut ui = Ui::new();
    let lit = scene(&doc, 0.0).lighting;
    assert!(lit.key_intensity > 1.0 && lit.ambient > 0.0 && lit.bloom_strength > 0.0);

    let toggle = |doc: &mut Document, ui: &mut Ui, i: usize| {
        let p = centre_of(doc, Id::new(&format!("layer[{i}]/hit")));
        gesture(doc, ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    };

    // Two off, and the caption counts them out of the same table the row is
    // built from.
    toggle(&mut doc, &mut ui, 4);
    toggle(&mut doc, &mut ui, 5);
    let s = scene(&doc, 0.0);
    assert_eq!(s.lighting.ao_strength, 0.0);
    assert_eq!(s.lighting.shadow_strength, 0.0, "the AO switch left the shadows on");
    assert_eq!(s.lighting.bloom_strength, 0.0);
    assert!(said(&s, "2 layers off"), "the caption should count them");

    // The rest, and then there is no light at all -- not flat paint. Only the
    // things that make their own are left.
    for i in 0..4 {
        toggle(&mut doc, &mut ui, i);
    }
    let dark = scene(&doc, 0.0).lighting;
    assert_eq!(dark.key_intensity, 0.0);
    assert_eq!(dark.ambient, 0.0);
    assert_eq!(dark.specular, 0.0);
    assert_eq!(dark.relief, 0.0);
    assert!(said(&scene(&doc, 0.0), "no light at all; only what makes its own"));

    // The row goes dark with it and still routes: hit-testing reads the
    // semantics plane and does not care how lit a control is. Everything back
    // on but the ambient, which is a button nobody could see being pressed.
    for i in [0, 2, 3, 4, 5] {
        toggle(&mut doc, &mut ui, i);
    }
    let s = scene(&doc, 0.0);
    assert!(s.lighting.key_intensity > 1.0, "the invisible buttons still worked");
    assert_eq!(s.lighting.ambient, 0.0);
    assert!(said(&s, "without the fill that stops a face going black"));
}

/// Whether the frame draws this exact string anywhere.
fn said(s: &fairlightui_core::scene::Scene, text: &str) -> bool {
    s.display.cmds.iter().any(|c| match c {
        fairlightui_core::display::Cmd::Text { spec, .. } => spec.text.as_str() == text,
        _ => false,
    })
}

#[test]
fn a_slider_moves_the_key_light() {
    // A control bound to a slot the `lighting` block reads relights the whole
    // frame, and nothing about the slider knows that is what it does: the rig
    // is data like everything else.
    let mut doc = open(SHOWCASE);
    let mut ui = Ui::new();
    turn_to(&mut doc, &mut ui, 4);

    let studio = scene(&doc, 0.0).lighting;
    assert!((studio.key_azimuth_deg + 15.0).abs() < 0.5, "{}", studio.key_azimuth_deg);
    assert!((studio.key_elevation_deg - 55.0).abs() < 0.5, "{}", studio.key_elevation_deg);

    // Press, then drag right twice: the azimuth follows, which is the claim.
    // Where the press itself lands is the track's business, so the assertion
    // is between the two moves rather than against the studio angle.
    let p = centre_of(&doc, Id::new("az/hit"));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(p.offset(30.0, 0.0), 0.1)]);
    let a = scene(&doc, 0.0).lighting;
    gesture(&mut doc, &mut ui, &[Event::moved(p.offset(60.0, 0.0), 0.2)]);
    let b = scene(&doc, 0.0).lighting;

    assert!(b.key_azimuth_deg > a.key_azimuth_deg, "{} then {}", a.key_azimuth_deg, b.key_azimuth_deg);
    assert_eq!(b.key_elevation_deg, studio.key_elevation_deg, "the elevation is a different slot");
    // And the key still lights: the SHADING row's switch is untouched by this.
    assert!(b.key_intensity > 1.0);
}

/// A rig field, named by the slider that writes it.
type RigField = (&'static str, fn(&fairlightui_core::lighting::Lighting) -> f32);

#[test]
fn every_field_of_the_rig_is_on_a_slider() {
    // The RIG page is eighteen `slider`s bound to eighteen slots the `lighting`
    // block reads. Nothing on it is a rig control in the sense of a widget that
    // knows about light, which is the claim worth pinning: drag each one and
    // the field it names moves, and nothing else does.
    let mut doc = open(SHOWCASE);
    let mut ui = Ui::new();
    turn_to(&mut doc, &mut ui, 4);

    // The two added with the soft shadows open at the studio rig's values, as
    // every other slot does; the model holds them as fractions of their range.
    let opened = scene(&doc, 0.0).lighting;
    let studio = fairlightui_core::lighting::Lighting::STUDIO;
    assert!((opened.key_softness_deg - studio.key_softness_deg).abs() < 0.01, "{}", opened.key_softness_deg);
    assert_eq!(opened.shadow_strength, studio.shadow_strength);
    // And the studio's four.
    assert!((opened.studio_sweep - studio.studio_sweep).abs() < 1e-4, "{}", opened.studio_sweep);
    assert!((opened.studio_floor - studio.studio_floor).abs() < 1e-4, "{}", opened.studio_floor);
    assert!((opened.studio_card - studio.studio_card).abs() < 1e-4, "{}", opened.studio_card);
    assert!((opened.studio_horizon_deg - studio.studio_horizon_deg).abs() < 1e-3, "{}", opened.studio_horizon_deg);

    // Every slider, and the field it should move. `az` and `elev` have their
    // own test; these are the sixteen magnitudes.
    let fields: [RigField; 16] = [
        ("key_i", |l| l.key_intensity),
        ("soft_i", |l| l.key_softness_deg),
        ("shadow_i", |l| l.shadow_strength),
        ("amb_i", |l| l.ambient),
        ("exposure", |l| l.exposure),
        ("spec_i", |l| l.specular),
        ("relief_i", |l| l.relief),
        ("ao_i", |l| l.ao_strength),
        ("ao_r", |l| l.ao_radius),
        ("bloom_i", |l| l.bloom_strength),
        ("bloom_t", |l| l.bloom_threshold),
        ("bloom_r", |l| l.bloom_radius),
        ("sweep", |l| l.studio_sweep),
        ("floor", |l| l.studio_floor),
        ("card", |l| l.studio_card),
        ("horizon", |l| l.studio_horizon_deg),
    ];

    for (id, read) in fields {
        let before = scene(&doc, 0.0).lighting;
        let p = centre_of(&doc, Id::new(&format!("{id}/hit")));
        // Press, then drag right: where the press lands is the track's
        // business, so the comparison is across the move.
        gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(p, 0.1)]);
        let pressed = scene(&doc, 0.0).lighting;
        gesture(
            &mut doc,
            &mut ui,
            &[Event::moved(p.offset(40.0, 0.0), 0.2), Event::up(p, 0.3)],
        );
        let after = scene(&doc, 0.0).lighting;

        assert!(read(&after) > read(&pressed), "`{id}` did not move: {} then {}", read(&pressed), read(&after));
        // The angles are a different pair of slots, and nothing else on the
        // page writes them.
        assert_eq!(after.key_azimuth_deg, before.key_azimuth_deg, "`{id}` moved the key");
        assert_eq!(after.key_elevation_deg, before.key_elevation_deg, "`{id}` moved the key");
    }
}

#[test]
fn a_switch_gates_the_slider_rather_than_replacing_it() {
    // The SHADING row zeroes a field the RIG page sets, so a layer can be taken
    // out and put back without losing where its slider was.
    let mut doc = open(SHOWCASE);
    let mut ui = Ui::new();
    let lit = scene(&doc, 0.0).lighting.key_intensity;
    assert!(lit > 1.0);

    let p = centre_of(&doc, Id::new("layer[0]/hit"));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(scene(&doc, 0.0).lighting.key_intensity, 0.0);

    gesture(&mut doc, &mut ui, &[Event::down(p, 0.2), Event::up(p, 0.3)]);
    assert_eq!(scene(&doc, 0.0).lighting.key_intensity, lit, "the level did not come back");
}

#[test]
fn the_shading_row_is_switches_and_quieter_than_the_tabs() {
    // Six lit accents is a lot of glare from something that is chrome rather
    // than content, so the row is switches, which glow at about a quarter of
    // a lit button, rather than buttons turned down.
    let doc = open(SHOWCASE);
    let s = scene(&doc, 0.0);
    let face = |id: Id| {
        s.display.cmds.iter().find(|c| c.id() == Some(id)).expect("drawn").clone()
    };
    let glow = |c: &fairlightui_core::display::Cmd| match c {
        fairlightui_core::display::Cmd::Rect { finish, .. } => finish.emission.luminance(),
        other => panic!("a switch's face is a rect, not {other:?}"),
    };
    let switch = face(Id::new("layer[0]/hit"));
    let tab = face(Id::new("page[0]/hit"));
    let r = switch.rect().expect("a face has a box");
    assert_eq!((r.w, r.h), (58.0, 20.0));
    assert_eq!(switch.physical().unwrap().dim, 1.0, "nothing turns the row down");
    assert!(glow(&switch) > 0.0, "the layer is on, and lit");
    assert!(glow(&switch) < glow(&tab) / 3.0, "the switch is not quieter than the tab");
}

#[test]
fn a_baseline_series_straddles_its_baseline() {
    // A flat list of numbers is a series about the centre line, so a positive
    // sample draws above it and a negative below. Written the other way round
    // every positive column asked for a negative height and collapsed to
    // `MIN_COLUMN_SPAN`, which made half of a waveform a hairline.
    let src = "scene { size = (100px, 100px); finish = theme.bg_panel
                 columns { data = [0.8, -0.8]; w = 80px; h = 80px; finish = theme.text_label } }";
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
    let src = r#"scene { size = (100px, 40px); finish = theme.bg_panel
                 text { content = "156K"; w = 34px; align = right } }"#;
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

/// `dome` and `dome(angle)` are one property with an optional argument.
///
/// The angle is the one the rim makes with the plane it sits on, and it is the
/// only profile whose argument is an angle rather than a length -- the other
/// two take the width of a ramp. Each is told about its own unit.
#[test]
fn a_dome_may_be_given_the_angle_its_rim_meets_the_plane_at() {
    use fairlightui_core::relief::Profile;
    let profile = |written: &str| {
        let src = format!(
            "scene {{ size = (60px, 60px); finish = theme.bg_panel
               stack {{ size = (40px, 40px); radius = 20px; finish = theme.bg_panel
                        elevation = 4px; profile = {written} }} }}"
        );
        let doc = Document::parse_strict("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
        let mut m = FixedMetrics::default();
        let s = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{written}: {e}"));
        s.display
            .cmds
            .iter()
            .filter_map(|c| c.physical().map(|p| p.profile))
            .find(|p| !matches!(p, Profile::Flat))
            .unwrap_or_else(|| panic!("{written}: no shaped element"))
    };

    assert_eq!(profile("dome"), Profile::Dome(None));
    let Profile::Dome(Some(a)) = profile("dome(25deg)") else { panic!("a capped dome") };
    assert!((a - 25f32.to_radians()).abs() < 1e-5, "{a}");
    // An angle is an angle however it is written, as everywhere else.
    let Profile::Dome(Some(b)) = profile("dome(22.9183deg)") else { panic!("a capped dome") };
    assert!((b - 0.4).abs() < 1e-5, "{b}");

    // And the refusals, each naming what it wanted. The first and third are
    // the check pass's, which sees the argument and its unit before a frame;
    // the second is the reader's, since 90 degrees is a perfectly good angle
    // and only the property knows it is not a rim.
    for (written, wanted) in [
        ("dome(4px)", "is an angle, and this is a number in px"),
        ("dome(90deg)", "between 0 and 90 degrees"),
        ("bevel(2deg)", "is a length, and this is a number in deg"),
    ] {
        let src = format!(
            "scene {{ size = (60px, 60px)
               stack {{ size = (40px, 40px); elevation = 4px; profile = {written} }} }}"
        );
        // Either reporter is a refusal under `--strict`, and which one it is
        // is the point: the check pass runs at load, the reader when a frame
        // wants the value.
        let e = match Document::parse_strict("t.fui", &src) {
            Err(e) => e,
            Ok(doc) => {
                let mut m = FixedMetrics::default();
                doc.scene(0.0, &mut m)
                    .err()
                    .unwrap_or_else(|| panic!("`{written}` should be refused"))
            }
        };
        assert!(e.contains(wanted), "`{written}`: {e}");
    }
}

/// A cylinder is written with the way its axis runs, and may be given the
/// angle its rim meets the plane at, as a dome may.
#[test]
fn a_cylinder_is_written_with_its_axis() {
    use fairlightui_core::relief::{Axis, Profile};
    let profile = |written: &str| {
        let src = format!(
            "scene {{ size = (60px, 60px); finish = theme.bg_panel
               stack {{ size = (40px, 20px); radius = 10px; finish = theme.bg_panel
                        elevation = 4px; profile = {written} }} }}"
        );
        let doc = Document::parse_strict("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
        let mut m = FixedMetrics::default();
        let s = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{written}: {e}"));
        s.display
            .cmds
            .iter()
            .filter_map(|c| c.physical().map(|p| p.profile))
            .find(|p| !matches!(p, Profile::Flat))
            .unwrap_or_else(|| panic!("{written}: no shaped element"))
    };
    assert_eq!(profile("cylinder(horizontal)"), Profile::Cylinder(Axis::Horizontal, None));
    assert_eq!(profile("cylinder(vertical)"), Profile::Cylinder(Axis::Vertical, None));
    let Profile::Cylinder(Axis::Horizontal, Some(a)) = profile("cylinder(horizontal, 25deg)") else {
        panic!("a capped cylinder")
    };
    assert!((a - 25f32.to_radians()).abs() < 1e-5, "{a}");

    for (written, wanted) in [
        ("cylinder(sideways)", "a cylinder's axis is one of horizontal, vertical, and this is `sideways`"),
        ("cylinder(2px)", "a cylinder's axis is a name, and this is a number in px"),
        ("cylinders(vertical)", "cylinder(axis)"),
        ("cylinder(vertical, 4px)", "a cylinder's rim is an angle, and this is a number in px"),
        ("cylinder(vertical, 90deg)", "between 0 and 90 degrees"),
        ("cylinder(vertical, 20deg, 2)", "takes at most 2 arguments"),
    ] {
        let src = format!(
            "scene {{ size = (60px, 60px)
               stack {{ size = (40px, 40px); elevation = 4px; profile = {written} }} }}"
        );
        let e = match Document::parse_strict("t.fui", &src) {
            Err(e) => e,
            Ok(doc) => {
                let mut m = FixedMetrics::default();
                doc.scene(0.0, &mut m)
                    .err()
                    .unwrap_or_else(|| panic!("`{written}` should be refused"))
            }
        };
        assert!(e.contains(wanted), "`{written}`: {e}");
    }
}

/// The check pass and the reader agree on how many arguments a form takes:
/// what one refuses at load the other refuses at a frame, and what one takes
/// the other does. They disagreed in three ways, which the Lean model's
/// rules for a written form found (see `botdocs/formal.md`).
#[test]
fn a_form_has_the_arguments_both_halves_say() {
    let load = |prop: &str, written: &str| {
        let src = format!(
            "scene {{ size = (60px, 60px)
               stack {{ size = (40px, 40px); elevation = 4px; {prop} = {written} }} }}"
        );
        // What the check pass says, and what a frame says once it is past.
        let checked = Document::parse_strict("t.fui", &src).err();
        let doc = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{written}: {e}"));
        (checked, doc.take_warnings().concat())
    };
    // An argument past the ones a form reads was refused at load and drawn
    // without at a frame; both refuse it now.
    for written in ["bevel(2px, 3px)", "dome(25deg, 1px)", "cylinder(vertical, 20deg, 2)"] {
        let (checked, read) = load("profile", written);
        assert!(checked.is_some_and(|e| e.contains("takes")), "`{written}` at load");
        assert!(read.contains("takes"), "`{written}` at a frame: {read}");
    }
    // A form of no arguments, and an edge of two or three sides, the reader
    // refused and the check pass let through; both refuse them now.
    for (prop, written, wanted) in [
        ("profile", "bevel()", "is flat, dome"),
        ("transition", "spring()", "is none, spring(time)"),
        ("profile", "edge(none, none)", "takes one side or four, given 2"),
    ] {
        let (checked, read) = load(prop, written);
        assert!(checked.is_some_and(|e| e.contains(wanted)), "`{written}` at load");
        assert!(read.contains(wanted), "`{written}` at a frame: {read}");
    }
    // An axis is a setting, which a string of its text is too: the check
    // pass took one, and now the reader does.
    let (checked, read) = load("profile", "cylinder(\"horizontal\")");
    assert!(checked.is_none(), "{checked:?}");
    assert!(read.is_empty(), "{read}");
}

/// `own`, and `own` less a length, are a travel's distance and nothing
/// else's: the check pass holds them to a travel's own want, by their type,
/// as the reader does by their value, rather than letting any form's
/// argument be one by how it is written. And a carve is checked for the
/// one field it needs at load, as the reader holds it at a frame.
#[test]
fn own_is_a_travels_distance_and_a_carve_needs_its_by() {
    let load = |written: &str| {
        let src = format!(
            "let less = own - 48px
             let gapped = {{ gap = 2px }}
             scene {{ size = (100px, 100px)
               stack {{ size = (60px, 60px); elevation = 4px; {written} }}
               stack {{ id = knob; size = (20px, 20px) }} }}"
        );
        let checked = Document::parse_strict("t.fui", &src).err();
        let doc = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{written}: {e}"));
        (checked, doc.take_warnings().concat())
    };
    // `own` where a profile's width goes was let through at load and refused
    // at every frame; both refuse it now.
    for written in ["profile = bevel(own)", "profile = bevel(own - 2px)", "profile = groove(less)"] {
        let (checked, read) = load(written);
        assert!(checked.is_some_and(|e| e.contains("a profile's width is a length")), "`{written}` at load");
        assert!(read.contains("a profile's width is a length"), "`{written}` at a frame: {read}");
    }
    // `own` less a length is typed as what it evaluates to, which a travel
    // takes held in a binding as it takes it written.
    for written in ["travel = vertical(less)", "travel = vertical(own - 48px)", "travel = horizontal(own)"] {
        let (checked, read) = load(written);
        assert!(checked.is_none(), "`{written}`: {checked:?}");
        assert!(read.is_empty(), "`{written}`: {read}");
    }
    // A second distance the check pass refused and the reader left unread;
    // both refuse it now.
    let (checked, read) = load("travel = vertical(20px, 3px)");
    assert!(checked.is_some_and(|e| e.contains("takes one argument, given 2")));
    assert!(read.contains("takes one argument, given 2"), "{read}");
    // A carve held in a binding without its `by` was let through at load.
    let (checked, read) = load("carve = gapped");
    assert!(checked.is_some_and(|e| e.contains("a carve needs a `by`")));
    assert!(read.contains("a carve needs a `by`"), "{read}");
}

/// A whole number stays whole wherever it is bound or joined: a `number`
/// is any number with no unit, whole or not. So a `number` where a whole
/// number is wanted could be one, which a normal check takes and the frame
/// holds to being one, and a complete check refuses.
#[test]
fn a_whole_number_stays_whole_where_its_type_says_number() {
    let src = |ix: &str| format!("scene {{ size = (100px, 20px); let xs = [1, 2, 3]; let n = if true {{ 1 }} else {{ 2.5 }}; text {{ content = \"{{xs[{ix}]}}\" }} }}");
    assert_eq!(strictly(&src("n")), "");
    assert!(completely(&src("n")).contains("an index is a whole number, and this is a bare number"), "{}", completely(&src("n")));
    // Held whole, a sum past an `i64` is said where it runs, as one of the
    // magnitudes no type says.
    let src = "let n = if true { 9223372036854775807 } else { 0.5 }\nscene { size = (100px, 20px); text { content = \"{n + 1}\" } }";
    assert!(strictly(src).contains("is past the largest"), "{}", strictly(src));
}

/// A form, a gradient and a record held in a binding are held to the want
/// where they are read by their types, as where they are written: a form's
/// arguments, a gradient's, a finish's fields and an edge's. Held in a
/// binding, each was let through at load and refused at every frame.
#[test]
fn a_form_or_a_record_held_in_a_binding_is_checked_where_it_is_read() {
    for (lets, written, wanted) in [
        ("let b = bevel(\"x\")", "profile = b", "a profile's width is a length"),
        ("let s = spring(2px)", "transition = s", "a spring's time is a time"),
        ("let g = linear(1px, #808080, #808080)", "finish = { albedo = g }", "a gradient's angle is an angle"),
        ("let f = { albedo = 2px }", "finish = f", "a finish's `albedo` is a colour"),
        ("let f = { gloss = #808080 }", "finish = f", "a finish has no `gloss`"),
        ("let f = { material = plastique }", "finish = f", "no material named `plastique`"),
        ("let side = { cove = \"a\", round = 4px, meet = 30pct }", "profile = edge(side)", "an edge's `cove` is a length or a percentage"),
        ("let side = { cove = 2px, round = 4px }", "profile = edge(side)", "an edge needs a `meet`"),
    ] {
        let src = format!(
            "{lets}
             scene {{ size = (60px, 60px)
               stack {{ w = 40px; h = 40px; elevation = 4px; {written} }} }}"
        );
        let e = Document::parse_strict("t.fui", &src).err().unwrap_or_else(|| panic!("`{written}` should be refused at load"));
        assert!(e.contains(wanted), "`{written}`: {e}");
    }
}

/// A tuple held in a binding says how many it holds and which is which, as
/// one written in place does: a pair is two, edges one, two or four, corners
/// four, an outline a width and then a finish. Each of the refused was let
/// through at load and refused at every frame, its type a list of any length
/// of the join of its elements. How many carves a list holds is known where
/// it is written.
#[test]
fn a_list_held_in_a_binding_says_how_many_it_holds_and_which_is_which() {
    let carves = (0..9).map(|_| "{ by = k }").collect::<Vec<_>>().join(", ");
    for (lets, written, wanted) in [
        ("let s = (10px, 10px, 10px)".to_string(), "size = s", "`size` is two lengths, and this is a tuple of 3"),
        ("let p = (1px, 2px, 3px)".to_string(), "padding = p", "`padding` is one, two or four lengths, and this is a tuple of 3"),
        ("let r = (1px, 2px)".to_string(), "radius = r", "`radius` is one length or four, and this is a tuple of 2"),
        ("let b = (theme.bg_panel, 1px)".to_string(), "border = b", "`border` is a length"),
        ("let b = (1px, theme.bg_panel, 1px)".to_string(), "border = b", "`border` is a width and a finish, and this is a tuple of 3"),
        ("let c = 0".to_string(), &format!("carve = [{carves}]"), "a box has 9 carves, and the most is 8"),
    ] {
        let src = format!(
            "{lets}
             scene {{ size = (60px, 60px)
               stack {{ id = k; size = (4px, 4px) }}
               stack {{ w = 40px; h = 40px; elevation = 4px; {written} }} }}"
        );
        let e = Document::parse_strict("t.fui", &src).err().unwrap_or_else(|| panic!("`{written}` should be refused at load"));
        assert!(e.contains(wanted), "`{written}`: {e}");
    }
    // Tuples of as many are a tuple of that many, and of different lengths
    // one of the two, each of which is read.
    for (lets, written) in [
        ("let p = if model.on { (1px, 2px) } else { (3px, 4px) }", "padding = p"),
        ("let p = if model.on { (1px, 2px) } else { (1px, 2px, 3px, 4px) }", "padding = p"),
        ("let b = (1px, theme.bg_panel)", "border = b"),
        ("let s = (50pct, 10px)", "size = s"),
    ] {
        let src = format!(
            "model {{ on: bool = false }}
             {lets}
             scene {{ size = (60px, 60px)
               stack {{ w = 40px; h = 40px; elevation = 4px; {written} }} }}"
        );
        let doc = Document::parse_strict("t.fui", &src).unwrap_or_else(|e| panic!("`{lets}`: {e}"));
        let _ = scene(&doc, 0.0);
    }
}

/// An edge is written as one record for every side or four for top, right,
/// bottom and left, `none` being a side with no edge.
#[test]
fn an_edge_is_written_as_one_side_or_four() {
    use fairlightui_core::relief::{Edge, Measure, Profile};
    let profile = |written: &str| {
        let src = format!(
            "let soft = {{ cove = 2px, round = 4px, meet = 30pct }}
             scene {{ size = (60px, 60px); finish = theme.bg_panel
               stack {{ size = (40px, 20px); radius = 4px; finish = theme.bg_panel
                        elevation = 4px; profile = {written} }} }}"
        );
        let doc = Document::parse_strict("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
        let mut m = FixedMetrics::default();
        let s = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{written}: {e}"));
        let snapshot = s.display.snapshot();
        let p = s
            .display
            .cmds
            .iter()
            .filter_map(|c| c.physical().map(|p| p.profile))
            .find(|p| !matches!(p, Profile::Flat))
            .unwrap_or_else(|| panic!("{written}: no shaped element"));
        (p, snapshot)
    };
    let soft = Edge { cove: Measure::Px(2.0), round: Measure::Px(4.0), meet: Measure::Pct(0.3), angle: None, plateau_radius: 0.0 };

    let (p, snap) = profile("edge(soft)");
    assert_eq!(p, Profile::Edge([Some(soft); 4]));
    assert!(snap.contains(" edge=2.00/4.00/30.00%"), "{snap}");

    let (p, snap) = profile("edge(soft, none, { cove = 0px, round = 100pct, meet = 0pct, angle = 30deg }, none)");
    let Profile::Edge([Some(t), None, Some(b), None]) = p else { panic!("{p:?}") };
    assert_eq!(t, soft);
    assert_eq!((b.cove, b.round, b.meet), (Measure::Px(0.0), Measure::Pct(1.0), Measure::Pct(0.0)));
    assert!((b.angle.unwrap() - 30f32.to_radians()).abs() < 1e-5);
    assert!(snap.contains(" edge=(2.00/4.00/30.00%,none,0.00/100.00%/0.00%/30.00deg,none)"), "{snap}");

    let (p, snap) = profile("edge({ cove = 2px, round = 4px, meet = 30pct, plateau_radius = 6px })");
    assert_eq!(p, Profile::Edge([Some(Edge { plateau_radius: 6.0, ..soft }); 4]));
    assert!(snap.contains(" edge=2.00/4.00/30.00%/r6.00"), "{snap}");

    for (written, wanted) in [
        ("edge(soft, soft)", "`edge` takes one side or four, given 2"),
        ("edge(2px)", "a side of an edge is a record or `none`"),
        ("edge({ cove = 2px, round = 4px })", "an edge needs a `meet`"),
        ("edge({ cove = 2px, round = 4px, meet = 1pct, curve = 2 })", "an edge has no `curve`"),
        ("edge({ cove = 2deg, round = 4px, meet = 1pct })", "an edge's `cove` is a length or a percentage"),
        ("edge({ cove = -2px, round = 4px, meet = 1pct })", "an edge's `cove` is not negative"),
        ("edge({ cove = 2px, round = 4px, meet = 1pct, angle = 90deg })", "between 0 and 90 degrees"),
        ("edge({ cove = 0px, round = 4px, meet = 50pct })", "an edge with no `cove` meets at the plane"),
        ("edge({ cove = 2px, round = 4px, meet = 1pct, plateau_radius = 50pct })", "an edge's `plateau_radius` is a length"),
        ("edge({ cove = 2px, round = 4px, meet = 1pct, plateau_radius = -1px })", "not negative"),
        ("edges(soft)", "edge(side)"),
    ] {
        let src = format!(
            "let soft = {{ cove = 2px, round = 4px, meet = 30pct }}
             scene {{ size = (60px, 60px)
               stack {{ size = (40px, 40px); elevation = 4px; profile = {written} }} }}"
        );
        let e = match Document::parse_strict("t.fui", &src) {
            Err(e) => e,
            Ok(doc) => {
                let mut m = FixedMetrics::default();
                doc.scene(0.0, &mut m)
                    .err()
                    .unwrap_or_else(|| panic!("`{written}` should be refused"))
            }
        };
        assert!(e.contains(wanted), "`{written}`: {e}");
    }
}

/// A carve names another node by its id, with a gap and an edge, one record
/// or a list of them; the cut is that node's outline grown by the gap, and a
/// node the carve names may come after it, or be one repetition of a `for`.
#[test]
fn a_carve_names_the_node_it_cuts_out() {
    let cuts = |written: &str| {
        let src = format!(
            "scene {{ size = (100px, 100px)
               stack {{ at = (0px, 0px); size = (60px, 60px); finish = theme.bg_panel; {written} }}
               stack {{ id = knob; at = (40px, 40px); size = (20px, 20px); radius = 10px; finish = theme.bg_panel }}
               for i in [0, 1] {{ stack {{ id = (dot, i); at = (0px, 50px); size = (4px, 4px) }} }} }}"
        );
        let doc = Document::parse_strict("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
        let mut m = FixedMetrics::default();
        let s = doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{written}: {e}"));
        s.display.snapshot()
    };
    let snap = cuts("carve = { by = knob, gap = 2px }");
    assert!(snap.contains(" cut=(38.00, 38.00) 24.00x24.00/r=12.00\n"), "{snap}");
    let snap = cuts("carve = { by = knob, fillet = 4px }");
    assert!(snap.contains(" cut=(40.00, 40.00) 20.00x20.00/r=10.00/fillet=4.00\n"), "{snap}");
    let snap = cuts("carve = [{ by = knob, edge = { cove = 0px, round = 3px, meet = 0pct } }, { by = (dot, 1) }]");
    assert!(snap.contains(" cut=(40.00, 40.00) 20.00x20.00/r=10.00/edge=0.00/3.00/0.00% cut=(0.00, 50.00) 4.00x4.00\n"), "{snap}");

    for (written, wanted) in [
        ("carve = knob", "`carve` is a record, or a list of them"),
        ("carve = [knob]", "a carve is a record"),
        ("carve = { gap = 2px }", "a carve needs a `by`"),
        ("carve = { by = knob, gap = 2 }", "a carve's `gap` is a length"),
        ("carve = { by = knob, fillet = 20pct }", "a carve's `fillet` is a length"),
        ("carve = [{ by = knob }, { by = knob }, { by = knob }, { by = knob }, { by = knob }, { by = knob }, { by = knob }, { by = knob }, { by = knob }]", "a box has 9 carves, and the most is 8"),
        ("carve = { by = knob, depth = 2px }", "a carve has no `depth`"),
        ("carve = { by = knob, edge = 2px }", "a carve's `edge` is a record or `none`"),
    ] {
        let (checked, read) = carved("", written);
        assert!(checked.is_some_and(|e| e.contains(wanted)), "`{written}` at load");
        assert!(read.contains(wanted), "`{written}` at a frame: {read}");
    }
    // Which ids the scene has is known only when it is built, and the check
    // pass has no magnitudes, so a `by` naming no node and a negative length
    // are refused at a frame and not at load.
    for (written, wanted) in [
        ("carve = { by = nobody }", "a carve's `by` names no node in the scene"),
        ("carve = { by = knob, gap = -2px }", "a carve's `gap` is not negative"),
        ("carve = { by = knob, fillet = -1px }", "a carve's `fillet` is not negative"),
    ] {
        let (checked, read) = carved("", written);
        assert!(checked.is_none(), "`{written}`: {checked:?}");
        assert!(read.contains(wanted), "`{written}` at a frame: {read}");
    }
}

/// What a strict load of a stack carved by `written`, with `lets` bound and
/// a knob to carve by, refuses, and what a lenient load of it says at a
/// frame.
fn carved(lets: &str, written: &str) -> (Option<String>, String) {
    let src = carving(lets, written);
    let checked = Document::parse_strict("t.fui", &src).err();
    let doc = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{written}: {e}"));
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{written}: {e}"));
    (checked, doc.take_warnings().concat())
}

/// A document of a stack carved by `written`, with `lets` bound, a model of
/// a bool and a `number` that is not whole, and a knob to carve by.
fn carving(lets: &str, written: &str) -> String {
    format!(
        "model {{ on: bool = false; n: number = 2.5 }}
         {lets}
         scene {{ size = (100px, 100px)
           stack {{ size = (60px, 60px); finish = theme.bg_panel; {written} }}
           stack {{ id = knob; size = (20px, 20px) }} }}"
    )
}

/// A carve is checked where its type says it is wrong, held in a binding or
/// as one of the values a binding may hold, as where it is written: its
/// `by` is an id, and the index of one is a whole number. An index that is
/// a `number`, which could be whole, a normal load leaves to the frame and a
/// complete load refuses.
#[test]
fn a_carves_mistakes_are_said_at_load() {
    for (lets, written, wanted) in [
        ("", "carve = { by = 3px }", "a carve's `by` is a name, or a name and an index"),
        ("", "carve = { by = true }", "a carve's `by` is a name, or a name and an index"),
        ("", "carve = { by = (knob, 1px) }", "an index is a whole number, and this is a number in px"),
        ("let c = { by = 3px }", "carve = c", "a carve's `by` is a name, or a name and an index"),
        ("let c = [{ by = knob }, 2px]", "carve = c", "a carve is a record, and this is a number in px"),
        ("let c = if model.on { { by = knob } } else { { by = 3px } }", "carve = c", "a carve's `by` is a name"),
        ("let c = if model.on { { by = knob } } else { 3px }", "carve = c", "`carve` is a record, or a list of them"),
        ("let c = if model.on { knob } else { 3px }", "carve = { by = c }", "a carve's `by` is a name"),
        ("let c = if model.on { { by = knob } } else { { gap = 2px } }", "carve = c", "a carve needs a `by`"),
    ] {
        let (checked, read) = carved(lets, written);
        let checked = checked.unwrap_or_else(|| panic!("`{lets}` `{written}` should be refused at load"));
        assert!(checked.contains(wanted), "`{lets}` `{written}`: {checked}");
        assert!(read.contains(wanted), "`{lets}` `{written}` at a frame: {read}");
    }
    for (lets, written) in [
        ("", "carve = { by = (knob, 0.5) }"),
        ("let c = if model.on { knob } else { (knob, 0.5) }", "carve = { by = c }"),
        ("let c = if model.on { 1 } else { 2.5 }", "carve = { by = (knob, c) }"),
        ("", "carve = { by = (knob, model.n) }"),
    ] {
        let (checked, read) = carved(lets, written);
        assert!(checked.is_none(), "`{lets}` `{written}`: {checked:?}");
        assert!(read.contains("an index is a whole number, and this is"), "`{lets}` `{written}` at a frame: {read}");
        let e = Document::parse_complete("t.fui", carving(lets, written)).err().unwrap_or_else(|| panic!("`{lets}` `{written}` should be refused by a complete load"));
        assert!(e.contains("an index is a whole number, and this is a bare number"), "`{lets}` `{written}`: {e}");
    }
    // Carves that are right are taken at load and cut at a frame, however
    // they are held.
    for (lets, written) in [
        ("let c = { by = knob, gap = 2px }", "carve = c"),
        ("let c = [{ by = knob }, { by = knob, fillet = 2px }]", "carve = c"),
        ("let c = if model.on { { by = knob } } else { { by = knob, gap = 2px } }", "carve = c"),
        ("let c = if model.on { knob } else { (knob, 1) }", "carve = { by = knob }"),
        ("", "carve = { by = \"knob\" }"),
    ] {
        let (checked, read) = carved(lets, written);
        assert!(checked.is_none(), "`{lets}` `{written}`: {checked:?}");
        assert!(read.is_empty(), "`{lets}` `{written}`: {read}");
    }
}

/// Outside `--strict` a carve naming no node is dropped and said, and the
/// rest of the scene is drawn.
#[test]
fn a_carve_naming_no_node_is_left_uncut() {
    let src = "scene { size = (100px, 100px)
                 stack { size = (60px, 60px); finish = theme.bg_panel; carve = [{ by = nobody }, { by = knob }] }
                 stack { id = knob; size = (20px, 20px) } }";
    let doc = Document::parse("t.fui", src).unwrap();
    let mut m = FixedMetrics::default();
    let s = doc.scene(0.0, &mut m).unwrap();
    let snap = s.display.snapshot();
    assert_eq!(snap.matches(" cut=").count(), 1, "{snap}");
    let warnings = doc.take_warnings();
    assert!(warnings.iter().any(|w| w.contains("names no node in the scene")), "{warnings:?}");
}

// ---------------------------------------------------------------------------
// Recovery: a document is drawn as far as it was understood
// ---------------------------------------------------------------------------

/// A damaged element still draws, at the defaults it could not be told.
#[test]
fn a_property_that_will_not_read_costs_the_property_and_not_the_frame() {
    let src = "scene {
        size = (120px, 60px)
        finish = theme.bg_panel
        row {
            pin = 8px; gap = 6px
            stack { w = 40px; h = 40px; radius = 4; finish = theme.bg_panel }
            stack { w = 40px; h = 40px; nonesuch = 1; finish = theme.accent }
            stack { w = 40px; h = 40px; finish = theme.bg_panel; profile = chamfer(2px) }
        }
    }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);

    // Three boxes, drawn, plus the backdrop.
    let painted = s.display.cmds.iter().filter(|c| c.physical().is_some()).count();
    assert!(painted >= 4, "the damaged row drew {painted} surfaces");

    // And the same element without the damage draws the same picture, which
    // is what "at the schema's default" means.
    let clean = src.replace("radius = 4; ", "").replace("nonesuch = 1; ", "")
        .replace("; profile = chamfer(2px)", "");
    let clean = Document::parse("t.fui", &clean).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(s.display.snapshot(), scene(&clean, 0.0).display.snapshot());
}

/// Each mistake is reported once, however many readers notice it.
///
/// The check pass and the property readers both see a value that will not
/// read, and a complaint is counted by where it points and what it says -- so
/// the two have to use the same sentence, and the only thing that keeps them
/// doing so is this. The earlier version of this test named two mistakes that
/// happened to agree already, and would have passed while every other want
/// double-reported, which every other want did.
#[test]
fn one_mistake_is_one_complaint_whatever_the_want() {
    for body in [
        "stack { w = 5 }",                                   // Dim
        "stack { grow = 5px }",                              // Ratio
        "stack { finish = theme.bg_panel; radius = 4deg }",  // Length
        r#"stack { gap = "x" }"#,                          // Length, wrong kind
        "stack { dim = 4px }",                               // Ratio, wrong unit
        "row { justify = middle }",                          // OneOf
        "stack { profile = chamfer(1px) }",                  // Profile
        "stack { finish = #202020 }",                        // Finish
        "stack { clip = 4px }",                              // Bool
        "knob { id = k; range = 4px }",                       // Range
        "stack { nonesuch = 1 }",                            // not a property
        "stack { radius = 4 }",                              // Length, no unit
    ] {
        let src = format!("scene {{ size = (40px, 40px)\n  {body} }}\n");
        let doc = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let mut m = FixedMetrics::default();
        let _ = doc.scene(0.0, &mut m);
        let ws = doc.take_warnings();
        assert_eq!(ws.len(), 1, "`{body}` was reported {} times:\n{}", ws.len(), ws.concat());
    }
}

/// Strict refuses what lax repairs, and says everything at once.
#[test]
fn strict_refuses_and_reports_all_of_it() {
    let src = "scene {
        size = (60px, 60px)
        stack { w = 40px; radius = 4; nonesuch = 1 }
    }";
    assert!(Document::parse("t.fui", src).is_ok(), "lax should draw it");

    let Err(e) = Document::parse_strict("t.fui", src) else {
        panic!("strict should refuse it");
    };
    // Both of them, rather than the first: a static pass has no reason to
    // stop early, and a document with two mistakes should report two.
    assert!(e.contains("`radius` is a length"), "{e}");
    assert!(e.contains("has no property `nonesuch`"), "{e}");
}

/// A document that is whole is whole under either.
#[test]
fn strict_says_nothing_about_the_checked_in_documents() {
    for name in ["swatches.fui", "compressor.fui", SHOWCASE].into_iter().chain(SHEETS) {
        let path = format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"));
        let doc = Document::open_strict(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// An element that cannot be built costs its own subtree and nothing else.
#[test]
fn a_placeholder_stands_where_an_element_could_not_be_built() {
    let row = |middle: &str| {
        format!(
            "scene {{ size = (100px, 40px); finish = theme.bg_panel
               row {{
                 pin = 4px; gap = 4px
                 stack {{ w = 24px; h = 24px; finish = theme.bg_panel }}
                 {middle}
                 stack {{ w = 24px; h = 24px; finish = theme.bg_panel }}
               }} }}"
        )
    };
    let rects = |src: &str| {
        let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
        let s = scene(&doc, 0.0);
        s.display
            .cmds
            .iter()
            .filter_map(|c| c.rect())
            .map(|r| (r.x, r.y, r.w, r.h))
            .collect::<Vec<_>>()
    };

    // A `text` with no `content` cannot be built. Its box is its own -- the
    // `w` and `h` read perfectly well -- so the placeholder stands exactly
    // where it would have, and the sibling after it does not shuffle.
    let whole = rects(&row("stack { w = 24px; h = 24px; finish = theme.bg_panel }"));
    let damaged = rects(&row("text { w = 24px; h = 24px }"));
    assert_eq!(whole, damaged, "the placeholder did not take the element's place");
    assert_eq!(whole.len(), 4, "backdrop and three boxes: {whole:?}");
}

#[test]
fn a_placeholder_is_marked_and_is_not_a_control() {
    use fairlightui_core::display::Cmd;
    let src = "model { x: number = 0.5 }
        scene { size = (60px, 40px); finish = theme.bg_panel
          knob { bind = model.x } }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);

    // Drawn, and visibly: an element that is *not there* has nothing else on
    // screen to say so, unlike a box that merely lost a property.
    let painted: Vec<_> = s
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { finish, rect, .. } => Some((finish.solid(), *rect)),
            _ => None,
        })
        .collect();
    let (mark, rect) = painted.last().expect("a placeholder");
    // The prelude's `bg`.
    assert_ne!(*mark, fairlightui_core::color::Color::hex(0x343434), "it is not the backdrop");
    assert!(rect.w >= 8.0 && rect.h >= 8.0, "it should be findable: {rect:?}");

    // And a gesture cannot land on it: a hole is not a control.
    assert!(s.display.semantics.is_empty(), "{:?}", s.display.semantics);
}

/// The other two ways an element fails, and what is left.
#[test]
fn an_unknown_element_and_a_bad_expression_leave_their_siblings() {
    for middle in [
        "widgit { w = 10px }",
        "stack { w = 10px; h = 10px; gap = nonesuch.field }",
    ] {
        let src = format!(
            "scene {{ size = (100px, 40px)
               row {{ pin = 4px
                 stack {{ w = 10px; h = 10px; finish = theme.bg_panel }}
                 {middle}
               }} }}"
        );
        let doc = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{middle}: {e}"));
        let s = scene(&doc, 0.0);
        let painted = s.display.cmds.iter().filter(|c| c.physical().is_some()).count();
        assert!(painted >= 2, "`{middle}` took its sibling with it");
        assert!(!doc.take_warnings().is_empty(), "`{middle}` said nothing");
    }
}

/// Strict still refuses every one of them.
#[test]
fn strict_refuses_what_the_placeholder_stands_in_for() {
    for src in [
        "scene { size = (10px, 10px); text { w = 4px } }",
        "scene { size = (10px, 10px); widgit { } }",
        "model { x: number = 0.5 }\nscene { size = (10px, 10px); knob { bind = model.x } }",
    ] {
        assert!(Document::parse("t.fui", src).is_ok(), "lax should draw: {src}");
        let Err(e) = Document::parse_strict("t.fui", src) else {
            panic!("strict should refuse: {src}");
        };
        assert!(!e.is_empty());
    }
}

// ---------------------------------------------------------------------------
// Things a review found: three crashes and five false positives
// ---------------------------------------------------------------------------

/// No document, however wrong, takes the process with it.
///
/// Each of these panicked. The first is the worst of them -- `size = 40` is
/// the mistake a language that insists on units exists to catch, and it
/// reached an `expect` in the pair reader.
#[test]
fn a_document_that_is_wrong_is_still_only_wrong() {
    for src in [
        // A number in a pair position that is not a length.
        "scene { size = (100px, 100px); stack { size = 40 } }",
        "scene { size = (100px, 100px); stack { at = 40 } }",
        "scene { size = (100px, 100px); stack { pin_x = 3 } }",
        "scene { size = (100px, 100px); stack { size = 40deg } }",
        // `bind` on the four elements that have no `id` to record it against.
        "model { x: number = 0.5 }\nscene { size = (60px, 60px); meter { bind = model.x } }",
        "model { x: number = 0.5 }\nscene { size = (60px, 60px); stereo_meter { bind = model.x } }",
        "model { x: number = 0.5 }\nscene { size = (60px, 60px); panel { bind = model.x } }",
        // A `scene` is a block; nesting one sent it through `structural`.
        "scene { size = (100px, 100px); scene { size = (10px, 10px) } }",
    ] {
        let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{src}\n{e}"));
    }
}

/// A `bind` on an element with no `id` is accepted and routes nowhere.
#[test]
fn a_meter_may_read_a_slot_without_being_a_control() {
    let src = "model { x: number = 0.5 }\nscene { size = (60px, 60px); meter { bind = model.x } }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    assert!(s.display.semantics.is_empty(), "a meter is not a control: {:?}", s.display.semantics);
}

/// Text is a string: a number or a bare word is refused, at load and by the
/// reader, and is made text by interpolating it or formatting it.
#[test]
fn text_is_a_string_and_only_a_string() {
    for (value, got) in [("5", "a bare number"), ("5px", "a number in px"), ("MAIN", "`MAIN`")] {
        let src = format!("scene {{ size = (40px, 40px); text {{ content = {value} }} }}");
        let e = match Document::parse_strict("t.fui", src.as_str()) {
            Ok(doc) => doc.scene(0.0, &mut FixedMetrics::default()).expect_err("refused"),
            Err(e) => e,
        };
        assert!(e.contains(&format!("`content` is a string, and this is {got}")), "{e}");
    }
    for value in ["\"{5}\"", "\"{5}ms\"", "fixed(5, 1)", "signed(5, 1)"] {
        let src = format!("scene {{ size = (40px, 40px); text {{ content = {value} }} }}");
        let doc = Document::parse_strict("t.fui", src.as_str()).unwrap_or_else(|e| panic!("{src}\n{e}"));
        doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{src}\n{e}"));
    }
}

/// The check pass accepts everything the property readers accept.
///
/// A false positive is the worst thing this pass can do -- and under
/// `--strict` it is not a warning but a refusal of a document that works.
/// Every one of these rendered correctly and was reported anyway.
#[test]
fn the_check_pass_refuses_nothing_the_readers_take() {
    for src in [
        // `props::identifier` takes a string as readily as a name.
        r#"scene { size = (40px, 40px); stack { id = "foo" } }"#,
        // A setting matched by text, which is what a `for` over names is.
        "let ms = [\"start\", \"center\"]\n\
         scene { size = (40px, 40px); for m in ms { row { justify = m } } }",
        // A finish held in a `let` is a record, and a record is a finish.
        "let f = { albedo = #202020 }\nscene { size = (40px, 40px); stack { finish = f } }",
        // A function over arguments whose types are undecidable has an
        // undecidable unit, and must not claim otherwise.
        "model { a: px = 1px, b: str = \"x\" }\nlet k = \"a\"\n\
         scene { size = (40px, 40px); stack { w = max(model[k], model[k]) } }",
        "model { a: px = 1px, b: str = \"x\" }\nlet k = \"a\"\n\
         scene { size = (40px, 40px); stack { w = max(model[k], model[k]) + 4px } }",
    ] {
        let doc = Document::parse_strict("t.fui", src)
            .unwrap_or_else(|e| panic!("refused a document that works:\n{src}\n{e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{src}\n{e}"));
    }
}

/// And still refuses what it should.
#[test]
fn the_check_pass_still_catches_what_it_was_built_for() {
    for (src, wanted) in [
        ("scene { size = (40px, 40px); stack { w = 10px + 5deg } }", "not the same quantity"),
        ("scene { size = (40px, 40px); row { justify = middle } }", "has no setting `middle`"),
        (
            "model { p: number = 0 }\nscene { size = (40px, 40px)\n  \
             if model.p == 1 { stack { radius = 4 } } }",
            "`radius` is a length",
        ),
        ("scene { size = (40px, 40px); stack { finish = { glow = #4fc3f7 } } }", "has no `glow`"),
        ("scene { size = (40px, 40px); text { content = true } }", "`content` is a string"),
        ("scene { size = (40px, 40px); stack { finish = #202020 } }", "bare colour"),
    ] {
        let Err(e) = Document::parse_strict("t.fui", src) else {
            panic!("accepted a document that is wrong:\n{src}");
        };
        assert!(e.contains(wanted), "{src}\nwanted `{wanted}`, got:\n{e}");
    }
}

// ---------------------------------------------------------------------------
// The two blocks that are not elements, and four smaller holes
// ---------------------------------------------------------------------------

/// The rig and a material recover like everything else.
///
/// They were the last two blocks outside the pass: a misspelt field in either
/// was a hard load failure with no diagnostic at load and nothing to be strict
/// about, while every other block in the language drew and reported.
#[test]
fn the_rig_and_a_material_are_repaired_like_anything_else() {
    use fairlightui_core::lighting::Lighting;
    for (src, wanted) in [
        ("lighting { ambeint = 0.2 }\nscene { size = (10px, 10px) }", "the rig has no `ambeint`"),
        ("lighting { ambient = 5px }\nscene { size = (10px, 10px) }", "`ambient` is a number"),
        (
            "materials { m = { roughnes = 1.0 } }\nscene { size = (10px, 10px) }",
            "a material has no `roughnes`",
        ),
        (
            "materials { m = { roughness = 5px } }\nscene { size = (10px, 10px) }",
            "`roughness` is a number",
        ),
    ] {
        // Lax draws it, once, with the field left as it was.
        let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let ws = doc.take_warnings();
        assert_eq!(ws.len(), 1, "{src}\n{}", ws.concat());
        assert!(ws[0].contains(wanted), "{src}\n{}", ws[0]);

        // Strict refuses it.
        assert!(Document::parse_strict("t.fui", src).is_err(), "strict took it: {src}");
    }

    // And a rig that is left alone is the studio rig.
    let doc = Document::parse("t.fui", "lighting { ambeint = 0.2 }\nscene { size = (10px,10px) }")
        .unwrap();
    assert_eq!(doc.lighting().ambient, Lighting::STUDIO.ambient);
}

/// A warning raised while a placeholder is built is not thrown away.
///
/// The placeholder reads the failed element's own bag to find the box it would
/// have had, and those readers warn -- but the bag was drained before it ran,
/// so what they said went nowhere. Lost in lax, and invisible to `--strict`.
#[test]
fn what_the_placeholder_notices_is_still_reported() {
    let src = "scene { size = (100px, 100px); path { size = (1px, 2px, 3px) } }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let mut m = FixedMetrics::default();
    doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));

    let ws = doc.take_warnings().concat();
    assert!(ws.contains("needs a `d`"), "{ws}");
    assert!(ws.contains("`size`"), "the three-element size went unreported:\n{ws}");
    assert!(Document::parse_strict("t.fui", src).is_err());
}

/// Four smaller holes the pass had.
#[test]
fn the_pass_counts_arguments_and_required_fields() {
    for (src, wanted) in [
        // A tagged call took any number of arguments and dropped the rest.
        (
            "scene { size = (10px,10px); stack { profile = bevel(2px, 3px) } }",
            "`bevel` takes one argument",
        ),
        // A square is a length, so an angle is not one -- this used to reach a
        // panic, then a frame-time warning, and is decidable at load.
        ("scene { size = (10px,10px); stack { size = 40deg } }", "`size` is a length"),
        ("scene { size = (10px,10px); stack { padding = 2deg } }", "`padding` is a length"),
    ] {
        let Err(e) = Document::parse_strict("t.fui", src) else {
            panic!("accepted: {src}");
        };
        assert!(e.contains(wanted), "{src}\nwanted `{wanted}`, got:\n{e}");
    }
}

#[test]
fn a_box_with_a_payload_is_a_button_assembled_by_hand() {
    // A cell that steps 0, 1, 2 and round again: the payload is computed from
    // the slot it writes, which is how one click reaches three states.
    let src = r#"
model { s: number = 0 }
scene {
    size = (100px, 100px)
    stack {
        size = (40px, 40px); finish = theme.bg_panel
        id = cell; bind = model.s; role = button
        value = if model.s == 2 { 0 } else { model.s + 1 }
    }
}
"#;
    let mut doc = Document::parse_strict("cell.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("cell"))).unwrap();
    assert!(e.semantics.actions.contains(Actions::ACTIVATE));

    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("cell"));
    for want in [1.0, 2.0, 0.0] {
        gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
        assert_eq!(slot(&doc, "s"), want);
    }
}

#[test]
fn a_right_click_writes_alt_value() {
    // Left toggles a fill and right toggles a mark; and a button with no
    // `alt_value` ignores the right click rather than writing anything.
    let src = r#"
model { s: number = 0; t: number = 0; u: number = 0 }
scene {
  size = (200px, 100px)
  row {
    gap = 10px
    stack {
      size = (40px, 40px); finish = theme.bg_panel
      id = cell; bind = model.s; role = button
      value = if model.s == 1 { 0 } else { 1 }
      alt_value = if model.s == 2 { 0 } else { 2 }
    }
    stack { size = (40px, 40px); id = b; bind = model.t; value = 1; alt_value = 7; role = button }
    stack { size = (40px, 40px); id = plain; bind = model.u; value = 1; role = button }
  }
}
"#;
    let mut doc = Document::parse_strict("alt.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let mut ui = Ui::new();
    let right = |e: Event| e.with_button(Button::Right);
    let mut click = |doc: &mut Document, id: &str, alt: bool| {
        let p = centre_of(doc, Id::new(id));
        let (down, up) = (Event::down(p, 0.0), Event::up(p, 0.1));
        let evs = if alt { [right(down), right(up)] } else { [down, up] };
        gesture(doc, &mut ui, &evs);
    };

    for (alt, want) in [(true, 2.0), (false, 1.0), (true, 2.0), (true, 0.0)] {
        click(&mut doc, "cell", alt);
        assert_eq!(slot(&doc, "s"), want, "after a {} click", if alt { "right" } else { "left" });
    }
    click(&mut doc, "b", true);
    assert_eq!(slot(&doc, "t"), 7.0);
    click(&mut doc, "plain", true);
    assert_eq!(slot(&doc, "u"), 0.0);
}

#[test]
fn a_stroke_repeats_the_first_write_on_cells_that_held_what_the_first_did() {
    // Four cells in a row, the third already marked. A stroke from an empty
    // cell fills the empty ones and passes over the mark; a stroke from a
    // filled cell then empties the filled ones and still leaves the mark.
    let src = r#"
model { cells: [number] = [0, 0, 2, 0] }
scene {
  size = (200px, 100px)
  row {
    for i in 0 .. 4 {
      let s = model.cells[i]
      stack {
        size = (40px, 40px); finish = theme.bg_panel
        id = (cell, i); bind = model.cells[i]; role = button; strokable
        value = if s == 1 { 0 } else { 1 }
        alt_value = if s == 2 { 0 } else { 2 }
      }
    }
  }
}
"#;
    let mut doc = Document::parse_strict("stroke.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let cells = |doc: &Document| match doc.model.get("cells") {
        Some(Value::List(xs)) => xs.iter().map(|x| x.as_num().expect("a number")).collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    let mut ui = Ui::new();
    let from = centre_of(&doc, Id::new("cell").indexed(0));
    let to = centre_of(&doc, Id::new("cell").indexed(3));
    let stroke = [Event::down(from, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)];

    gesture(&mut doc, &mut ui, &stroke);
    assert_eq!(cells(&doc), vec![1.0, 1.0, 2.0, 1.0]);
    gesture(&mut doc, &mut ui, &stroke);
    assert_eq!(cells(&doc), vec![0.0, 0.0, 2.0, 0.0]);

    // A right stroke from an empty cell marks the empty ones.
    let right = |e: Event| e.with_button(Button::Right);
    let alt_stroke = [right(Event::down(from, 0.0)), Event::moved(to, 0.1), right(Event::up(to, 0.2))];
    gesture(&mut doc, &mut ui, &alt_stroke);
    assert_eq!(cells(&doc), vec![2.0, 2.0, 2.0, 2.0]);
}

#[test]
fn an_icon_draws_what_the_icon_library_draws() {
    use fairlightui_core::build::Builder;
    use fairlightui_core::node::{Node, Style};
    use fairlightui_core::color::Color;
    use fairlightui_core::finish::Finish;
    use fairlightui_core::relief::Relief;
    // One stroked only and one with filled dots, in grid units and in pixels.
    let filled = fairlightui_icons::all().iter().find(|i| i.fill.is_some()).expect("some icon fills").name;
    for (name, weight, px, engraved) in [("rocket", "1.5", None, false), (filled, "1.25px", Some(1.25), true)] {
        let elevation = if engraved { "; elevation = -1.5px" } else { "" };
        let doc = Document::parse(
            "t.fui",
            format!("scene {{ size = (100px, 100px); icon {{ name = \"{name}\"; size = 48px; weight = {weight}; finish = theme.accent{elevation} }} }}"),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let mut ours = scene(&doc, 0.0).display;
        // A document seeds and keys what it draws by where it is written, and
        // the library has no document; neither is geometry.
        let unplaced = |list: &mut fairlightui_core::display::DisplayList| {
            for cmd in &mut list.cmds {
                if let fairlightui_core::display::Cmd::Path { physical, key, .. } = cmd {
                    physical.seed = 0;
                    *key = fairlightui_core::node::Key::ROOT;
                }
            }
        };
        unplaced(&mut ours);

        let mut b = Builder::new();
        b.build(Node::new(Style::stack().fill()), |b| {
            // `theme.accent`, as the prelude writes it.
            let lens = doc.materials().find("lens").expect("the prelude's");
            let accent = Finish::new(Color::hex(0x4fc3f7).scale(0.15))
                .with_material(lens)
                .with_emission(Color::hex(0x4fc3f7).scale(6.0));
            let mut look = fairlightui_icons::Look::new(accent);
            look = match px {
                Some(p) => look.pixels(p),
                None => look.weight(1.5),
            };
            if engraved {
                look = look.relief(Relief { elevation: -1.5, ..Relief::FLAT });
            }
            fairlightui_icons::icon(name).draw(b, 48.0, &look);
        });
        let tree = b.tree();
        let solved = fairlightui_core::layout::solve(tree, fairlightui_core::geom::Size::new(100.0, 100.0), &mut FixedMetrics::default());
        let mut theirs = fairlightui_core::display::flatten(tree, &solved);
        unplaced(&mut theirs);
        assert_eq!(ours.snapshot(), theirs.snapshot(), "{name}");
        assert_eq!(format!("{:?}", ours.cmds), format!("{:?}", theirs.cmds), "{name}: the geometry differs");
    }
}

#[test]
fn an_icon_that_is_not_there_says_what_might_be_meant() {
    let e = error(r#"scene { size = (10px, 10px); icon { name = "rokcet" } }"#);
    assert!(e.contains("there is no icon called `rokcet`"), "{e}");
    assert!(e.contains("rocket"), "it should suggest the near one: {e}");
    let e = error(r#"scene { size = (10px, 10px); icon { name = "rocket"; weight = 2deg } }"#);
    assert!(e.contains("grid units"), "{e}");
}

// -- texture seeds ---------------------------------------------------------

/// Every rect's texture seed, in drawing order.
fn seeds(doc: &Document) -> Vec<u32> {
    scene(doc, 0.0)
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            fairlightui_core::display::Cmd::Rect { physical, .. } => Some(physical.seed),
            _ => None,
        })
        .collect()
}

#[test]
fn every_element_is_seeded_by_where_it_is_written() {
    // Two identical plates side by side are two places, so two seeds, and
    // the same document gives the same seeds every frame.
    let src = "scene { size = (100px, 40px)\n\
               row { pin = 0px\n\
                 stack { w = 20px; finish = theme.bg_panel }\n\
                 stack { w = 20px; finish = theme.bg_panel }\n\
                 for i in 0 .. 3 { stack { w = 10px; finish = theme.bg_panel } }\n\
               } }";
    let doc = Document::parse("t.fui", src).unwrap();
    let s = seeds(&doc);
    assert_eq!(s.len(), 5);
    let mut distinct = s.clone();
    distinct.sort();
    distinct.dedup();
    assert_eq!(distinct.len(), 5, "{s:?}");
    assert_eq!(seeds(&doc), s, "a second frame seeded differently");
    assert_eq!(seeds(&Document::parse("t.fui", src).unwrap()), s, "a second load seeded differently");
}

#[test]
fn a_seed_survives_what_appears_before_it() {
    // An `if` that starts drawing something is a change of state, not of
    // the document, so the plate after it keeps its seed: seeds follow where
    // an element is written, not how many nodes were built before it.
    let mut doc = Document::parse(
        "t.fui",
        "model { open: bool = false }\n\
         scene { size = (100px, 40px)\n\
           row { pin = 0px\n\
             if model.open { stack { w = 20px; finish = theme.bg_panel } }\n\
             stack { w = 20px; finish = theme.bg_inset }\n\
           } }",
    )
    .unwrap();
    let closed = seeds(&doc);
    doc.model.set("open", Value::Bool(true));
    let open = seeds(&doc);
    assert_eq!(closed.len(), 1);
    assert_eq!(open.len(), 2);
    assert_eq!(open[1], closed[0]);
}

#[test]
fn a_written_seed_is_the_seed_and_two_instances_differ_without_one() {
    // `seed = n` on an element is its seed; on a component's instance it
    // starts the instance's subtree from `n`, so two instances given one seed
    // are the same and two given none are not.
    let doc = Document::parse(
        "t.fui",
        "use uilib/panel as lib_panel\n\
         scene { size = (100px, 40px)\n\
           row { pin = 0px\n\
             stack { w = 10px; seed = 7; finish = theme.bg_panel }\n\
             lib_panel { w = 20px }\n\
             lib_panel { w = 20px }\n\
             lib_panel { w = 20px; seed = 3 }\n\
             lib_panel { w = 20px; seed = 3 }\n\
           } }",
    )
    .unwrap();
    let s = seeds(&doc);
    assert_eq!(s.len(), 5, "{s:?}");
    assert_eq!(s[0], 7);
    assert_ne!(s[1], s[2], "two instances drew alike");
    assert_eq!(s[3], s[4], "two instances given one seed drew differently");
    assert_ne!(s[1], s[3]);
}

// -- keys --------------------------------------------------------------------

/// Every rect's key, in drawing order.
fn keys(doc: &Document) -> Vec<fairlightui_core::node::Key> {
    scene(doc, 0.0)
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            fairlightui_core::display::Cmd::Rect { key, .. } => Some(*key),
            _ => None,
        })
        .collect()
}

#[test]
fn every_command_in_every_document_has_a_key_of_its_own() {
    let mut docs: Vec<Document> = SHEETS
        .iter()
        .chain(std::iter::once(&SHOWCASE))
        .map(|p| open(p))
        .collect();
    docs.push(open("compressor.fui"));
    for doc in &docs {
        let list = scene(doc, 0.0).display;
        let mut k: Vec<_> = list.cmds.iter().filter_map(|c| c.key()).collect();
        let n = k.len();
        k.sort();
        k.dedup();
        assert_eq!(k.len(), n, "two commands of one document share a key");
        let again: Vec<_> = scene(doc, 0.0).display.cmds.iter().filter_map(|c| c.key()).collect();
        let first: Vec<_> = list.cmds.iter().filter_map(|c| c.key()).collect();
        assert_eq!(again, first, "a second frame keyed differently");
    }
}

#[test]
fn a_key_survives_what_appears_before_it() {
    let mut doc = Document::parse(
        "t.fui",
        "model { open: bool = false }\n\
         scene { size = (100px, 40px)\n\
           row { pin = 0px\n\
             if model.open { stack { w = 20px; finish = theme.bg_panel } }\n\
             stack { w = 20px; finish = theme.bg_inset }\n\
           } }",
    )
    .unwrap();
    let closed = keys(&doc);
    doc.model.set("open", Value::Bool(true));
    let open = keys(&doc);
    assert_eq!(open[1], closed[0]);
}

#[test]
fn two_elements_given_one_seed_match_but_are_still_two() {
    // A written seed restarts the texture's variant and leaves identity alone,
    // or two plates that are meant to look alike would animate as one.
    let doc = Document::parse(
        "t.fui",
        "use uilib/panel as lib_panel\n\
         scene { size = (100px, 40px)\n\
           row { pin = 0px\n\
             lib_panel { w = 20px; seed = 3 }\n\
             lib_panel { w = 20px; seed = 3 }\n\
           } }",
    )
    .unwrap();
    let s = seeds(&doc);
    let k = keys(&doc);
    assert_eq!(s[0], s[1]);
    assert_ne!(k[0], k[1]);
}

/// A row of plates over `model.rows`, keyed by `id` when `keyed`.
fn rows(keyed: bool) -> Document {
    let key = if keyed { " key r.id" } else { "" };
    Document::parse(
        "t.fui",
        format!(
            "model {{ rows: [{{ id: str }}] = [{{ id = \"kick\" }}, {{ id = \"snare\" }}, {{ id = \"hat\" }}] }}\n\
             scene {{ size = (100px, 40px)\n\
               row {{ pin = 0px\n\
                 for r in model.rows{key} {{ stack {{ w = 20px; finish = theme.bg_panel }} }}\n\
               }} }}"
        ),
    )
    .unwrap_or_else(|e| panic!("{e}"))
}

/// The same rows as [`rows`] with the first two swapped.
fn swap(doc: &mut Document) {
    let row = |id: &'static str| Value::Record(std::sync::Arc::from(vec![("id".to_string(), Value::Str(id.into()))]));
    doc.model.set("rows", Value::List(vec![row("snare"), row("kick"), row("hat")].into()));
}

#[test]
fn a_keyed_repetition_keeps_its_key_and_its_seed_when_the_list_moves() {
    let mut doc = rows(true);
    let (k, s) = (keys(&doc), seeds(&doc));
    swap(&mut doc);
    let (k2, s2) = (keys(&doc), seeds(&doc));
    assert_eq!((k2[0], k2[1], k2[2]), (k[1], k[0], k[2]), "the keys did not follow the rows");
    assert_eq!((s2[0], s2[1], s2[2]), (s[1], s[0], s[2]), "the textures did not follow the rows");
}

#[test]
fn an_unkeyed_repetition_is_where_it_is_in_the_list() {
    let mut doc = rows(false);
    let k = keys(&doc);
    swap(&mut doc);
    assert_eq!(keys(&doc), k);
}

#[test]
fn a_key_taken_twice_or_that_is_not_a_key_is_reported() {
    let w = warnings(
        "scene { size = (100px, 40px)\n\
           row { pin = 0px\n\
             for x in [1, 2, 1] key x { stack { w = 10px; finish = theme.bg_panel } }\n\
           } }",
    );
    assert!(w.contains("two repetitions have the key `1`"), "{w}");
    let w = warnings(
        "scene { size = (100px, 40px)\n\
           row { pin = 0px\n\
             for x in [[1], [2]] key x { stack { w = 10px; finish = theme.bg_panel } }\n\
           } }",
    );
    assert!(w.contains("a `for` key is a number, a string or a name"), "{w}");
}

// -- transitions -------------------------------------------------------------

/// Every command's motion, in drawing order.
fn motions(src: &str) -> Vec<fairlightui_core::motion::Motion> {
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    scene(&doc, 0.0).display.cmds.iter().filter_map(|c| c.motion()).collect()
}

#[test]
fn a_transition_is_a_spring_and_everything_inside_moves_with_it() {
    use fairlightui_core::motion::{Motion, Spring};
    let m = motions(
        "scene { size = (100px, 40px)\n\
           stack { pin = 0px; finish = theme.bg_panel; transition = spring(150ms)\n\
             stack { size = (10px, 10px); finish = theme.bg_inset }\n\
             stack { size = (10px, 10px); finish = theme.bg_inset; transition = spring(300ms, 0.25) }\n\
             stack { size = (10px, 10px); finish = theme.bg_inset; transition = none }\n\
           } }",
    );
    let quick = Motion::Spring(Spring::new(0.15, 0.0));
    assert_eq!(m, vec![quick, quick, Motion::Spring(Spring::new(0.3, 0.25)), Motion::Still]);
}

#[test]
fn a_transition_on_the_scene_reaches_everything() {
    use fairlightui_core::motion::{Motion, Spring};
    let m = motions(
        "scene { size = (100px, 40px); finish = theme.bg_backdrop; transition = spring(200ms)\n\
           stack { size = (10px, 10px); finish = theme.bg_inset } }",
    );
    assert!(m.iter().all(|m| *m == Motion::Spring(Spring::new(0.2, 0.0))), "{m:?}");
}

#[test]
fn animates_says_what_a_transition_moves_and_what_is_inside_moves_the_same() {
    use fairlightui_core::motion::{Animates, Motion, Spring};
    let m = motions(
        "scene { size = (100px, 40px)\n\
           stack { pin = 0px; finish = theme.bg_panel; transition = spring(150ms); animates = [elevation, finish]\n\
             stack { size = (10px, 10px); finish = theme.bg_inset }\n\
             stack { size = (10px, 10px); finish = theme.bg_inset; transition = spring(150ms) }\n\
           } }",
    );
    let press = Motion::Spring(Spring::new(0.15, 0.0).animating(Animates::ELEVATION.union(Animates::FINISH)));
    assert_eq!(m, vec![press, press, Motion::Spring(Spring::new(0.15, 0.0))]);

    let w = warnings("scene { size = (10px, 10px); stack { transition = spring(150ms); animates = [elevaton] } }");
    assert!(w.contains("a spring moves layout, shape, elevation, dim, finish, and not `elevaton`"), "{w}");
    let w = warnings("scene { size = (10px, 10px); stack { animates = [elevation] } }");
    assert!(w.contains("`animates` says what the `transition` beside it moves, and there is none"), "{w}");
}

#[test]
fn a_transition_that_is_not_one_says_what_it_should_be() {
    let w = warnings("scene { size = (10px, 10px); stack { transition = spring(3px) } }");
    assert!(w.contains("a spring's time is a time, and this is a number in px"), "{w}");
    let w = warnings("scene { size = (10px, 10px); stack { transition = bouncy } }");
    assert!(w.contains("`transition` is none, spring(time) or spring(time, bounce)"), "{w}");
    let w = warnings("scene { size = (10px, 10px); stack { transition = spring(150ms, 2) } }");
    assert!(w.contains("a spring's bounce is from 0 to 0.95"), "{w}");
    let w = warnings("scene { size = (10px, 10px); stack { transition = spring(0ms) } }");
    assert!(w.contains("a spring takes longer than no time at all"), "{w}");
}

#[test]
fn a_time_is_written_in_ms_or_s_and_adds_up_as_one() {
    let m = motions(
        "let quick = 100ms\n\
         scene { size = (10px, 10px)\n\
           stack { size = (10px, 10px); finish = theme.bg_inset; transition = spring(quick + 50ms) } }",
    );
    assert_eq!(m.len(), 1);
    let fairlightui_core::motion::Motion::Spring(s) = m[0] else { panic!("{m:?}") };
    assert!((s.duration - 0.15).abs() < 1e-6, "{s:?}");
}

#[test]
fn appear_is_written_once_and_reaches_everything_inside() {
    use fairlightui_core::motion::Entry;
    let doc = Document::parse(
        "t.fui",
        "scene { size = (100px, 40px)\n\
           stack { size = (40px, 20px); finish = theme.bg_panel; elevation = 2px; transition = spring(150ms); appear = rise\n\
             stack { size = (10px, 10px); finish = theme.bg_inset }\n\
             stack { size = (10px, 10px); finish = theme.bg_inset; appear = none }\n\
           } }",
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let entries: Vec<Entry> = scene(&doc, 0.0).display.cmds.iter().filter_map(|c| c.entry()).collect();
    assert_eq!(entries, vec![Entry::Rise(2.0), Entry::Rise(2.0), Entry::None]);
}

#[test]
fn an_appear_that_is_not_one_names_the_ones_there_are() {
    let w = warnings("scene { size = (10px, 10px); stack { appear = slide } }");
    assert!(w.contains("`appear` has no setting `slide`"), "{w}");
    assert!(w.contains("none fade rise grow"), "{w}");
}

// ---------------------------------------------------------------------------
// The phone sheet, which the Android test app shows
// ---------------------------------------------------------------------------

const MOBILE: &str = "../../../swatches/mobile.fui";

fn list_slot(doc: &Document, name: &str, i: usize) -> f32 {
    match doc.model.get(name) {
        Some(Value::List(l)) => l[i].as_num().unwrap_or_else(|| panic!("{name}[{i}] is not a number")),
        v => panic!("{name} is not a list: {v:?}"),
    }
}

/// How many rects of the materials sheet are painted each solid colour, most
/// first.
fn materials_sheet_paints(doc: &Document) -> Vec<usize> {
    let s = scene(doc, 0.0);
    let mut seen: Vec<(Color, usize)> = Vec::new();
    for c in &s.display.cmds {
        if let fairlightui_core::display::Cmd::Rect { finish, .. } = c {
            if let Brush::Solid(col) = finish.albedo {
                match seen.iter_mut().find(|(k, _)| *k == col) {
                    Some((_, n)) => *n += 1,
                    None => seen.push((col, 1)),
                }
            }
        }
    }
    let mut counts: Vec<usize> = seen.into_iter().map(|(_, n)| n).collect();
    counts.sort_unstable_by(|a, b| b.cmp(a));
    counts
}

#[test]
fn clicking_a_colour_on_the_materials_sheet_paints_every_material_in_it() {
    let path = "../../../swatches/materials.fui";
    let mut doc = open(path);
    let mut ui = Ui::new();
    assert_eq!(slot(&doc, "pick"), -1.0);
    assert!(materials_sheet_paints(&doc)[0] < 9, "the materials start in their own colours");

    // The darkest gray: the eight dielectrics and the patch wear it, and the
    // four metals a lighter one, since no metal is that dark.
    let p = centre_of(&doc, Id::new("color").indexed(0));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(slot(&doc, "pick"), 0.0);
    assert_eq!(materials_sheet_paints(&doc)[..2], [9, 4]);

    // No colour on the sheet makes a metal nothing could be made of.
    for i in 0..19 {
        let p = centre_of(&doc, Id::new("color").indexed(i));
        gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
        assert_eq!(slot(&doc, "pick"), i as f32);
        scene(&doc, 0.0);
        assert_eq!(doc.take_warnings(), Vec::<String>::new(), "colour {i}");
    }
}

#[test]
fn the_phone_sheet_is_sized_for_fingers() {
    let s = scene(&open(MOBILE), 0.0);
    let findings = fairlightui_test::Audit::new().run(&s.display);
    assert!(findings.is_empty(), "{}", fairlightui_test::Audit::new().report(&s.display));
}

/// Where a row of the phone sheet's list is drawn, as `ui` has it scrolled.
fn row_at(doc: &Document, ui: &Ui, i: usize) -> fairlightui_core::geom::Rect {
    let s = scene(doc, 0.0);
    let shown = ui.scrolled(&s.display);
    shown.semantics.iter().find(|e| e.id == Some(Id::new("row").indexed(i))).expect("a row").rect
}

#[test]
fn dragging_the_list_scrolls_it_and_picks_nothing() {
    let mut doc = open(MOBILE);
    let mut ui = Ui::new();
    let before = row_at(&doc, &ui, 1);
    let p = centre_of(&doc, Id::new("row").indexed(1));
    let up = p.offset(0.0, -104.0);
    let acted = gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.5)]);
    assert_eq!(acted, vec![]);
    assert_eq!(slot(&doc, "picked"), 0.0);
    let after = row_at(&doc, &ui, 1);
    assert_eq!(before.y - after.y, 104.0 - fairlightui_core::ui::SCROLL_SLOP, "with the finger, past the slop");
    assert!(!ui.coasting(), "held still before it was let go");
}

#[test]
fn a_tap_picks_the_row_under_it_wherever_the_list_is_scrolled() {
    let mut doc = open(MOBILE);
    let mut ui = Ui::new();
    let tap = |doc: &mut Document, ui: &mut Ui, p: DevicePoint, t: f64| {
        gesture(doc, ui, &[Event::down(p, t), Event::up(p, t + 0.1)]);
    };
    let p = centre_of(&doc, Id::new("row").indexed(2));
    tap(&mut doc, &mut ui, p, 0.0);
    assert_eq!(slot(&doc, "picked"), 2.0);

    // Four notches of the wheel is 200, four rows and a bit.
    gesture(&mut doc, &mut ui, &[Event::scroll(p, 0.0, -4.0, 1.0)]);
    let r = row_at(&doc, &ui, 6);
    tap(&mut doc, &mut ui, Fit::IDENTITY.point(r.center()), 2.0);
    assert_eq!(slot(&doc, "picked"), 6.0);
}

#[test]
fn each_fader_moves_its_own_slot() {
    let mut doc = open(MOBILE);
    let mut ui = Ui::new();
    let p = centre_of(&doc, Id::new("fader").indexed(1));
    let up = p.offset(0.0, -30.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);
    assert_eq!(list_slot(&doc, "faders", 0), 0.7, "the left fader moved too");
    assert!(list_slot(&doc, "faders", 1) > 0.3, "the right fader did not move");
}

/// A fader's track, the control, and its thumb, in a frame of `doc`.
fn fader_and_thumb(doc: &Document, i: usize) -> (fairlightui_core::geom::Rect, fairlightui_core::geom::Rect) {
    let s = scene(doc, 0.0);
    let track = s.display.semantics.iter().find(|e| e.id == Some(Id::new("fader").indexed(i))).unwrap().rect;
    let thumb = s
        .display
        .cmds
        .iter()
        .filter_map(|c| c.rect())
        .find(|r| r.w == 64.0 && r.h == 48.0 && r.x >= track.x && r.max_x() <= track.max_x())
        .expect("a thumb");
    (track, thumb)
}

#[test]
fn a_faders_thumb_reaches_both_ends_of_its_track_and_is_grabbed_there() {
    let mut doc = open(MOBILE);
    let mut ui = Ui::new();
    for (i, dy) in [(0, -1000.0), (1, 1000.0)] {
        let p = centre_of(&doc, Id::new("fader").indexed(i));
        let to = p.offset(0.0, dy);
        gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    }
    assert_eq!((list_slot(&doc, "faders", 0), list_slot(&doc, "faders", 1)), (1.0, 0.0));

    let s = scene(&doc, 0.0);
    let (track, up) = fader_and_thumb(&doc, 0);
    assert_eq!(up.y, track.y, "all the way up is the top of the track");
    let (track, down) = fader_and_thumb(&doc, 1);
    assert_eq!(down.max_y(), track.max_y(), "all the way down is the bottom");

    // Every part of a thumb at an end is the fader's, the half that
    // overhangs where its centre runs too.
    for (i, thumb) in [(0, up), (1, down)] {
        for y in [thumb.y + 1.0, thumb.center().y, thumb.max_y() - 1.0] {
            let hit = fairlightui_core::hit::hit_test(&s.display, Point::new(thumb.center().x, y)).map(|h| h.id);
            assert_eq!(hit, Some(Id::new("fader").indexed(i)), "{y} on thumb {i} at {thumb:?}");
        }
    }
}

#[test]
fn a_faders_thumb_stays_under_the_finger() {
    let mut doc = open(MOBILE);
    let mut ui = Ui::new();
    let (_, before) = fader_and_thumb(&doc, 0);
    let p = Fit::IDENTITY.point(before.center());
    let to = p.offset(0.0, -30.0);
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    let (_, after) = fader_and_thumb(&doc, 0);
    assert!((before.y - after.y - 30.0).abs() < 1e-3, "moved {} for 30", before.y - after.y);
}

#[test]
fn two_fingers_move_both_faders_at_once() {
    use fairlightui_core::interact::Pointer;
    let mut doc = open(MOBILE);
    let mut ui = Ui::new();
    let (l, r) = (centre_of(&doc, Id::new("fader").indexed(0)), centre_of(&doc, Id::new("fader").indexed(1)));
    let up = |p: DevicePoint| p.offset(0.0, -30.0);
    let (one, two) = (Pointer(1), Pointer(2));
    gesture(
        &mut doc,
        &mut ui,
        &[
            Event::down(l, 0.0).from(one),
            Event::down(r, 0.0).from(two),
            Event::moved(up(l), 0.1).from(one),
            Event::moved(up(r), 0.1).from(two),
        ],
    );
    let held = (list_slot(&doc, "faders", 0), list_slot(&doc, "faders", 1));
    assert!(held.0 > 0.7 && held.1 > 0.3, "both moved while both were held: {held:?}");
    gesture(&mut doc, &mut ui, &[Event::up(up(l), 0.2).from(one), Event::up(up(r), 0.2).from(two)]);
    assert_eq!((list_slot(&doc, "faders", 0), list_slot(&doc, "faders", 1)), held);
}

/// The phone sheet at a phone's size in each orientation, as the Android host
/// tells it in dp.
fn mobile_at(w: f32, h: f32) -> Document {
    let mut doc = open(MOBILE);
    doc.set_window(Some(fairlightui_core::geom::Size::new(w, h)));
    doc
}

/// A scene that fills the window reads it, and one of a size of its own
/// does not, though it reads `window`, which is its own size: a host need
/// not build it again for a window of another size.
#[test]
fn a_scene_reads_the_hosts_window_only_where_it_fills_it() {
    let filled = mobile_at(412.0, 916.0);
    scene(&filled, 0.0);
    assert!(filled.reads_host());

    let dir = std::env::temp_dir().join(format!("fairlightui-reads-host-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.fui");
    std::fs::write(&path, "scene {\n  size = (200px, 100px)\n  stack { w = window.w / 2; h = 10px }\n}\n").unwrap();
    let mut sized = Document::open(&path).unwrap_or_else(|e| panic!("{e}"));
    assert!(sized.reads_host(), "nothing is known of a document that has drawn nothing");
    sized.set_window(Some(fairlightui_core::geom::Size::new(640.0, 480.0)));
    let s = scene(&sized, 0.0);
    assert!(!sized.reads_host());
    assert_eq!(s.display.viewport.w, 200.0, "laid out at its own size");
}

#[test]
fn the_phone_sheet_fills_a_phone_either_way_up() {
    for (w, h) in [(412.0, 916.0), (923.0, 411.0), (360.0, 780.0), (780.0, 360.0)] {
        let s = scene(&mobile_at(w, h), 0.0);
        assert_eq!((s.display.viewport.w, s.display.viewport.h), (w, h));
        let r = reach(&s);
        assert!(r.0 <= w && r.1 <= h, "{w}x{h} overflows: {r:?}");
        let findings = fairlightui_test::Audit::new().run(&s.display);
        assert!(findings.is_empty(), "{w}x{h}: {}", fairlightui_test::Audit::new().report(&s.display));
    }
}

#[test]
fn the_phone_sheets_controls_keep_inside_the_insets() {
    use fairlightui_core::geom::Rect;
    use fairlightui_core::node::Edges;
    // A status bar and a gesture bar upright; on its side, a cutout to the
    // left as well.
    let upright = Edges { left: 0.0, top: 24.0, right: 0.0, bottom: 48.0 };
    let side = Edges { left: 48.0, top: 24.0, right: 0.0, bottom: 24.0 };
    for (w, h, i) in [(412.0, 916.0, upright), (923.0, 411.0, side)] {
        let mut doc = mobile_at(w, h);
        doc.set_inset(i);
        let s = scene(&doc, 0.0);
        let safe = Rect::new(i.left, i.top, w - i.left - i.right, h - i.top - i.bottom);
        for e in s.display.semantics.iter().filter(|e| e.id.is_some()) {
            let r = e.visible_rect();
            assert_eq!(r.intersect(&safe), r, "{w}x{h}: {:?} at {r:?} is under the system's", e.semantics.label);
        }
        let findings = fairlightui_test::Audit::new().run(&s.display);
        assert!(findings.is_empty(), "{w}x{h}: {}", fairlightui_test::Audit::new().report(&s.display));
    }
}

#[test]
fn on_its_side_the_list_is_beside_the_controls() {
    let doc = mobile_at(923.0, 411.0);
    let (tap, list) = (centre_of(&doc, Id::new("tap")), centre_of(&doc, Id::new("row").indexed(0)));
    assert!(list.x > tap.x + 200.0, "the list is not to the right: {tap:?} {list:?}");
    let doc = mobile_at(412.0, 916.0);
    let (tap, list) = (centre_of(&doc, Id::new("tap")), centre_of(&doc, Id::new("row").indexed(0)));
    assert!(list.y > tap.y + 200.0, "upright, the list is not below: {tap:?} {list:?}");
}

// ---------------------------------------------------------------------------
// A field typed into
// ---------------------------------------------------------------------------

fn form(name: &str) -> Document {
    let src = format!(
        "model {{ name: str = \"{name}\" }}\n\
         scene {{ size = (200px, 40px)\n\
         field {{ id = name; bind = model.name; w = 200px; h = 30px; padding = 4px; placeholder = \"who\" }} }}"
    );
    Document::parse("form.fui", src).unwrap_or_else(|e| panic!("{e}"))
}

/// The document's frame with the router's focus handed over, as a host
/// does before each build.
fn typed_scene(doc: &Document, ui: &Ui) -> fairlightui_core::scene::Scene {
    doc.focus(ui.focused());
    scene(doc, 0.0)
}

fn field_of(s: &fairlightui_core::scene::Scene) -> (fairlightui_core::geom::Rect, fairlightui_core::semantics::TextField) {
    let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("name"))).expect("the field");
    (e.rect, e.semantics.field.clone().expect("a text field"))
}

/// The bars the document drew over the field: its caret, 1.5 wide, and a
/// selection, if any.
fn carets(s: &fairlightui_core::scene::Scene) -> Vec<fairlightui_core::geom::Rect> {
    s.display.cmds.iter().filter_map(|c| match c {
        fairlightui_core::display::Cmd::Rect { rect, id: None, .. } if rect.w == 1.5 => Some(*rect),
        _ => None,
    }).collect()
}

fn texts_of(s: &fairlightui_core::scene::Scene) -> Vec<String> {
    s.display.cmds.iter().filter_map(|c| match c {
        fairlightui_core::display::Cmd::Text { spec, .. } => Some(spec.text.as_str().to_string()),
        _ => None,
    }).collect()
}

#[test]
fn a_field_says_where_a_caret_can_go_from_its_padding_on() {
    let s = scene(&form("ab"), 0.0);
    let (rect, f) = field_of(&s);
    assert_eq!(f.text.as_str(), "ab");
    let ats: Vec<u32> = f.stops.iter().map(|s| s.at).collect();
    assert_eq!(ats, [0, 1, 2]);
    assert_eq!(f.stops[0].x, 4.0, "the text starts inside the padding");
    assert!(f.stops[1].x > 4.0 && f.stops[2].x > f.stops[1].x);
    assert_eq!(rect.w, 200.0);
    assert!(carets(&s).is_empty(), "no caret until it is focused");
}

#[test]
fn a_click_focuses_a_field_and_typing_writes_its_slot() {
    let mut doc = form("ab");
    let mut ui = Ui::new();
    let (rect, f) = field_of(&scene(&doc, 0.0));
    let end = Fit::IDENTITY.point(Point::new(rect.x + f.stops[2].x + 30.0, rect.y + 15.0));
    gesture(&mut doc, &mut ui, &[Event::down(end, 0.0), Event::up(end, 0.05)]);
    assert_eq!(ui.focused().map(|(id, e)| (id, e.caret())), Some((Id::new("name"), 2)));

    let s = typed_scene(&doc, &ui);
    let [caret] = carets(&s)[..] else { panic!("one caret: {:?}", carets(&s)) };
    assert_eq!(caret.x + 0.75, rect.x + f.stops[2].x, "at the end of the text");

    for a in ui.text("c") {
        doc.apply(a);
    }
    let held = match doc.model.get("name") {
        Some(Value::Str(s)) => s.as_str().to_string(),
        other => panic!("the slot holds {other:?}"),
    };
    assert_eq!(held, "abc");
    let s = typed_scene(&doc, &ui);
    assert!(texts_of(&s).contains(&"abc".to_string()), "{:?}", texts_of(&s));
}

#[test]
fn an_empty_field_shows_its_placeholder_until_it_is_focused() {
    let mut doc = form("");
    let mut ui = Ui::new();
    let s = scene(&doc, 0.0);
    assert_eq!(texts_of(&s), ["who"]);
    let (rect, _) = field_of(&s);
    let p = Fit::IDENTITY.point(Point::new(rect.x + 50.0, rect.y + 15.0));
    gesture(&mut doc, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.05)]);
    let s = typed_scene(&doc, &ui);
    assert_eq!(texts_of(&s), [""], "typed into, it holds what is typed, which is nothing");
    assert_eq!(carets(&s).len(), 1);
}

/// What strictly loading and drawing `src` said, if anything.
fn strictly(src: &str) -> String {
    match Document::parse_strict("t.fui", src) {
        Ok(doc) => doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default(),
        Err(e) => e,
    }
}

/// An id names one node. Two nodes of one id, which a `for` makes of an id
/// it does not index, are said once the scene is built: a strict load
/// refuses the frame, and a lenient one keeps the first and takes the id
/// from the rest, so what is done to the id is done to the first. Before,
/// both drew, and pressing either wrote the first's slot.
#[test]
fn two_nodes_of_one_id_are_said() {
    let doc = |body: &str| format!("model {{ a: int = 0; b: int = 0; cells: [int] = fill(0, 3) }}\nscene {{ size = (100px, 40px); row {{ {body} }} }}");
    let said = "another node in the scene has this `id`";
    for body in [
        "stack { id = k; size = (9px, 9px) }\n stack { id = k; size = (9px, 9px) }",
        "for i in 0 .. 3 { stack { id = cell; size = (9px, 9px); bind = model.cells[i]; value = 1; role = button } }",
        "if model.a == 0 { stack { id = k; size = (9px, 9px) } }\n stack { id = k; size = (9px, 9px) }",
    ] {
        let e = strictly(&doc(body));
        assert!(e.contains(said), "`{body}`: {e}");
    }
    for body in [
        "for i in 0 .. 3 { stack { id = (cell, i); size = (9px, 9px); bind = model.cells[i]; value = 1; role = button } }",
        "if model.a == 0 { stack { id = k; size = (9px, 9px) } } else { stack { id = k; size = (9px, 9px) } }",
        // A name and its repetitions are each another id.
        "stack { id = k; size = (9px, 9px) }\n for i in 0 .. 3 { stack { id = (k, i); size = (9px, 9px) } }",
    ] {
        assert_eq!(strictly(&doc(body)), "", "`{body}`");
    }
    // Each instance of a component names its nodes under its own id.
    let src = "component pad {\n  model { on: bool = false }\n  scene { size = (20px, 20px); stack { id = hit; size = (9px, 9px); bind = model.on; value = not model.on; role = button } }\n}\n\
               scene { size = (100px, 40px); row { pad { id = p }; pad { id = q } } }";
    assert_eq!(strictly(src), "");

    let mut lenient = Document::parse("t.fui", doc("stack { id = k; size = (9px, 9px); bind = model.a; value = model.a + 1; role = button }\n\
                                                    stack { id = k; size = (9px, 9px); bind = model.b; value = model.b + 1; role = button }")).unwrap();
    let s = scene(&lenient, 0.0);
    assert!(lenient.take_warnings().concat().contains(said));
    assert_eq!(s.display.semantics.iter().filter(|e| e.id == Some(Id::new("k"))).count(), 1);
    lenient.apply(Action::Activate { id: Id::new("k") });
    assert_eq!((lenient.model.get("a"), lenient.model.get("b")), (Some(&Value::Int(1)), Some(&Value::Int(0))));
    // Taken for the frame and given back to the tree it was built from, so
    // a frame that keeps that tree takes it again.
    let s = scene(&lenient, 0.0);
    assert_eq!(s.display.semantics.iter().filter(|e| e.id == Some(Id::new("k"))).count(), 1);
    // A field that loses its id is not typed into, and was taken to have one.
    let src = "model { name: str = \"\" }\nscene { size = (100px, 40px); row { field { id = f; w = 30px; h = 12px; bind = model.name }; field { id = f; w = 30px; h = 12px; bind = model.name } } }";
    let lenient = Document::parse("t.fui", src).unwrap();
    let _ = scene(&lenient, 0.0);
    assert!(lenient.take_warnings().concat().contains(said));
}

/// A complete load vouches for each value it takes, so where only some
/// values of a type are read -- a word as a form's argument, a form held in
/// a type, a list of carves of a length known only when it runs -- it
/// refuses what a normal load leaves to the frame. Each drew a frame that
/// refused it after a complete load took it, found by holding a complete
/// check to the formal model's. `own` of anything but one length is no
/// travel's distance in either.
#[test]
fn a_complete_load_refuses_what_only_some_values_read() {
    let component = |props: &str, body: &str, instance: &str| {
        format!("component c {{\n  props {{ {props} }}\n  scene {{ size = (20px, 20px); {body} }}\n}}\nscene {{ size = (40px, 40px); c {{ id = a; {instance} }} }}")
    };
    for (src, wanted) in [
        (component("axis: word = horizontal", "stack { size = (10px, 10px); elevation = 2px; profile = cylinder(axis) }", "axis = banana"),
         "a cylinder's axis is one of its settings, and this could be any word"),
        (component("p: cylinder(word) = cylinder(horizontal)", "stack { size = (10px, 10px); elevation = 2px; profile = p }", "p = cylinder(banana)"),
         "a cylinder's axis is one of its settings, and this could be any word"),
        ("model { cuts: [{ by: word }] = [{ by = k }] }\nscene { size = (40px, 40px); stack { size = (20px, 20px); finish = theme.bg_panel; carve = model.cuts }; stack { id = k; size = (4px, 4px) } }".to_string(),
         "how many this list holds is known only where it is written"),
        (component("cut: { by: word, edge: word } = { by = k, edge = none }", "stack { size = (10px, 10px); finish = theme.bg_panel; carve = cut }; stack { id = k; size = (4px, 4px) }", "cut = { by = k, edge = banana }"),
         "a carve's `edge` takes only some, and this could be any word"),
    ] {
        let e = completely(&src);
        assert!(e.contains(wanted), "{src}\n{e}");
        assert!(Document::parse_strict("t.fui", &src).is_ok(), "a normal load leaves it to the frame:\n{src}");
    }
    let src = "model { x: number = 0.5 }\nscene { size = (40px, 40px); stack { id = k; size = (10px, 10px); bind = model.x; role = slider; travel = vertical(own()) } }";
    let e = Document::parse_strict("t.fui", src).err().unwrap_or_default();
    assert!(e.contains("a length, `own`, or `own` less a length"), "{e}");
    // What every value of reads is still taken.
    for src in [
        component("axis: horizontal | vertical = horizontal", "stack { size = (10px, 10px); elevation = 2px; profile = cylinder(axis) }", "axis = vertical"),
        "model { x: number = 0.5 }\nscene { size = (40px, 40px); stack { id = k; size = (10px, 10px); bind = model.x; role = slider; travel = vertical(own - 4px) } }".to_string(),
        "scene { size = (40px, 40px); stack { size = (20px, 20px); finish = theme.bg_panel; carve = [{ by = k }] }; stack { id = k; size = (4px, 4px) } }".to_string(),
    ] {
        assert_eq!(completely(&src), "", "{src}");
    }
}

/// A string written in an interpolation ends the string around it, which
/// is said as a hole not closed; the error says so, and what to write.
#[test]
fn a_string_in_an_interpolation_says_what_to_write_instead() {
    for content in [r#""{if model.on { "on" } else { "off" }}""#, r#""{model["on"]}""#, r#""{1 + 2""#] {
        let src = format!("model {{ on: bool = false }}\nscene {{ size = (40px, 40px); text {{ content = {content} }} }}");
        let e = Document::parse_strict("t.fui", &src).err().unwrap_or_else(|| panic!("`{content}` should not parse"));
        assert!(e.contains("an interpolation is not closed"), "{e}");
        assert!(e.contains("no string can be written in an interpolation"), "{e}");
        assert!(e.contains("bind the text with `let`"), "{e}");
    }
    // What the help says to write instead.
    let src = "model { on: bool = false }\nlet shown = if model.on { \"on\" } else { \"off\" }\nscene { size = (40px, 40px); text { content = \"{shown}, \" + (if model.on { \"lit\" } else { \"dark\" }) } }";
    assert_eq!(strictly(src), "");
}

/// `animates` is a list of what the `transition` beside it moves, each named,
/// and is said at load where it names anything else or stands alone. Both
/// were let through by a complete load, held only to being a list, and
/// said at a frame.
#[test]
fn animates_is_held_to_what_a_spring_moves_at_load() {
    let doc = |props: &str, body: &str| {
        format!("component c {{\n  props {{ {props} }}\n  scene {{ size = (20px, 20px); stack {{ size = (10px, 10px); {body} }} }}\n}}\nscene {{ size = (40px, 40px); c {{ id = a }} }}")
    };
    for (body, wanted) in [
        ("transition = spring(100ms); animates = [banana]", "a spring moves layout, shape, elevation, dim, finish, and not `banana`"),
        ("transition = spring(100ms); animates = [elevation, 3px]", "a spring moves layout, shape, elevation, dim, finish, and not a number"),
        ("animates = [elevation]", "`animates` says what the `transition` beside it moves, and there is none"),
    ] {
        let e = Document::parse_strict("t.fui", doc("x: bool = false", body)).err().unwrap_or_else(|| panic!("`{body}` should be refused at load"));
        assert!(e.contains(wanted), "`{body}`: {e}");
    }
    // Some word could be one, which a complete load refuses.
    let src = doc("m: word = elevation", "transition = spring(100ms); animates = [m]");
    assert!(Document::parse_strict("t.fui", &src).is_ok());
    assert!(completely(&src).contains("a spring moves layout, shape, elevation, dim, finish, and this could be any word"), "{}", completely(&src));
    for (props, body) in [
        ("x: bool = false", "transition = spring(100ms); animates = [elevation, finish]"),
        ("x: bool = false", "transition = spring(100ms); animates = []"),
        ("m: elevation | shape = elevation", "transition = spring(100ms); animates = [m, layout]"),
        ("ms: [elevation | shape] = [elevation]", "transition = spring(100ms); animates = ms"),
    ] {
        assert_eq!(completely(&doc(props, body)), "", "`{props}` `{body}`");
    }
}

/// A path's commands whose text is known at load -- written whole, or held
/// in a `let` -- are read there by the reader's parser, and said in its
/// words. Built by interpolation they are known only when it runs.
#[test]
fn a_paths_commands_are_read_at_load_where_their_text_is_known() {
    let doc = |lets: &str, d: &str| format!("{lets}\nscene {{ size = (40px, 40px); path {{ w = 20px; h = 20px; d = {d}; fill = theme.accent }} }}");
    for (lets, d) in [("", r#""release""#), (r#"let curve = "M 0,0 A 1 1 0 0 1 1 1""#, "curve"), (r#"let curve = if true { "M 0,0 L 1,1" } else { "M 0,1 L 1" }"#, "curve")] {
        let e = Document::parse_strict("t.fui", doc(lets, d)).err().unwrap_or_else(|| panic!("`{d}` should be refused at load"));
        assert!(e.contains("path command") || e.contains("takes"), "`{lets}` `{d}`: {e}");
    }
    for (lets, d) in [("", r#""M 0,0 L 1,1""#), ("let k = 0.5", r#""M 0,0 L {k},1""#)] {
        assert_eq!(completely(&doc(lets, d)), "", "`{lets}` `{d}`");
    }
}

/// A bound element needs an `id` to be held by, and a `field` a `bind` to
/// be typed into. Whether each is written is known at load, where they are
/// said; each was let through by a complete load and refused at every
/// frame.
#[test]
fn a_bound_element_needs_its_id_at_load() {
    let doc = |element: &str| format!("model {{ x: number = 0.5; name: str = \"\" }}\nevents {{ go() }}\nscene {{ size = (40px, 40px); {element} }}");
    for (element, wanted) in [
        ("stack { size = (10px, 10px); bind = model.x; role = knob }", "`stack` is bound, and needs an `id`"),
        ("for i in 0 .. 2 { stack { size = (10px, 10px); role = slider; bind = model.x } }", "`stack` is bound, and needs an `id`"),
        ("field { w = 30px; h = 12px; bind = model.name }", "a `field` is bound, and needs an `id`"),
        ("field { w = 30px; h = 12px; id = f }", "a `field` is typed into, and needs a `bind`"),
        ("stack { size = (10px, 10px); role = button; says = go() }", "`stack` says an event, and needs an `id`"),
    ] {
        let src = doc(element);
        let e = Document::parse_complete("t.fui", &src).err().unwrap_or_else(|| panic!("`{element}` should be refused at load"));
        assert!(e.contains(wanted), "`{element}`: {e}");
        let lenient = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{e}"));
        let framed = lenient.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default();
        let said = format!("{framed}{}", lenient.take_warnings().concat());
        assert!(said.contains(wanted), "`{element}` at a frame: {said}");
    }
    for element in [
        "stack { size = (10px, 10px); id = k; bind = model.x; role = knob }",
        "stack { size = (10px, 10px); id = g; role = button; says = go() }",
        "field { w = 30px; h = 12px; id = f; bind = model.name }"] {
        assert_eq!(completely(&doc(element)), "", "`{element}`");
    }
}

/// A control's `role` says what kind it is -- pressed, toggled or dragged --
/// and what else it is written with is held to that, at load and at every
/// frame; and a `field` is a text field without one.
#[test]
fn a_controls_role_says_what_kind_it_is() {
    let doc = |element: &str| {
        format!("model {{ x: number = 0.5; tab: int = 0; on: bool = false; name: str = \"\" }}\nevents {{ go() }}\nscene {{ size = (40px, 40px); {element} }}")
    };
    for (element, wanted) in [
        ("stack { id = k; size = (10px, 10px); bind = model.x }", "`stack` is a control, and its `role` says which kind"),
        ("stack { id = k; size = (10px, 10px); bind = model.tab; value = 1 }", "`stack` is a control, and its `role` says which kind"),
        ("stack { id = k; size = (10px, 10px); role = label; bind = model.x }", "a `label` is no control, and this `stack` is one"),
        ("stack { id = k; size = (10px, 10px); role = slider; bind = model.tab; value = 1 }", "a `slider` is dragged, and writes no `value`"),
        ("stack { id = k; size = (10px, 10px); role = knob; says = go() }", "a `knob` is dragged, and says no event"),
        ("stack { id = k; size = (10px, 10px); role = button; bind = model.x }", "a `button` is pressed, and writes a `value` or says an event, and this `stack` does neither"),
        ("stack { id = k; size = (10px, 10px); role = checkbox; bind = model.on; value = not model.on }", "a `checkbox` flips its slot, and writes no `value` of its own"),
        ("stack { id = k; size = (10px, 10px); role = checkbox; says = go() }", "a `checkbox` is toggled, and says no event"),
        ("stack { id = k; size = (10px, 10px); role = checkbox; bind = model.x }", "a `checkbox` flips a true-or-false slot, and this holds"),
        ("field { id = f; w = 30px; h = 12px; bind = model.name; role = text_field }", "a `field` is typed into, and is a `text_field` without being told"),
    ] {
        let src = doc(element);
        let e = Document::parse_complete("t.fui", &src).err().unwrap_or_else(|| panic!("`{element}` should be refused at load"));
        assert!(e.contains(wanted), "`{element}`: {e}");
        let lenient = Document::parse("t.fui", &src).unwrap_or_else(|e| panic!("{e}"));
        let framed = lenient.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default();
        let said = format!("{framed}{}", lenient.take_warnings().concat());
        assert!(said.contains(wanted), "`{element}` at a frame: {said}");
    }
    for element in [
        "stack { id = k; size = (10px, 10px); role = slider; bind = model.x }",
        "stack { id = k; size = (10px, 10px); role = knob; bind = model.x; travel = horizontal(own) }",
        "stack { id = k; size = (10px, 10px); role = button; bind = model.tab; value = 1 }",
        "stack { id = k; size = (10px, 10px); role = button; bind = model.on; value = not model.on }",
        "stack { id = k; size = (10px, 10px); role = checkbox; bind = model.on }",
        "stack { id = k; size = (10px, 10px); role = list_item; bind = model.tab; value = 1; alt_value = 0 }",
        "stack { id = k; size = (10px, 10px); role = button; says = go() }",
        "stack { size = (10px, 10px); role = slider }",
        "field { id = f; w = 30px; h = 12px; bind = model.name }",
    ] {
        assert_eq!(completely(&doc(element)), "", "`{element}`");
    }
}

/// A control says an event its file declares, carrying what the
/// declaration says it does: not a string, and not one the file does not
/// declare. An `events` block is the file's, at its top level, and names
/// each event once, and none as a function.
#[test]
fn a_control_says_an_event_its_file_declares() {
    let doc = |events: &str, element: &str| {
        format!("model {{ n: int = 0 }}\n{events}\nscene {{ size = (40px, 40px); {element} }}")
    };
    let says = |what: &str| format!("stack {{ id = k; size = (10px, 10px); role = button; says = {what} }}");
    for (events, element, wanted) in [
        ("events { go() }", says("stop()"), "`stop` is no event this file declares"),
        ("", says("go()"), "`go` is no event this file declares"),
        ("events { go() }", says("\"go\""), "a control says an event its file declares, not a string"),
        ("events { go() }", says("go(1)"), "`go` carries nothing, and this gives it one value"),
        ("events { open(int) }", says("open()"), "`open` carries one value, and this gives it nothing"),
        ("events { open(int) }", says("open(\"two\")"), "`open` carries"),
        ("events { go(); go() }", says("go()"), "`go` is declared twice"),
        ("events { round(number) }", String::new(), "`round` is a function"),
    ] {
        let src = doc(events, &element);
        let e = Document::parse_complete("t.fui", &src).err().unwrap_or_else(|| panic!("`{events}` `{element}` should be refused at load"));
        assert!(e.contains(wanted), "`{events}` `{element}`: {e}");
    }
    // A string is refused at a frame as well, where it was worked out.
    let lenient = Document::parse("t.fui", &doc("events { go() }", &says("if model.n == 0 { \"go\" } else { \"stop\" }"))).unwrap_or_else(|e| panic!("{e}"));
    let framed = lenient.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default();
    let said = format!("{framed}{}", lenient.take_warnings().concat());
    assert!(said.contains("a control says an event its file declares, not a string"), "{said}");
    for (events, element) in [
        ("events { go() }", says("go()")),
        ("events { open(int) }", says("open(model.n + 1)")),
        ("events { go(); open(int, str) }", "for i in 0 .. 2 { stack { id = (k, i); size = (10px, 10px); role = button; says = open(i, \"{i}\") } }".to_string()),
    ] {
        assert_eq!(completely(&doc(events, &element)), "", "`{events}` `{element}`");
    }
    let e = Document::parse_complete("t.fui", "scene { size = (40px, 40px); column { events { go() } } }").err().expect("refused");
    assert!(e.contains("an `events` block goes at the top level"), "{e}");
}

/// A checkbox flips the slot it is bound to at each press, from what the
/// slot holds then, and writes nothing else; a right click does nothing.
#[test]
fn a_checkbox_flips_its_slot() {
    let src = "model { on: bool = false }\nscene { size = (40px, 40px); stack { id = k; size = (10px, 10px); role = checkbox; bind = model.on } }";
    let mut doc = Document::parse_complete("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    let k = Action::Activate { id: Id::new("k") };
    doc.apply(k.clone());
    assert_eq!(doc.model.get("on"), Some(&Value::Bool(true)));
    doc.apply(k);
    assert_eq!(doc.model.get("on"), Some(&Value::Bool(false)), "again with no frame between");
    doc.apply(Action::AltActivate { id: Id::new("k") });
    assert_eq!(doc.model.get("on"), Some(&Value::Bool(false)));
    let scene = doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    let k = scene.display.semantics.iter().find(|e| e.id == Some(Id::new("k"))).expect("drawn");
    assert_eq!(k.semantics.role, Role::Checkbox);
    assert!(k.semantics.actions.contains(Actions::ACTIVATE));
}

/// A bound control's slot holds what the control writes into it: a bare
/// number for one that is adjusted, text for a field, and the payload's type
/// for one that writes a `value`.
#[test]
fn a_bound_slot_holds_what_its_control_writes() {
    let doc = |model: &str, element: &str| format!("model {{ {model} }}\nscene {{ size = (40px, 40px); {element} }}");
    for (model, element) in [
        ("x: number = 0.5", "stack { id = s; bind = model.x; role = slider }"),
        ("x: str = \"\"", "field { id = f; bind = model.x }"),
        ("x: bool = false", "stack { id = b; bind = model.x; value = not model.x; role = button }"),
        ("xs: [int] = [1, 2]", "stack { id = b; bind = model.xs[0]; value = 3; alt_value = 0; role = button }"),
    ] {
        assert_eq!(strictly(&doc(model, element)), "", "{element}");
    }
    for (model, element, says) in [
        (
            "x: bool = false",
            "stack { id = s; bind = model.x; role = slider }",
            "`bind` makes this a control adjusted from 0 to 1, so its slot holds a bare number, and this holds true or false",
        ),
        (
            "x: px = 10px",
            "stack { id = s; bind = model.x; role = slider }",
            "so its slot holds a bare number, and this holds a number in px",
        ),
        ("x: number = 0", "field { id = f; bind = model.x }", "a `field` writes text, and this slot holds a bare number"),
        (
            "x: bool = false",
            "stack { id = b; bind = model.x; value = 2; role = button }",
            "here the slot holds true or false and `value` is a bare number",
        ),
    ] {
        let said = strictly(&doc(model, element));
        assert!(said.contains(says), "{element}\n{said}");
    }
}

/// A model slot is named by text the file writes, so which slots it may be,
/// and what they hold, is known at load. Named by a string whose text is not
/// known, it could be any slot, of any of their types, and is refused.
#[test]
fn a_slot_is_named_by_text_the_file_writes() {
    for body in [
        "stack { visible = model[model.k] }",
        "for i in 0 .. 2 { stack { visible = model[\"o{i}\"] } }",
    ] {
        let src = in_scene("", body);
        let e = Document::parse_strict("t.fui", &src).map(|_| ()).expect_err(&src);
        assert!(e.contains("a model slot is named by a string the file writes, and this one's text is not known"), "{body}\n{e}");
    }
    for (lets, body) in [
        ("let k = \"on\"", "stack { visible = model[k] }"),
        ("let rows = [{ s = \"on\" }, { s = \"on\" }]", "for r in rows { stack { visible = model[r.s] } }"),
    ] {
        assert_eq!(strictly(&in_scene(lets, body)), "", "{body}");
    }
}

/// A slider bound to a slot that holds no number is not drawn at 0, as it
/// once was, but refused, and in a lax load stands as a placeholder.
#[test]
fn an_adjusted_control_on_a_slot_with_no_number_is_refused_when_drawn() {
    // The slot's type is undecidable at load, so only the frame can say.
    let src = "model { a: bool = false, b: number = 0.5 }\nlet k = \"a\"\n\
               scene { size = (40px, 40px); stack { id = s; bind = model[k]; role = slider } }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let s = scene(&doc, 0.0);
    assert!(s.display.semantics.is_empty(), "{:?}", s.display.semantics);
    let said = doc.take_warnings().concat();
    assert!(said.contains("so its slot holds a bare number, and this holds true or false"), "{said}");
}

/// What a complete load and frame of `src` said, if anything.
fn completely(src: &str) -> String {
    match Document::parse_complete("t.fui", src) {
        Ok(doc) => doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default(),
        Err(e) => e,
    }
}

fn in_scene(lets: &str, body: &str) -> String {
    format!("model {{ on: bool = false; n: number = 2; k: str = \"on\" }}\n{lets}\nscene {{ size = (40px, 40px); {body} }}")
}

/// A mistake whose types are known is said at load, in the evaluator's
/// words, whether or not the frame takes the branch it is on.
#[test]
fn the_check_pass_refuses_operations_on_the_wrong_kind() {
    for (lets, body, says) in [
        ("", "if model.n { stack { w = 1px } }", "a condition is true or false, not a number"),
        ("", "stack { w = if 5 { 1px } else { 2px } }", "a condition is true or false, not a number"),
        ("", "for x in 5 { stack { w = 1px } }", "`for` needs a list, found a number"),
        ("", "if model.on { stack { visible = not 5 } }", "cannot apply `not` to a number"),
        ("", "if model.on { stack { visible = model.on and 1 } }", "expected true or false, found a number"),
        ("", "if model.on { stack { w = 1px + true } }", "cannot apply `+` to a number and a boolean"),
        ("let s = \"a\"", "if model.on { stack { visible = s < \"b\" } }", "cannot apply `<` to a string and a string"),
        ("let n = 5", "if model.on { stack { w = n.w } }", "no field `w` on a number"),
        ("let n = 5", "if model.on { stack { w = n[0] } }", "cannot index a number"),
        ("let xs = [1px]", "if model.on { stack { w = xs[\"a\"] } }", "expected an index, found a string"),
        ("let p = { s = \"of\" }", "if model.on { stack { visible = model[p.s] } }", "no model slot named `of`"),
    ] {
        let said = strictly(&in_scene(lets, body));
        assert!(said.contains(says), "{body}\n{said}");
    }
}

/// Lists and tables of unlike things type as what each element is, so a
/// complete check can follow them.
#[test]
fn a_complete_check_follows_tables_and_unions() {
    for (lets, body) in [
        ("", "for f in [sans, mono] { text { content = \"x\"; face = f } }"),
        ("let ogee = { cove = 4px, round = 6px, meet = 40pct }\nlet swept = { cove = 4px, round = 6px, meet = 40pct, plateau_radius = 4px }",
         "for o in [{ e = ogee, p = bevel(2px) }, { e = swept, p = dome }, { e = none, p = flat }] { stack { w = 10px; h = 10px; profile = edge(o.e); dim = 0.5 }\n stack { w = 10px; h = 10px; profile = o.p } }"),
        ("let rows = [{ slot = \"on\", name = \"ON\" }]",
         "for r in rows { stack { id = b; role = button; bind = model[r.slot]; value = not model[r.slot]; label = r.name } }"),
        ("let rows = [{ slot = \"on\" }, { slot = \"k\" }]", "for r in rows { text { content = \"{model[r.slot]}\" } }"),
    ] {
        assert_eq!(completely(&in_scene(lets, body)), "", "{body}");
    }
}

/// What a complete check cannot type, it refuses, where strict loading
/// would let it through to be found, or not, by the branch a frame takes.
#[test]
fn a_complete_check_refuses_what_it_cannot_type() {
    let src = in_scene("let xs = []", "stack { w = 2px }");
    assert_eq!(strictly(&src), "", "strict says nothing of\n{src}");
    let said = completely(&src);
    assert!(said.contains("an empty list holds nothing that says what it holds"), "{src}\n{said}");
    // A union where only one type will do is refused too, and not as a
    // mistake, since the one it is when it runs may be the one.
    let src = in_scene("let x = if model.on { \"no\" } else { true }", "if x { stack { w = 1px } }");
    assert!(completely(&src).contains("this is one of several types, and only one will do here"), "{}", completely(&src));
    assert_eq!(strictly(&src), "");
}

/// The documents this crate checks in are complete.
#[test]
fn a_complete_check_says_nothing_about_the_checked_in_documents() {
    for name in ["swatches.fui", "compressor.fui", SHOWCASE].into_iter().chain(SHEETS) {
        let path = format!("{}/examples/{name}", env!("CARGO_MANIFEST_DIR"));
        let doc = Document::open_complete(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
}

/// A model slot or a prop may say its type, which its value is checked
/// against and which the document is checked with: what an empty list a
/// host fills needs, since it says nothing of what it holds.
#[test]
fn a_slot_says_its_type() {
    let doc = |items: &str, use_: &str| {
        format!("model {{ {items} }}\nscene {{ size = (40px, 40px); for it in model.items {{ text {{ content = {use_} }} }} }}")
    };
    let typed = "items: [{ name: str, char: str }] = []";
    assert_eq!(completely(&doc(typed, "it.name")), "");
    // Typed, a misspelt field is found with nothing in the list.
    let said = strictly(&doc(typed, "it.nmae"));
    assert!(said.contains("no field `nmae` here"), "{said}");
    // Untyped, it is refused, since nothing says what it holds.
    let said = strictly(&doc("items = []", "it.name"));
    assert!(said.contains("`items` says no type") && said.contains("`items: type = …`"), "{said}");

    // What it starts as is held to it, element by element.
    for (slot, says) in [
        ("x: px = 5", "`x` is a number in px, as its type says, and this is a bare number"),
        ("items: [{ name: str }] = [{ name = 5 }]", "`items` is a string, as its type says, and this is a bare number"),
        ("items: [{ name: str }] = [{ char = \"a\" }]", "`items`'s type has a field `name`, and this record has none"),
        ("side: left | right = middle", "`side` is one of `left`, `right`, as its type says, and this is `middle`"),
    ] {
        let said = strictly(&format!("model {{ {slot} }}\nscene {{ size = (40px, 40px) }}"));
        assert!(said.contains(says), "{slot}\n{said}");
    }
}

/// The type syntax: names, units, words, strings, lists, records and
/// alternatives, and only on a model slot or a prop.
#[test]
fn a_type_is_written_on_a_slot_or_a_prop() {
    let src = r#"
model {
  a: number = 1
  in b: px | pct = 4px
  c: [str] = ["x"]
  d: { w: px, on: bool } = { w = 1px, on = true }
  e: "one" | "two" = "one"
  f: colour = #ffffff
  g: [{ k: [deg] }] = [{ k = [1deg, 114.5916deg] }]
}
props { align: start | center | end = center }
scene { size = (40px, 40px) }
"#;
    assert_eq!(completely(src), "");
    for (src, says) in [
        ("scene { size = (40px, 40px); stack { w: px = 1px } }", "a type is written on a model slot or a prop, and this is in `stack`"),
        ("let x = { w: px = 1px }\nscene { size = (40px, 40px) }", "a type is written on a model slot or a prop, and this is a record's field"),
        ("model { x: = 1 }\nscene { size = (40px, 40px) }", "a type is a name, a string, `[T]`, `(T, U)`, `{ name: T }` or `name(T)`"),
        ("model { x: [str, str] = [] }\nscene { size = (40px, 40px) }", "a list type is `[T]`"),
        ("model { x: str }\nscene { size = (40px, 40px) }", "`x: …` is followed by its value"),
    ] {
        let said = strictly(src);
        assert!(said.contains(says), "{src}\n{said}");
    }
}

/// A host writing a slot is held to the type written on it.
#[test]
#[should_panic(expected = "`items` holds `[str]`, and this is `number`")]
fn a_host_writes_a_typed_slot_its_type() {
    let mut doc = Document::parse_strict("t.fui", "model { items: [str] = [] }\nscene { size = (40px, 40px) }").unwrap();
    doc.model.set("items", Value::List(vec![Value::Str("ok".into())].into()));
    doc.model.set("items", Value::num(1.0));
}

/// A reload keeps a slot's value only if the slot's type still takes it.
#[test]
fn a_reload_keeps_what_the_new_type_takes() {
    let old = Document::parse_strict("t.fui", "model { a: number = 1; b: number = 2 }\nscene { size = (40px, 40px) }").unwrap();
    let mut old_model = old.model.clone();
    old_model.set("a", Value::num(5.0));
    old_model.set("b", Value::num(6.0));
    let mut new = Document::parse_strict("t.fui", "model { a: number = 1; b: str = \"x\" }\nscene { size = (40px, 40px) }").unwrap();
    new.model.carry(&old_model);
    assert_eq!(new.model.get("a").and_then(Value::as_num), Some(5.0));
    assert!(matches!(new.model.get("b"), Some(Value::Str(s)) if s.as_str() == "x"));
}

/// An icon's `weight` is grid units or pixels, which the check pass holds it
/// to, in the reader's words, on a branch no frame takes.
#[test]
fn an_icon_weight_is_grid_units_or_pixels() {
    let icon = |w: &str| format!("model {{ on: bool = false }}\nscene {{ size = (40px, 40px); if model.on {{ icon {{ name = \"rocket\"; size = 24px; weight = {w} }} }} }}");
    for w in ["2", "1.5px", "if model.on { 2px } else { 2 }"] {
        assert_eq!(completely(&icon(w)), "", "{w}");
    }
    for w in ["2deg", "\"thin\"", "true"] {
        let said = strictly(&icon(w));
        assert!(said.contains("an icon's `weight` is grid units, `2`, or pixels, `1.5px`"), "{w}\n{said}");
    }
}

/// A slot with no type written on it holds the type it starts as, and a host
/// is held to that as to a written one.
#[test]
#[should_panic(expected = "`gain` holds `number`, and this is `str`")]
fn a_host_writes_an_untyped_slot_the_type_it_starts_as() {
    let mut doc = Document::parse_strict("t.fui", "model { gain: number = 0.5 }\nscene { size = (40px, 40px) }").unwrap();
    doc.model.set("gain", Value::num(0.7));
    doc.model.set("gain", Value::Str("loud".into()));
}

/// A slot that starts as an indexed id holds one, so a host writing another
/// is writing its type.
#[test]
fn a_slot_started_as_an_indexed_id_takes_another() {
    let mut doc = Document::parse_strict("t.fui", "model { sel: (word, int) = (cell, 0) }\nscene { size = (40px, 40px) }").unwrap();
    let id = |i| Value::Tuple([Value::Name("cell".into()), Value::Int(i)].into());
    doc.model.set("sel", id(1));
    assert_eq!(doc.model.get("sel"), Some(&id(1)));
}

/// A list of lists, one of them mixed, holds its own value: the mixed one's
/// elements are of no one type, which is not the same as there being none.
#[test]
fn a_slot_holds_the_list_it_starts_as() {
    let mut doc = Document::parse_strict("t.fui", "model { xs: [[px | str]] = [[1px, \"a\"], [2px]] }\nscene { size = (40px, 40px) }").unwrap();
    let v = doc.model.get("xs").cloned().unwrap();
    doc.model.set("xs", v);
    assert_eq!(doc.take_warnings(), Vec::<String>::new());
}

/// A record names each field once: a second `left` left which one a read
/// meant to guess, and the record no value of its own type, whose fields
/// are its first. Once a frame read the edges of one and stopped.
#[test]
fn a_record_names_each_field_once() {
    for src in [
        "scene { size = (40px, 40px); row { padding = { left = 1px, left = 2px, top = 1px, right = 1px } } }",
        "model { r: { a: int, a: str } = { a = 1 } }\nscene { size = (40px, 40px) }",
    ] {
        let said = Document::parse("t.fui", src).map(|_| ()).expect_err(src).to_string();
        assert!(said.contains("is named twice in this record"), "{said}");
    }
}

/// A bare `auto` where two lengths go leaves both to the layout, as the check
/// pass and the language reference say; the reader refused it, which a
/// strict load stopped on.
#[test]
fn a_pair_takes_a_bare_auto() {
    let doc = |size: &str| format!("model {{ wide: bool = true }}\nscene {{ size = (100px, 40px); row {{ w = 100px; stack {{ {size}grow = 1; finish = theme.bg_panel }} }} }}");
    for size in ["size = auto; ", "size = if model.wide { auto } else { (20px, 20px) }; ", "at = auto; ", "pin_x = auto; "] {
        assert_eq!(strictly(&doc(size)), "", "{size}");
    }
    let drawn = |src: &str| Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}")).scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}")).display.cmds;
    assert_eq!(drawn(&doc("size = auto; ")), drawn(&doc("")), "auto is what leaving it out means");
}

/// An index is a whole number from 0. A cast took `-1` and `NaN` to the first
/// element and `1.7` to the second, which read the wrong one and said
/// nothing; a number that is not whole is now refused at load, and a whole
/// one below 0 when it runs.
#[test]
fn an_index_is_a_whole_number_from_0() {
    for (ix, found) in [("-1", "an element is numbered from 0, found -1"), ("1.7", "an index is a whole number, and this is a bare number"), ("0 / 0", "an index is a whole number, and this is a bare number")] {
        let text = strictly(&format!("model {{ xs: [number] = [10, 20, 30] }}\nscene {{ size = (40px, 40px); text {{ content = \"{{[10, 20, 30][{ix}]}}\" }} }}"));
        assert!(text.contains(found), "{ix}: {text}");
        let slot = strictly(&format!("model {{ xs: [number] = [10, 20, 30] }}\nscene {{ size = (40px, 40px); text {{ content = \"{{model.xs[{ix}]}}\" }} }}"));
        assert!(slot.contains(found), "{ix}: {slot}");
        let id = strictly(&format!("scene {{ size = (40px, 40px); stack {{ id = (cell, {ix}); size = (10px, 10px) }} }}"));
        assert!(id.contains(found), "{ix}: {id}");
    }
    assert_eq!(strictly("model { xs: [number] = [10, 20, 30] }\nscene { size = (40px, 40px); text { content = \"{model.xs[2]}\" } }"), "");
}

/// A comparison holds the numbers in each side, place by place, to one
/// quantity, at load as well as when it runs: the check pass said nothing of
/// `[1px] == [1deg]`, which the evaluator refuses.
#[test]
fn a_comparison_of_lists_holds_their_numbers_to_one_quantity() {
    let checked = |e: &str| {
        let src = format!("model {{ x: bool = false }}\nscene {{ size = (40px, 40px); if model.x {{ text {{ content = \"{{{e}}}\" }} }} }}\n");
        Document::parse("t.fui", src.as_str()).unwrap_or_else(|e| panic!("{e}")).take_warnings().join("\n")
    };
    for e in ["[1px] == [1deg]", "{ a = 1px } == { a = 2deg }", "[[1px]] != [[1]]"] {
        assert!(checked(e).contains("are not the same quantity"), "{e}: {}", checked(e));
    }
    for e in ["[1px] == [2px]", "[1px] == []", "{ a = 1px } == { b = 2deg }", "[true] == [1px]", "90deg == 57.2958deg"] {
        assert_eq!(checked(e), "", "{e}");
    }
}

/// A tagged value's type says what its arguments are, so only a gradient
/// of a gradient's arguments scales as one, and a tagged argument is held to
/// its parameter's arguments: the check pass took any `linear(…)` for a
/// gradient and any `bevel(…)` for a `bevel(px)`.
#[test]
fn a_tagged_type_says_what_its_arguments_are() {
    let checked = |e: &str| {
        let src = format!("model {{ x: bool = false }}\nscene {{ size = (40px, 40px); if model.x {{ stack {{ size = (4px, 4px); finish = {{ albedo = {e} }} }} }} }}\n");
        Document::parse("t.fui", src.as_str()).unwrap_or_else(|e| panic!("{e}")).take_warnings().join("\n")
    };
    assert_eq!(checked("linear(90deg, #ffffff, #000000) * 0.5"), "");
    for e in ["linear(1, 2) * 0.5", "linear(1, #ffffff, #000000) * 0.5"] {
        assert!(checked(e).contains("cannot apply `*` to a call and a number"), "{e}: {}", checked(e));
    }
    let src = |arg: &str| format!(
        "component bar {{\n  props {{ p: bevel(px) = bevel(1px) }}\n  scene {{ size = (20px, 20px); stack {{ size = (4px, 4px); profile = p }} }}\n}}\n\
         scene {{ size = (40px, 40px); bar {{ p = {arg} }} }}"
    );
    assert_eq!(strictly(&src("bevel(2px)")), "");
    let said = strictly(&src("bevel(2deg)"));
    assert!(said.contains("`bar`'s `p` is `bevel(px)`, and this is `bevel(deg)`"), "{said}");
}

/// A record type names every field its values have, so a record written
/// against one may not have another, and a host may not write one.
#[test]
fn a_record_has_exactly_its_types_fields() {
    let said = strictly("model { r: { a: number } = { a = 1, b = 2 } }\nscene { size = (40px, 40px) }");
    assert!(said.contains("`r`'s type has no field `b`"), "{said}");
    let doc = Document::parse_strict("t.fui", "model { r: { a: number } = { a = 1 } }\nscene { size = (40px, 40px) }").unwrap_or_else(|e| panic!("{e}"));
    let mut model = doc.model.clone();
    let wider = Value::Record([("a".to_string(), Value::int(2)), ("b".to_string(), Value::int(3))].into_iter().collect());
    let wrote = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| model.set("r", wider)));
    assert!(wrote.is_err(), "a record of more fields than its type written to a slot");
}

/// A finish is not a record, even of a finish's field names: the check took
/// one for any such record, whatever its fields' types, so a finish passed
/// where `{ albedo: str }` was declared loaded and its `albedo` was no string.
#[test]
fn a_finish_is_not_a_record_of_its_fields() {
    let src = |decl: &str| format!(
        "component bar {{\n  props {{ f: {decl} = {{ albedo = \"x\" }} }}\n  scene {{ size = (20px, 20px) }}\n}}\n\
         scene {{ size = (40px, 40px); bar {{ f = theme.accent }} }}"
    );
    let said = strictly(&src("{ albedo: str }"));
    assert!(said.contains("`bar`'s `f` is a record, and this is a finish"), "{said}");
}

/// Every prop and model slot says its type, since a default is not a
/// declaration: `gain = 0` is a level or an index. One that does not is
/// refused however the file is loaded, with help naming the type its default
/// would make it.
#[test]
fn a_prop_or_slot_that_says_no_type_is_refused() {
    for (decls, says) in [
        ("model { gain = 0; tab: int = 0 }", "`gain: int` if it counts or selects, `gain: number` if it measures"),
        ("props { label = \"x\" }", "`label: str`"),
        ("props { gap = 4px * 2 }", "`gap: px`"),
        ("model { xs = [] }", "`xs: type = …`"),
    ] {
        let src = format!("{decls}\nscene {{ size = (40px, 40px) }}");
        let refused = Document::parse("t.fui", &src).err().expect("a lenient load refuses it too");
        assert!(refused.contains("says no type") && refused.contains(says), "{decls}: {refused}");
    }
}

/// Only a whole number indexes, and the check pass knows which are: a loop's
/// index is one, a slot declared `int` is one; a `number` could be one, and
/// is held to being one when it runs, or by a complete check at load.
#[test]
fn the_check_pass_knows_a_whole_number() {
    let doc = |model: &str, ix: &str| format!("model {{ {model} }}\nscene {{ size = (40px, 40px); column {{ for i in 0 .. 3 {{ text {{ content = \"{{model.xs[{ix}]}}\" }} }} }} }}");
    for (model, ix) in [("xs: [int] = [1, 2, 3]", "i"), ("xs: [int] = [1, 2, 3]; k: int = 1", "model.k"), ("xs: [int] = [1, 2, 3]", "floor(i / 2)")] {
        assert_eq!(strictly(&doc(model, ix)), "", "{model}, {ix}");
    }
    let said = strictly(&doc("xs: [int] = [1, 2, 3]", "i / 2"));
    assert!(said.contains("an index is a whole number, and this is a bare number"), "{said}");
    let k = doc("xs: [int] = [1, 2, 3]; k: number = 1", "model.k");
    assert_eq!(strictly(&k), "");
    assert!(completely(&k).contains("an index is a whole number, and this is a bare number"), "{}", completely(&k));
}

/// A slot declared `int` holds whole numbers, and a host writing a number
/// to one is a host's mistake.
#[test]
fn an_int_slot_holds_whole_numbers() {
    let doc = Document::parse_strict("t.fui", "model { k: int = 1 }\nscene { size = (40px, 40px) }").unwrap_or_else(|e| panic!("{e}"));
    let mut model = doc.model.clone();
    model.set("k", Value::int(3));
    let wrote = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| model.set("k", Value::num(3.0))));
    assert!(wrote.is_err(), "a number written to an int slot");
}

/// A count and a loop are bounded. A count of `1e30` was a whole number,
/// and `fill` asked the allocator for that many and stopped the process.
#[test]
fn a_count_and_a_loop_are_bounded() {
    let most = fairlightui_lang::env::MOST;
    let fill = |n: &str| strictly(&format!("model {{ xs: [number] = fill(0, {n}) }}\nscene {{ size = (40px, 40px) }}"));
    assert_eq!(fill(&most.to_string()), "");
    for n in [(most + 1).to_string(), "1000000000000".to_string()] {
        assert!(fill(&n).contains(&format!("a count is from 0 to {most}")), "{n}: {}", fill(&n));
    }
    assert!(fill("1e30").contains("a count is a whole number, and this is a bare number"), "{}", fill("1e30"));
    let each = |range: &str| strictly(&format!("scene {{ size = (40px, 40px); column {{ for i in {range} {{ stack {{ size = (1px, 1px) }} }} }} }}"));
    assert_eq!(each("-2 .. 2"), "");
    let past = format!("0 .. {}", most + 1);
    assert!(each(&past).contains(&format!("a `for` takes at most {most} steps")), "{}", each(&past));
    let far = "-9223372036854775807 .. 9223372036854775807";
    assert!(each(far).contains(&format!("a `for` takes at most {most} steps")), "{}", each(far));
    // An end is a whole number as a property's is, so a number with no unit
    // that is not one is refused where it runs, and so is one that is.
    assert_eq!(each("0 .. floor(10 / 5)"), "");
    for range in ["0 .. 2.5", "0 .. 1e30", "0 .. 1 / 0", "0 .. 2.0", "0 .. 10 / 5"] {
        assert!(each(range).contains("a `for`'s end is a whole number, and this is a bare number"), "{range}: {}", each(range));
    }
    // An end in a unit is never whole, and was once counted as its number.
    assert!(each("0 .. 3px").contains("a `for`'s end is a whole number, and this is a number in px"), "{}", each("0 .. 3px"));
    // A `number` end could be whole, which only a complete load refuses.
    let src = "model { n: number = 2 }\nscene { size = (40px, 40px); column { for i in 0 .. model.n { stack { size = (1px, 1px) } } } }";
    assert_eq!(strictly(src), "");
    assert!(completely(src).contains("a `for`'s end is a whole number, and this is a bare number"), "{}", completely(src));
}

/// A name in a string's hole that names nothing is a misspelling, since it
/// would show as the word itself; a binding holding a word is not.
#[test]
fn a_hole_names_something() {
    let said = strictly("let label = \"A\"\nscene { size = (40px, 40px); text { content = \"{lable}\" } }");
    assert!(said.contains("`lable` names nothing here"), "{said}");
    assert_eq!(completely("scene { size = (40px, 40px); for f in [sans, mono] { text { content = \"{f}\"; face = f } } }"), "");
}

/// A function's numbers are numbers, said at load in the evaluator's words.
#[test]
fn a_functions_numbers_are_numbers() {
    for call in ["lerp(\"a\", 0, 1)", "max(true, 1)", "round(\"2\")", "fill(0, \"many\")", "fixed(\"x\", 1)", "signed(1, false)"] {
        let src = format!("model {{ on: bool = false }}\nscene {{ size = (40px, 40px); if model.on {{ let x = {call} }} }}");
        let said = strictly(&src);
        assert!(said.contains("expected a number, found"), "{call}\n{said}");
    }
    for call in ["\"{1}{true}x\"", "fill(\"x\", 3)", "lerp(0, 1, 0.5)"] {
        let src = format!("scene {{ size = (40px, 40px); let x = {call} }}");
        assert_eq!(strictly(&src), "", "{call}");
    }
}

/// Loaded to be edited, a host's write of the wrong type is said once and
/// stored, so an edit to a slot's type cannot crash a host that was right
/// before it; what reads the slot repairs it as it would anything else.
#[test]
fn a_lenient_host_write_of_the_wrong_type_is_said_and_stored() {
    let mut doc = Document::parse("t.fui", "model { count: number = 0 }\nscene { size = (40px, 40px); text { content = \"{model.count}\" } }").unwrap();
    doc.model.set("count", Value::Str("seven".into()));
    doc.model.set("count", Value::Str("seven".into()));
    assert!(matches!(doc.model.get("count"), Some(Value::Str(s)) if s.as_str() == "seven"));
    let said = doc.take_warnings().concat();
    assert_eq!(said.matches("`count` holds `number`, and this is `str`").count(), 1, "{said}");
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));

    // A slot whose type the edit changed, written as before.
    let old = Document::parse("t.fui", "model { items: [str] = [\"a\"] }\nscene { size = (40px, 40px) }").unwrap();
    let mut new = Document::parse("t.fui", "model { items: [{ name: str }] = [] }\nscene { size = (40px, 40px) }").unwrap();
    new.model.carry(&old.model);
    new.model.set("items", Value::List(vec![Value::Str("b".into())].into()));
    assert!(new.take_warnings().concat().contains("`items` holds `[{ name: str }]`, and this is `[str]`"));
}

/// Loaded to be edited, a host's write to a slot the document does not have
/// is said once and dropped, since an edit may have renamed it; loaded
/// strictly it is a misspelling, and panics.
#[test]
fn a_lenient_host_write_to_no_slot_is_said_and_dropped() {
    let src = "model { gain: number = 0.5 }\nscene { size = (40px, 40px) }";
    let mut doc = Document::parse("t.fui", src).unwrap();
    doc.model.set("gian", Value::num(0.7));
    doc.model.set("gian", Value::num(0.8));
    doc.model.set_element("cells", 0, Value::num(1.0));
    assert!(doc.model.get("gian").is_none());
    let said = doc.take_warnings().concat();
    assert_eq!(said.matches("the model has no slot `gian`; it has gain").count(), 1, "{said}");
    assert!(said.contains("the model has no slot `cells`"), "{said}");
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));

    let strict = std::panic::catch_unwind(|| {
        let mut doc = Document::parse_strict("t.fui", src).unwrap();
        doc.model.set("gian", Value::num(0.7));
    });
    assert!(strict.is_err());
}

/// A setting whose default only the layout knows, written wrong, is said and
/// left to the layout, as any setting written wrong is left to its default.
#[test]
fn a_layout_setting_that_will_not_read_is_left_to_the_layout() {
    let src = "let gap = 4px\nscene { size = (40px, 40px); row { direction = gap; stack { align_self = 5; size = 4px }; text { content = \"x\"; overflow = 2 } } }";
    let doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    scene(&doc, 0.0);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`direction` is a name, and this is a number in px"), "{said}");
    assert!(said.contains("`align_self` is a name, and this is a bare number"), "{said}");
    assert!(said.contains("`overflow` is a name, and this is a bare number"), "{said}");
}

/// An edge or a corner is pixels, written alone or in a list, inline or
/// through a `let`, as the readers hold it; only a pair, a size, may be a
/// percentage of the parent.
#[test]
fn an_edge_or_a_corner_is_pixels_and_a_pair_may_be_a_percentage() {
    for (lets, prop) in [
        ("", "padding = 20pct"),
        ("let e = (20pct, 10pct)", "padding = e"),
        ("", "radius = 20pct"),
        ("let e = (2pct, 2pct, 20pct, 2pct)", "radius = e"),
    ] {
        let src = format!("{lets}\nscene {{ size = (40px, 40px); stack {{ size = 20px; {prop} }} }}");
        let e = Document::parse_strict("t.fui", src.as_str()).err().unwrap_or_else(|| panic!("{prop} was taken"));
        assert!(e.contains("is a length, and this is a number in pct"), "{prop}: {e}");
    }
    let src = "let s = (50pct, 10px)\nscene { size = (40px, 40px); stack { size = s; stack { size = (20pct, 4px) } } }";
    let doc = Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    scene(&doc, 0.0);
}

/// A tuple written for a pair, edges or corners holds as many as the reader
/// takes, which is known where it is written.
#[test]
fn a_literal_pair_edges_or_corners_holds_as_many_as_it_takes() {
    for (prop, said) in [
        ("size = (1px, 0px, 1px, 5px)", "`size` is two lengths, and this is a tuple of 4"),
        ("padding = (1px, 2px, 3px)", "`padding` takes one, two or four lengths, given 3"),
        ("radius = (1px, 2px)", "`radius` takes one length or four, given 2"),
    ] {
        let src = format!("scene {{ size = (40px, 40px); stack {{ size = 20px; stack {{ {prop} }} }} }}");
        let e = Document::parse_strict("t.fui", src.as_str()).err().unwrap_or_else(|| panic!("{prop} was taken"));
        assert!(e.contains(said), "{prop}: {e}");
    }
}

/// A count written as a literal is refused in the reader's words: at load
/// where the check pass can tell, and when it runs where a number with no
/// unit could be whole.
#[test]
fn a_literal_count_that_is_not_one_is_refused() {
    for (prop, said) in [
        ("lines = 0.6", "`lines` is a whole number, and this is a bare number"),
        ("lines = 0", "`lines` is a count of lines, and 0 is not one"),
        ("steps = 1", "`steps` is how many positions a control stops at, and 1 is not one"),
        ("seed = 2.5", "`seed` is a whole number, and this is a bare number"),
        ("seed = -1", "`seed` picks a texture's variant, and -1 is not one"),
    ] {
        let src = format!("model {{ v: number = 0.5 }}\nscene {{ size = (40px, 40px); text {{ id = t1; bind = model.v; content = \"x\"; {prop} }} }}");
        let e = strictly(&src);
        assert!(e.contains(said), "{prop}: {e}");
    }
    for prop in ["lines = 2", "steps = 0", "steps = 5", "seed = 3"] {
        let src = format!("model {{ v: number = 0.5 }}\nscene {{ size = (40px, 40px); text {{ id = t1; bind = model.v; content = \"x\"; {prop} }} }}");
        Document::parse_strict("t.fui", src.as_str()).unwrap_or_else(|e| panic!("{prop}: {e}"));
    }
}

/// A string whose text the check pass cannot know is not a setting a
/// complete load can vouch for, though a lenient one tries it.
#[test]
fn a_complete_load_refuses_a_setting_of_unknown_text() {
    let said = completely(&in_scene("let w = \"left\"", "text { content = \"x\"; align = \"{w}\" }"));
    assert!(said.contains("`align` is one of its settings, and this could be any string"), "{said}");
    assert_eq!(completely(&in_scene("", "text { content = \"x\"; align = \"left\" }")), "");
}

/// A slot an instance passes of its own reads as that instance's default
/// until it is stored, not as the default of the component it is passed to:
/// here a flag, which has no element to bind.
#[test]
fn a_passed_slot_reads_as_its_callers_default() {
    let src = "component inner {\n  model { cells: [number] = fill(0, 3) }\n  scene { size = (40px, 20px); row { stack { size = (10px, 10px); id = c; bind = model.cells[1]; value = 1; role = button } } }\n}\n\
               component outer {\n  model { on: bool = false }\n  scene { size = (40px, 20px); row { inner { id = i; cells = model.on } } }\n}\n\
               scene { size = (100px, 100px); outer { id = o } }";
    let mut doc = Document::parse("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    let _ = scene(&doc, 0.0);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`cells` holds true or false, which has no elements"), "{said}");
    // Nothing is bound to write an element of the flag once it is stored.
    doc.apply(Action::Activate { id: Id::new("o/i/c") });
    let _ = scene(&doc, 0.0);
}

/// A name or a value a `let` holds is held where it lands to what that
/// position takes, as one written there is: a material the document has,
/// a profile's or a motion's forms, a carve's fields, an outline's width and
/// finish. Each is certain, so a strict load refuses it.
#[test]
fn what_a_let_holds_is_held_to_where_it_lands() {
    for (lets, body, says) in [
        ("let m = \"lens\"", "stack { w = 4px; h = 4px; finish = { albedo = #808080, material = m } }", "a material is named, not written as a string"),
        ("let m = wibble", "stack { w = 4px; h = 4px; finish = { albedo = #808080, material = m } }", "no material named `wibble`"),
        ("let f = { albedo = #808080, material = wibble }", "stack { w = 4px; h = 4px; finish = f }", "no material named `wibble`"),
        ("let p = dome", "stack { w = 4px; h = 4px; transition = p }", "`transition` is none, spring(…), and this is `dome`"),
        ("let p = wobble(2px)", "stack { w = 4px; h = 4px; profile = p }", "and this is `wobble(…)`"),
        ("let c = { by = k, x = 1 }", "stack { w = 4px; h = 4px; carve = c }", "a carve has no `x`"),
        ("let b = (1px, 2px)", "stack { w = 4px; h = 4px; border = b }", "`border` is a finish, and this is a number in px"),
    ] {
        let src = in_scene(lets, body);
        let e = Document::parse_strict("t.fui", &src).err().unwrap_or_else(|| panic!("`{lets}` should be refused"));
        assert!(e.contains(says), "`{lets}`: {e}");
    }
}

/// A prop typed `word` holds whichever word its caller gives, which
/// a complete load cannot vouch for where only some words are taken; typed by
/// the words it takes, it can.
#[test]
fn a_complete_load_refuses_a_word_prop_where_only_some_words_go() {
    let src = |decl: &str, body: &str| {
        format!("component bar {{\n  props {{ {decl} }}\n  scene {{ size = (20px, 20px); {body} }}\n}}\nscene {{ size = (40px, 40px); bar {{ }} }}")
    };
    for (decl, body) in [
        ("p: word = flat", "stack { w = 4px; h = 4px; profile = p }"),
        ("d: word = auto", "stack { w = d; h = 4px }"),
        // A pair held in a binding, each element where a pair's is.
        ("s: (word, px) = (auto, 4px)", "stack { size = s }"),
    ] {
        let said = completely(&src(decl, body));
        assert!(said.contains("takes only some, and this could be any word"), "`{decl}`: {said}");
    }
    assert_eq!(completely(&src("p: flat | dome = flat", "stack { w = 4px; h = 4px; profile = p }")), "");
}

/// A material is a reference to its definition, resolved where its name is
/// written: a component's prop holds whichever its caller gives, the
/// caller's own included, and is typed a material.
#[test]
fn a_component_is_given_its_callers_material() {
    let src = |decl: &str, arg: &str| {
        format!(
            "materials {{ felt = {{ roughness = 0.95 }} }}\n\
             component bar {{\n  props {{ {decl} }}\n  scene {{ size = (20px, 20px); stack {{ w = 4px; h = 4px; finish = {{ albedo = #808080, material = m }} }}\n    text {{ content = m.name }} }}\n}}\n\
             scene {{ size = (40px, 40px); bar {{ {arg} }} }}"
        )
    };
    for arg in ["", "m = felt"] {
        assert_eq!(completely(&src("m: material = lens", arg)), "", "`{arg}`");
    }
    let doc = Document::parse("t.fui", src("m: material = lens", "m = felt").as_str()).expect("loads");
    let scene = doc.scene(0.0, &mut FixedMetrics::default()).expect("draws");
    let felt = doc.materials().iter().position(|m| m.name.as_str() == "felt").expect("defined");
    assert!(
        scene.display.cmds.iter().any(|c| format!("{c:?}").contains(&format!("material: MaterialId({felt})"))),
        "the caller's `felt` is what the component draws with"
    );
    // A word is not a material.
    let said = completely(&src("m: word = wibble", ""));
    assert!(said.contains("takes no word"), "{said}");
}

/// A name has no elements, so indexing one is refused, at load and when it
/// runs, and a repeated control's id is a name and an index, `(cell, i)`,
/// which is not a setting.
#[test]
fn a_name_is_not_indexed_and_an_id_is_a_name_and_an_index() {
    for body in ["row { stack { id = cell[1]; w = 4px; h = 4px } }", "text { content = \"{cell[0]}\" }"] {
        let e = Document::parse_strict("t.fui", in_scene("", body)).err().unwrap_or_else(|| panic!("`{body}` should be refused"));
        assert!(e.contains("cannot index a name") && e.contains("`(cell, i)`"), "`{body}`: {e}");
    }
    let src = "model { x: bool = false }\nscene { size = (40px, 40px); if model.x { text { content = \"{cfg[0]}\" } } }\n";
    let said = Document::parse("t.fui", src).unwrap_or_else(|d| panic!("{d}")).take_warnings().join("\n");
    assert!(said.contains("cannot index a name"), "{said}");
    let e = Document::parse_strict("t.fui", in_scene("", "column { align = (center, 0); stack { w = 4px; h = 4px } }")).err().unwrap();
    assert!(e.contains("this is a tuple of 2"), "{e}");
    assert_eq!(completely(&in_scene("", "row { stack { id = (cell, 1); w = 4px; h = 4px }; stack { id = (\"cell\", 2); w = 4px; h = 4px } }")), "");
}

/// A model slot holds plain data, the state a document shares with its host,
/// so it may not be typed a finish or a material. A record in it becomes a
/// finish where it lands in one, and is a record until then.
#[test]
fn a_slot_holds_plain_data() {
    for (decl, what) in [
        ("f: finish = { albedo = #808080 }", "a finish"),
        ("fs: [finish] = []", "a finish"),
        ("m: material = lens", "a material"),
    ] {
        let said = completely(&format!("model {{ {decl} }}\nscene {{ size = (10px, 10px) }}"));
        assert!(said.contains(&format!("is a model slot, which holds plain data, and {what} is not")), "`{decl}`: {said}");
    }
    let src = |body: &str| format!("model {{ f: {{ albedo: colour }} = {{ albedo = #808080 }} }}\nscene {{ size = (10px, 10px); {body} }}");
    assert_eq!(completely(&src("stack { w = 4px; h = 4px; finish = model.f }")), "");
    let scaled = completely(&src("stack { w = 4px; h = 4px; finish = model.f * 0.5 }"));
    assert!(scaled.contains("cannot apply `*` to a record and a number"), "{scaled}");
}

/// A slot may hold a gradient, typed `gradient`, so a host can write either
/// a colour or a gradient into one typed `colour | gradient` and the finish
/// made of it draws whichever it holds.
#[test]
fn a_slot_typed_colour_or_gradient_takes_either() {
    let src = "model { look: { albedo: colour | gradient, emission: colour } = { albedo = #808080, emission = #000000 } }
scene { size = (10px, 10px); stack { w = 4px; h = 4px; finish = { albedo = model.look.albedo; emission = model.look.emission } } }";
    assert_eq!(completely(src), "");
    let mut doc = Document::parse_strict("t.fui", src).expect("loads");
    let linear = Value::Call(
        "linear".into(),
        [Value::Num(90.0, fairlightui_lang::unit::Unit::Deg), Value::colour(Color::hex(0x202020)), Value::colour(Color::hex(0x404040))].into(),
    );
    doc.model.set("look", Value::Record([("albedo".to_string(), linear), ("emission".to_string(), Value::colour(Color::hex(0)))].into()));
    assert!(doc.scene(0.0, &mut FixedMetrics::default()).is_ok());
    let wrong = completely("model { g: gradient = #808080 }\nscene { size = (10px, 10px) }");
    assert!(wrong.contains("linear(…)"), "{wrong}");
}

/// Whatever is typed a finish is one, a record a prop holds included: it is
/// made a finish where it is bound, as a theme role and a palette entry are,
/// so it answers `.albedo` with what was written, a colour or a gradient,
/// and `.emission` and `.material` whether or not they were written, and it
/// scales.
#[test]
fn a_record_a_finish_prop_holds_answers_as_a_finish() {
    let body = "stack { w = 4px; h = 4px; finish = { albedo = f.albedo; emission = f.emission; material = f.material } }
      stack { w = 4px; h = 4px; finish = f * 0.5 }
      stack { w = 4px; h = 4px; finish = g * 0.5 }";
    let src = format!(
        "component bar {{\n  props {{ f: finish = {{ albedo = linear(90deg, #202020, #404040) }}; g: finish = theme.bg_panel }}\n  scene {{ size = (20px, 20px); {body} }}\n}}\nscene {{ size = (40px, 40px); bar {{ }}\n  bar {{ f = {{ albedo = #808080; material = matte_plastic }}; g = {{ albedo = #303030 }} }} }}"
    );
    assert_eq!(completely(&src), "");
    let doc = Document::parse("t.fui", src.as_str()).expect("loads");
    assert!(doc.scene(0.0, &mut FixedMetrics::default()).is_ok());
    // A record a `let` holds is a record until it lands where a finish goes.
    let held = in_scene("let t = { albedo = #808080 }", "stack { w = 4px; h = 4px; finish = t * 0.5 }");
    assert!(completely(&held).contains("cannot apply `*` to a record and a number"), "{}", completely(&held));
    assert_eq!(completely(&in_scene("let t = { albedo = #808080 }", "stack { w = 4px; h = 4px; finish = t }")), "");
}

/// A finish's albedo is what was written, a gradient included, typed
/// `albedo`: it passes whole into another finish and scales, a gradient stop
/// by stop, and is not a colour, so it is no gradient's stop.
#[test]
fn a_finish_answers_its_albedo_as_written() {
    let src = |body: &str| format!("palette {{ knob = {{ albedo = linear(90deg, #202020, #404040) }} }}\nscene {{ size = (10px, 10px); {body} }}");
    let worn = src("stack { w = 4px; h = 4px; finish = { albedo = knob.albedo; material = lens } }");
    assert_eq!(completely(&worn), "");
    let doc = Document::parse("t.fui", worn.as_str()).expect("loads");
    let scene = doc.scene(0.0, &mut FixedMetrics::default()).expect("draws");
    let fs: Vec<Brush> = scene
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            fairlightui_core::display::Cmd::Rect { finish, .. } => Some(finish.albedo),
            _ => None,
        })
        .collect();
    assert!(fs.iter().any(|b| matches!(b, Brush::Linear { angle_deg, .. } if *angle_deg == 90.0)), "{fs:?}");
    let scaled = src("stack { w = 4px; h = 4px; finish = { albedo = knob.albedo * 0.5 } }");
    assert_eq!(completely(&scaled), "");
    let doc = Document::parse("t.fui", scaled.as_str()).expect("loads");
    let scene = doc.scene(0.0, &mut FixedMetrics::default()).expect("draws");
    let halved = scene.display.cmds.iter().find_map(|c| match c {
        fairlightui_core::display::Cmd::Rect { finish, .. } => match finish.albedo {
            Brush::Linear { from, to, .. } => Some((from, to)),
            Brush::Solid(_) => None,
        },
        _ => None,
    });
    assert_eq!(halved, Some((Color::hex(0x202020).scale(0.5), Color::hex(0x404040).scale(0.5))));
    let stop = completely(&src("stack { w = 4px; h = 4px; finish = { albedo = linear(0deg, knob.albedo, #000000) } }"));
    assert_ne!(stop, "", "a stop is a colour");
}

/// A count's ends are numbers, which the evaluator refused and the check
/// pass did not look at, and whole ones, so one in a unit is refused too,
/// where the evaluator counted it as its number.
#[test]
fn a_counts_ends_are_numbers() {
    let src = |e: &str| format!("model {{ x: bool = false }}\nscene {{ size = (40px, 40px); if model.x {{ column {{ for i in {e} {{ stack {{ size = (1px, 1px) }} }} }} }} }}\n");
    let said = |e: &str| Document::parse("t.fui", src(e).as_str()).unwrap_or_else(|d| panic!("{d}")).take_warnings().join("\n");
    assert_eq!(said("0 .. 2"), "");
    assert!(said("0 .. 2px").contains("a `for`'s end is a whole number"), "{}", said("0 .. 2px"));
    assert!(said("\"a\" .. 2").contains("a `for`'s end is a whole number, and this is a string"), "{}", said("\"a\" .. 2"));
}

/// Each of a record's four edges is a length, as each of a list's is. The
/// check pass asked only that the record name the four, so one of a string
/// edge loaded, strictly, and was refused at every frame.
#[test]
fn an_edges_records_fields_are_lengths() {
    for src in [
        "scene { size = (40px, 40px); row { padding = { left = \"a\", top = 1px, right = 1px, bottom = 1px } } }",
        "scene { size = (40px, 40px); let r = { left = 1px, top = 1, right = 1px, bottom = 1px }; row { padding = r } }",
        "model { r: { left: str, top: px, right: px, bottom: px } = { left = \"a\", top = 1px, right = 1px, bottom = 1px } }\nscene { size = (40px, 40px); row { padding = model.r } }",
    ] {
        let said = Document::parse_strict("t.fui", src).map(|_| ()).expect_err(src);
        assert!(said.contains("`padding`'s `"), "{said}");
    }
    assert_eq!(strictly("scene { size = (40px, 40px); row { padding = { left = 1px, top = 1px, right = 1px, bottom = 1px } } }"), "");
}

/// A slot typed `number` holds a whole number as it was written or
/// written into it, since a `number` is any number with no unit; one typed
/// `int` holds only whole numbers.
#[test]
fn a_number_slot_holds_a_whole_number_as_written() {
    let src = "model { n: number = 2; k: int = 2; xs: [number] = [1, 2.5] }\nscene { size = (40px, 40px) }";
    let mut doc = Document::parse("t.fui", src).unwrap();
    assert!(matches!(doc.model.get("n"), Some(Value::Int(2))));
    assert!(matches!(doc.model.get("xs"), Some(Value::List(xs)) if matches!(xs[0], Value::Int(1))));
    doc.model.set("n", Value::Int(3));
    assert!(matches!(doc.model.get("n"), Some(Value::Int(3))));
    doc.model.set("n", Value::num(0.5));
    doc.model.set("k", Value::Int(3));
    assert!(matches!(doc.model.get("k"), Some(Value::Int(3))));
    assert!(doc.take_warnings().is_empty());
}

/// Two arms or elements of different types are one of the two, a union, and
/// not anything: a position holds each member to its rule. Two numbers of
/// different units were a number of some unit, and a number and anything
/// else unknown, either of which every position let through, so a length
/// that was an angle on one branch loaded and was refused when it ran.
#[test]
fn a_join_of_different_types_is_a_union() {
    let doc = |lets: &str, body: &str| {
        format!("model {{ on: bool = false }}\nscene {{ size = (40px, 40px); {lets}; {body} }}")
    };
    for (lets, body, said) in [
        ("let x = if model.on { 1px } else { 1deg }", "stack { w = x }", "this is a number in deg"),
        ("let x = if model.on { 1px } else { \"a\" }", "stack { w = x }", "this is a string"),
        ("let xs = (1px, 1deg)", "row { padding = xs }", "this is a number in deg"),
        ("let xs = (1px, 2)", "row { padding = xs }", "this is a bare number"),
    ] {
        let src = doc(lets, body);
        let e = Document::parse_strict("t.fui", &src).map(|_| ()).expect_err(&src);
        assert!(e.contains(said), "{src}\n{e}");
    }
    // Where every member will do, nothing is said.
    for (lets, body) in [
        ("let x = if model.on { 1px } else { 2pct }", "stack { w = x }"),
        ("let x = if model.on { 1deg } else { 57.2958deg }", "stack { w = 10px; h = 10px; profile = dome(x) }"),
    ] {
        assert_eq!(strictly(&doc(lets, body)), "", "{lets}");
    }
}

/// A finish is a prop's whole type: a record given for it is made a finish
/// where it is bound, and is held to what a finish property takes. Inside a
/// list or a record a finish would stay the record it was given as, so a
/// type saying one there is refused.
#[test]
fn a_finish_is_a_props_whole_type() {
    let src = |decl: &str, arg: &str| {
        format!(
            "component bar {{\n  props {{ {decl} }}\n  scene {{ size = (20px, 20px); stack {{ w = 4px; h = 4px; finish = f }} }}\n}}\n\
             scene {{ size = (40px, 40px); bar {{ {arg} }} }}"
        )
    };
    assert_eq!(completely(&src("f: finish = theme.accent", "f = { albedo = #202020 }")), "");
    let said = strictly(&src("f: finish = theme.accent", "f = { albedo = \"x\" }"));
    assert!(said.contains("`albedo` is a colour or `linear(angle, from, to)`, and this is a string"), "{said}");
    let src = "props { looks: [finish] = [theme.accent] }\nscene { size = (40px, 40px) }";
    let said = strictly(src);
    assert!(said.contains("`looks`'s type has a finish inside it, and a finish is only a prop's whole type"), "{said}");
}

/// A tuple, `(a, b)`, holds as many as are written, each in its place, and is
/// what a pair, edges, corners and an outline read; a list, `[a, b]`, holds
/// any number, and is what a loop runs over and an index reads. Neither is
/// the other, however many a list holds.
#[test]
fn a_tuple_is_written_in_parentheses_and_a_list_in_brackets() {
    let doc = |lets: &str, body: &str| format!("scene {{ size = (100px, 40px); {lets}; {body} }}");
    for (src, said) in [
        (doc("let p = [1px, 2px]", "row { padding = p }"), "`padding` is one, two or four lengths, and this is a list"),
        (doc("let p = 1px", "row { padding = [p, p] }"), "`padding` is one, two or four lengths, and this is a list"),
        (doc("let t = (1, 2)", "text { content = \"{t[0]}\" }"), "cannot index a tuple"),
        (doc("let t = (1px, 2px)", "for x in t { stack { w = x } }"), "a tuple"),
        (
            "component part {\n  props { pad: [px] = (1px, 2px) }\n  scene { size = (20px, 20px); row { padding = pad } }\n}\nscene { size = (40px, 40px); part { } }".to_string(),
            "a tuple",
        ),
    ] {
        let e = Document::parse_strict("t.fui", &src).map(|_| ()).expect_err(&src);
        assert!(e.contains(said), "{src}\n{e}");
    }
    for src in [
        doc("let p = (1px, 2px)", "row { padding = p }"),
        doc("let xs = [1px, 2px, 3px]", "for x in xs { stack { w = x } }"),
        "component part {\n  props { pad: (px, px) = (1px, 2px) }\n  scene { size = (20px, 20px); row { padding = pad } }\n}\nscene { size = (40px, 40px); part { pad = (3px, 4px) } }".to_string(),
    ] {
        let d = Document::parse_strict("t.fui", &src).unwrap_or_else(|e| panic!("{src}\n{e}"));
        let mut m = FixedMetrics::default();
        d.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{src}\n{e}"));
        assert_eq!(d.take_warnings().concat(), "", "{src}");
    }
}

/// An instance's `id` is read as a control's is, a name or one with a whole
/// number, and was not checked at load at all.
#[test]
fn an_instances_id_is_checked_where_it_is_written() {
    let src = |id: &str| format!("component k {{ scene {{ size = (10px, 10px) }} }}\nscene {{ size = (40px, 40px); column {{ k {{ id = {id} }} }} }}");
    assert_eq!(completely(&src("(u, 2)")), "");
    let px = strictly(&src("3px"));
    assert!(px.contains("`id` is a name, or a name and an index, and this is a number in px"), "{px}");
    let half = completely(&src("(u, 2.5)"));
    assert!(half.contains("an index is a whole number, and this is a bare number"), "{half}");
}

/// A `for`'s `key` is a number, a string or a name, which the check pass
/// worked out the type of and did not hold to one, so a loop not drawn
/// loaded with any.
#[test]
fn a_fors_key_is_checked_where_it_is_written() {
    let src = |k: &str| format!("model {{ off: bool = false; xs: [{{ id: str }}] = [{{ id = \"a\" }}] }}\nscene {{ size = (40px, 40px); if model.off {{ column {{ for x in model.xs key {k} {{ stack {{ size = (1px, 1px) }} }} }} }} }}");
    for good in ["x.id", "1", "true", "a"] {
        assert_eq!(completely(&src(good)), "", "{good}");
    }
    for bad in ["[x.id]", "#808080", "(x.id, 1)", "{ k = x.id }", "if true { x.id } else { [1] }"] {
        let said = strictly(&src(bad));
        assert!(said.contains("a `for` key is a number, a string or a name"), "{bad}: {said}");
    }
}


/// A grain is `radial`, `linear` or `linear(angle)`, which the check holds
/// to an angle, and a material that writes none is as `linear` is.
#[test]
fn a_grains_angle_is_an_angle() {
    let e = error("materials { m = { anisotropy = 0.5, grain = linear(5px) } }\nscene { size = (10px, 10px); stack { finish = { albedo = #808080, material = m } } }");
    assert!(e.contains("a grain's direction"), "{e}");
    let e = error("materials { m = { grain = none } }\nscene { size = (10px, 10px); stack { finish = { albedo = #808080, material = m } } }");
    assert!(e.contains("radial, linear"), "{e}");

    let grain = |m: &str| {
        let doc = Document::parse_strict("t.fui", &format!("materials {{ m = {{ {m} }} }}\nscene {{ size = (10px, 10px); stack {{ finish = {{ albedo = #808080, material = m }} }} }}")).unwrap();
        let scene = doc.scene(0.0, &mut FixedMetrics::default()).unwrap();
        scene.materials.iter().find(|m| &*m.name == "m").expect("the material").grain
    };
    assert_eq!(grain("roughness = 0.5"), grain("grain = linear"));
    assert_eq!(grain("grain = linear"), grain("grain = linear(0deg)"));
    let default = fairlightui_lang::schema::MATERIAL.iter().find(|p| p.name == fairlightui_lang::schema::Prop::Grain).unwrap();
    assert!(matches!(default.default, fairlightui_lang::schema::Default_::Name("linear")));
}
