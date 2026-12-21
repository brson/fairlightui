//! The panel against a document hosted as the viewed app hosts it: what is
//! typed is drafted, scenes behind what was typed are left alone, changes
//! made elsewhere come in as edits, and undo, redo and commit are the
//! drafts'.

use super::*;
use fairlightui_core::interact::Modifiers;
use fairlightui_lang::{Document, Hosted};
use fairlightui_text::bundled;
use std::path::PathBuf;

const DOC: &str = "scene {\n  size = (100px, 40px)\n  stack { size = (20px, 20px); finish = { albedo = #335577 } }\n}\n";

/// A document of its own for each test, since a commit writes it.
fn file(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fairlightui-source-panel-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    let path = d.join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    path
}

/// The viewed document, and the panel open on it, shown its first scene.
fn opened(name: &str) -> (Hosted, Source, PathBuf) {
    let path = file(name);
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    hosted.set_sources(true);
    let mut source = Source::new(Link::unheard());
    source.set_open(true);
    source.observe(&frame(&mut hosted));
    build(&mut source);
    (hosted, source, path)
}

fn frame(hosted: &mut Hosted) -> Scene {
    hosted.frame(0.0, &mut bundled::shaper())
}

fn build(source: &mut Source) -> Arc<Scene> {
    source.scene(LogicalSize::new(1200.0, 700.0), 1.0, &mut bundled::shaper())
}

fn drafted(hosted: &mut Hosted) -> String {
    frame(hosted).sources.as_ref().and_then(|s| s.text.as_ref()).expect("the text").text.to_string()
}

/// Make `revisions`, as the viewed app does: a draft that will not be read
/// is said, as a notice, and drawn as the last that would.
fn revise(hosted: &mut Hosted, revisions: Vec<Revision>) {
    for r in revisions {
        let _ = hosted.revise(r);
    }
}

fn typed(source: &mut Source, text: &str) -> Vec<Revision> {
    let id = source.view().expect("a view").text_id();
    source.apply(Action::Type { id, text: Str::from(text.to_string()) })
}

fn key(source: &mut Source, key: KeyName, mods: Modifiers) -> Vec<Revision> {
    let id = source.view().expect("a view").text_id();
    source.apply(Action::Key { id, press: KeyPress::new(key).with_mods(mods) })
}

const CTRL: Modifiers = Modifiers { ctrl: true, shift: false, alt: false };

#[test]
fn what_is_typed_is_drafted_and_a_run_of_it_is_one_step() {
    let (mut hosted, mut source, path) = opened("typed");
    assert_eq!(source.text().as_deref(), Some(DOC));
    for ch in ["// ", "a", "b"] {
        let r = typed(&mut source, ch);
        revise(&mut hosted, r);
    }
    let r = key(&mut source, KeyName::Enter, Modifiers::default());
    revise(&mut hosted, r);
    let now = format!("// ab\n{DOC}");
    assert_eq!(drafted(&mut hosted), now);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(now.clone()));

    // Undo is the drafts', a step at a time: the line break, then the run
    // of typing.
    let r = key(&mut source, KeyName::Char('z'), CTRL);
    assert_eq!(r, [Revision::Close, Revision::Undo]);
    revise(&mut hosted, r);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("// ab{DOC}")));
    let r = key(&mut source, KeyName::Char('z'), CTRL);
    revise(&mut hosted, r);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text().as_deref(), Some(DOC));
    let r = key(&mut source, KeyName::Char('y'), CTRL);
    revise(&mut hosted, r);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("// ab{DOC}")));

    // And Ctrl+S writes the drafts to the file.
    assert_eq!(std::fs::read_to_string(&path).unwrap(), DOC);
    let r = key(&mut source, KeyName::Char('s'), CTRL);
    revise(&mut hosted, r);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("// ab{DOC}"));
}

#[test]
fn a_scene_behind_what_was_typed_is_left_alone() {
    let (mut hosted, mut source, _) = opened("behind");
    // A scene from before anything was typed, come after it: the viewed
    // app builds them all the while, for an animation, a hover.
    let before = frame(&mut hosted);
    let first = typed(&mut source, "x");
    source.observe(&before);
    assert_eq!(source.text(), Some(format!("x{DOC}")));
    // And again, as it is said again by every frame until the edit is made.
    source.observe(&before);
    assert_eq!(source.text(), Some(format!("x{DOC}")));
    let second = typed(&mut source, "y");
    revise(&mut hosted, first);
    // The scene of the first is older than the panel's text: kept as it is.
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("xy{DOC}")));
    revise(&mut hosted, second);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("xy{DOC}")));
    assert_eq!(drafted(&mut hosted), format!("xy{DOC}"));
}

#[test]
fn a_change_made_elsewhere_comes_in_as_an_edit_and_the_caret_stays_with_its_text() {
    let (mut hosted, mut source, _) = opened("elsewhere");
    // A caret after `stack`.
    let at = DOC.find("stack").unwrap() + "stack".len();
    let id = source.view().unwrap().text_id();
    for _ in 0..2 {
        source.apply(Action::Key { id, press: KeyPress::new(KeyName::Down) });
    }
    let row_start = DOC.find("  stack").unwrap();
    for _ in row_start..at {
        source.apply(Action::Key { id, press: KeyPress::new(KeyName::Right) });
    }
    assert_eq!(source.view().unwrap().editor().spans()[0].head, at);

    // The colour rewritten, as the finish page's sliders do, and a line
    // put in above.
    let colour = DOC.find("#335577").unwrap() as u32;
    let file = frame(&mut hosted).sources.as_ref().unwrap().text.as_ref().unwrap().file.clone();
    let edit = |start: u32, was: &str, now: &str| {
        Revision::Edit(SourceEdit { file: file.clone(), start, end: start + was.len() as u32, was: was.into(), now: now.into() })
    };
    revise(&mut hosted, vec![edit(colour, "#335577", "#808080"), edit(0, "", "// above\n"), Revision::Close]);
    source.observe(&frame(&mut hosted));
    let now = format!("// above\n{}", DOC.replace("#335577", "#808080"));
    assert_eq!(source.text(), Some(now.clone()));
    assert_eq!(source.view().unwrap().editor().spans()[0].head, at + "// above\n".len());

    // What is typed next is of the text as it is now.
    let r = typed(&mut source, "s");
    revise(&mut hosted, r);
    let mut typed_now = now.clone();
    typed_now.insert(at + "// above\n".len(), 's');
    assert_eq!(drafted(&mut hosted), typed_now);
}

#[test]
fn text_that_will_not_draw_is_still_the_text() {
    let (mut hosted, mut source, _) = opened("broken");
    // Half an element, which does not parse: the scenes are the last good
    // one's, but say the text as drafted, so nothing typed is taken back.
    let mut read = Vec::new();
    for ch in ["s", "t", "a"] {
        for r in typed(&mut source, ch) {
            read.push(hosted.revise(r));
        }
        source.observe(&frame(&mut hosted));
    }
    assert_eq!(source.text(), Some(format!("sta{DOC}")));
    assert!(read.last().unwrap().is_err(), "the draft is not read");
}

#[test]
fn the_panel_draws_the_text_coloured_and_takes_the_keys() {
    let (_, mut source, _) = opened("drawn");
    let scene = build(&mut source);
    let text = scene.display.semantics.iter().find(|e| e.id == Some(source.view().unwrap().text_id())).expect("the text");
    assert!(text.semantics.actions.contains(Actions::KEYS));
    let keyword = scene.display.cmds.iter().find_map(|c| match c {
        Cmd::Text { spec, .. } if spec.text.starts_with("scene") => Some(spec.tints.clone()),
        _ => None,
    });
    assert_eq!(keyword.expect("the first line").first().map(|t| (t.start, t.end, t.color)), Some((0, 5, colour_of(Class::Keyword))));
    // Closed, it takes nothing.
    source.set_open(false);
    assert!(build(&mut source).display.cmds.is_empty());
    assert_eq!(source.last().unwrap().1.takes, 0.0);
}

#[test]
fn an_undo_sent_before_any_scene_caught_up_is_drawn_and_the_scenes_between_are_not() {
    let (mut hosted, mut source, _) = opened("undone");
    let before = frame(&mut hosted);
    let typed_x = typed(&mut source, "x");
    let undo = key(&mut source, KeyName::Char('z'), CTRL);
    // Older than both, and then older than the undo: each says a text the
    // panel had, but neither is the drafts as they will be.
    source.observe(&before);
    assert_eq!(source.text(), Some(format!("x{DOC}")));
    revise(&mut hosted, typed_x);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("x{DOC}")));
    // The undo made: the same text as before anything was typed, but after.
    revise(&mut hosted, undo);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text().as_deref(), Some(DOC));
}

#[test]
fn an_edit_refused_because_the_drafts_changed_under_it_gives_way_to_them() {
    let (mut hosted, mut source, _) = opened("refused");
    let file = frame(&mut hosted).sources.as_ref().unwrap().text.as_ref().unwrap().file.clone();
    // The panel deletes the first char while a line is put in above it.
    let deleted = key(&mut source, KeyName::Delete, Modifiers::default());
    assert_eq!(source.text().as_deref(), Some(&DOC[1..]));
    let above = SourceEdit { file, start: 0, end: 0, was: "".into(), now: "// above\n".into() };
    revise(&mut hosted, vec![Revision::Edit(above), Revision::Close]);
    let mut refused = Vec::new();
    for r in deleted {
        refused.push(hosted.revise(r));
    }
    assert!(refused.iter().any(Result::is_err), "the delete is refused");
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("// above\n{DOC}")));
}

#[test]
fn a_scene_after_a_pages_edit_but_before_what_was_typed_is_left_alone() {
    let (mut hosted, mut source, _) = opened("page");
    let r = typed(&mut source, "x");
    revise(&mut hosted, r);
    source.observe(&frame(&mut hosted));
    // A slider's edit, sent before the next keystroke of the run, which is
    // an edit alone, and made before it.
    let file = frame(&mut hosted).sources.as_ref().unwrap().text.as_ref().unwrap().file.clone();
    let colour = 1 + DOC.find("#335577").unwrap() as u32;
    let slider = Revision::Edit(SourceEdit { file, start: colour, end: colour + 7, was: "#335577".into(), now: "#808080".into() });
    source.revised(&slider);
    let y = typed(&mut source, "y");
    assert_eq!(y.len(), 1);
    revise(&mut hosted, vec![slider]);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("xy{DOC}")), "what was typed is kept");
    revise(&mut hosted, y);
    source.observe(&frame(&mut hosted));
    assert_eq!(source.text(), Some(format!("xy{}", DOC.replace("#335577", "#808080"))));
}
