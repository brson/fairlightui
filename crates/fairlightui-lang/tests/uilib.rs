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
fn switch_widget(size: Size, style: Style, on: bool) -> DisplayList {
    widget(size, |b| {
        fairlightui_widgets::switch(
            b,
            fairlightui_widgets::Switch { id: Id::new("hit"), text: "ON".into(), on, style, scale: 1.0 },
        );
    })
}

#[test]
fn the_switch_draws_what_the_widget_draws_on_and_off() {
    let mut doc = open("switch.fui");
    for on in [false, true] {
        doc.model.set("slot", Value::Bool(on));
        let theirs = switch_widget(Size::new(58.0, 20.0), Style::stack().size(58.0, 20.0), on);
        assert_eq!(drawn(&doc).snapshot(), theirs.snapshot(), "on = {on}");
    }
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
