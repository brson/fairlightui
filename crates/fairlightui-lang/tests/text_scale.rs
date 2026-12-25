//! `text_scale`: how much larger than written the reader wants text, which
//! the host says and a document multiplies into what should follow it.

use std::path::PathBuf;

use fairlightui_core::display::Cmd;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::UseOf;
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Hosted, Reuse, replay};

/// Every font size `doc` draws, in order.
fn sizes(doc: &Document) -> Vec<f32> {
    let scene = doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    scene
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { spec, .. } => Some(spec.font.size),
            _ => None,
        })
        .collect()
}

fn strict(src: &str) -> Document {
    Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}"))
}

const LABEL: &str = r#"
scene {
  size = (100px, 40px)
  column {
    text { content = "SCALED"; size = 10px * text_scale }
    text { content = "FIXED"; size = 10px }
  }
}
"#;

#[test]
fn text_scale_is_one_until_the_host_says_otherwise() {
    let mut doc = strict(LABEL);
    assert_eq!(doc.text_scale(), 1.0);
    assert_eq!(sizes(&doc), [10.0, 10.0]);
    doc.set_text_scale(1.5);
    assert_eq!(sizes(&doc), [15.0, 10.0], "only what multiplies by it follows it");
}

#[test]
fn a_length_in_sp_is_pixels_times_the_text_scale() {
    let mut doc = strict(
        r#"
scene {
  size = (100px, 200px)
  column {
    text { content = "SP"; size = 10sp }
    text { content = "PRODUCT"; size = 10px * text_scale }
    text { content = "MIXED"; size = 2px + 4sp }
    text { content = "NEGATED"; size = -(-1.5sp) * 4 }
  }
}
"#,
    );
    assert_eq!(sizes(&doc), [10.0, 10.0, 6.0, 6.0]);
    doc.set_text_scale(2.0);
    assert_eq!(sizes(&doc), [20.0, 20.0, 10.0, 12.0]);
    // It is a length: as a width, and not as a bare number.
    strict("scene { size = (10px, 10px); stack { w = 4sp; h = 1sp + 1px } }");
    let e = match Document::parse_strict("t.fui", "scene { size = (10px, 10px); stack { grow = 2sp } }") {
        Ok(_) => panic!("a length was taken for a share"),
        Err(e) => e,
    };
    assert!(e.contains("a number in px"), "{e}");
}

#[test]
fn sp_is_no_type() {
    let e = match Document::parse_strict("t.fui", "component c {\n  props { s: sp = 7sp }\n  scene { size = (1px, 1px) }\n}\nscene { size = (1px, 1px) }") {
        Ok(_) => panic!("`sp` was taken for a type"),
        Err(e) => e,
    };
    assert!(e.contains("`sp` is not a type") && e.contains("declare it `px`"), "{e}");
    strict("component c {\n  props { s: px = 7sp }\n  scene { size = (1px, 1px) }\n}\nscene { size = (1px, 1px); c { s = 3sp } }");
}

#[test]
fn text_scale_is_a_bare_number_to_the_check_pass() {
    // It scales a length; it is not one.
    let e = match Document::parse_strict("t.fui", "scene { size = (10px, 10px); stack { w = text_scale } }") {
        Ok(_) => panic!("a bare number was taken for a width"),
        Err(e) => e,
    };
    assert!(e.contains("bare number"), "{e}");
    strict("scene { size = (10px, 10px); stack { w = 4px * text_scale; grow = text_scale } }");
    // Named in a string, it is what it reads, not a stray word.
    let doc = strict(r#"scene { size = (100px, 10px); text { content = "{text_scale}" } }"#);
    assert!(doc.take_warnings().is_empty());
}

#[test]
fn a_change_of_text_scale_builds_again_only_what_read_it() {
    // Held to a frame built again whole.
    let mut doc = strict(
        r#"
scene {
  size = (100px, 100px)
  column { text { content = "A"; size = 10px * text_scale }; row { stack { w = 10px; h = 10px } } }
}
"#,
    );
    doc.set_reuse(Reuse::Verify);
    sizes(&doc);
    sizes(&doc);
    let still = doc.reuse();
    assert_eq!(still.kept, still.elements, "{still:?}");

    doc.set_text_scale(2.0);
    assert_eq!(sizes(&doc), [20.0]);
    // The column holds the text that read it; the row and its stack did
    // not read it.
    let after = doc.reuse();
    assert_eq!((after.elements, after.kept), (4, 2), "{after:?}");
}

#[test]
fn a_text_scale_read_through_a_component_and_definitions_is_seen() {
    // As a library's type sizes are read. A frame built through definitions
    // keeps nothing once an input they read changes, as for the clock, so
    // this asks only that what is built is right.
    let mut doc = strict(
        r#"
defs type { let size = 10px * text_scale }
component label { scene { size = (40px, 10px); text { content = "A"; size = type.size } } }
scene { size = (100px, 100px); column { label { }; label { } } }
"#,
    );
    doc.set_reuse(Reuse::Verify);
    assert_eq!(sizes(&doc), [10.0, 10.0]);
    doc.set_text_scale(1.3);
    assert_eq!(sizes(&doc), [13.0, 13.0]);
    doc.set_text_scale(1.0);
    assert_eq!(sizes(&doc), [10.0, 10.0]);
}

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fairlightui-text-scale-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn a_reload_keeps_the_text_scale() {
    let path = dir("reload").join("doc.fui");
    std::fs::write(&path, LABEL).unwrap();
    let mut h = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    h.set_text_scale(1.25);
    h.reload(Document::open(&path).unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.doc.text_scale(), 1.25);
    assert_eq!(sizes(&h.doc), [12.5, 10.0]);
}

#[test]
fn a_literal_in_sp_is_read_solved_and_written_back_in_sp() {
    use fairlightui_lang::literal::{Literal, is_literal};
    use fairlightui_lang::unit::Unit;
    assert_eq!(Literal::read("7sp"), Literal::Num(7.0, Unit::Sp));
    assert_eq!(Literal::read("-1.5sp"), Literal::Num(-1.5, Unit::Sp));
    assert_eq!(Literal::Num(8.0, Unit::Sp).write("7sp"), "8sp");
    assert!(is_literal("7sp") && is_literal("-0.5sp"));
    // The product written out is two things, not one literal.
    assert!(!is_literal("7px * text_scale"));

    let path = dir("solve-sp").join("doc.fui");
    std::fs::write(&path, "lighting { ao_radius = 4sp }\nscene { size = (10px, 10px) }\n").unwrap();
    let mut h = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    h.set_text_scale(1.5);
    h.set_sources(true);
    let scene: Scene = h.frame(0.0, &mut FixedMetrics::default());
    assert_eq!(scene.lighting.ao_radius, 6.0);
    let sources = scene.sources.expect("asked for");
    let d = sources
        .outline
        .uses
        .iter()
        .find_map(|u| matches!(&u.of, UseOf::Rig(n) if &**n == "ao_radius").then(|| u.derived.clone()))
        .expect("the rig's ao_radius");
    let literals = d.literals();
    assert_eq!(literals.iter().map(|s| &*s.text).collect::<Vec<_>>(), ["4sp"], "one literal, the number and its unit");
    let site = literals[0].clone();
    assert_eq!(replay::solve(&d, &site, 9.0), Some(6.0));
    let edit = Literal::Num(6.0, Unit::Sp).write(&site.text);
    assert_eq!(edit, "6sp");
}

#[test]
fn a_literal_scaled_by_the_text_scale_solves_to_what_is_written() {
    // What the element page does with a length it is asked to move: the
    // literal is moved, and the scale it is read at is left as it is.
    let path = dir("solve").join("doc.fui");
    std::fs::write(&path, "lighting { ao_radius = 4px * text_scale }\nscene { size = (10px, 10px) }\n").unwrap();
    let mut h = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    h.set_text_scale(1.5);
    h.set_sources(true);
    let scene: Scene = h.frame(0.0, &mut FixedMetrics::default());
    assert_eq!(scene.lighting.ao_radius, 6.0);
    let sources = scene.sources.expect("asked for");
    let d = sources
        .outline
        .uses
        .iter()
        .find_map(|u| matches!(&u.of, UseOf::Rig(n) if &**n == "ao_radius").then(|| u.derived.clone()))
        .expect("the rig's ao_radius");
    let literals = d.literals();
    assert_eq!(literals.iter().map(|s| &*s.text).collect::<Vec<_>>(), ["4px"], "the scale is no literal");
    let site = literals[0].clone();
    assert_eq!(replay::solve(&d, &site, 6.0), Some(4.0));
    assert_eq!(replay::solve(&d, &site, 9.0), Some(6.0));
}
