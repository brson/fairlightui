//! What a frame could have kept of the last rather than built again, and
//! that what it could have kept is what it built.

use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Reuse, ReuseStats, Value};

fn open(src: &str) -> Document {
    let mut doc = Document::parse_strict("main.fui", src).unwrap_or_else(|e| panic!("{e}"));
    doc.set_reuse(Reuse::Verify);
    doc
}

fn draw(doc: &Document, t: f64) -> ReuseStats {
    doc.scene(t, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    doc.reuse()
}

#[test]
fn a_frame_drawn_again_could_have_kept_all_of_itself() {
    let doc = open(
        r#"
model { level = 0.5 }
scene {
  size = (200px, 100px)
  column {
    text { content = "{round(model.level * 100)}" }
    row { gap = 4px; stack { w = 10px; h = 10px; finish = theme.accent } }
  }
}
"#,
    );
    draw(&doc, 0.0);
    let again = draw(&doc, 0.0);
    assert_eq!(again.kept, again.elements, "{again:?}");
    // Everything but the scene's own node, which no element built.
    assert_eq!(again.kept_nodes, again.nodes - 1, "{again:?}");
}

#[test]
fn a_changed_slot_costs_what_reads_it_and_what_holds_that() {
    let mut doc = open(
        r#"
model { a = 1; b = 1 }
scene {
  size = (200px, 100px)
  column {
    text { content = "{model.a}" }
    row { text { content = "{model.b}" } }
  }
}
"#,
    );
    draw(&doc, 0.0);
    doc.model.set("a", Value::num(2.0));
    let after = draw(&doc, 0.0);
    // The column holds the text that read `a`; the row and its text did
    // not read it.
    assert_eq!((after.elements, after.kept), (4, 2), "{after:?}");
}

#[test]
fn an_instance_reads_what_the_definitions_it_uses_read_though_another_made_them() {
    // The second `bar` finds `anim` made by the first, and reads the clock
    // through it all the same: kept at the same time, built at another.
    let doc = open(
        r#"
defs anim { let w = 10px + t * 1px }
component bar { scene { size = (10px, 10px); stack { w = anim.w; h = 4px } } }
scene { size = (100px, 100px); column { bar { }; bar { } } }
"#,
    );
    draw(&doc, 0.0);
    let still = draw(&doc, 0.0);
    assert_eq!(still.kept, still.elements, "{still:?}");
    let later = draw(&doc, 1.0);
    assert_eq!(later.kept, 0, "{later:?}");
}

#[test]
fn what_builds_a_callers_children_cannot_be_kept_and_what_holds_it_can() {
    let doc = open(
        r#"
component panel { scene { size = (10px, 10px); column { gap = 2px; children } } }
scene { size = (100px, 100px); row { panel { text { content = "inside" } } } }
"#,
    );
    draw(&doc, 0.0);
    let again = draw(&doc, 0.0);
    // The panel's column built its caller's text, in its caller's scope.
    assert_eq!(again.opaque, 1, "{again:?}");
    // The row, the instance and the text are each asked from where they
    // begin; the column is not.
    assert_eq!(again.kept, again.elements - 1, "{again:?}");
}
