//! Where a scene's finishes were written, for an editor that changes them
//! in the file.
//!
//! A producer that knows -- a document -- may attach [`Sources`] to a
//! [`Scene`](crate::scene::Scene): for each node that wears a finish it was
//! given, the literals that finish was made from. An editor hit-tests the
//! scene, finds the node's [`Key`], and rewrites a literal with a
//! [`SourceEdit`]. Nothing here reads or writes a file.

use rmx::rustc_hash::FxHashSet as HashSet;
use std::sync::Arc;

use crate::geom::Rect;
use crate::node::Key;

/// One literal, where it is written: its file, its byte range, and what is
/// there, so an edit can tell the file has not moved under it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Site {
    pub file: Arc<str>,
    pub start: u32,
    pub end: u32,
    /// The line it is on, from 1, for saying where it is.
    pub line: u32,
    pub text: Arc<str>,
}

impl Site {
    /// Whether `other` is the same literal, wherever an edit of it left its
    /// end and its text.
    pub fn same_literal(&self, other: &Site) -> bool {
        self.file == other.file && self.start == other.start
    }

    /// The edit that writes `now` where this literal is.
    pub fn edit(&self, now: impl Into<String>) -> SourceEdit {
        SourceEdit { file: self.file.clone(), start: self.start, end: self.end, was: self.text.clone(), now: now.into() }
    }

    /// This literal as it is once `edit` is made: moved if the edit was
    /// before it in the same file, and rewritten if it was this one.
    ///
    /// For an editor holding several sites while the file changes under
    /// them, which it does on every edit until a scene built from the new
    /// file arrives.
    pub fn after(&self, edit: &SourceEdit) -> Site {
        if edit.file != self.file {
            return self.clone();
        }
        let delta = edit.now.len() as i64 - (edit.end - edit.start) as i64;
        if edit.start == self.start && edit.end == self.end {
            return Site { end: (self.end as i64 + delta) as u32, text: Arc::from(edit.now.as_str()), ..self.clone() };
        }
        if edit.end <= self.start {
            let shift = |x: u32| (x as i64 + delta) as u32;
            let lines = edit.now.matches('\n').count() as i64 - edit.was.matches('\n').count() as i64;
            return Site {
                start: shift(self.start),
                end: shift(self.end),
                line: (self.line as i64 + lines) as u32,
                ..self.clone()
            };
        }
        self.clone()
    }

    /// `file:line`, with the file's directories dropped.
    pub fn place(&self) -> String {
        format!("{}:{}", file_name(&self.file), self.line)
    }
}

/// The last part of `path`, a file's name, whichever separator it was
/// written with.
pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Replace `was`, at `start..end` in `file`, with `now`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SourceEdit {
    pub file: Arc<str>,
    pub start: u32,
    pub end: u32,
    pub was: Arc<str>,
    pub now: String,
}

impl SourceEdit {
    /// `src` with the edit made, or `None` if `was` is not where the edit
    /// says it is: the file changed since the site was read.
    pub fn apply(&self, src: &str) -> Option<String> {
        let (start, end) = (self.start as usize, self.end as usize);
        if src.get(start..end)? != &*self.was {
            return None;
        }
        let mut out = String::with_capacity(src.len() + self.now.len());
        out.push_str(&src[..start]);
        out.push_str(&self.now);
        out.push_str(&src[end..]);
        Some(out)
    }
}

impl SourceEdit {
    /// The edit that takes this one back, made on the text this one left.
    pub fn inverse(&self) -> SourceEdit {
        SourceEdit {
            file: self.file.clone(),
            start: self.start,
            end: self.start + self.now.len() as u32,
            was: Arc::from(self.now.as_str()),
            now: self.was.to_string(),
        }
    }

    /// This edit followed by `next`, as one, if `next` rewrites exactly the
    /// text this one wrote: a slider dragged over one literal.
    pub fn then(&self, next: &SourceEdit) -> Option<SourceEdit> {
        let wrote = self.start + self.now.len() as u32;
        let same = next.file == self.file && next.start == self.start && next.end == wrote && *next.was == *self.now;
        same.then(|| SourceEdit { now: next.now.clone(), ..self.clone() })
    }
}

/// A change an editor asks of an app's source.
///
/// Edits are drafted, not written: the app draws them at once and writes
/// them to their files only when committed. The edits between two
/// [`Revision::Close`]s are one step, undone and redone together.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Revision {
    /// Make an edit, as part of the step being made.
    Edit(SourceEdit),
    /// End the step being made: a gesture began or finished.
    Close,
    /// Undo the step being made and forget it: a gesture abandoned.
    Abandon,
    Undo,
    Redo,
    /// Undo or redo to what was last committed.
    Revert,
    /// Write every drafted edit to its file.
    Commit,
    /// Show the files as they are beneath the drafts, or the drafts again.
    ///
    /// For comparing the drafts with what was last saved. The drafts and
    /// their history are kept, and any other revision shows them again
    /// before it is made. Not counted in [`Sources::edits`], so an editor
    /// does not wait on it; a scene showing the files says so in
    /// [`Drafted::disk`].
    Compare(bool),
}

/// Where an app's drafted edits stand, as its last scene says.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Drafted {
    pub undo: bool,
    pub redo: bool,
    /// How many steps the source is from what was last committed.
    pub uncommitted: usize,
    /// Whether the scene shows the files beneath the drafts rather than
    /// the drafts; see [`Revision::Compare`].
    pub disk: bool,
}

/// A material a finish was made with, as its tree says: its name where the
/// finish names it, each number its definition writes as a literal, and
/// its texture's pattern and its grain where it writes them as words or a
/// form.
#[derive(Clone, PartialEq, Debug)]
pub struct MaterialSource {
    pub name: Arc<str>,
    pub at: Site,
    /// The field as the `materials` block names it, its value, and the
    /// literal.
    pub fields: Vec<(Arc<str>, f32, Site)>,
    /// The pattern, where it is written as a word: `noise`.
    pub texture: Option<Site>,
    pub grain: Option<GrainSource>,
    /// Every field the definition writes, as a literal or not: one it does
    /// not is its default, and can be written at `insert`.
    pub written: Vec<Arc<str>>,
    pub insert: Insertion,
}

/// A material's grain as its definition writes it.
#[derive(Clone, PartialEq, Debug)]
pub enum GrainSource {
    /// `radial`, where it is written.
    Radial(Site),
    /// `linear` or `linear(angle)`, where it is written, and the angle in
    /// degrees and its literal where it is written as one.
    Linear { at: Site, angle: Option<(f32, Site)> },
}

impl GrainSource {
    /// Where the whole grain is written.
    pub fn at(&self) -> &Site {
        match self {
            GrainSource::Radial(at) | GrainSource::Linear { at, .. } => at,
        }
    }
}

/// What one node's `finish` was made from: the surface it fills, or a
/// text's glyphs, but not a border or a stroke.
#[derive(Clone, PartialEq, Debug)]
pub struct Picked {
    /// The element that drew it: `stack`, `text`.
    pub element: Arc<str>,
    /// Where its `finish` is written.
    pub at: Site,
    /// The literal its albedo is, when it is a solid colour read unchanged
    /// from one, through any number of names.
    pub albedo: Option<Site>,
    /// Likewise its emission.
    pub emission: Option<Site>,
}

/// What every node's finish in a scene was made from, by the node's key.
#[derive(Clone, PartialEq, Debug)]
pub struct Sources {
    /// How many edits the producer had made when it read the document the
    /// scene was built from, so an editor can tell a scene built before its
    /// last edit from one after.
    ///
    /// A draft the document cannot be read from leaves the last one it
    /// could drawing, and its scenes say how many edits that one had seen:
    /// what they say of where everything is written is of older drafts.
    pub edits: u64,
    /// Which reading of the producer's files, in which scheme, the scene
    /// was built from: a new one whenever they are read again, by an edit,
    /// a reload or a comparison. Two scenes of one reading were built from
    /// the same text, so every literal is where it was and written for what
    /// it was; they differ only in what was made of them, as the frames of
    /// an animation do.
    pub reading: u64,
    /// The reading the producer made this one from by edits of its drafts
    /// alone, through as many readings as the edits took: `reading` itself
    /// where it read its files some other way, opened them, reloaded them,
    /// compared them or read them in another scheme, or an edit was refused
    /// or undone. An editor that followed every edit since a reading of the
    /// same origin knows where everything it found then is now, as far as
    /// the edits say.
    pub origin: u64,
    /// Where the producer's drafted edits stood when it built the scene.
    pub drafted: Drafted,
    /// Whether the producer said where everything was written and how each
    /// value was made: `picked`, `outline` and `rig`. While its text is
    /// being typed it says only the text and the counts above, and says the
    /// rest once the typing pauses, so a keystroke costs what a frame that
    /// says nothing does.
    pub explained: bool,
    pub picked: Vec<(Key, Picked)>,
    /// The elements the scene was built from, as written; shared with the
    /// producer, whose next frame copies what it keeps of it.
    pub outline: Arc<Outline>,
    pub rig: Rig,
    /// The producer's own file as drafted, edits it could not read
    /// included: what an editor of its text shows, which the rest of what
    /// is said here may be older than.
    pub text: Option<SourceText>,
}

/// A file's text, as an editor of it shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SourceText {
    /// The file, as a [`SourceEdit`] of it names it.
    pub file: Arc<str>,
    pub text: Arc<str>,
    /// How many revisions the producer had been asked for when it read
    /// the text, made or refused, comparisons aside: so an editor that has
    /// sent some can tell a text from before they arrived from one after.
    pub edits: u64,
}

/// Where the rig the scene was lit by is written, past what the outline's
/// [`UseOf::Rig`] uses say of how each field was made: by the document, or
/// by the prelude where the document does not write it.
#[derive(Clone, PartialEq, Debug)]
pub struct Rig {
    /// The fields the document writes, by the name a `lighting` block gives
    /// each, for the scheme the scene was built in.
    pub written: Vec<Arc<str>>,
    /// Where a field the document does not write would be written.
    pub insert: Insertion,
}

/// Where a field of a block or a record goes that it does not write, and
/// what goes either side of it: a line of its own below its last field, or
/// after it on its line, or a block of its own where there is none.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Insertion {
    /// Where, as a site with nothing in it; or, of a record with no field,
    /// the whole record, which the field is written in place of.
    pub at: Site,
    pub before: Arc<str>,
    pub after: Arc<str>,
}

impl Insertion {
    /// The edit that writes `name = value` there.
    pub fn edit(&self, name: &str, value: &str) -> SourceEdit {
        self.at.edit(format!("{}{name} = {value}{}", self.before, self.after))
    }
}

/// One name and what it is, as a browser shows it: what is written, and
/// what that came to when it was not the same thing.
#[derive(Clone, PartialEq, Debug)]
pub struct Field {
    pub name: Arc<str>,
    /// The expression as written, or empty where nothing was.
    pub written: Arc<str>,
    pub value: Arc<str>,
    /// How the value was made, where the producer explains it.
    pub derived: Option<Arc<Derived>>,
    /// For a prop given to an instance, or left at its default, the type
    /// its component declares it, as written there: `number`, `colour`.
    pub declared: Option<Arc<str>>,
}

/// How a value was made, as an editor shows it: the expression as written,
/// what it came to, and the parts it was made from, down to the literals
/// written in a file.
///
/// A part another reaches too, a name read twice, is the same `Arc`, which
/// two are compared by before what they hold. The literals that can change
/// the value are [`Derived::literals`]; see `botdocs/plan-derivations.md`
/// for the calculus this follows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Derived {
    pub written: Arc<str>,
    pub value: Arc<str>,
    /// Whether it came to a number with no unit, whole or not: what scales
    /// a quantity rather than being one.
    pub bare: bool,
    pub how: How,
    pub parts: Vec<Arc<Derived>>,
    /// What the run did not take. Of a [`How::Decided`]: an `if`'s other
    /// branch, or both where its test did not come to true or false, and
    /// the right side of an `and` or `or` its left side decided. Of a
    /// [`How::Chosen`]: every element the read could choose instead, and,
    /// of a field read, the record's other fields, made all the same, as
    /// the parts of one [`How::Made`]. No part of the value, so none of its
    /// literals is a leaf; but a literal used here is used, and an edit of
    /// it must suit this use too.
    pub untaken: Vec<Arc<Derived>>,
}

/// What made a value, one step.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum How {
    /// A literal written in a file: what an editor changes.
    Literal(Site),
    /// A word written where the language reads it as one rather than as a
    /// name bound to something: `center`, `noise`, `radial`. An editor
    /// changes which, of the words its place takes.
    ///
    /// `bound` is every word the language gives a place that is bound to
    /// something where this one is written: written here, it would read the
    /// binding, so an editor does not offer it.
    Word { at: Site, bound: Vec<Arc<str>> },
    /// A material named where it is written, and every name of a material
    /// that could be written there instead: an editor changes which.
    /// `parts[0]` is its definition, a record of its fields, and `insert`
    /// where a field the definition does not write goes.
    Material { at: Site, names: Vec<Arc<str>>, insert: Insertion },
    /// A name, and `parts[0]` what it is bound to.
    Name,
    /// An operator of its parts, as written: `*`, or `-` of one part.
    Op(Arc<str>),
    /// A function or a form of its parts, by its name, and where the whole
    /// call is written: `darken`, `linear`.
    Call(Arc<str>, Site),
    /// Made of its parts some other way: a string with holes, or a loop's
    /// index.
    Made,
    /// A list of its parts.
    List,
    /// A tuple of its parts, which is read as a list is.
    Tuple,
    /// A record of its parts, by these names.
    Record(Vec<Arc<str>>),
    /// A definitions module's names, by name, as a record of its parts.
    ///
    /// Each is made apart, and one that will not evaluate is left out alone,
    /// so a read of one depends on none of the others, as it does on a
    /// [`How::Record`]'s, which are made with it.
    Defs(Vec<Arc<str>>),
    /// One element of a container: `parts[0]` the element, and the rest what
    /// chose it, an index, and whatever decided which container it was.
    Chosen,
    /// An `if` or an `and` or `or` decided by its left side: `parts[0]` the
    /// test, and `parts[1]`, if any, the branch taken.
    Decided,
    /// From outside the document: the model, the clock, the window, the
    /// pointer, or a bare name that would not evaluate, which a word, a
    /// [`How::Word`], does.
    Input,
}

impl Derived {
    /// Every literal that can change the value, each once.
    ///
    /// A part shared by many, as a palette's colour is by every patch
    /// drawn in it, is walked once, so this is linear in the parts.
    pub fn literals(&self) -> Vec<&Site> {
        let mut out: Vec<&Site> = Vec::new();
        let mut seen: HashSet<(&str, u32)> = HashSet::default();
        let mut walked: HashSet<*const Derived> = HashSet::default();
        let mut stack = vec![self];
        while let Some(d) = stack.pop() {
            if !walked.insert(d) {
                continue;
            }
            if let How::Literal(site) = &d.how
                && seen.insert((&site.file, site.start))
            {
                out.push(site);
            }
            stack.extend(d.parts.iter().map(|p| &**p));
        }
        out
    }
}

/// One element of the scene as written, as it was built this frame: a
/// built-in element, an instance of a component, or the scene itself.
#[derive(Clone, PartialEq, Debug)]
pub struct Written {
    /// The element it is inside, by its index in [`Outline::written`].
    pub parent: Option<u32>,
    /// `stack`, `text`, a component by the name it is used under, or
    /// `scene`.
    pub name: Arc<str>,
    /// For an instance, the file of the component.
    pub component: Option<Arc<str>>,
    /// Where it is written.
    pub file: Arc<str>,
    pub line: u32,
    /// Its `id`, scoped as the router knows it.
    pub id: Option<Arc<str>>,
    /// The nodes it built, as indices into [`Outline::keys`]: the first is
    /// its own box, and the rest are inside it.
    pub nodes: std::ops::Range<u32>,
    /// Its own box as laid out, in the scene's units, unscrolled.
    pub rect: Option<Rect>,
    /// The properties written on it, or given to an instance.
    pub props: Vec<Field>,
    /// An instance's or the scene's model slots, and their values.
    pub slots: Vec<Field>,
    /// An instance's or the scene's own `let`s.
    pub lets: Vec<Field>,
}

impl Written {
    /// `name.fui:12`.
    pub fn place(&self) -> String {
        format!("{}:{}", file_name(&self.file), self.line)
    }
}

/// A scene's elements as written, in the order they were built, so each is
/// after the element it is inside.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Outline {
    pub written: Vec<Written>,
    /// Every node of the frame's tree, by its index, as its key.
    pub keys: Vec<Key>,
    /// What the scene read other than its elements' properties, which an
    /// edit of a literal must suit as well as the properties.
    pub uses: Vec<Use>,
}

/// A value read outside a property, and how it was made.
#[derive(Clone, PartialEq, Debug)]
pub struct Use {
    pub of: UseOf,
    pub derived: Arc<Derived>,
}

/// What reads a value outside a property.
#[derive(Clone, PartialEq, Debug)]
pub enum UseOf {
    /// An element-level `if`'s condition.
    Condition,
    /// An end of a `for`'s count, `a .. b`.
    Count,
    /// The list a `for` walks. Each element is held where the loop's
    /// binding is used, which is in the properties the loop built; what
    /// decided which list it is is held here.
    Each,
    /// A `for`'s `key`.
    Key,
    /// A field of the rig, by the name a `lighting` block gives it: as the
    /// document writes it, or as the prelude does where it does not.
    Rig(Arc<str>),
    /// A name, or a theme's entry, read where this frame built nothing: the
    /// arm of an `if` not taken, the body of a `for` that repeated nothing.
    /// An edit can make the frame build it, so what it reads is held as it
    /// is.
    Unbuilt,
    /// A palette's entry, or a theme's, which is made a finish where it is
    /// bound, read or not, and a scope that cannot make it refuses.
    Finish,
    /// A prop's default, where the instance was given none, which is made
    /// the type its component declares, as written there.
    Default(Arc<str>),
    /// A `let`, which is made where it is bound, read or not, and a scope
    /// that cannot make it refuses. Held as it is where nothing else reads
    /// it; where something does, that holds it.
    Bound,
}

impl Outline {
    /// The innermost element that built the node keyed `key`.
    ///
    /// The last written of those that built it, since an element is
    /// written down before anything inside it.
    pub fn of(&self, key: Key) -> Option<usize> {
        let n = self.keys.iter().position(|k| *k == key)? as u32;
        self.written.iter().rposition(|w| w.nodes.contains(&n))
    }

    /// The element called `name` whose own box is keyed `key`, which is how
    /// an element is known from one frame to the next. The name tells an
    /// instance from the element at the top of its component, which is the
    /// instance's box too.
    pub fn find(&self, key: Key, name: &str) -> Option<usize> {
        self.written.iter().position(|w| self.key(w) == Some(key) && *w.name == *name)
    }

    /// The key of an element's own box.
    pub fn key(&self, w: &Written) -> Option<Key> {
        self.keys.get(w.nodes.start as usize).copied().filter(|_| !w.nodes.is_empty())
    }

    /// Element `i` and every element it is inside, innermost first.
    pub fn ancestry(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(i), |&j| self.written[j].parent.map(|p| p as usize))
    }
}

impl Sources {
    pub fn get(&self, key: Key) -> Option<&Picked> {
        self.picked.iter().find(|(k, _)| *k == key).map(|(_, p)| p)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_name_is_the_last_part_of_either_kind_of_path() {
        assert_eq!(file_name("uilib/knob.fui"), "knob.fui");
        assert_eq!(file_name(r"C:\uilib\knob.fui"), "knob.fui");
        assert_eq!(file_name("knob.fui"), "knob.fui");
    }

    fn site(start: u32, text: &str, line: u32) -> Site {
        Site { file: Arc::from("a.fui"), start, end: start + text.len() as u32, line, text: Arc::from(text) }
    }

    #[test]
    fn an_edit_replaces_what_it_read_and_refuses_what_moved() {
        let src = "let a = #102030\nlet b = 0.5\n";
        let e = site(8, "#102030", 1).edit("#405060");
        assert_eq!(e.apply(src).as_deref(), Some("let a = #405060\nlet b = 0.5\n"));
        assert_eq!(e.apply("let a = #999999\n"), None);
        assert_eq!(e.apply("let"), None);
    }

    #[test]
    fn a_site_after_an_edit_moves_with_it() {
        let b = site(24, "0.5", 2);
        let e = site(8, "#102030", 1).edit("#405060aa");
        let moved = b.after(&e);
        assert_eq!((moved.start, moved.end, moved.line), (26, 29, 2));
        let same = b.after(&b.edit("0.75"));
        assert_eq!((same.start, same.end, &*same.text), (24, 28, "0.75"));
        // An edit after it leaves it be.
        assert_eq!(site(8, "#102030", 1).after(&b.edit("0.75")), site(8, "#102030", 1));
    }
}
