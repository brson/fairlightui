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

/// A control turned off takes nothing an action would write, whatever
/// sends it, and not only what the router hands it: but a drag cancelled
/// when it was turned off puts back what was there before it.
#[test]
fn a_control_turned_off_takes_no_action_whatever_sends_it() {
    use fairlightui_core::ui::Action;

    let mut doc = parse(
        r#"
model { on: bool = false; n: number = 0; name: str = "a"; x: number = 0.25 }
scene {
  size = (200px, 100px)
  column {
    enabled = model.on
    stack { id = b; bind = model.n; value = 1; role = button; size = (40px, 20px) }
    field { id = f; bind = model.name; w = 100px }
    stack { id = s; bind = model.x; role = slider; size = (100px, 20px) }
  }
}
"#,
    );
    let off = |doc: &mut Document, on: bool| {
        doc.model.set("on", Value::Bool(on));
        drawn(doc);
    };
    off(&mut doc, false);
    let (b, f, s) = (Id::new("b"), Id::new("f"), Id::new("s"));
    for a in [
        Action::Activate { id: b },
        Action::AltActivate { id: b },
        Action::SetText { id: f, text: "typed".into() },
        Action::Begin { id: s },
        Action::SetValue { id: s, normalized: 0.9 },
    ] {
        assert!(!doc.takes(&a), "{a:?}");
        doc.apply(a);
    }
    assert_eq!(num(&doc, "n"), 0.0);
    assert!(matches!(doc.model.get("name"), Some(Value::Str(t)) if t.as_str() == "a"));
    assert_eq!(num(&doc, "x"), 0.25);

    // Dragged while on, and turned off before it is let go of: cancelled,
    // it puts back what it held.
    off(&mut doc, true);
    doc.apply(Action::Begin { id: s });
    doc.apply(Action::SetValue { id: s, normalized: 0.9 });
    assert_eq!(num(&doc, "x"), 0.9);
    off(&mut doc, false);
    doc.apply(Action::Cancel { id: s });
    assert_eq!(num(&doc, "x"), 0.25);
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

/// An instance whose `enabled` will not read is turned off, as an element
/// whose `enabled` will not read is a placeholder nothing in can be used:
/// what was meant to turn it off does not turn it on.
#[test]
fn an_instance_whose_enabled_will_not_read_is_turned_off() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "button.fui" as button
model { can: [bool] = [true] }
scene { size = (200px, 100px); button { id = a; enabled = model.can[3] } }
"#,
        ),
        ("button.fui", BUTTON),
    ]);
    // Not strictly, which would refuse the document for it: as an editor
    // opens one, carrying on past what will not read.
    let doc = Document::open(&main).unwrap_or_else(|e| panic!("{e}"));
    assert!(disabled(&doc, "a"));
}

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

/// No component has a prop or a model slot of its own called `enabled`,
/// which would take a caller's `enabled = false` as itself and turn nothing
/// off.
#[test]
fn no_prop_or_slot_is_called_enabled() {
    for block in ["props { enabled: bool = true }", "model { enabled: bool = true }"] {
        let e = Document::parse_strict("lamp.fui", format!("{block}\nscene {{ size = (10px, 10px) }}")).err().expect("refused");
        assert!(e.to_string().contains("is called `enabled`, which turns an instance off"), "{e}");
    }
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

/// What turns a part of a generated document off, if anything: a literal,
/// or one of the model's flags.
#[derive(Clone, Copy)]
enum Off {
    Lit(bool),
    Flag(usize),
}

impl Off {
    fn written(self) -> String {
        match self {
            Off::Lit(on) => format!("enabled = {on}; "),
            Off::Flag(k) => format!("enabled = model.f{k}; "),
        }
    }

    fn on(self, flags: &[bool]) -> bool {
        match self {
            Off::Lit(on) => on,
            Off::Flag(k) => flags[k],
        }
    }
}

const FLAGS: usize = 3;

/// A document of stacks, columns and instances, some given `enabled`, with
/// controls among them, written so that what turns each control off is
/// known: every `Off` around it, its own among them.
struct Gen {
    rng: rmx::rand_pcg::Pcg64,
    text: String,
    controls: Vec<(String, Vec<Off>)>,
}

impl Gen {
    fn off(&mut self) -> Option<Off> {
        use rmx::prelude::*;
        match self.rng.random_range(0..6) {
            0 => Some(Off::Lit(false)),
            1 => Some(Off::Lit(true)),
            2 | 3 => Some(Off::Flag(self.rng.random_range(0..FLAGS))),
            _ => None,
        }
    }

    fn node(&mut self, depth: u32, around: &[Off]) {
        use rmx::prelude::*;
        let off = self.off();
        let around: Vec<Off> = around.iter().copied().chain(off).collect();
        let given = off.map(Off::written).unwrap_or_default();
        match (depth, self.rng.random_range(0..3)) {
            (0, _) | (_, 0) => {
                let id = format!("c{}", self.controls.len());
                self.text.push_str(&format!(
                    "stack {{ id = {id}; bind = model.n; value = 1; role = button; size = (4px, 4px); {given}text {{ content = \"{id} {{enabled}}\" }} }}\n"
                ));
                self.controls.push((id, around));
            }
            (_, kind) => {
                let open = if kind == 1 { "column" } else { "frame" };
                self.text.push_str(&format!("{open} {{ {given}\n"));
                for _ in 0..self.rng.random_range(1..=3) {
                    self.node(depth - 1, &around);
                }
                self.text.push_str("}\n");
            }
        }
    }
}

/// Generated documents of controls nested in elements and instances given
/// `enabled`, literally or by the model: each control is turned off just
/// where it or anything around it is, whatever the model's flags, and
/// reads `enabled` as that. Rebuilt with each change of the flags, and
/// verified against a build from nothing, so an element kept though what
/// it is in was turned on or off is found.
#[test]
fn a_control_is_turned_off_just_where_something_around_it_is() {
    use rmx::prelude::*;

    for seed in 0..40 {
        let mut g = Gen { rng: rmx::rand_pcg::Pcg64::seed_from_u64(seed), text: String::new(), controls: Vec::new() };
        g.node(4, &[]);
        let flags: String = (0..FLAGS).map(|k| format!("f{k}: bool = true; ")).collect();
        let main = format!("use \"frame.fui\" as frame\nmodel {{ n: number = 0; {flags}}}\nscene {{\n  size = (400px, 400px)\n{}}}\n", g.text);
        let (_dir, path) = files(&[("main.fui", &main), ("frame.fui", FRAME)]);
        let mut doc = open(&path);
        for bits in 0..1u32 << FLAGS {
            let set: Vec<bool> = (0..FLAGS).map(|k| bits & (1 << k) != 0).collect();
            for (k, on) in set.iter().enumerate() {
                doc.model.set(&format!("f{k}"), Value::Bool(*on));
            }
            let shown = texts(&doc);
            for (id, around) in &g.controls {
                let on = around.iter().all(|o| o.on(&set));
                assert_eq!(disabled(&doc, id), !on, "seed {seed}, flags {set:?}: `{id}`\n{main}");
                assert!(shown.contains(&format!("{id} {on}")), "seed {seed}, flags {set:?}: `{id}` reads `enabled` as {on}\n{main}");
            }
        }
    }
}
