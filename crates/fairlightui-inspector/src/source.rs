//! The viewed document's own file, edited beside the scene it draws.
//!
//! The text is the viewed app's drafts: what it draws from and writes when
//! committed. Each change typed here is sent to them as an edit, a step of
//! their history closing wherever the editor would begin a new step of its
//! own, and their undo, redo and commit are the panel's too, so there is one
//! history, whoever made each step. Every scene the viewed app builds says
//! what its file is as drafted and how many revisions it had been asked for
//! then. One from before the last revision sent arrived, by this panel or
//! anyone, is left alone; in any other, a text not the panel's is a change
//! made elsewhere -- the element page's sliders, the top bar's undo, a save
//! from outside, an edit of the panel's refused -- and is made here as
//! edits, so the carets and the scroll stay with their text.
//!
//! Drawn by Rust rather than a document, as the editor is; see
//! `botdocs/plan-code-editor.md`.

use std::ops::Range;
use std::sync::Arc;

use fairlightui_buffer::{Buffer, Rope, Snapshot};
use fairlightui_core::interact::{KeyName, KeyPress};
use fairlightui_core::prelude::*;
use fairlightui_core::source::{Revision, SourceEdit, SourceText};
use fairlightui_core::ui::LocalClipboard;
use fairlightui_core::window::LogicalSize;
use fairlightui_editor::{Colourer, Colouring, Colours, Command, Look, View, changed, changes, keymap};
use fairlightui_host::Link;
use fairlightui_host::layout::{Dock, Edge};
use fairlightui_lang::highlight::{Class, highlight};

/// How wide the panel is, in its own units.
const WIDTH: f32 = 560.0;

/// The size of its type at text scale one.
const TYPE: f32 = 12.0;

/// `.fui`, coloured by the classes its highlighter gives it.
pub struct Fui;

impl Colouring for Fui {
    fn colour(&self, text: &Rope) -> Vec<(Range<usize>, Color)> {
        highlight(&text.to_string()).into_iter().map(|h| (h.span, colour_of(h.class))).collect()
    }
}

/// A class's colour, against the panel's dark ground.
pub fn colour_of(class: Class) -> Color {
    match class {
        Class::Comment => Color::hex(0x7a7a88),
        Class::String => Color::hex(0xa8d08a),
        Class::Interpolation => Color::hex(0xe0c080),
        Class::Number | Class::Unit | Class::Constant | Class::Color => Color::hex(0xe0a070),
        Class::Keyword => Color::hex(0xc896e0),
        Class::Element => Color::hex(0x78b4f0),
        Class::Property => Color::hex(0x80d0d0),
        Class::Function | Class::Builtin => Color::hex(0xf0d878),
    }
}

/// Colours made on the colourer's thread, for the view of the file they
/// were asked for: a view made since, of another file, has a buffer the
/// colours' anchors are not of.
pub struct Coloured {
    view: u64,
    colours: Colours,
}

/// The view of a file, and what has been said of its text.
struct Editing {
    view: View,
    file: Arc<str>,
    /// Which view this is, of all the panel has made.
    made: u64,
    /// The text as it was last sent or heard: what the next edit is of.
    sent: Snapshot,
    /// The editor's steps when it was.
    steps: u64,
}

/// The panel: closed, or open on the viewed document's file.
pub struct Source {
    open: bool,
    editing: Option<Editing>,
    /// What a scene said of the file before there was a view of it, which
    /// the next scene built makes one of.
    told: Option<SourceText>,
    /// How many views have been made.
    made: u64,
    /// The overlay's link, by which the colours come back.
    link: Link,
    clipboard: LocalClipboard,
    dock: Option<Dock>,
    last: Option<Arc<Scene>>,
}

impl Source {
    /// The panel, closed, colouring by way of `link`, which sends the
    /// colours to the app holding it as [`Coloured`].
    pub fn new(link: Link) -> Source {
        Source {
            open: false,
            editing: None,
            told: None,
            made: 0,
            link,
            clipboard: LocalClipboard::default(),
            dock: None,
            last: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn set_open(&mut self, open: bool) {
        self.open = open;
    }

    /// Logical pixels it takes from the window's left at UI scale `ui`,
    /// which is none while it is closed.
    pub fn panel_w(&self, ui: f32) -> f32 {
        if self.open { WIDTH * ui } else { 0.0 }
    }

    /// The text being edited, if any.
    pub fn text(&self) -> Option<String> {
        self.editing.as_ref().map(|e| e.view.buffer().text().to_string())
    }

    /// The view, if one has been made.
    pub fn view(&self) -> Option<&View> {
        self.editing.as_ref().map(|e| &e.view)
    }

    /// Take what `scene` says of the file as drafted, unless it was said
    /// before the last of the `sent` revisions arrived.
    pub fn observe(&mut self, scene: &Scene, sent: u64) {
        let Some(text) = scene.sources.as_ref().and_then(|s| s.text.clone()) else { return };
        let Some(e) = &mut self.editing else {
            self.told = Some(text);
            return;
        };
        // Another document: a view of it is made afresh.
        if e.file != text.file {
            self.editing = None;
            self.told = Some(text);
            return;
        }
        // A scene built before what was sent arrived, as the viewed app
        // builds them all the while, for an animation or a hover.
        if text.edits < sent {
            return;
        }
        let now = e.view.buffer().text().to_string();
        if *text.text == *now {
            return;
        }
        // Each change apart, from the last, so a caret between two stays
        // where it was.
        for (ours, theirs) in changes(&now, &text.text).into_iter().rev() {
            e.view.edit_elsewhere(ours, &text.text[theirs]);
        }
        e.sent = e.view.buffer().snapshot();
        e.steps = e.view.editor().steps();
    }

    /// Take colours made on the colourer's thread.
    pub fn colour(&mut self, coloured: Coloured) {
        if let Some(e) = &mut self.editing
            && e.made == coloured.view
        {
            e.view.set_colours(coloured.colours);
        }
    }

    /// Hear `action` on the panel, and say what it asks of the drafts: the
    /// edits typed, and undo, redo and commit, which are the drafts' own.
    pub fn apply(&mut self, action: Action) -> Vec<Revision> {
        let Some(e) = &mut self.editing else { return Vec::new() };
        match &action {
            Action::Key { press, .. } if let Some(revision) = drafts_key(*press) => vec![Revision::Close, revision],
            _ => {
                e.view.apply(&action, &mut self.clipboard);
                e.edits()
            }
        }
    }

    /// The panel for a `window` this big, at `ui` times its size and its
    /// text `zoom` times larger in that, its type at text scale `text`:
    /// against the window's left edge, taking from the canvas what it
    /// covers, which is nothing while it is closed.
    ///
    /// The editor has no narrowest, since its lines scroll, so the room it
    /// takes is the same at any zoom and any text scale.
    pub fn scene(&mut self, window: LogicalSize, ui: f32, zoom: f32, text: f32, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        let across = self.panel_w(ui);
        let scale = ui * zoom;
        self.dock = Some(Dock { edge: Edge::Left, scale, across, takes: across });
        let size = Size::new(WIDTH / zoom, window.h / scale);
        if self.open
            && self.editing.is_none()
            && let Some(told) = self.told.take()
        {
            self.editing = Some(self.editing_of(told, text, metrics));
        }
        if let Some(e) = &mut self.editing
            && e.view.look().font.size != TYPE * text
        {
            e.view.set_look(look(text, metrics));
        }
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| match (&mut self.editing, self.open) {
            (Some(e), true) => {
                e.view.resize(size);
                e.view.build(b);
            }
            (None, true) => {
                b.leaf(Node::fill(Style::inset_fill(0.0), Color::hex(0x24242a)));
            }
            (_, false) => {}
        });
        let layout = layout::solve(tree, if self.open { size } else { Size::ZERO }, metrics);
        let scene = Arc::new(Scene::new(display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO));
        self.last = Some(scene.clone());
        scene
    }

    /// A view of `text`, coloured on a thread of its own.
    fn editing_of(&mut self, text: SourceText, scale: f32, metrics: &mut dyn TextMeasure) -> Editing {
        self.made += 1;
        let mut view = View::new(Buffer::new(&text.text), look(scale, metrics), Id::new("source"));
        let (link, made) = (self.link.clone(), self.made);
        view.set_colours(Colours::of(&Fui, view.buffer()));
        view.colour_by(Colourer::new(Fui, move |colours| {
            link.send(Box::new(Coloured { view: made, colours }));
        }));
        let (sent, steps) = (view.buffer().snapshot(), view.editor().steps());
        Editing { view, file: text.file, made, sent, steps }
    }

    /// The scene last built, for routing a gesture to it, and how it docks.
    pub fn last(&self) -> Option<(&Arc<Scene>, Dock)> {
        Some((self.last.as_ref()?, self.dock?))
    }
}

/// How the editor looks at text scale `text`: its type that much larger.
fn look(text: f32, metrics: &mut dyn TextMeasure) -> Look {
    Look::new(Font::new(TYPE * text).face(Face::Mono), metrics)
}

impl Editing {
    /// What changed since the text was last sent, as an edit of the
    /// drafts, closing a step first where the editor began a new one.
    fn edits(&mut self) -> Vec<Revision> {
        let s = self.view.buffer().snapshot();
        let Some((was, now)) = changed(self.sent.text(), s.text()) else { return Vec::new() };
        let mut out = Vec::new();
        if self.view.editor().steps() != self.steps {
            out.push(Revision::Close);
        }
        let text: String = s.text().chunks_in(now).collect();
        let replaced: String = self.sent.text().chunks_in(was.clone()).collect();
        out.push(Revision::Edit(SourceEdit {
            file: self.file.clone(),
            start: was.start as u32,
            end: was.end as u32,
            was: Arc::from(replaced),
            now: text,
        }));
        self.sent = s;
        self.steps = self.view.editor().steps();
        out
    }
}

/// What a key asks of the drafts rather than the editor: undo and redo,
/// which are theirs, and Ctrl+S, which commits them.
fn drafts_key(press: KeyPress) -> Option<Revision> {
    if press.mods.ctrl && press.key == KeyName::Char('s') {
        return Some(Revision::Commit);
    }
    match keymap::command(press)? {
        Command::Undo => Some(Revision::Undo),
        Command::Redo => Some(Revision::Redo),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
