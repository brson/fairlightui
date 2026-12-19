//! Components: one `.fui` file used as an element by another.
//!
//! Each test writes its files to a directory of its own, since a `use` is a
//! path on disk.

use std::path::{Path, PathBuf};

use fairlightui_core::display::{Cmd, DisplayList};
use fairlightui_core::node::Id;
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::ui::Action;
use fairlightui_lang::Document;
use rmx::tempfile::{TempDir, tempdir};

/// A counter: its own state, a prop for its label, and a slot for a total
/// that a caller may share.
const COUNTER: &str = r#"
props { label: str = "N" }
model { count: number = 0; total: number = 0 }
scene {
  size = (40px, 20px)
  stack {
    id = hit; bind = model.count; value = model.count + 1; role = button; size = (40px, 20px)
    text { content = "{label}{model.count}/{model.total}" }
  }
}
"#;

fn files(list: &[(&str, &str)]) -> (TempDir, PathBuf) {
    let dir = tempdir().expect("a temporary directory");
    for (name, src) in list {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, src).unwrap();
    }
    let main = dir.path().join(list[0].0);
    (dir, main)
}

fn open(path: &Path) -> Document {
    Document::open_strict(path).unwrap_or_else(|e| panic!("{e}"))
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

fn num(doc: &Document, slot: &str) -> Option<f32> {
    doc.model.get(slot).map(|v| v.as_num().expect("a number"))
}

fn press(doc: &mut Document, id: &str) {
    drawn(doc);
    doc.apply(Action::Activate { id: Id::new(id) });
}

#[test]
fn a_prop_is_its_default_until_a_caller_passes_one() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "counter.fui" as counter
scene { size = (100px, 100px); column { counter { id = a }; counter { id = b; label = "B" } } }
"#,
        ),
        ("counter.fui", COUNTER),
    ]);
    assert_eq!(texts(&open(&main)), ["N0/0", "B0/0"]);
}

#[test]
fn each_instance_keeps_its_own_state_under_its_id() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "counter.fui" as counter
scene { size = (100px, 100px); column { counter { id = a }; counter { id = b } } }
"#,
        ),
        ("counter.fui", COUNTER),
    ]);
    let mut doc = open(&main);
    press(&mut doc, "a/hit");
    press(&mut doc, "a/hit");
    press(&mut doc, "b/hit");
    assert_eq!(texts(&doc), ["N2/0", "N1/0"]);
    // The model is one table, and an instance's slots are in it by path.
    assert_eq!(num(&doc, "a/count"), Some(2.0));
    assert_eq!(num(&doc, "b/count"), Some(1.0));
}

#[test]
fn a_slot_passed_a_place_is_the_callers() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "counter.fui" as counter
model { clicks: number = 5; sum: number = 7 }
scene {
  size = (100px, 100px)
  column { counter { id = a; count = model.clicks; total = model.sum }; counter { id = b; total = model.sum } }
}
"#,
        ),
        ("counter.fui", COUNTER),
    ]);
    let mut doc = open(&main);
    assert_eq!(texts(&doc), ["N5/7", "N0/7"]);
    press(&mut doc, "a/hit");
    assert_eq!(num(&doc, "clicks"), Some(6.0));
    assert!(doc.model.get("a/count").is_none(), "nothing of its own was made");
    assert_eq!(texts(&doc), ["N6/7", "N0/7"]);
}

#[test]
fn instances_nest_and_their_paths_with_them() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "parts/pair.fui" as pair
scene { size = (100px, 100px); column { for i in 0 .. 2 { pair { id = (row, i) } } } }
"#,
        ),
        // Relative to the file that says it, which is in `parts/`.
        (
            "parts/pair.fui",
            r#"
use "../counter.fui" as counter
scene { size = (80px, 20px); row { counter { id = left }; counter { id = right } } }
"#,
        ),
        ("counter.fui", COUNTER),
    ]);
    let mut doc = open(&main);
    assert_eq!(doc.files().filter(|f| f.ends_with("counter.fui")).count(), 1, "the counter is loaded once");
    press(&mut doc, "row[1]/right/hit");
    assert_eq!(num(&doc, "row[1]/right/count"), Some(1.0));
    assert_eq!(texts(&doc), ["N0/0", "N0/0", "N0/0", "N1/0"]);
}

#[test]
fn children_are_built_in_the_callers_scope() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "frame.fui" as frame
let word = "caller"
scene { size = (100px, 100px); frame { title = "T"; text { content = word } } }
"#,
        ),
        (
            "frame.fui",
            r#"
props { title: str = "" }
let word = "component"
scene { size = (100px, 100px); column { text { content = "{title} {word}" }; children } }
"#,
        ),
    ]);
    assert_eq!(texts(&open(&main)), ["T component", "caller"]);
}

#[test]
fn a_component_sees_nothing_of_its_callers_scope() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "leaf.fui" as leaf
let secret = "caller's"
scene { size = (100px, 100px); leaf { } }
"#,
        ),
        ("leaf.fui", "scene { size = (10px, 10px); text { content = \"{secret}\" } }"),
    ]);
    // The caller's `let` is not in scope, so the name is bound to nothing,
    // and drawn leniently it is the word itself.
    let doc = Document::open(&main).unwrap();
    assert_eq!(texts(&doc), ["secret"]);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`secret` names nothing here") && said.contains("leaf.fui"), "{said}");
}

#[test]
fn an_instance_with_state_of_its_own_needs_an_id() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"counter.fui\" as counter\nscene { size = (100px, 100px); counter { } }\n"),
        ("counter.fui", COUNTER),
    ]);
    let doc = Document::open(&main).unwrap();
    drawn(&doc);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`counter` needs an `id`"), "{said}");
    assert!(said.contains("main.fui"), "{said}");

    // Passing every slot leaves nothing to keep, and so nothing to key.
    let (_dir, main) = files(&[
        (
            "main.fui",
            "use \"counter.fui\" as counter\nmodel { c: number = 0 }\nscene { size = (100px, 100px); counter { count = model.c; total = model.c } }\n",
        ),
        ("counter.fui", COUNTER),
    ]);
    assert_eq!(texts(&open(&main)), ["N0/0"]);
}

#[test]
fn an_argument_the_component_does_not_take_is_said_once_where_it_is_written() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"counter.fui\" as counter\nscene { size = (100px, 100px); counter { id = a; labl = \"x\" } }\n"),
        ("counter.fui", COUNTER),
    ]);
    let doc = Document::open(&main).unwrap();
    drawn(&doc);
    let said = doc.take_warnings();
    let about: Vec<&String> = said.iter().filter(|w| w.contains("has no `labl`")).collect();
    assert_eq!(about.len(), 1, "{said:?}");
    assert!(about[0].contains("did you mean `label`"), "{}", about[0]);
}

#[test]
fn a_slot_passed_a_value_is_refused() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"counter.fui\" as counter\nscene { size = (100px, 100px); counter { id = a; total = 3 } }\n"),
        ("counter.fui", COUNTER),
    ]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("passed a place"), "{err}");
}

/// A 40x20 tile that says its own size and a little of its own dimming.
const TILE: &str = r#"
scene {
  size = (40px, 20px)
  stack { id = hit; size = (40px, 20px); dim = 0.5; padding = 2px; role = button; finish = theme.bg_panel }
}
"#;

/// Where the tile at `id` was drawn.
fn rect_of(doc: &Document, id: &str) -> fairlightui_core::geom::Rect {
    let list = drawn(doc);
    list.semantics.iter().find(|e| e.id == Some(Id::new(id))).expect("the tile is drawn").rect
}

fn tiles(main: &str) -> (TempDir, Document) {
    let (dir, path) = files(&[("main.fui", main), ("tile.fui", TILE)]);
    let doc = open(&path);
    (dir, doc)
}

#[test]
fn an_instance_is_placed_by_its_caller_field_by_field() {
    let (_dir, doc) = tiles(
        "use \"tile.fui\" as tile\n\
         scene { size = (200px, 100px); stack { tile { id = a }; tile { id = b; w = 100px; at = (10px, 50px) } } }\n",
    );
    let a = rect_of(&doc, "a/hit");
    assert_eq!((a.w, a.h), (40.0, 20.0), "unplaced, it is the size it says");
    let b = rect_of(&doc, "b/hit");
    // The caller's width replaces the root's; its height is still the root's.
    assert_eq!((b.x, b.y, b.w, b.h), (10.0, 50.0, 100.0, 20.0));
}

#[test]
fn an_instance_may_take_the_leftover_of_a_line() {
    let (_dir, doc) = tiles(
        "use \"tile.fui\" as tile\n\
         scene { size = (200px, 100px); row { w = 200px; gap = 10px; tile { id = a }; tile { id = b; grow = 1 } } }\n",
    );
    assert_eq!(rect_of(&doc, "a/hit").w, 40.0);
    assert_eq!(rect_of(&doc, "b/hit").w, 200.0 - 40.0 - 10.0);
}

#[test]
fn a_callers_dim_multiplies_the_components_own() {
    let (_dir, doc) = tiles("use \"tile.fui\" as tile\nscene { size = (200px, 100px); tile { id = a; dim = 0.5 } }\n");
    let list = drawn(&doc);
    let dims: Vec<f32> = list.cmds.iter().filter_map(|c| c.physical()).map(|p| p.dim).collect();
    assert_eq!(dims, [0.25]);
}

#[test]
fn how_a_component_lays_out_its_own_box_is_not_the_callers() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"tile.fui\" as tile\nscene { size = (200px, 100px); tile { id = a; padding = 8px } }\n"),
        ("tile.fui", TILE),
    ]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("`tile` has no `padding`"), "{err}");
    assert!(err.contains("how `tile` lays out or draws its own box"), "{err}");
}

#[test]
fn a_component_declares_no_prop_with_a_placement_name() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"wide.fui\" as wide\nscene { size = (200px, 100px); wide { w = 50px } }\n"),
        ("wide.fui", "props { w: px = 30px }\nscene { size = (30px, 30px); stack { w = w; h = 30px } }\n"),
    ]);
    let err = Document::open_strict(&main).err().expect("it does not load");
    assert!(err.contains("`w` is placement, which a caller gives any instance"), "{err}");
}

#[test]
fn a_component_with_two_boxes_at_its_top_cannot_be_placed() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"pair.fui\" as pair\nscene { size = (200px, 100px); column { pair { w = 50px } } }\n"),
        ("pair.fui", "scene { size = (30px, 30px); stack { size = (30px, 10px) }; stack { size = (30px, 10px) } }\n"),
    ]);
    let err = Document::open_strict(&main)
        .and_then(|d| d.scene(0.0, &mut FixedMetrics::default()).map(|_| ()))
        .expect_err("strict refuses it");
    assert!(err.contains("`pair` built 2 boxes at its top, so there is no one box to place"), "{err}");
}

#[test]
fn a_component_mistake_is_reported_against_its_own_file() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"bad.fui\" as bad\nscene { size = (100px, 100px); bad { } }\n"),
        ("bad.fui", "scene { size = (10px, 10px); stack { gapp = 1px } }\n"),
    ]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("bad.fui"), "{err}");
    assert!(err.contains("gapp"), "{err}");
}

#[test]
fn the_files_a_document_uses_must_be_there_and_must_not_loop() {
    let (_dir, main) = files(&[("main.fui", "use \"gone.fui\" as gone\nscene { size = (1px, 1px) }\n")]);
    let err = Document::open(&main).err().expect("a missing file");
    assert!(err.contains("cannot read"), "{err}");

    let (_dir, main) = files(&[
        ("a.fui", "use \"b.fui\" as b\nscene { size = (1px, 1px) }\n"),
        ("b.fui", "use \"a.fui\" as a\nscene { size = (1px, 1px) }\n"),
    ]);
    let err = Document::open(&main).err().expect("a cycle");
    assert!(err.contains("cannot use itself"), "{err}");

    let (_dir, main) = files(&[
        ("main.fui", "use \"x.fui\" as text\nscene { size = (1px, 1px) }\n"),
        ("x.fui", "scene { size = (1px, 1px) }\n"),
    ]);
    let err = Document::open(&main).err().expect("a built-in's name");
    assert!(err.contains("already an element"), "{err}");
}

#[test]
fn a_components_materials_join_the_one_table() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"shiny.fui\" as shiny\nscene { size = (10px, 10px); shiny { } }\n"),
        (
            "shiny.fui",
            "materials { chrome = { roughness = 0.1, metallic = 1.0 } }\n\
             palette { face = { albedo = #c8c8c8, material = chrome } }\n\
             scene { size = (10px, 10px); stack { size = (10px, 10px); finish = face } }\n",
        ),
    ]);
    let doc = open(&main);
    let chrome = doc.materials().find("chrome").expect("the component's material");
    let list = drawn(&doc);
    let Some(Cmd::Rect { finish, .. }) = list.cmds.first() else { panic!("{list:?}") };
    assert_eq!(finish.material, chrome);
}

// ---------------------------------------------------------------------------
// Controllers: Rust scoped to one instance
// ---------------------------------------------------------------------------

use std::cell::RefCell;
use std::rc::Rc;

use fairlightui_lang::{Controller, Hosted, Scope, Value};

/// A tally, whose note and count its controller writes.
const TALLY: &str = r#"
use "press.fui" as press
model { note: str = ""; starts: number = 0 }
scene {
  size = (40px, 20px)
  column {
    press { id = up }
    text { content = "{model.note} {model.starts}" }
  }
}
"#;

/// A button with state of its own and no controller.
const PRESS: &str = r#"
model { n: number = 0 }
scene { size = (10px, 10px); stack { id = hit; bind = model.n; value = model.n + 1; role = button } }
"#;

/// Counts what it is told, and says so in its instance's `note`.
struct Tally {
    starts: usize,
    presses: usize,
    log: Rc<RefCell<Vec<String>>>,
}

impl Controller for Tally {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.starts += 1;
        self.log.borrow_mut().push(format!("start {}", scope.path()));
        self.write(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: fairlightui_core::ui::Action) {
        if action == (fairlightui_core::ui::Action::Activate { id: scope.id("up/hit") }) {
            self.presses += 1;
        }
        self.write(scope);
    }
}

impl Tally {
    fn write(&self, scope: &mut Scope<'_>) {
        scope.set("note", Value::Str(format!("{}:{}", scope.path(), self.presses).into()));
        scope.set("starts", Value::num(self.starts as f32));
    }
}

fn hosted(main: &Path, log: &Rc<RefCell<Vec<String>>>) -> Hosted {
    let mut h = Hosted::new(open(main));
    let tally = main.parent().unwrap().join("tally.fui");
    let log = log.clone();
    h.control(tally, move |path| {
        log.borrow_mut().push(format!("make {path}"));
        Box::new(Tally { starts: 0, presses: 0, log: log.clone() })
    });
    h
}

fn frame_texts(h: &mut Hosted) -> Vec<String> {
    let scene = h.frame(0.0, &mut FixedMetrics::default());
    assert_eq!(h.error(), None);
    scene
        .display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { spec, .. } => Some(spec.text.as_str().to_string()),
            _ => None,
        })
        .collect()
}

const TWO_TALLIES: &str = r#"
use "tally.fui" as tally
model { show: bool = true }
scene { size = (100px, 100px); column { tally { id = a }; if model.show { tally { id = b } } } }
"#;

#[test]
fn a_controller_writes_its_instance_before_the_instance_is_first_seen() {
    let (_dir, main) =
        files(&[("main.fui", TWO_TALLIES), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut h = hosted(&main, &log);
    assert_eq!(frame_texts(&mut h), ["a:0 1", "b:0 1"]);
    assert_eq!(*log.borrow(), ["make a", "make b", "start a", "start b"]);
}

#[test]
fn an_intent_inside_an_instance_reaches_the_nearest_controller_around_it() {
    let (_dir, main) =
        files(&[("main.fui", TWO_TALLIES), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut h = hosted(&main, &log);
    frame_texts(&mut h);
    // `b/up/hit` is in `press`, which has no controller, inside `b`, which has.
    h.apply(fairlightui_core::ui::Action::Activate { id: Id::new("b/up/hit") });
    assert_eq!(frame_texts(&mut h), ["a:0 1", "b:1 1"]);
    // And the press's own binding was applied first.
    assert_eq!(h.doc.model.get("b/up/n").and_then(Value::as_num), Some(1.0));
}

#[test]
fn a_controller_outlives_its_instance_going_away_and_a_reload() {
    let (_dir, main) =
        files(&[("main.fui", TWO_TALLIES), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let log = Rc::new(RefCell::new(Vec::new()));
    let mut h = hosted(&main, &log);
    frame_texts(&mut h);
    h.apply(fairlightui_core::ui::Action::Activate { id: Id::new("b/up/hit") });

    h.doc.model.set("show", Value::Bool(false));
    assert_eq!(frame_texts(&mut h), ["a:0 1"]);
    h.doc.model.set("show", Value::Bool(true));
    assert_eq!(frame_texts(&mut h), ["a:0 1", "b:1 1"], "b kept its count");

    // A reload starts the model over, and each controller writes it again.
    h.reload(open(&main)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(frame_texts(&mut h), ["a:0 2", "b:1 2"]);
    assert_eq!(log.borrow().iter().filter(|l| l.starts_with("make")).count(), 2, "{:?}", log.borrow());
}

/// Asked a number, answers ten times it. `ask` comes in and `said` goes out.
const ECHO: &str = r#"
model { in ask: number = 0; out said: number = 0 }
scene { size = (10px, 10px); text { content = "{model.ask}>{model.said}" } }
"#;

/// A button that counts its presses into `ask`, which one echo is passed, and
/// a second echo asked whatever the first said.
const CHAIN: &str = r#"
use "echo.fui" as echo
model { ask: number = 0; said: number = 0; show: bool = true }
scene {
  size = (100px, 100px)
  column {
    stack { id = go; bind = model.ask; value = model.ask + 1; role = button }
    if model.show { echo { id = e; ask = model.ask; said = model.said } }
    echo { id = f; ask = model.said }
  }
}
"#;

struct Echo {
    heard: Rc<RefCell<Vec<String>>>,
}

impl Controller for Echo {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        self.heard.borrow_mut().push(format!("{} {slot}", scope.path()));
        let ask = scope.get("ask").as_num().unwrap();
        scope.set("said", Value::num(ask * 10.0));
    }
}

fn echoes(main: &Path, heard: &Rc<RefCell<Vec<String>>>) -> Hosted {
    let mut h = Hosted::new(open(main));
    let heard = heard.clone();
    h.control(main.parent().unwrap().join("echo.fui"), move |_| Box::new(Echo { heard: heard.clone() }));
    frame_texts(&mut h);
    h
}

/// Two echoes, each asked one element of a list and saying into another.
const ROW_OF_ECHOES: &str = r#"
use "echo.fui" as echo
model { asks: [number] = fill(0, 2); says: [number] = fill(0, 2) }
scene {
  size = (100px, 100px)
  column {
    for i in 0 .. 2 {
      stack { id = (go, i); bind = model.asks[i]; value = model.asks[i] + 1; role = button }
      echo { id = (e, i); ask = model.asks[i]; said = model.says[i] }
    }
  }
}
"#;

#[test]
fn a_controller_passed_an_element_hears_and_writes_that_element_alone() {
    let (_dir, main) = files(&[("main.fui", ROW_OF_ECHOES), ("echo.fui", ECHO)]);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut h = echoes(&main, &heard);
    h.apply(Action::Activate { id: Id::new("go").indexed(1) });
    // The other echo's element did not change, so it hears nothing.
    assert_eq!(*heard.borrow(), ["e[1] ask"]);
    assert_eq!(frame_texts(&mut h), ["0>0", "1>10"]);
}

#[test]
fn a_controller_hears_a_slot_it_was_passed_change_and_what_it_writes_goes_on() {
    let (_dir, main) = files(&[("main.fui", CHAIN), ("echo.fui", ECHO)]);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut h = echoes(&main, &heard);
    assert!(heard.borrow().is_empty(), "nothing has changed yet: {:?}", heard.borrow());

    h.apply(Action::Activate { id: Id::new("go") });
    // `e` hears its `ask`, writes the caller's `said`, which is `f`'s `ask`.
    // Neither hears its own `said`, which is an output.
    assert_eq!(*heard.borrow(), ["e ask", "f ask"]);
    assert_eq!(frame_texts(&mut h), ["1>10", "10>100"]);
}

#[test]
fn only_a_change_is_heard() {
    let (_dir, main) = files(&[("main.fui", CHAIN), ("echo.fui", ECHO)]);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut h = echoes(&main, &heard);
    // The model is the host's to write, and writing what is there is nothing.
    h.doc.model.set("ask", Value::num(0.0));
    h.apply(Action::Activate { id: Id::new("nothing") });
    assert!(heard.borrow().is_empty(), "{:?}", heard.borrow());
}

#[test]
fn an_instance_that_is_not_drawn_still_hears_what_it_was_passed() {
    let (_dir, main) = files(&[("main.fui", CHAIN), ("echo.fui", ECHO)]);
    let heard = Rc::new(RefCell::new(Vec::new()));
    let mut h = echoes(&main, &heard);
    h.doc.model.set("show", Value::Bool(false));
    assert_eq!(frame_texts(&mut h), ["0>0"]);
    h.apply(Action::Activate { id: Id::new("go") });
    assert_eq!(*heard.borrow(), ["e ask", "f ask"]);
    assert_eq!(num(&h.doc, "said"), Some(10.0));
}

/// Hears its `n` and writes it back one more, which is fine alone and a loop
/// with two sharing it.
const UPPER: &str = r#"
model { n: number = 0 }
scene { size = (10px, 10px); text { content = "{model.n}" } }
"#;

struct Upper;

impl Controller for Upper {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn changed(&mut self, scope: &mut Scope<'_>, _: &str) {
        let n = scope.get("n").as_num().unwrap();
        scope.set("n", Value::num(n + 1.0));
    }
}

fn uppers(main: &str) -> (TempDir, Hosted) {
    let (dir, main) = files(&[("main.fui", main), ("upper.fui", UPPER)]);
    let mut h = Hosted::new(open(&main));
    h.control(dir.path().join("upper.fui"), |_| Box::new(Upper));
    frame_texts(&mut h);
    (dir, h)
}

#[test]
fn a_controller_is_not_told_of_its_own_writes() {
    let (_dir, mut h) = uppers(
        "use \"upper.fui\" as upper\nmodel { n: number = 0 }\n\
         scene { size = (100px, 100px); column { stack { id = go; bind = model.n; value = 5; role = button }; upper { id = a; n = model.n } } }\n",
    );
    h.apply(Action::Activate { id: Id::new("go") });
    assert_eq!(num(&h.doc, "n"), Some(6.0));
}

#[test]
#[should_panic(expected = "the controllers did not settle")]
fn controllers_answering_each_other_forever_are_stopped() {
    let (_dir, mut h) = uppers(
        "use \"upper.fui\" as upper\nmodel { n: number = 0 }\n\
         scene { size = (100px, 100px); column {\n\
           stack { id = go; bind = model.n; value = 5; role = button }\n\
           upper { id = a; n = model.n }; upper { id = b; n = model.n } } }\n",
    );
    h.apply(Action::Activate { id: Id::new("go") });
}

struct Rude;

impl Controller for Rude {
    fn start(&mut self, scope: &mut Scope<'_>) {
        scope.set("ask", Value::num(1.0));
    }
}

#[test]
#[should_panic(expected = "`ask` is an input of `e`")]
fn a_controller_may_not_write_an_input() {
    let (_dir, main) = files(&[("main.fui", CHAIN), ("echo.fui", ECHO)]);
    let mut h = Hosted::new(open(&main));
    h.control(main.parent().unwrap().join("echo.fui"), |_| Box::new(Rude));
    h.frame(0.0, &mut FixedMetrics::default());
}

#[test]
fn a_control_inside_a_component_may_not_write_its_input() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"bad.fui\" as bad\nscene { size = (100px, 100px); bad { id = b } }\n"),
        (
            "bad.fui",
            "use \"echo.fui\" as echo\nmodel { in ask: number = 0; in other: number = 0 }\n\
             scene { size = (10px, 10px); column {\n\
               stack { id = hit; bind = model.ask; value = 1; role = button }\n\
               echo { id = e; said = model.other } } }\n",
        ),
        ("echo.fui", ECHO),
    ]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("`ask` is an input, and a control bound to it writes it"), "{err}");
    assert!(err.contains("`other` is an input, and `echo`'s `said` writes it"), "{err}");
}

/// A slot bound by its name is the slot that name is, or one of those a
/// table's names may be, and an input among them is written as surely.
#[test]
fn a_control_may_not_write_an_input_by_its_name() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"bad.fui\" as bad\nscene { size = (100px, 100px); bad { id = b } }\n"),
        (
            "bad.fui",
            "model { in ask: number = 0; free: number = 0; in other: number = 0 }\n\
             let rows = [{ id = 0, slot = \"free\" }, { id = 1, slot = \"other\" }]\n\
             scene { size = (10px, 10px); column {\n\
               stack { id = hit; bind = model[\"ask\"]; value = 1; role = button }\n\
               for r in rows key r.id { stack { id = (row, r.id); bind = model[r.slot]; value = 1; role = button } } } }\n",
        ),
    ]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("`ask` is an input, and a control bound to it writes it"), "{err}");
    assert!(err.contains("`other` is an input, and a control bound to it writes it"), "{err}");
    assert!(!err.contains("`free` is an input"), "{err}");
}

#[test]
fn in_and_out_belong_to_a_model() {
    let (_dir, main) = files(&[("main.fui", "props { in x: number = 0 }\nscene { size = (1px, 1px) }\n")]);
    let err = Document::open_strict(&main).err().expect("it does not parse");
    assert!(err.contains("`in` marks a component's model slot, and this is in `props`"), "{err}");
}

#[test]
fn pressed_and_hovered_are_a_controls_own_and_false_elsewhere() {
    let (_dir, main) = files(&[(
        "main.fui",
        "scene { size = (100px, 100px); column {\n\
           text { content = \"{pressed} {hovered}\" }\n\
           stack { id = a; role = button; size = (60px, 20px); text { content = \"a {pressed} {hovered}\" } }\n\
           stack { id = b; role = button; size = (60px, 20px); text { content = \"b {pressed} {hovered}\" } } } }\n",
    )]);
    let doc = open(&main);
    assert_eq!(texts(&doc), ["false false", "a false false", "b false false"]);
    doc.pointer(Some(Id::new("b")), &[Id::new("a")]);
    assert_eq!(texts(&doc), ["false false", "a true false", "b false true"]);
}

#[test]
fn every_control_a_finger_holds_reads_pressed() {
    let (_dir, main) = files(&[(
        "main.fui",
        "scene { size = (100px, 100px); column {\n\
           stack { id = a; role = button; size = (60px, 20px); text { content = \"a {pressed}\" } }\n\
           stack { id = b; role = button; size = (60px, 20px); text { content = \"b {pressed}\" } } } }\n",
    )]);
    let doc = open(&main);
    doc.pointer(None, &[Id::new("a"), Id::new("b")]);
    assert_eq!(texts(&doc), ["a true", "b true"]);
}

/// A label in the theme's colour, with a theme of its own for opening alone.
const LABEL: &str = r#"
theme { text_label = { albedo = #30a030, material = default } }
scene { size = (40px, 20px); text { content = "x"; finish = theme.text_label } }
"#;

#[test]
fn a_documents_theme_reaches_every_component_in_it() {
    let red = "{ albedo = #a03030, material = default }";
    let (_dir, main) = files(&[
        (
            "main.fui",
            &format!(
                "use \"label.fui\" as label\ntheme {{ text_label = {red} }}\n\
                 scene {{ size = (100px, 100px); column {{ label {{ }}; text {{ content = \"y\"; finish = theme.bg_inset }} }} }}\n"
            ),
        ),
        ("label.fui", LABEL),
        (
            "same.fui",
            &format!(
                "scene {{ size = (100px, 100px); column {{ text {{ content = \"x\"; finish = {red} }}; \
                 text {{ content = \"y\"; finish = theme.bg_inset }} }} }}\n"
            ),
        ),
    ]);
    // The component's own theme is for opening it alone, and the entry the
    // document did not replace is the built-in one.
    let same = open(&main.with_file_name("same.fui"));
    assert_eq!(drawn(&open(&main)).snapshot(), drawn(&same).snapshot());
}

#[test]
fn a_theme_block_replaces_entries_and_adds_none() {
    let (_dir, main) =
        files(&[("main.fui", "theme { bg_insett = { albedo = #ff0000, material = default } }\nscene { size = (1px, 1px) }\n")]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("the theme has no `bg_insett`"), "{err}");
    assert!(err.contains("did you mean `bg_inset`"), "{err}");
}

/// A row of four cells, each bound to one element of a list.
const ROW: &str = r#"
model { cells: [number] = fill(0, 4) }
scene {
  size = (100px, 20px)
  row {
    for i in 0 .. 4 {
      stack { size = (20px, 20px); id = (c, i); bind = model.cells[i]; value = model.cells[i] + 1; role = button }
    }
  }
}
"#;

fn cells(doc: &Document) -> Vec<f32> {
    let Some(Value::List(xs)) = doc.model.get("cells") else { panic!("cells is a list") };
    xs.iter().map(|x| x.as_num().unwrap()).collect()
}

#[test]
fn a_control_may_be_bound_to_one_element_of_a_list() {
    let (_dir, main) = files(&[("main.fui", ROW)]);
    let mut doc = open(&main);
    drawn(&doc);
    assert_eq!(cells(&doc), [0.0; 4]);
    doc.apply(Action::Activate { id: Id::new("c").indexed(2) });
    assert_eq!(cells(&doc), [0.0, 0.0, 1.0, 0.0]);
    drawn(&doc);
    doc.apply(Action::Activate { id: Id::new("c").indexed(2) });
    doc.apply(Action::Activate { id: Id::new("c").indexed(0) });
    assert_eq!(cells(&doc), [1.0, 0.0, 2.0, 0.0]);
}

#[test]
fn an_element_past_the_end_is_said_and_not_bound() {
    let (_dir, main) = files(&[("main.fui", &ROW.replace("0 .. 4", "0 .. 5"))]);
    let err = Document::open_strict(&main)
        .and_then(|d| d.scene(0.0, &mut FixedMetrics::default()).map(|_| ()))
        .expect_err("strict refuses it");
    assert!(err.contains("element 4 is past the end of `cells`, which holds 4"), "{err}");
}

#[test]
fn a_components_slot_may_be_passed_one_element_of_a_list() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            "use \"counter.fui\" as counter\nmodel { xs: [number] = fill(0, 2) }\n\
             scene { size = (100px, 100px); column { for i in 0 .. 2 { counter { id = (c, i); count = model.xs[i] } } } }\n",
        ),
        ("counter.fui", COUNTER),
    ]);
    let mut doc = open(&main);
    let xs = |doc: &Document| -> Vec<f32> {
        let Some(Value::List(xs)) = doc.model.get("xs") else { panic!("`xs` is a list") };
        xs.iter().map(|x| x.as_num().unwrap()).collect()
    };
    press(&mut doc, "c[1]/hit");
    press(&mut doc, "c[1]/hit");
    press(&mut doc, "c[0]/hit");
    assert_eq!(xs(&doc), [1.0, 2.0]);
    assert!(doc.model.get("c[1]/count").is_none(), "nothing of its own was made");
    assert_eq!(texts(&doc), ["N1/0", "N2/0"]);
}

#[test]
fn an_element_passed_to_a_component_has_no_elements_of_its_own() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            "use \"pick.fui\" as pick\nmodel { xs: [[number]] = [[0, 1], [2, 3]] }\n\
             scene { size = (100px, 100px); pick { id = p; row = model.xs[1] } }\n",
        ),
        (
            "pick.fui",
            "model { row: [number] = [0, 0] }\nscene { size = (10px, 10px); stack { id = hit; bind = model.row[0]; value = 9; role = button } }\n",
        ),
    ]);
    let err = Document::open_strict(&main)
        .and_then(|d| d.scene(0.0, &mut FixedMetrics::default()).map(|_| ()))
        .expect_err("strict refuses it");
    assert!(err.contains("`row` is element 1 of `xs`, and has no elements of its own to name"), "{err}");
}

#[test]
fn fill_counts_in_whole_numbers() {
    let (_dir, main) = files(&[("main.fui", "model { xs: [number] = fill(0, 2.5) }\nscene { size = (1px, 1px) }\n")]);
    let err = Document::open_strict(&main).err().expect("it does not load");
    assert!(err.contains("a count is a whole number, and this is a bare number"), "{err}");
}

#[test]
fn binding_an_element_of_an_input_writes_the_input() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"bad.fui\" as bad\nscene { size = (100px, 100px); bad { id = b } }\n"),
        (
            "bad.fui",
            "model { in xs: [number] = fill(0, 2) }\n\
             scene { size = (10px, 10px); stack { id = hit; bind = model.xs[0]; value = 1; role = button } }\n",
        ),
    ]);
    let err = Document::open_strict(&main).err().expect("strict refuses it");
    assert!(err.contains("`xs` is an input, and a control bound to it writes it"), "{err}");
}

struct Typo;

impl Controller for Typo {
    fn start(&mut self, scope: &mut Scope<'_>) {
        scope.set("notee", Value::num(1.0));
    }
}

#[test]
#[should_panic(expected = "`a` has no model slot `notee`")]
fn a_controller_writes_only_slots_its_component_declares() {
    let (_dir, main) =
        files(&[("main.fui", TWO_TALLIES), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let mut h = Hosted::new(open(&main));
    h.control(main.parent().unwrap().join("tally.fui"), |_| Box::new(Typo));
    h.frame(0.0, &mut FixedMetrics::default());
}

/// What a document draws, as the text of each label and the id of each
/// control, in order: what a host or a test sees of it.
fn seen(doc: &Document) -> (Vec<String>, Vec<Id>) {
    let list = drawn(doc);
    let ids = list.semantics.iter().filter_map(|e| e.id).collect();
    (texts(doc), ids)
}

#[test]
fn a_component_written_in_the_file_is_the_component_in_a_file_of_its_own() {
    let caller = r#"
model { shared: number = 3 }
scene {
  size = (100px, 100px)
  column { counter { id = a; label = "A" }; counter { id = b; total = model.shared } }
}
"#;
    let local = format!("component counter {{\n{COUNTER}\n}}\n{caller}");
    let doc = Document::parse_strict("main.fui", local).unwrap_or_else(|e| panic!("{e}"));
    let (_dir, main) = files(&[("main.fui", &format!("use \"counter.fui\" as counter\n{caller}")), ("counter.fui", COUNTER)]);
    let file = open(&main);
    assert_eq!(seen(&doc), seen(&file));
    assert_eq!(seen(&doc).0, ["A0/0", "N0/3"]);

    let mut doc = doc;
    press(&mut doc, "a/hit");
    assert_eq!(num(&doc, "a/count"), Some(1.0), "its own state is under its id");
    assert_eq!(doc.files().collect::<Vec<_>>().len(), 2, "the file and the prelude, each once");
}

#[test]
fn a_component_in_a_file_sees_the_files_elements_and_none_of_its_values() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            r#"
use "leaf.fui" as leaf
let secret = "caller's"
component label {
  props { content: str = "" }
  scene { size = (10px, 10px); text { content = "{content} {secret}" } }
}
component pair {
  scene { size = (20px, 10px); row { leaf { }; label { content = "L" } } }
}
scene { size = (100px, 100px); pair { } }
"#,
        ),
        ("leaf.fui", "scene { size = (10px, 10px); text { content = \"leaf\" } }"),
    ]);
    // The hole names nothing the component sees, which loaded to be edited
    // is said and shown as the word.
    let doc = Document::open(&main).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(texts(&doc), ["leaf", "L secret"]);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`secret` names nothing here"), "{said}");
}

#[test]
fn a_component_does_not_see_those_below_it_or_itself() {
    let src = r#"
component a { scene { size = (10px, 10px); b { } } }
component b { scene { size = (10px, 10px); text { content = "b" } } }
scene { size = (100px, 100px); a { } }
"#;
    let err = Document::parse_strict("main.fui", src).err().expect("strict refuses it");
    assert!(err.contains("`b` is not an element"), "{err}");

    let src = "component a { scene { size = (10px, 10px); a { } } }\nscene { size = (10px, 10px); a { } }\n";
    let err = Document::parse_strict("main.fui", src).err().expect("strict refuses it");
    assert!(err.contains("`a` is not an element"), "{err}");
}

#[test]
fn a_component_takes_a_name_no_element_has() {
    let err = Document::parse("main.fui", "component stack { scene { size = (1px, 1px) } }\nscene { size = (1px, 1px) }")
        .err()
        .expect("refused");
    assert!(err.contains("`stack` is already an element"), "{err}");
    let err = Document::parse(
        "main.fui",
        "component a { scene { size = (1px, 1px) } }\ncomponent a { scene { size = (1px, 1px) } }\nscene { size = (1px, 1px) }",
    )
    .err()
    .expect("refused");
    assert!(err.contains("`a` is used twice"), "{err}");
    let err = Document::parse("main.fui", "component a { model { x: number = 1 } }\nscene { size = (1px, 1px) }").err().expect("refused");
    assert!(err.contains("`a` has no `scene`"), "{err}");
    let err = Document::parse("main.fui", "scene { size = (1px, 1px); component a { } }").err().expect("refused");
    assert!(err.contains("a `component` goes at the top level"), "{err}");
}

/// A button whose one control is the instance.
const PAD: &str = r#"
component pad {
  props { value: number = 0 }
  model { slot: number = 0 }
  scene {
    size = (20px, 20px)
    stack { id = self; bind = model.slot; value = value; role = button; w = 20px; h = 20px }
  }
}
"#;

#[test]
fn a_control_that_is_self_has_the_instances_id() {
    let inline = r#"
model { tab: number = 0 }
scene { size = (100px, 100px); row { for i in 0 .. 3 { stack { id = (tab, i); bind = model.tab; value = i; role = button; w = 20px; h = 20px } } } }
"#;
    let pads = format!(
        "{PAD}\nmodel {{ tab: number = 0 }}\nscene {{ size = (100px, 100px); row {{ for i in 0 .. 3 {{ pad {{ id = (tab, i); slot = model.tab; value = i }} }} }} }}\n"
    );
    let inline = Document::parse_strict("main.fui", inline).unwrap_or_else(|e| panic!("{e}"));
    let mut pads = Document::parse_strict("main.fui", pads).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(seen(&inline).1, seen(&pads).1);
    assert_eq!(seen(&pads).1[2], Id::new("tab").indexed(2));

    drawn(&pads);
    pads.apply(Action::Activate { id: Id::new("tab").indexed(2) });
    assert_eq!(num(&pads, "tab"), Some(2.0));

    // Nested, it is the id the caller gives it, under the caller's own.
    let nested = format!(
        "{PAD}\ncomponent bank {{ scene {{ size = (20px, 20px); pad {{ id = first }} }} }}\nscene {{ size = (100px, 100px); bank {{ id = b }} }}\n"
    );
    let nested = Document::parse_strict("main.fui", nested).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(seen(&nested).1, [Id::new("b/first")]);
}

#[test]
fn self_is_one_control_of_an_instance_with_an_id() {
    let refused = |body: &str| {
        let src = format!("component c {{ scene {{ size = (20px, 20px); {body} }} }}\nscene {{ size = (1px, 1px) }}");
        Document::parse("main.fui", src).err().expect("refused")
    };
    let button = "stack { id = self; bind = model.s; value = 1; role = button }";
    let err = refused(&format!("column {{ {button}; {button} }}"));
    assert!(err.contains("a second control with `id = self`"), "{err}");
    let err = refused(&format!("column {{ for i in 0 .. 2 {{ {button} }} }}"));
    assert!(err.contains("`id = self` inside a `for`"), "{err}");
    // One arm or the other is one control.
    let src = format!(
        "model {{ s: number = 0 }}\ncomponent c {{ model {{ s: number = 0 }}\nscene {{ size = (20px, 20px); if model.s == 0 {{ {button} }} else {{ {button} }} }} }}\nscene {{ size = (1px, 1px); c {{ s = model.s }} }}"
    );
    assert!(Document::parse("main.fui", src).is_ok());

    // With no id there is nothing for it to be.
    let doc = Document::parse("main.fui", format!("{PAD}\nmodel {{ t: number = 0 }}\nscene {{ size = (100px, 100px); pad {{ slot = model.t }} }}")).unwrap();
    drawn(&doc);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`pad` needs an `id`") && said.contains("`id = self`"), "{said}");

    // And an instance is not itself `self`.
    let doc = Document::parse(
        "main.fui",
        format!("{PAD}\ncomponent bank {{ scene {{ size = (20px, 20px); pad {{ id = self }} }} }}\nscene {{ size = (100px, 100px); bank {{ id = b }} }}"),
    )
    .unwrap();
    drawn(&doc);
    let said = doc.take_warnings().concat();
    assert!(said.contains("an instance's `id` is a name of its own"), "{said}");
}

// ---------------------------------------------------------------------------
// Definitions
// ---------------------------------------------------------------------------

const SIZES: &str = r#"
let label = 12px
let word = "big"
let shout = "{word}!"
palette { lamp = theme.accent * 0.5 }
"#;

#[test]
fn definitions_are_read_by_name_from_a_file_or_from_the_same_file() {
    let caller = r#"
scene {
  size = (100px, 100px)
  text { content = "{sizes.shout} {fixed(sizes.label / 1px, 0)}"; size = sizes.label; finish = sizes.lamp }
}
"#;
    let (_dir, main) = files(&[("main.fui", &format!("use \"sizes.fui\" as sizes\n{caller}")), ("sizes.fui", SIZES)]);
    let file = open(&main);
    let local = Document::parse_strict("main.fui", format!("defs sizes {{\n{SIZES}\n}}\n{caller}")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(texts(&file), ["big! 12"]);
    assert_eq!(drawn(&file).cmds, drawn(&local).cmds);
}

#[test]
fn a_component_in_the_file_reads_the_definitions_above_it() {
    let src = r#"
let private = "file's"
defs sizes { let word = "shared" }
component tag { scene { size = (10px, 10px); text { content = "{sizes.word} {private}" } } }
defs later { let word = "below" }
scene { size = (100px, 100px); column { tag { }; text { content = later.word } } }
"#;
    let doc = Document::parse("main.fui", src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(texts(&doc), ["shared private", "below"]);
}

#[test]
fn definitions_read_definitions_and_the_theme_and_nothing_of_their_reader() {
    let src = r#"
model { level: number = 1 }
defs base { let unit = 4px }
defs sizes {
  let gap = base.unit * 2
  let lit = theme.accent * 0.35
}
scene { size = (100px, 100px); column { gap = sizes.gap; text { content = "{fixed(sizes.gap / 1px, 0)}"; finish = sizes.lit } } }
"#;
    let doc = Document::parse_strict("main.fui", src).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(texts(&doc), ["8"]);

    let src = "model { level: number = 1 }\ndefs d { let x = model.level }\nscene { size = (10px, 10px); text { content = \"{d.x}\" } }";
    let err = Document::parse_strict("main.fui", src).err().expect("strict refuses it");
    assert!(err.contains("no model slot named `level`"), "{err}");
}

#[test]
fn a_misspelt_definition_is_said_where_it_is_read() {
    let src = "defs sizes { let label = 12px }\nscene { size = (10px, 10px); text { content = \"x\"; size = sizes.lebel } }";
    let err = Document::parse_strict("main.fui", src).err().expect("strict refuses it");
    assert!(err.contains("no field `lebel`") && err.contains("did you mean `label`"), "{err}");
}

#[test]
fn definitions_hold_only_definitions_and_draw_nothing() {
    for (body, what) in [
        ("model { x: number = 1 }", "`model`"),
        ("props { x: number = 1 }", "`props`"),
        ("scene { size = (1px, 1px) }", "`scene`"),
        ("theme { accent = theme.bg_inset }", "`theme`"),
        ("component c { scene { size = (1px, 1px) } }", "`component`"),
    ] {
        let err = Document::parse("main.fui", format!("defs d {{ {body} }}\nscene {{ size = (1px, 1px) }}")).err().expect("refused");
        assert!(err.contains(&format!("definitions hold no {what}")), "{body}: {err}");
    }
    // A file another uses with no scene is definitions, and the same holds.
    let (_dir, main) = files(&[
        ("main.fui", "use \"d.fui\" as d\nscene { size = (1px, 1px) }"),
        ("d.fui", "model { x: number = 1 }"),
    ]);
    let err = Document::open(&main).err().expect("refused");
    assert!(err.contains("definitions hold no `model`") && err.contains("d.fui"), "{err}");

    let doc = Document::parse("main.fui", "defs d { let x = 1 }\nscene { size = (10px, 10px); d { } }").unwrap();
    drawn(&doc);
    let said = doc.take_warnings().concat();
    assert!(said.contains("`d` is definitions, which draw nothing"), "{said}");
}

#[test]
fn a_name_read_before_the_file_binds_it_is_said_where_it_is_read() {
    // Said at load, or by the frame, which a scope that will not evaluate
    // costs.
    let said = |src: &str| match Document::parse("main.fui", src) {
        Ok(doc) => {
            let frame = doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default();
            doc.take_warnings().concat() + &frame
        }
        Err(e) => e,
    };
    // A palette is bound before the `let`s, so a colour for it goes in defs.
    let s = said("let orange = #ff8a65\npalette { warm = { albedo = orange * 0.15 } }\nscene { size = (1px, 1px) }");
    assert!(s.contains("`orange` is not bound yet here") && s.contains("a `let`, bound later"), "{s}");
    assert!(s.contains("goes in `defs`"), "{s}");
    let s = said("defs hue { let orange = #ff8a65 }\npalette { warm = { albedo = hue.orange * 0.15 } }\nscene { size = (1px, 1px) }");
    assert!(!s.contains("not bound yet"), "{s}");

    // A prop before the `let`s, and a `let` before those below it.
    let s = said("props { a: word = b }\nlet b = 1\nscene { size = (1px, 1px) }");
    assert!(s.contains("`b` is not bound yet here"), "{s}");
    let s = said("let a = b + 1\nlet b = 1\nscene { size = (1px, 1px) }");
    assert!(s.contains("`b` is not bound yet here"), "{s}");

    // The theme comes before definitions, which may be made from it.
    let s = said("defs hue { let orange = #ff8a65 }\ntheme { bg_panel = { albedo = hue.orange * 0.15 } }\nscene { size = (1px, 1px) }");
    assert!(s.contains("`hue` is not bound yet here") && s.contains("cannot read them"), "{s}");
}

/// A selector as uilib writes one: what it writes into its slot and compares
/// with it are generic, `value: T` and `slot: T`, so either may be any type,
/// as long as both are the same.
const TOGGLE: &str = r#"
props { label: str = "ON"; value: T = true; active: bool = model.slot == value }
model { slot: T = false }
scene {
  size = (40px, 20px)
  stack {
    id = hit; bind = model.slot; value = value; role = button; label = label
    text { content = "{value}" }
  }
}
"#;

/// What the strict load of `main.fui` against `toggle.fui` said, if anything.
fn said(main: &str, toggle: &str) -> String {
    let (_dir, main) = files(&[("main.fui", main), ("toggle.fui", toggle)]);
    match Document::open_strict(&main) {
        Ok(doc) => doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default(),
        Err(e) => e,
    }
}

fn using(model: &str, instance: &str) -> String {
    format!("use \"toggle.fui\" as toggle\nmodel {{ {model} }}\nscene {{ size = (100px, 100px); {instance} }}\n")
}

#[test]
fn an_argument_is_held_to_its_parameters_type() {
    let said = said(&using("x: bool = false", "toggle { id = tg; slot = model.x; label = 5px }"), TOGGLE);
    assert!(said.contains("`toggle`'s `label` is a string, and this is a number in px"), "{said}");

    // A slot the component uses at a type of its own is held to it.
    let counter = "model { n: number = 0 }\nscene { size = (40px, 20px); stack { id = hit; role = button; bind = model.n; value = model.n + 1 } }\n";
    let (_dir, main) = files(&[
        ("main.fui", "use \"counter.fui\" as counter\nmodel { x: bool = false }\nscene { size = (100px, 100px); counter { id = c; n = model.x } }\n"),
        ("counter.fui", counter),
    ]);
    let e = Document::open_strict(&main).err().expect("refused");
    assert!(e.contains("`counter`'s `n` holds a bare number, and this slot holds true or false"), "{e}");
}

/// A variable makes a pair generic: any type, but one type.
#[test]
fn a_declared_variable_makes_a_pair_generic() {
    for (model, instance) in [
        ("x: bool = false", "toggle { id = tg; slot = model.x; value = true }"),
        ("x: int = 0", "toggle { id = tg; slot = model.x; value = 2 }"),
        ("x: str = \"a\"", "toggle { id = tg; slot = model.x; value = \"b\" }"),
        ("xs: [bool] = [false, true]", "toggle { id = tg; slot = model.xs[1]; value = false }"),
    ] {
        let said = said(&using(model, instance), TOGGLE);
        assert_eq!(said, "", "{instance}");
    }
    let said = self::said(&using("x: int = 0", "toggle { id = tg; slot = model.x; value = true }"), TOGGLE);
    assert!(
        said.contains("`toggle`'s `value` and `slot` hold one type, and here `value` is true or false and `slot` holds a bare number"),
        "{said}"
    );
    // A slot not passed is the instance's own, and holds its default's type.
    let said = self::said(&using("x: int = 0", "toggle { id = tg; value = 2 }"), TOGGLE);
    assert!(said.contains("`value` is a bare number and `slot` holds true or false"), "{said}");
}

/// Inside its component a variable's parameter is opaque, and a use of it at
/// a type is said there, in the component, rather than at its callers.
#[test]
fn a_variable_is_opaque_inside_its_component() {
    let misused = TOGGLE.replace("content = \"{value}\"", "content = \"{value + 1}\"");
    let said = said(&using("x: bool = false", "toggle { id = tg; slot = model.x; value = true }"), &misused);
    assert!(said.contains("`value` is `T`, which is whatever its caller gives, and this uses it as one type"), "{said}");
    assert!(said.contains("toggle.fui"), "said at the component: {said}");
}

/// A prop may be any word, or a tagged value of one name.
#[test]
fn a_prop_may_be_any_word_or_a_tagged_value() {
    let bar = "props { side: word = left; edge: bevel(px) = bevel(1px) }\n\
               scene { size = (40px, 20px); stack { w = 4px; h = 4px; profile = edge } }\n";
    let said = |args: &str| {
        let main = format!("use \"bar.fui\" as bar\nscene {{ size = (100px, 100px); bar {{ {args} }} }}\n");
        let (_dir, main) = files(&[("main.fui", main.as_str()), ("bar.fui", bar)]);
        match Document::open_strict(&main) {
            Ok(doc) => doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default(),
            Err(e) => e,
        }
    };
    assert_eq!(said("side = right; edge = bevel(2px)"), "");
    let s = said("side = \"right\"");
    assert!(s.contains("`bar`'s `side` is a word, and this is a string"), "{s}");
    let s = said("edge = groove(1px)");
    assert!(s.contains("`bar`'s `edge` is `bevel(…)`, and this is `groove(…)`"), "{s}");
}

/// A record argument has exactly its parameter's fields: one missing is
/// refused, and so is one more, since a record type names every field its
/// values have.
#[test]
fn a_record_argument_has_exactly_its_parameters_fields() {
    let card = "props { p: { w: px, label: str } = { w = 10px, label = \"x\" } }\nscene { size = (40px, 20px); text { content = p.label; w = p.w } }\n";
    let (_dir, main) = files(&[
        ("main.fui", "use \"card.fui\" as card\nscene { size = (100px, 100px); card { p = { w = 20px } } }\n"),
        ("card.fui", card),
    ]);
    let e = Document::open_strict(&main).err().expect("refused");
    assert!(e.contains("`card`'s `p` is `{ w: px, label: str }`, and this is `{ w: px }`"), "{e}");

    let (_dir, main) = files(&[
        ("main.fui", "use \"card.fui\" as card\nscene { size = (100px, 100px); card { p = { w = 20px, label = \"y\", more = 1 } } }\n"),
        ("card.fui", card),
    ]);
    let e = Document::open_strict(&main).err().expect("refused");
    assert!(e.contains("`card`'s `p` is `{ w: px, label: str }`, and this is `{ w: px, label: \"y\", more: int }`"), "{e}");

    let (_dir, main) = files(&[
        ("main.fui", "use \"card.fui\" as card\nscene { size = (100px, 100px); card { p = { w = 20px, label = \"y\" } } }\n"),
        ("card.fui", card),
    ]);
    open(&main);
}

/// A prop that says which words it takes is held to them by every caller,
/// and is not generic, even where every use of it would allow it.
#[test]
fn a_typed_prop_holds_its_callers_to_its_words() {
    let bar = "props { align: start | center | end = center }\nscene { size = (40px, 20px); row { align = align } }\n";
    let main = |align: &str| format!("use \"bar.fui\" as bar\nscene {{ size = (100px, 100px); bar {{ align = {align} }} }}\n");
    let said = |align: &str| {
        let (_dir, main) = files(&[("main.fui", main(align).as_str()), ("bar.fui", bar)]);
        Document::open_complete(&main).err().unwrap_or_default()
    };
    assert_eq!(said("end"), "");
    let typo = said("cneter");
    assert!(typo.contains("`bar`'s `align` is one of `start`, `center`, `end`, and this is `cneter`"), "{typo}");
    // A word prop could be any word, and a complete check says so where the
    // component uses it as a setting.
    let (_dir, main) = files(&[("main.fui", main("end").as_str()), ("bar.fui", &bar.replace("align: start | center | end = center", "align: word = center"))]);
    let e = Document::open_complete(&main).err().expect("refused");
    assert!(e.contains("`align` is one of its settings, and this could be any word"), "{e}");

    // A typed toggle's pair is its type, not generic.
    let typed = TOGGLE.replace("value: T = true;", "value: bool = true;").replace("slot: T = false", "slot: bool = false");
    let said = self::said(&using("x: int = 0", "toggle { id = tg; slot = model.x; value = true }"), &typed);
    assert!(said.contains("`toggle`'s `slot` holds true or false, and this slot holds a bare number"), "{said}");
}

/// A controller writing a typed slot is held to its type.
#[test]
#[should_panic(expected = "`c`'s `n` holds `number`, and its controller wrote `str`")]
fn a_controller_writes_a_typed_slot_its_type() {
    struct Wrong;
    impl Controller for Wrong {
        fn start(&mut self, scope: &mut Scope<'_>) {
            scope.set("n", Value::Str("one".into()));
        }
    }
    let (_dir, main) = files(&[
        ("main.fui", "use \"c.fui\" as c\nscene { size = (100px, 100px); c { id = c } }\n"),
        ("c.fui", "model { n: number = 0 }\nscene { size = (40px, 20px); text { content = \"{model.n}\" } }\n"),
    ]);
    let mut h = Hosted::new(open(&main));
    h.control(main.parent().unwrap().join("c.fui"), |_| Box::new(Wrong));
    frame_texts(&mut h);
}

/// Loaded to be edited, a controller's write of the wrong type is said and
/// stored rather than a panic.
#[test]
fn a_lenient_controller_write_of_the_wrong_type_is_said() {
    struct Wrong;
    impl Controller for Wrong {
        fn start(&mut self, scope: &mut Scope<'_>) {
            scope.set("n", Value::Str("one".into()));
        }
    }
    let (_dir, main) = files(&[
        ("main.fui", "use \"c.fui\" as c\nscene { size = (100px, 100px); c { id = c } }\n"),
        ("c.fui", "model { n: number = 0 }\nscene { size = (40px, 20px); text { content = \"{model.n}\" } }\n"),
    ]);
    let mut h = Hosted::new(Document::open(&main).unwrap());
    h.control(main.parent().unwrap().join("c.fui"), |_| Box::new(Wrong));
    assert_eq!(frame_texts(&mut h), ["one"]);
    let said = h.doc.take_warnings().concat();
    assert!(said.contains("`c`'s `n` holds `number`, and its controller wrote `str`"), "{said}");
}

/// Loaded to be edited, a controller's write to a slot its component does
/// not declare is said and dropped.
#[test]
fn a_lenient_controller_write_to_no_slot_is_said() {
    struct Renamed;
    impl Controller for Renamed {
        fn start(&mut self, scope: &mut Scope<'_>) {
            scope.set("count", Value::num(3.0));
        }
    }
    let (_dir, main) = files(&[
        ("main.fui", "use \"c.fui\" as c\nscene { size = (100px, 100px); c { id = c } }\n"),
        ("c.fui", "model { n: number = 0 }\nscene { size = (40px, 20px); text { content = \"{model.n}\" } }\n"),
    ]);
    let mut h = Hosted::new(Document::open(&main).unwrap());
    h.control(main.parent().unwrap().join("c.fui"), |_| Box::new(Renamed));
    assert_eq!(frame_texts(&mut h), ["0"]);
    let said = h.doc.take_warnings().concat();
    assert!(said.contains("`c` has no model slot `count`; it has n"), "{said}");
}

/// Loaded to be edited, a controller that panics -- here reading a slot an
/// edit renamed -- is said and stopped, and the rest of the document goes on;
/// the next reload makes it again.
#[test]
fn a_lenient_controller_that_panics_is_stopped_until_a_reload() {
    struct Reads {
        starts: Rc<RefCell<u32>>,
    }
    impl Controller for Reads {
        fn start(&mut self, scope: &mut Scope<'_>) {
            *self.starts.borrow_mut() += 1;
            let n = scope.get("n").as_num().expect("`n` is a number");
            scope.set("shown", Value::num(n + 1.0));
        }
    }
    let leaf = |n: &str| format!("model {{ {n}: number = 1; shown: number = 0 }}\nscene {{ size = (40px, 20px); text {{ content = \"{{model.shown}}\" }} }}\n");
    let (dir, main) = files(&[
        ("main.fui", "use \"c.fui\" as c\nscene { size = (100px, 100px); column { c { id = a }\n text { content = \"still\" } } }\n"),
        ("c.fui", leaf("count").as_str()),
    ]);
    let starts = Rc::new(RefCell::new(0));
    let mut h = Hosted::new(Document::open(&main).unwrap());
    let made = starts.clone();
    h.control(dir.path().join("c.fui"), move |_| Box::new(Reads { starts: made.clone() }));
    assert_eq!(frame_texts(&mut h), ["0", "still"]);
    let said = h.doc.take_warnings().concat();
    assert!(said.contains("the controller of `a` panicked: `a` has no model slot `n`; it has count, shown"), "{said}");
    assert!(said.contains("it is stopped until the document is next reloaded"), "{said}");
    frame_texts(&mut h);
    assert_eq!(*starts.borrow(), 1, "a stopped controller is not run again");

    // The edit is put right, and the reload makes the controller again.
    std::fs::write(dir.path().join("c.fui"), leaf("n")).unwrap();
    h.reload(Document::open(&main).unwrap()).unwrap();
    assert_eq!(frame_texts(&mut h), ["2", "still"]);
    assert_eq!(*starts.borrow(), 2);
}

/// Loaded to be edited, a controller's write to a slot an edit made an
/// input is said and dropped.
#[test]
fn a_lenient_controller_write_to_an_input_is_said_and_dropped() {
    struct Writes;
    impl Controller for Writes {
        fn start(&mut self, scope: &mut Scope<'_>) {
            scope.set("n", Value::num(3.0));
        }
    }
    let (_dir, main) = files(&[
        ("main.fui", "use \"c.fui\" as c\nmodel { x: number = 1 }\nscene { size = (100px, 100px); c { id = c; n = model.x } }\n"),
        ("c.fui", "model { in n: number = 0 }\nscene { size = (40px, 20px); text { content = \"{model.n}\" } }\n"),
    ]);
    let mut h = Hosted::new(Document::open(&main).unwrap());
    h.control(main.parent().unwrap().join("c.fui"), |_| Box::new(Writes));
    assert_eq!(frame_texts(&mut h), ["1"]);
    let said = h.doc.take_warnings().concat();
    assert!(said.contains("`n` is an input of `c`, so its controller may not write it"), "{said}");
}

/// A slot is a place both caller and component use, so how its type may
/// differ from the caller's depends on which of them writes it.
#[test]
fn a_slot_argument_is_held_to_its_callers_type_by_its_flow() {
    let main = "use \"c.fui\" as c\nmodel { x: { a: number, b: number, c: number } = { a = 1, b = 2, c = 3 } }\nscene { size = (100px, 100px); c { id = c; r = model.x } }\n";
    let c = |model: &str| format!("model {{ {model} }}\nscene {{ size = (40px, 20px); text {{ content = \"c\" }} }}\n");
    let loads = |model: &str| {
        let (_dir, main) = files(&[("main.fui", main), ("c.fui", &c(model))]);
        Document::open_strict(&main).err().unwrap_or_default()
    };
    // A record type names every field its values have, so whichever way a
    // record slot's state flows, it holds just the caller's fields.
    for flow in ["in ", "out ", ""] {
        assert_eq!(loads(&format!("{flow}r: {{ a: number, b: number, c: number }} = {{ a = 0, b = 0, c = 0 }}")), "", "{flow}");
        let e = loads(&format!("{flow}r: {{ a: number, b: number }} = {{ a = 0, b = 0 }}"));
        assert!(
            e.contains("`c`'s `r` holds `{ a: number, b: number }`, and this slot holds `{ a: number, b: number, c: number }`"),
            "{flow}: {e}"
        );
    }
    // A number is the type that flows: a whole number's slot may be read
    // as a number. A number written into a whole number's slot could be
    // whole, so a normal check takes it, and a complete one does not.
    let main = "use \"c.fui\" as c\nmodel { x: int = 1 }\nscene { size = (100px, 100px); c { id = c; r = model.x } }\n";
    let loads = |model: &str, complete: bool| {
        let (_dir, main) = files(&[("main.fui", main), ("c.fui", &c(model))]);
        match complete {
            true => Document::open_complete(&main).err().unwrap_or_default(),
            false => Document::open_strict(&main).err().unwrap_or_default(),
        }
    };
    assert_eq!(loads("in r: number = 0", true), "");
    assert_eq!(loads("out r: number = 0", false), "");
    let e = loads("out r: number = 0", true);
    assert!(e.contains("an `out` slot is written by the component and read by it as well"), "{e}");
}

/// An `out` slot is read by the component's own expressions, so a caller's
/// slot of a wider type is refused: a number in a whole number's `out` slot
/// would be read inside as whole.
#[test]
fn an_out_slot_is_held_to_just_its_callers_type() {
    let c = "model { out c: int = 0 }
scene { size = (40px, 20px)
  \
             stack { size = (20px, 20px); id = b; bind = model.c; value = model.c + 1; role = button }
  \
             for i in 0 .. model.c { stack { size = 4px } } }
";
    let main = "use \"c.fui\" as c
model { lv: number = 0.5 }
scene { size = (100px, 100px); c { id = c; c = model.lv } }
";
    let (_dir, main) = files(&[("main.fui", main), ("c.fui", c)]);
    let e = Document::open_complete(&main).err().unwrap_or_default();
    assert!(e.contains("`c`'s `c` holds a whole number, and this slot holds a bare number"), "{e}");
}

/// Loaded to be edited, a component's write its caller's slot does not take
/// is said, though it is of the component's own type.
#[test]
fn a_lenient_controller_write_its_callers_slot_does_not_take_is_said() {
    struct Narrow;
    impl Controller for Narrow {
        fn start(&mut self, scope: &mut Scope<'_>) {
            let r = Value::Record(vec![("a".into(), Value::num(4.0)), ("b".into(), Value::num(5.0))].into());
            scope.set("r", r);
        }
    }
    let (_dir, main) = files(&[
        (
            "main.fui",
            "use \"c.fui\" as c\nmodel { x: { a: number, b: number, c: number } = { a = 1, b = 2, c = 3 } }\nscene { size = (100px, 100px); c { id = c; r = model.x } }\n",
        ),
        ("c.fui", "model { r: { a: number, b: number } = { a = 0, b = 0 } }\nscene { size = (40px, 20px); text { content = \"{model.r.a}\" } }\n"),
    ]);
    let mut h = Hosted::new(Document::open(&main).unwrap());
    h.control(main.parent().unwrap().join("c.fui"), |_| Box::new(Narrow));
    assert_eq!(frame_texts(&mut h), ["4"]);
    let said = h.doc.take_warnings().concat();
    assert!(said.contains("`x` holds `{ a: number, b: number, c: number }`, and `r` wrote `{ a: number, b: number }` into it"), "{said}");
}

/// A strip whose box fills whatever holds it when it is opened on its own.
const STRIP: &str = r#"
scene {
  size = (100px, 10px)
  stack { pin = 0px; finish = { albedo = #808080 } }
}
"#;

fn rects(doc: &Document) -> Vec<(f32, f32, f32, f32)> {
    drawn(doc)
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { rect, .. } => Some((rect.x, rect.y, rect.w, rect.h)),
            _ => None,
        })
        .collect()
}

#[test]
fn where_an_instance_sits_is_its_callers_and_never_the_components() {
    // Pinned at its top, the strip fills its own scene, opened on its own.
    let (_d, strip) = files(&[("strip.fui", STRIP)]);
    assert_eq!(rects(&open(&strip)), [(0.0, 0.0, 100.0, 10.0)]);

    // Used in a column and given a height, it is in the column's flow, one
    // after the other, rather than pinned over the column and each other.
    let main = r#"
use "strip.fui" as strip
scene {
  size = (100px, 40px)
  column {
    pin = 0px
    strip { h = 10px }
    strip { h = 10px }
  }
}
"#;
    let (_d, path) = files(&[("main.fui", main), ("strip.fui", STRIP)]);
    assert_eq!(rects(&open(&path)), [(0.0, 0.0, 100.0, 10.0), (0.0, 10.0, 100.0, 10.0)]);

    // And the caller may pin it, as it may any element of its own.
    let pinned = r#"
use "strip.fui" as strip
scene {
  size = (100px, 40px)
  stack {
    pin = 0px
    strip { pin = (0px, 30px, 0px, 0px) }
  }
}
"#;
    let (_d, path) = files(&[("main.fui", pinned), ("strip.fui", STRIP)]);
    assert_eq!(rects(&open(&path)), [(0.0, 30.0, 100.0, 10.0)]);
}

/// A library module is named from the library, so a document anywhere can
/// use one, and a module the library itself uses by a relative path is the
/// same module as one the document names from the library.
#[test]
fn a_library_module_is_found_wherever_the_document_is() {
    let (_dir, main) = files(&[(
        "deep/down/main.fui",
        "use uilib/button as lib_button\nuse uilib/style as style\n\
         scene { size = (80px, 40px); lib_button { id = go; label = \"Go\" } }",
    )]);
    let doc = open(&main);
    assert!(texts(&doc).iter().any(|t| t == "Go"), "{:?}", texts(&doc));
    let read: Vec<&str> = doc.files().collect();
    assert_eq!(read.iter().filter(|f| f.ends_with("style.fui")).count(), 1, "style is two modules: {read:?}");
    assert!(read.contains(&"@res/uilib/button.fui"), "{read:?}");
}

/// A library or a module that is not there is said where it is written,
/// with what is there.
#[test]
fn a_library_or_module_not_there_is_said_with_what_is() {
    let said = |src: &str| {
        let (_dir, main) = files(&[("main.fui", src)]);
        Document::open_strict(&main).err().expect("refused")
    };
    let e = said("use uilb/button as b\nscene { size = (1px, 1px) }");
    assert!(e.contains("there is no library `uilb`") && e.contains("did you mean `uilib`"), "{e}");
    let e = said("use uilib/buton as b\nscene { size = (1px, 1px) }");
    assert!(e.contains("`uilib` has no module `buton`") && e.contains("did you mean `button`"), "{e}");
    assert!(e.contains("available:") && e.contains(" knob ") && !e.contains("prelude"), "{e}");
    let e = said("use uilib as b\nscene { size = (1px, 1px) }");
    assert!(e.contains("`uilib` is a library, and the module in it is missing"), "{e}");
}

/// A variable's parameter passed whole to a generic parameter of another
/// component is passed on, not used: the callee holds it as opaquely. What
/// the callee holds to one type is one type here too, and passed with a
/// value, a parameter is used at that value's type.
#[test]
fn a_variable_passed_on_to_a_generic_parameter_stays_generic() {
    let said = |choice: &str, instance: &str, model: &str| {
        let main = format!("use \"choice.fui\" as choice\nmodel {{ {model} }}\nscene {{ size = (100px, 100px); {instance} }}\n");
        let (_dir, main) = files(&[("main.fui", main.as_str()), ("choice.fui", choice), ("toggle.fui", TOGGLE)]);
        match Document::open_strict(&main) {
            Ok(doc) => doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default(),
            Err(e) => e,
        }
    };
    let choice = |types: (&str, &str), args: &str| {
        format!(
            "use \"toggle.fui\" as toggle\nprops {{ value: {} = 0 }}\nmodel {{ slot: {} = 0 }}\n\
             scene {{ size = (40px, 20px); toggle {{ id = pick; {args} }} }}\n",
            types.0, types.1
        )
    };
    let passed = choice(("T", "T"), "slot = model.slot; value = value");
    assert_eq!(said(&passed, "choice { id = c; slot = model.x; value = 2 }", "x: int = 0"), "");
    assert_eq!(said(&passed, "choice { id = c; slot = model.x; value = \"b\" }", "x: str = \"a\""), "");
    let s = said(&passed, "choice { id = c; slot = model.x; value = true }", "x: int = 0");
    assert!(s.contains("`choice`'s `value` and `slot` hold one type"), "{s}");

    // Two variables passed to one group of the callee's are one type.
    let joined = choice(("T", "U"), "slot = model.slot; value = value");
    let s = said(&joined, "choice { id = c; slot = model.x; value = true }", "x: int = 0");
    assert!(s.contains("`choice`'s `value` and `slot` hold one type"), "{s}");

    // Passed with a value, a variable's parameter is used at its type.
    let fixed = choice(("T", "T"), "slot = model.slot; value = 3");
    let s = said(&fixed, "choice { id = c; slot = model.x; value = 2 }", "x: int = 0");
    assert!(s.contains("`slot` is `T`, which is whatever its caller gives, and this uses it as one type"), "{s}");
}

/// A document whose own controller keeps which screen is shown, beside two
/// tallies with controllers of their own.
const SCREENS: &str = r#"
use "tally.fui" as tally
model { screen: str = "home"; heard: number = 0; show: bool = true }
scene {
  size = (100px, 100px)
  column {
    text { content = "{model.screen} {model.heard}" }
    stack { id = go; bind = model.screen; value = "away"; role = button; size = (10px, 10px) }
    tally { id = a }
    if model.show { tally { id = b } }
  }
}
"#;

/// The document's own: counts the intents it hears, and goes back home.
struct Screens {
    heard: usize,
}

impl Controller for Screens {
    fn start(&mut self, scope: &mut Scope<'_>) {
        assert_eq!(scope.path(), "");
        scope.set("heard", Value::num(self.heard as f32));
        scope.say(fairlightui_lang::Notice::Note("screens started\n".into()));
    }

    fn apply(&mut self, scope: &mut Scope<'_>, _action: Action) {
        self.heard += 1;
        scope.set("heard", Value::num(self.heard as f32));
    }

    fn back(&mut self, scope: &mut Scope<'_>) -> bool {
        let away = matches!(scope.get("screen"), Value::Str(s) if s.as_str() != "home");
        if away {
            scope.set("screen", Value::Str("home".into()));
        }
        away
    }
}

/// A tally that goes back a press, until it has none.
struct Undoing(Tally);

impl Controller for Undoing {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.0.start(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        self.0.apply(scope, action);
    }

    fn back(&mut self, scope: &mut Scope<'_>) -> bool {
        let went = self.0.presses > 0;
        self.0.presses = self.0.presses.saturating_sub(1);
        self.0.write(scope);
        went
    }
}

fn screens(main: &Path) -> Hosted {
    let mut h = Hosted::new(open(main));
    let log = Rc::new(RefCell::new(Vec::new()));
    h.control(main.parent().unwrap().join("tally.fui"), move |_| {
        Box::new(Undoing(Tally { starts: 0, presses: 0, log: log.clone() }))
    });
    h.control_root(|_| Box::new(Screens { heard: 0 }));
    h
}

/// The document's own controller writes its model before the first frame
/// is seen, hears every intent no instance's controller does, and can say
/// something to the host.
#[test]
fn a_documents_own_controller_hears_what_no_instances_does() {
    let (_dir, main) = files(&[("main.fui", SCREENS), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let mut h = screens(&main);
    assert_eq!(frame_texts(&mut h), ["home 0", "a:0 1", "b:0 1"]);
    assert!(h.take_notices().iter().any(|n| n.text() == "screens started\n"), "said, for the host");

    h.apply(Action::Activate { id: Id::new("go") });
    assert_eq!(frame_texts(&mut h), ["away 1", "a:0 1", "b:0 1"], "the binding, then the document's controller");
    h.apply(Action::Activate { id: Id::new("a/up/hit") });
    assert_eq!(frame_texts(&mut h), ["away 1", "a:1 1", "b:0 1"], "a's, and not the document's");

    // A reload starts it again, writing the fresh model.
    h.reload(open(&main)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(frame_texts(&mut h), ["home 1", "a:1 2", "b:0 2"], "what it heard is its own, written again");
}

/// Back is asked of the instances drawn, innermost first, and of the
/// document's own last, until one goes somewhere; an instance not drawn is
/// not asked.
#[test]
fn back_is_asked_of_the_instances_drawn_and_then_the_document() {
    let (_dir, main) = files(&[("main.fui", SCREENS), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let mut h = screens(&main);
    frame_texts(&mut h);
    h.apply(Action::Activate { id: Id::new("go") });
    h.apply(Action::Activate { id: Id::new("b/up/hit") });
    frame_texts(&mut h);

    assert!(h.back(), "b goes back its press");
    assert_eq!(frame_texts(&mut h), ["away 1", "a:0 1", "b:0 1"]);
    assert!(h.back(), "then the document goes home");
    assert_eq!(frame_texts(&mut h), ["home 1", "a:0 1", "b:0 1"]);
    assert!(!h.back(), "and nowhere is left");

    h.apply(Action::Activate { id: Id::new("b/up/hit") });
    h.doc.model.set("show", Value::Bool(false));
    frame_texts(&mut h);
    assert!(!h.back(), "b, not drawn, is not asked");
    h.doc.model.set("show", Value::Bool(true));
    frame_texts(&mut h);
    assert!(h.back(), "drawn again, it is");
}

/// The document's own controller, stopped by a panic in a document loaded
/// to be edited, is made again by the next reload, as an instance's is.
#[test]
fn a_documents_own_controller_stopped_is_made_again_by_a_reload() {
    struct Brittle;
    impl Controller for Brittle {
        fn start(&mut self, scope: &mut Scope<'_>) {
            scope.set("heard", Value::num(0.0));
        }
        fn apply(&mut self, _: &mut Scope<'_>, _: Action) {
            panic!("brittle");
        }
    }
    let (_dir, main) = files(&[("main.fui", SCREENS), ("tally.fui", TALLY), ("press.fui", PRESS)]);
    let mut h = Hosted::new(Document::open(&main).unwrap_or_else(|e| panic!("{e}")));
    let made = Rc::new(RefCell::new(0));
    let count = made.clone();
    h.control_root(move |_| {
        *count.borrow_mut() += 1;
        Box::new(Brittle)
    });
    frame_texts(&mut h);
    h.apply(Action::Activate { id: Id::new("go") });
    assert!(h.take_notices().iter().any(|n| n.text().contains("panicked: brittle")));
    h.reload(Document::open(&main).unwrap_or_else(|e| panic!("{e}"))).unwrap_or_else(|e| panic!("{e}"));
    frame_texts(&mut h);
    assert_eq!(*made.borrow(), 2, "made again");
}

/// A box that says how tall its caller made it, which only the layout knows.
const MEASURED: &str = r#"
model { tall: number = 0; seen: number = 0 }
scene {
  size = (40px, 40px)
  stack {
    stack { id = area; bind = model.seen; role = slider; pin = 0px }
    text { content = "{model.tall}" }
  }
}
"#;

/// Reads how tall `area` was laid out, and counts how many times it is
/// shown a layout.
struct Measure(Rc<RefCell<usize>>);

impl Controller for Measure {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn laid_out(&mut self, scope: &mut Scope<'_>, scene: &fairlightui_core::scene::Scene) {
        *self.0.borrow_mut() += 1;
        let id = scope.id("area");
        let area = scene.display.semantics.iter().find(|e| e.id == Some(id)).expect("drawn").rect;
        scope.set("tall", Value::num(area.h));
    }
}

/// A controller reads where its instance was laid out, and the frame seen
/// is built again with what it wrote, so nothing is shown laid out for a
/// size it no longer has; a frame it writes nothing new in is built once.
#[test]
fn the_frame_seen_is_built_with_what_a_controller_made_of_its_layout() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"measured.fui\" as measured\nmodel { h: number = 30 }\nscene { size = (100px, 100px); measured { id = m; size = (40px, model.h * 1px) } }\n"),
        ("measured.fui", MEASURED),
    ]);
    let mut h = Hosted::new(open(&main));
    let shown = Rc::new(RefCell::new(0));
    let count = shown.clone();
    h.control(main.parent().unwrap().join("measured.fui"), move |_| Box::new(Measure(count.clone())));
    assert_eq!(frame_texts(&mut h), ["30"], "measured before it is seen");
    assert_eq!(frame_texts(&mut h), ["30"]);
    let before = *shown.borrow();
    h.doc.model.set("h", Value::num(50.0));
    assert_eq!(frame_texts(&mut h), ["50"], "and again when its caller resizes it");
    assert_eq!(*shown.borrow(), before + 1, "shown the layout it changed, and not the one built with that");
}

/// Twice what it is passed.
const DOUBLED: &str = r#"
model { in n: number = 0; out twice: number = 0 }
scene { size = (10px, 10px) }
"#;

struct Double;

impl Controller for Double {
    fn start(&mut self, scope: &mut Scope<'_>) {
        self.changed(scope, "n");
    }

    fn changed(&mut self, scope: &mut Scope<'_>, _: &str) {
        let n = scope.get("n").as_num().unwrap();
        scope.set("twice", Value::num(2.0 * n));
    }
}

/// What the document's own controller keeps, which its host tells it.
#[derive(Default)]
struct Kept(f32);

impl Controller for Kept {
    fn start(&mut self, scope: &mut Scope<'_>) {
        scope.set("n", Value::num(self.0));
    }
}

/// The document's own controller is made when it is put there, so its host
/// can tell it something before anything is drawn; and what it writes when
/// told is heard by whoever reads it, as an intent's writes are.
#[test]
fn a_host_tells_a_controller_and_whoever_reads_what_it_writes_hears() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            "use \"doubled.fui\" as doubled\nmodel { n: number = 0; twice: number = 0 }\n\
             scene { size = (100px, 100px); column { doubled { id = d; n = model.n; twice = model.twice }; text { content = \"{model.n} {model.twice}\" } } }\n",
        ),
        ("doubled.fui", DOUBLED),
    ]);
    let mut h = Hosted::new(open(&main));
    h.control(main.parent().unwrap().join("doubled.fui"), |_| Box::new(Double));
    h.control_root(|_| Box::new(Kept::default()));
    let told = h.tell::<Kept, _>("", |k, scope| {
        k.0 = 2.0;
        scope.set("n", Value::num(k.0));
        "told"
    });
    assert_eq!(told, Some("told"));
    assert_eq!(frame_texts(&mut h), ["2 4"], "told before the first frame, and the instance started with it");
    h.tell::<Kept, _>("", |k, scope| {
        k.0 = 3.0;
        scope.set("n", Value::num(k.0));
    });
    assert_eq!(frame_texts(&mut h), ["3 6"], "heard by the instance");
    h.reload(open(&main)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(frame_texts(&mut h), ["3 6"], "what it was told is its own, written again");
}

/// A pad of a button and a slider for each of its values, each its own
/// component, as a library's are.
const BOUND_PAD: &str = r#"
use "key.fui" as key
use "knob.fui" as knob
model { act: str = ""; vals: [number] = [0, 0] }
scene {
  size = (100px, 100px)
  column {
    key { id = undo; slot = model.act; value = "undo" }
    for (i, v) in model.vals { knob { id = (k, i); slot = model.vals[i] } }
    stack { id = own; bind = model.vals[0]; role = slider; size = (10px, 10px) }
  }
}
"#;

const KEY: &str = r#"
props { value: str = "" }
model { slot: str = "" }
scene { size = (10px, 10px); stack { id = hit; bind = model.slot; value = value; role = button; size = (10px, 10px) } }
"#;

const KNOB: &str = r#"
model { slot: number = 0 }
scene { size = (10px, 10px); stack { id = hit; bind = model.slot; role = slider; size = (10px, 10px) } }
"#;

/// Writes down what each intent's control is bound to.
struct Heard(Rc<RefCell<Vec<Option<fairlightui_lang::BoundTo>>>>);

impl Controller for Heard {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        self.0.borrow_mut().push(scope.bound(&action));
    }
}

/// A controller tells its controls apart by what they are bound to, in its
/// own names, through the library components they are in: every press of a
/// button, whether or not it changes the slot, and which element of a list
/// a slider is.
#[test]
fn a_controller_hears_which_of_its_slots_a_control_is_bound_to() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"pad.fui\" as pad\nscene { size = (100px, 100px); pad { id = p } }\n"),
        ("pad.fui", BOUND_PAD),
        ("key.fui", KEY),
        ("knob.fui", KNOB),
    ]);
    let mut h = Hosted::new(open(&main));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let log = heard.clone();
    h.control(main.parent().unwrap().join("pad.fui"), move |_| Box::new(Heard(log.clone())));
    // The sliders, in the order they are drawn: each knob's, then the pad's
    // own.
    let scene = h.frame(0.0, &mut FixedMetrics::default());
    let sliders: Vec<Id> = scene
        .display
        .semantics
        .iter()
        .filter(|e| e.semantics.role == fairlightui_core::semantics::Role::Slider)
        .map(|e| e.id.expect("a control"))
        .collect();
    assert_eq!(sliders.len(), 3);
    let press = Action::Activate { id: Id::new("p/undo/hit") };
    h.apply(press.clone());
    h.apply(press);
    h.apply(Action::SetValue { id: sliders[1], normalized: 0.5 });
    h.apply(Action::SetValue { id: sliders[2], normalized: 0.25 });
    let undo = fairlightui_lang::BoundTo { slot: "act".into(), index: None, payload: Some(Value::Str("undo".into())) };
    let knob = fairlightui_lang::BoundTo { slot: "vals".into(), index: Some(1), payload: None };
    let own = fairlightui_lang::BoundTo { slot: "vals".into(), index: Some(0), payload: None };
    assert_eq!(*heard.borrow(), [Some(undo.clone()), Some(undo), Some(knob), Some(own)]);
}

/// A pad of buttons that say what they mean, through a library button that
/// writes its slot when given no word, as `lib_button` does.
const SAYING_PAD: &str = r#"
use "word.fui" as word
model { tab: int = 0 }
events { undo(); level(int) }
scene {
  size = (100px, 100px)
  column {
    word { id = undo; says = undo() }
    word { id = tab; slot = model.tab; value = 1 }
    stack { id = level; role = button; says = level(3); size = (10px, 10px) }
  }
}
"#;

const WORD: &str = r#"
props { says: E = ""; value: int = 1 }
model { slot: int = 0 }
scene { size = (10px, 10px); stack { id = hit; bind = model.slot; value = value; says = says; role = button; size = (10px, 10px) } }
"#;

/// Writes down the event each intent's control says.
struct Said(Rc<RefCell<Vec<Option<fairlightui_lang::Event>>>>);

impl Controller for Said {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn apply(&mut self, scope: &mut Scope<'_>, action: Action) {
        self.0.borrow_mut().push(scope.says(&action));
    }
}

/// A button that says an event writes nothing and is heard at every press,
/// with what the event carries, by the controller of the instance that
/// placed it; one given no event is the button its `bind` makes it.
#[test]
fn a_button_that_says_an_event_writes_nothing_and_is_heard_at_every_press() {
    let (_dir, main) = files(&[
        ("main.fui", "use \"pad.fui\" as pad\nscene { size = (100px, 100px); pad { id = p } }\n"),
        ("pad.fui", SAYING_PAD),
        ("word.fui", WORD),
    ]);
    let mut h = Hosted::new(open(&main));
    let heard = Rc::new(RefCell::new(Vec::new()));
    let log = heard.clone();
    h.control(main.parent().unwrap().join("pad.fui"), move |_| Box::new(Said(log.clone())));
    h.frame(0.0, &mut FixedMetrics::default());
    let undo = Action::Activate { id: Id::new("p/undo/hit") };
    // The first intent stores what every instance's own slots hold, which
    // read as their defaults until then.
    h.apply(undo.clone());
    let before = h.doc.model.version();
    h.apply(undo);
    h.apply(Action::Activate { id: Id::new("p/level") });
    assert_eq!(h.doc.model.version(), before, "an event is written nowhere");
    assert_eq!(h.doc.model.get("p/undo/slot"), Some(&Value::Int(0)), "not even to the slot the button is bound to");
    h.apply(Action::Activate { id: Id::new("p/tab/hit") });
    assert_ne!(h.doc.model.version(), before, "a button with no event writes its slot");
    let event = |name: &str, args: &[Value]| Some(fairlightui_lang::Event { name: name.into(), args: args.into() });
    assert_eq!(*heard.borrow(), [event("undo", &[]), event("undo", &[]), event("level", &[Value::Int(3)]), None]);
}


/// An event given to a component that a control inside says is the
/// caller's, checked against the caller's `events`: through a library
/// button, and through a component that passes its own on to one.
#[test]
fn an_event_given_to_a_component_is_declared_by_its_caller() {
    const KEY: &str = r#"
props { says: E = "" }
model { slot: int = 0 }
scene { size = (10px, 10px); stack { id = hit; bind = model.slot; value = 1; says = says; role = button; size = (10px, 10px) } }
"#;
    const WRAP: &str = r#"
use "key.fui" as key
props { act: F = "" }
scene { size = (10px, 10px); key { id = inner; says = act } }
"#;
    for (body, wanted) in [
        ("key { id = a; says = stop() }", Some("`stop` is no event this file declares")),
        ("key { id = a; says = \"go\" }", Some("a control says an event its file declares, not a string")),
        ("key { id = a; says = go(1) }", Some("`go` carries nothing, and this gives it one value")),
        ("wrap { id = a; act = stop() }", Some("`stop` is no event this file declares")),
        ("key { id = a; says = go() }", None),
        ("key { id = a }", None),
        ("wrap { id = a; act = go() }", None),
    ] {
        let main = format!("use \"key.fui\" as key\nuse \"wrap.fui\" as wrap\nevents {{ go() }}\nscene {{ size = (40px, 40px); {body} }}\n");
        let (_dir, path) = files(&[("main.fui", &main), ("key.fui", KEY), ("wrap.fui", WRAP)]);
        let got = Document::open_complete(&path).err();
        match wanted {
            Some(w) => assert!(got.as_deref().is_some_and(|e| e.contains(w)), "`{body}`: {got:?}"),
            None => assert_eq!(got, None, "`{body}`"),
        }
    }
}

/// Writes the clock into the document before each frame, when it ticks.
struct Clock {
    ticks: bool,
}

impl Controller for Clock {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn frame(&mut self, scope: &mut Scope<'_>, t: f64) {
        scope.set("n", Value::num(t as f32));
    }

    fn ticking(&self) -> bool {
        self.ticks
    }
}

/// What a controller writes before a frame is in that frame, and heard by
/// an instance that reads it; and one that says it ticks is a host's reason
/// to build again unasked, as a document that reads the clock is.
#[test]
fn a_controller_writes_the_clock_into_each_frame() {
    let (_dir, main) = files(&[
        (
            "main.fui",
            "use \"doubled.fui\" as doubled\nmodel { n: number = 0; twice: number = 0 }\n\
             scene { size = (100px, 100px); column { doubled { id = d; n = model.n; twice = model.twice }; text { content = \"{model.n} {model.twice}\" } } }\n",
        ),
        ("doubled.fui", DOUBLED),
    ]);
    for ticks in [true, false] {
        let mut h = Hosted::new(open(&main));
        h.control(main.parent().unwrap().join("doubled.fui"), |_| Box::new(Double));
        h.control_root(move |_| Box::new(Clock { ticks }));
        let at = |h: &mut Hosted, t: f64| -> String {
            let scene = h.frame(t, &mut FixedMetrics::default());
            assert_eq!(h.error(), None);
            scene.display.cmds.iter().find_map(|c| match c {
                Cmd::Text { spec, .. } => Some(spec.text.as_str().to_string()),
                _ => None,
            }).expect("the text")
        };
        assert_eq!(at(&mut h, 1.0), "1 2", "written before the frame, and heard by the instance in it");
        assert_eq!(at(&mut h, 3.0), "3 6");
        assert!(!h.doc.reads_clock(), "the document itself reads no clock");
        assert_eq!(h.reads_clock(), ticks, "the controller says whether a later frame would differ");
    }
}
