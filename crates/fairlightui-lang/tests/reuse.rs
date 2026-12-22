//! What a frame could have kept of the last rather than built again, and
//! that what it could have kept is what it built.

use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Reuse, ReuseStats, Value};

/// `src`, drawn reusing what it can, and each frame built again whole and
/// held to it.
fn open(src: &str) -> Document {
    open_as(src, Reuse::Verify)
}

fn open_as(src: &str, reuse: Reuse) -> Document {
    let mut doc = Document::parse_strict("main.fui", src).unwrap_or_else(|e| panic!("{e}"));
    doc.set_reuse(reuse);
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
model { level: number = 0.5 }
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
model { a: number = 1; b: number = 1 }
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
fn what_builds_a_callers_children_is_asked_again_in_the_callers_scope() {
    // The panel's column builds its caller's row, in its caller's scope,
    // which the column reaches through the instance it is in.
    let mut doc = open(
        r#"
model { title: str = "one"; inside: str = "a" }
component panel {
  props { title: str = "" }
  scene { size = (10px, 10px); stack { column { gap = 2px; children }; text { content = title } } }
}
let word = "{model.inside}!"
scene { size = (100px, 100px); panel { title = model.title; row { text { content = word } } } }
"#,
    );
    draw(&doc, 0.0);
    // The title is read by the panel and its stack, not by the column, so
    // the column is kept with the caller's row in it.
    doc.model.set("title", Value::Str("two".into()));
    let titled = draw(&doc, 0.0);
    assert_eq!((titled.elements, titled.kept, titled.opaque), (6, 3, 0), "{titled:?}");
    // What the caller's row reads, a name its file binds, the column reads
    // too, and asks again in the caller's scope.
    doc.model.set("inside", Value::Str("b".into()));
    let inside = draw(&doc, 0.0);
    assert_eq!((inside.elements, inside.kept), (6, 0), "{inside:?}");
}

#[test]
fn what_a_kept_element_read_is_read_by_what_holds_it() {
    let mut doc = open(
        r#"
model { a: number = 1; b: number = 1 }
scene {
  size = (200px, 100px)
  column { gap = model.a * 1px; row { text { content = "{model.b}" } } }
}
"#,
    );
    draw(&doc, 0.0);
    // The column is built again, around the row it keeps.
    doc.model.set("a", Value::num(2.0));
    let around = draw(&doc, 0.0);
    assert_eq!((around.elements, around.kept), (3, 2), "{around:?}");
    // The column read `b` through the row it kept, and is built again when
    // it changes, though it read nothing else that did.
    doc.model.set("b", Value::num(2.0));
    let inside = draw(&doc, 0.0);
    assert_eq!((inside.elements, inside.kept), (3, 0), "{inside:?}");
}

#[test]
fn an_element_kept_inside_a_kept_one_is_known_the_frame_after() {
    let mut doc = open(
        r#"
model { a: number = 1; b: number = 1 }
scene {
  size = (200px, 100px)
  column {
    text { content = "{model.a}" }
    row { row { stack { w = 4px; h = 4px } }; text { content = "{model.b}" } }
  }
}
"#,
    );
    draw(&doc, 0.0);
    draw(&doc, 0.0);
    // The outer row was kept whole last frame, and what is inside it with
    // it, so a change to `b` still keeps the inner row and its `stack`.
    doc.model.set("b", Value::num(2.0));
    let after = draw(&doc, 0.0);
    assert_eq!((after.elements, after.kept), (6, 2), "{after:?}");
}

#[test]
fn an_element_of_a_list_is_read_as_that_element() {
    let mut doc = open(
        r#"
model { cells: [number] = [1, 2, 3] }
scene {
  size = (200px, 100px)
  column {
    for i in 0 .. 3 {
      row { text { content = "{model.cells[i]}" } }
    }
    for i in 0 .. 3 {
      row { stack { id = (cell, i); role = button; bind = model.cells[i]; value = 9; w = 4px; h = 4px } }
    }
  }
}
"#,
    );
    draw(&doc, 0.0);
    doc.model.set("cells", Value::List(vec![Value::int(1), Value::int(5), Value::int(3)].into()));
    let after = draw(&doc, 0.0);
    // The column and the two rows that read element 1 are built again; the
    // other four rows, and what is in them, are not.
    assert_eq!((after.elements, after.kept), (13, 8), "{after:?}");
}

#[test]
fn storing_an_instances_defaults_changes_nothing_that_read_them() {
    // The first intent stores every instance's own slots at their defaults,
    // which is where they were already read.
    let mut doc = open(
        r#"
model { level: number = 0.5 }
component meter {
  model { on: bool = false; cells: [number] = [1, 2] }
  scene {
    size = (100px, 40px)
    column {
      row { text { content = "{model.on}" } }
      for c in model.cells { row { text { content = "{c}" } } }
      for i in 0 .. 2 { row { text { content = "{model.cells[i]}" } } }
    }
  }
}
scene {
  size = (200px, 100px)
  column {
    row { stack { size = (20px, 20px); id = knob; bind = model.level; role = slider; travel = horizontal(80px) } }
    meter { id = m }
  }
}
"#,
    );
    draw(&doc, 0.0);
    doc.apply(fairlightui_core::ui::Action::SetValue { id: fairlightui_core::node::Id::new("knob"), normalized: 0.9 });
    let after = draw(&doc, 0.0);
    // The outer column, the knob's row and the knob are built again; the
    // meter and everything in it are not.
    assert_eq!((after.elements, after.kept), (15, 12), "{after:?}");
}

/// `src`, drawn reusing what it can, held to each frame built again whole,
/// and saying where everything was written.
fn open_saying(src: &str) -> Document {
    let mut doc = open(src);
    doc.set_sources(true);
    doc
}

#[test]
fn a_frame_saying_where_things_were_written_keeps_what_it_can_and_says_it_again() {
    let doc = open_saying(
        r#"
scene {
  size = (200px, 100px)
  column {
    row { gap = 4px; stack { w = 10px + t * 1px; h = 10px; finish = { albedo = #335577 } } }
    row { gap = 4px; stack { w = 10px; h = 10px; finish = theme.accent } }
  }
}
"#,
    );
    let first = doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    let moved = doc.scene(1.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    // The row that did not read the clock is kept, and said as it was.
    let stats = doc.reuse();
    assert_eq!((stats.elements, stats.kept), (5, 2), "{stats:?}");
    let (first, moved) = (first.sources.expect("said"), moved.sources.expect("said"));
    assert_eq!(first.picked.len(), 2);
    assert_eq!(first.picked.iter().map(|(_, p)| &p.at).collect::<Vec<_>>(), moved.picked.iter().map(|(_, p)| &p.at).collect::<Vec<_>>());
    assert_eq!(first.outline.written.len(), moved.outline.written.len());
}

#[test]
fn an_element_that_read_the_same_value_made_another_way_is_built_again() {
    // `w` is 10px either way, from one literal before the clock passes 1
    // and another after: what an editor of it changes is not the same.
    let doc = open_saying(
        r#"
let w = if t < 1 { 10px } else { 10px }
scene {
  size = (200px, 100px)
  column { row { stack { w = w; h = 10px } } }
}
"#,
    );
    let at = |t: f64| {
        let scene = doc.scene(t, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
        let sources = scene.sources.expect("said");
        let stack = sources.outline.written.iter().find(|w| &*w.name == "stack").expect("the stack").clone();
        let w = stack.props.iter().find(|f| &*f.name == "w").expect("its w").clone();
        w.derived.expect("explained").literals().into_iter().map(|s| s.start).collect::<Vec<_>>()
    };
    let before = at(0.0);
    let after = at(2.0);
    assert_ne!(before, after, "the literal taken changed");
    let stats = doc.reuse();
    assert_eq!(stats.kept, 0, "{stats:?}");
    // And with nothing changed, all of it is kept.
    at(2.0);
    let stats = doc.reuse();
    assert_eq!(stats.kept, stats.elements, "{stats:?}");
}
