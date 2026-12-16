//! `enabled`: an element or an instance turned off, with everything in it.
//!
//! What being turned off does is the router's: a control turned off takes
//! no pointer and no keyboard. What it looks like is the document's, which
//! reads `enabled` as it reads `pressed`.

use std::path::{Path, PathBuf};

use fairlightui_core::display::{Cmd, DisplayList};
use fairlightui_core::fit::Fit;
use fairlightui_core::interact::Event;
use fairlightui_core::node::Id;
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::ui::Ui;
use fairlightui_lang::{Document, Reuse, Value};
use rmx::tempfile::{TempDir, tempdir};

fn files(list: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let dir = tempdir().expect("a temporary directory");
    for (name, src) in list {
        std::fs::write(dir.path().join(name), src).unwrap();
    }
    let main = dir.path().join(list[0].0);
    (dir, main)
}

/// Each frame drawn reusing what it can of the last, and held to one built
/// whole, so an element kept though what it is in was turned off is found.
fn open(path: &Path) -> Document {
    let mut doc = Document::open_strict(path).unwrap_or_else(|e| panic!("{e}"));
    doc.set_reuse(Reuse::Verify);
    doc
}

fn parse(src: &str) -> Document {
    let mut doc = Document::parse_strict("main.fui", src).unwrap_or_else(|e| panic!("{e}"));
    doc.set_reuse(Reuse::Verify);
    doc
}

fn drawn(doc: &Document) -> DisplayList {
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}")).display
}

fn texts(doc: &Document) -> Vec<String> {
    drawn(doc)
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { spec, .. } => Some(spec.text.as_str().to_string()),
            _ => None,
        })
        .collect()
}

/// Whether the control `id` is turned off, as the router sees it.
fn disabled(doc: &Document, id: &str) -> bool {
    let list = drawn(doc);
    let e = list.semantics.iter().find(|e| e.id == Some(Id::new(id))).unwrap_or_else(|| panic!("no {id}"));
    e.semantics.disabled
}

/// A click on `id`, routed, with what it does applied.
fn click(doc: &mut Document, id: &str) {
    let mut ui = Ui::new();
    let list = drawn(doc);
    let e = list.semantics.iter().find(|e| e.id == Some(Id::new(id))).unwrap();
    let p = Fit::IDENTITY.point(e.rect.center());
    for ev in [Event::down(p, 0.0), Event::up(p, 0.1)] {
        let list = drawn(doc);
        for a in ui.event(ev, &list) {
            doc.apply(a);
        }
    }
}

fn num(doc: &Document, slot: &str) -> f32 {
    doc.model.get(slot).and_then(|v| v.as_num()).unwrap_or_else(|| panic!("no slot {slot}"))
}

#[test]
fn an_element_turned_off_turns_off_what_is_in_it_and_says_so() {
    let mut doc = parse(
        r#"
model { on: bool = true; n: number = 0 }
scene {
  size = (200px, 100px)
  column {
    enabled = model.on
    text { content = "outer {enabled}" }
    stack {
      id = b; bind = model.n; value = model.n + 1; role = button; size = (40px, 20px)
      dim = if enabled { 1 } else { 0.4 }
      text { content = "inner {enabled}" }
    }
  }
  text { content = "beside {enabled}" }
}
"#,
    );
    assert_eq!(texts(&doc), ["outer true", "inner true", "beside true"]);
    assert!(!disabled(&doc, "b"));
    click(&mut doc, "b");
    assert_eq!(num(&doc, "n"), 1.0);

    doc.model.set("on", Value::Bool(false));
    assert_eq!(texts(&doc), ["outer false", "inner false", "beside true"]);
    assert!(disabled(&doc, "b"));
    click(&mut doc, "b");
    assert_eq!(num(&doc, "n"), 1.0, "a click on it does nothing");

    doc.model.set("on", Value::Bool(true));
    assert_eq!(texts(&doc), ["outer true", "inner true", "beside true"]);
    click(&mut doc, "b");
    assert_eq!(num(&doc, "n"), 2.0);
}

#[test]
fn nothing_inside_turns_back_on_what_is_turned_off() {
    let doc = parse(
        r#"
model { n: number = 0 }
scene {
  size = (200px, 100px)
  stack {
    enabled = false
    stack {
      id = b; bind = model.n; value = 1; role = button; size = (40px, 20px); enabled = true
      text { content = "{enabled}" }
    }
  }
}
"#,
    );
    assert_eq!(texts(&doc), ["false"]);
    assert!(disabled(&doc, "b"));
}

#[test]
fn a_control_turned_off_is_never_pressed_or_hovered() {
    let doc = parse(
        r#"
model { on: bool = true; n: number = 0 }
scene {
  size = (200px, 100px)
  stack {
    id = b; bind = model.n; value = 1; role = button; size = (40px, 20px); enabled = model.on
    text { content = "{pressed} {hovered}" }
  }
}
"#,
    );
    doc.pointer(Some(Id::new("b")), &[Id::new("b")]);
    assert_eq!(texts(&doc), ["true true"]);
    let mut doc = doc;
    doc.model.set("on", Value::Bool(false));
    assert_eq!(texts(&doc), ["false false"]);
}

#[test]
fn a_field_turned_off_says_so() {
    let doc = parse(
        r#"
model { name: str = "a" }
scene { size = (200px, 100px); field { id = f; bind = model.name; w = 100px; enabled = false } }
"#,
    );
    assert!(disabled(&doc, "f"));
}

#[test]
fn enabled_is_a_bool() {
    let e = Document::parse_strict("main.fui", "scene { size = (10px, 10px); stack { enabled = 3 } }").err().expect("refused");
    assert!(e.to_string().contains("enabled"), "{e}");
    let e = Document::parse_strict("main.fui", "scene { size = (10px, 10px); text { content = \"{enabled + 1}\" } }")
        .err()
        .expect("refused");
    assert!(e.to_string().contains("bool"), "{e}");
}

/// A button that looks turned off by reading `enabled`, which its caller
/// sets on the instance or on something around it.
const BUTTON: &str = r#"
model { slot: number = 0 }
let look = if enabled { "on" } else { "off" }
scene {
  size = (40px, 20px)
  stack {
    id = self; bind = model.slot; value = model.slot + 1; role = button; size = (40px, 20px)
    text { content = "{look}" }
  }
}
"#;

/// A frame that draws what its caller gives it.
const FRAME: &str = r#"
scene { size = (100px, 40px); row { children } }
"#;

#[test]
fn an_instance_turned_off_turns_off_its_insides_and_what_it_is_given() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "button.fui" as button
use "frame.fui" as frame
model { on: bool = true; n: number = 0; m: number = 0 }
scene {
  size = (200px, 100px)
  column {
    button { id = a; slot = model.n; enabled = model.on }
    row { enabled = model.on; button { id = b } }
    frame { enabled = model.on; button { id = c; slot = model.m } }
    button { id = d }
  }
}
"#,
        ),
        ("button.fui", BUTTON),
        ("frame.fui", FRAME),
    ]);
    let mut doc = open(&main);
    assert_eq!(texts(&doc), ["on", "on", "on", "on"]);
    click(&mut doc, "a");
    assert_eq!(num(&doc, "n"), 1.0);

    doc.model.set("on", Value::Bool(false));
    assert_eq!(texts(&doc), ["off", "off", "off", "on"], "its `let`s, too, see it turned off");
    for id in ["a", "b", "c"] {
        assert!(disabled(&doc, id), "{id}");
    }
    assert!(!disabled(&doc, "d"));
    click(&mut doc, "a");
    click(&mut doc, "c");
    assert_eq!((num(&doc, "n"), num(&doc, "m")), (1.0, 0.0));

    doc.model.set("on", Value::Bool(true));
    assert_eq!(texts(&doc), ["on", "on", "on", "on"]);
    assert!(!disabled(&doc, "c"));
}

#[test]
fn a_component_may_have_a_prop_of_its_own_called_enabled() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "lamp.fui" as lamp
scene { size = (200px, 100px); lamp { id = l; enabled = false } }
"#,
        ),
        (
            "lamp.fui",
            r#"
props { enabled: bool = true }
model { n: number = 0 }
scene {
  size = (40px, 20px)
  stack { id = self; bind = model.n; value = 1; role = button; size = (40px, 20px); text { content = "{enabled}" } }
}
"#,
        ),
    ]);
    let doc = open(&main);
    assert_eq!(texts(&doc), ["false"], "its prop, read by its name");
    assert!(!disabled(&doc, "l"), "and nothing turned off by it");
}

#[test]
fn an_instance_is_given_a_bool() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"button.fui\" as button\nscene { size = (10px, 10px); button { id = a; enabled = 1 } }"),
        ("button.fui", BUTTON),
    ]);
    let e = Document::open_strict(&main).err().expect("refused");
    assert!(e.to_string().contains("enabled"), "{e}");
}

/// The example in `botdocs/fairlightui-language.md`'s "Turned off".
#[test]
fn the_languages_example_loads() {
    let mut doc = parse(
        r#"
model { command: str = ""; can_undo: bool = false }
scene {
  size = (200px, 100px)
  stack {
    id = undo; bind = model.command; value = "undo"; role = button
    enabled = model.can_undo
    dim = if enabled { 1 } else { 0.4 }
    text { content = "UNDO"; weight = if enabled { 700 } else { 400 } }
  }
}
"#,
    );
    assert!(disabled(&doc, "undo"));
    doc.model.set("can_undo", Value::Bool(true));
    assert!(!disabled(&doc, "undo"));
}
