//! The panel against a document hosted as the viewed app hosts it: what is
//! typed is drafted, scenes behind what was sent are left alone, changes
//! made elsewhere come in as edits, and undo, redo and commit are the
//! drafts'.

use super::*;
use fairlightui_core::interact::Modifiers;
use fairlightui_lang::{Document, Hosted};
use fairlightui_text::bundled;
use std::path::PathBuf;

const DOC: &str = "scene {\n  size = (100px, 40px)\n  stack { size = (20px, 20px); finish = { albedo = #335577 } }\n}\n";

const CTRL: Modifiers = Modifiers { ctrl: true, shift: false, alt: false };

/// The viewed document and the panel open on it, with the count of what
/// was sent to it that the overlay keeps.
struct Viewed {
    hosted: Hosted,
    source: Source,
    sent: u64,
    path: PathBuf,
}

impl Viewed {
    /// A document of its own, since a commit writes it, shown to the panel
    /// as its first scene.
    fn open(name: &str) -> Viewed {
        let d = std::env::temp_dir().join(format!("fairlightui-source-panel-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join("doc.fui");
        std::fs::write(&path, DOC).unwrap();
        let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
        hosted.set_sources(true);
        let mut source = Source::new(Link::unheard());
        source.set_open(true);
        let mut v = Viewed { hosted, source, sent: 0, path };
        v.caught_up();
        v.build();
        v
    }

    fn frame(&mut self) -> Scene {
        self.hosted.frame(0.0, &mut bundled::shaper())
    }

    fn observe(&mut self, scene: &Scene) {
        self.source.observe(scene, self.sent);
    }

    /// A scene built now, observed.
    fn caught_up(&mut self) {
        let scene = self.frame();
        self.observe(&scene);
    }

    fn build(&mut self) -> Arc<Scene> {
        self.source.scene(LogicalSize::new(1200.0, 700.0), 1.0, 1.0, 1.0, &mut bundled::shaper())
    }

    fn file(&mut self) -> Arc<str> {
        self.frame().sources.as_ref().unwrap().text.as_ref().unwrap().file.clone()
    }

    fn drafted(&mut self) -> String {
        self.frame().sources.as_ref().and_then(|s| s.text.as_ref()).expect("the text").text.to_string()
    }

    fn text(&self) -> Option<String> {
        self.source.text()
    }

    /// What the panel sent for `action`, counted.
    fn apply(&mut self, action: Action) -> Vec<Revision> {
        let sent = self.source.apply(action);
        self.sent += sent.len() as u64;
        sent
    }

    fn typed(&mut self, text: &str) -> Vec<Revision> {
        let id = self.source.view().expect("a view").text_id();
        self.apply(Action::Type { id, text: Str::from(text.to_string()) })
    }

    fn key(&mut self, key: KeyName, mods: Modifiers) -> Vec<Revision> {
        let id = self.source.view().expect("a view").text_id();
        self.apply(Action::Key { id, press: KeyPress::new(key).with_mods(mods) })
    }

    /// Revisions sent by another, as a page of the sidebar sends them,
    /// counted.
    fn elsewhere(&mut self, revisions: &[Revision]) {
        self.sent += revisions.len() as u64;
    }

    /// Make `revisions`, as the viewed app does: a draft that will not be
    /// read is drawn as the last that would, and said; whether each was.
    fn make(&mut self, revisions: Vec<Revision>) -> Vec<Result<(), String>> {
        revisions.into_iter().map(|r| self.hosted.revise(r)).collect()
    }
}

#[test]
fn what_is_typed_is_drafted_and_a_run_of_it_is_one_step() {
    let mut v = Viewed::open("typed");
    assert_eq!(v.text().as_deref(), Some(DOC));
    for ch in ["// ", "a", "b"] {
        let r = v.typed(ch);
        v.make(r);
    }
    let r = v.key(KeyName::Enter, Modifiers::default());
    v.make(r);
    let now = format!("// ab\n{DOC}");
    assert_eq!(v.drafted(), now);
    v.caught_up();
    assert_eq!(v.text(), Some(now.clone()));

    // Undo is the drafts', a step at a time: the line break, then the run
    // of typing.
    let r = v.key(KeyName::Char('z'), CTRL);
    assert_eq!(r, [Revision::Close, Revision::Undo]);
    v.make(r);
    v.caught_up();
    assert_eq!(v.text(), Some(format!("// ab{DOC}")));
    let r = v.key(KeyName::Char('z'), CTRL);
    v.make(r);
    v.caught_up();
    assert_eq!(v.text().as_deref(), Some(DOC));
    let r = v.key(KeyName::Char('y'), CTRL);
    v.make(r);
    v.caught_up();
    assert_eq!(v.text(), Some(format!("// ab{DOC}")));

    // And Ctrl+S writes the drafts to the file.
    assert_eq!(std::fs::read_to_string(&v.path).unwrap(), DOC);
    let r = v.key(KeyName::Char('s'), CTRL);
    v.make(r);
    assert_eq!(std::fs::read_to_string(&v.path).unwrap(), format!("// ab{DOC}"));
}

#[test]
fn a_scene_behind_what_was_typed_is_left_alone() {
    let mut v = Viewed::open("behind");
    // A scene from before anything was typed, come after it: the viewed
    // app builds them all the while, for an animation, a hover.
    let before = v.frame();
    let first = v.typed("x");
    v.observe(&before);
    assert_eq!(v.text(), Some(format!("x{DOC}")));
    // And again, as it is said again by every frame until the edit is made.
    v.observe(&before);
    assert_eq!(v.text(), Some(format!("x{DOC}")));
    let second = v.typed("y");
    v.make(first);
    // The scene of the first is older than the panel's text: kept as it is.
    v.caught_up();
    assert_eq!(v.text(), Some(format!("xy{DOC}")));
    v.make(second);
    v.caught_up();
    assert_eq!(v.text(), Some(format!("xy{DOC}")));
    assert_eq!(v.drafted(), format!("xy{DOC}"));
}

#[test]
fn a_change_made_elsewhere_comes_in_as_an_edit_and_the_caret_stays_with_its_text() {
    let mut v = Viewed::open("elsewhere");
    // A caret after `stack`.
    let at = DOC.find("stack").unwrap() + "stack".len();
    let id = v.source.view().unwrap().text_id();
    for _ in 0..2 {
        v.apply(Action::Key { id, press: KeyPress::new(KeyName::Down) });
    }
    let row_start = DOC.find("  stack").unwrap();
    for _ in row_start..at {
        v.apply(Action::Key { id, press: KeyPress::new(KeyName::Right) });
    }
    assert_eq!(v.source.view().unwrap().editor().spans()[0].head, at);

    // The colour rewritten, as the element page's sliders do, and a line
    // put in above.
    let colour = DOC.find("#335577").unwrap() as u32;
    let file = v.file();
    let edit = |start: u32, was: &str, now: &str| {
        Revision::Edit(SourceEdit { file: file.clone(), start, end: start + was.len() as u32, was: was.into(), now: now.into() })
    };
    let theirs = vec![edit(colour, "#335577", "#808080"), edit(0, "", "// above\n"), Revision::Close];
    v.elsewhere(&theirs);
    v.make(theirs);
    v.caught_up();
    let now = format!("// above\n{}", DOC.replace("#335577", "#808080"));
    assert_eq!(v.text(), Some(now.clone()));
    assert_eq!(v.source.view().unwrap().editor().spans()[0].head, at + "// above\n".len());

    // What is typed next is of the text as it is now.
    let r = v.typed("s");
    v.make(r);
    let mut typed_now = now.clone();
    typed_now.insert(at + "// above\n".len(), 's');
    assert_eq!(v.drafted(), typed_now);
}

#[test]
fn text_that_will_not_draw_is_still_the_text() {
    let mut v = Viewed::open("broken");
    // Half an element, which does not parse: the scenes are the last good
    // one's, but say the text as drafted, so nothing typed is taken back.
    let mut read = Vec::new();
    for ch in ["s", "t", "a"] {
        let r = v.typed(ch);
        read.extend(v.make(r));
        v.caught_up();
    }
    assert_eq!(v.text(), Some(format!("sta{DOC}")));
    assert!(read.last().unwrap().is_err(), "the draft is not read");
}

#[test]
fn the_panel_draws_the_text_coloured_and_takes_the_keys() {
    let mut v = Viewed::open("drawn");
    let scene = v.build();
    let text = scene.display.semantics.iter().find(|e| e.id == Some(v.source.view().unwrap().text_id())).expect("the text");
    assert!(text.semantics.actions.contains(Actions::KEYS));
    let keyword = scene.display.cmds.iter().find_map(|c| match c {
        Cmd::Text { spec, .. } if spec.text.starts_with("scene") => Some(spec.tints.clone()),
        _ => None,
    });
    assert_eq!(keyword.expect("the first line").first().map(|t| (t.start, t.end, t.color)), Some((0, 5, colour_of(Class::Keyword))));
    // Closed, it takes nothing.
    v.source.set_open(false);
    assert!(v.build().display.cmds.is_empty());
    assert_eq!(v.source.last().unwrap().1.takes, 0.0);
}

#[test]
fn an_undo_sent_before_any_scene_caught_up_is_drawn_and_the_scenes_between_are_not() {
    let mut v = Viewed::open("undone");
    let before = v.frame();
    let typed_x = v.typed("x");
    let undo = v.key(KeyName::Char('z'), CTRL);
    // Older than both, and then older than the undo: each says a text the
    // panel had, but neither is the drafts as they will be.
    v.observe(&before);
    assert_eq!(v.text(), Some(format!("x{DOC}")));
    v.make(typed_x);
    v.caught_up();
    assert_eq!(v.text(), Some(format!("x{DOC}")));
    // The undo made: the same text as before anything was typed, but after.
    v.make(undo);
    v.caught_up();
    assert_eq!(v.text().as_deref(), Some(DOC));
}

#[test]
fn an_edit_refused_because_the_drafts_changed_under_it_gives_way_to_them() {
    let mut v = Viewed::open("refused");
    let file = v.file();
    // The panel deletes the first char while a line is put in above it.
    let deleted = v.key(KeyName::Delete, Modifiers::default());
    assert_eq!(v.text().as_deref(), Some(&DOC[1..]));
    let above = vec![Revision::Edit(SourceEdit { file, start: 0, end: 0, was: "".into(), now: "// above\n".into() }), Revision::Close];
    v.elsewhere(&above);
    v.make(above);
    let refused = v.make(deleted);
    assert!(refused.iter().any(Result::is_err), "the delete is refused");
    v.caught_up();
    assert_eq!(v.text(), Some(format!("// above\n{DOC}")));
}

#[test]
fn a_scene_after_a_pages_edit_but_before_what_was_typed_is_left_alone() {
    let mut v = Viewed::open("page");
    let r = v.typed("x");
    v.make(r);
    v.caught_up();
    // A slider's edit, sent before the next keystroke of the run, which is
    // an edit alone, and made before it.
    let file = v.file();
    let colour = 1 + DOC.find("#335577").unwrap() as u32;
    let slider = vec![Revision::Edit(SourceEdit { file, start: colour, end: colour + 7, was: "#335577".into(), now: "#808080".into() })];
    v.elsewhere(&slider);
    let y = v.typed("y");
    assert_eq!(y.len(), 1);
    v.make(slider);
    v.caught_up();
    assert_eq!(v.text(), Some(format!("xy{DOC}")), "what was typed is kept");
    v.make(y);
    v.caught_up();
    assert_eq!(v.text(), Some(format!("xy{}", DOC.replace("#335577", "#808080"))));
}

#[test]
fn a_scene_that_says_only_its_text_is_the_panels_and_no_pages() {
    let mut v = Viewed::open("text_only");
    v.hosted.set_typing_pause(std::time::Duration::from_secs(60));
    let mut page = crate::lighting_page::LightingPage::default();
    let scene = v.frame();
    page.observe(&scene, v.sent);
    page.read();
    let before = page.view().fields.len();
    assert!(before > 0, "the page read the rig");

    let r = v.typed("x");
    v.make(r);
    let scene = v.frame();
    assert!(!scene.sources.as_ref().unwrap().explained);
    v.observe(&scene);
    assert_eq!(v.text(), Some(format!("x{DOC}")), "the panel follows the text");
    // The page waits for a scene that says where the rig is written.
    let mut fresh = crate::lighting_page::LightingPage::default();
    fresh.observe(&scene, v.sent);
    fresh.read();
    assert_eq!(fresh.view().fields.len(), 0);
}

#[test]
fn the_editors_type_follows_the_text_scale_and_its_room_does_not() {
    let mut v = Viewed::open("text-scale");
    let sizes = |scene: &Scene| -> Vec<f32> {
        let mut out: Vec<f32> = scene
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                fairlightui_core::display::Cmd::Text { spec, .. } => Some(spec.font.size),
                _ => None,
            })
            .collect();
        out.dedup();
        out
    };
    let window = LogicalSize::new(1200.0, 700.0);
    let one = v.source.scene(window, 1.0, 1.0, 1.0, &mut bundled::shaper());
    let across = v.source.panel_w(1.0);
    let larger = v.source.scene(window, 1.0, 1.0, 1.5, &mut bundled::shaper());
    assert_eq!(sizes(&one), [TYPE]);
    assert_eq!(sizes(&larger), [TYPE * 1.5]);
    assert_eq!(v.source.view().expect("a view").viewport().line(), v.source.view().unwrap().look().line);
    assert_eq!(v.source.panel_w(1.0), across, "its lines scroll rather than widen it");
}
