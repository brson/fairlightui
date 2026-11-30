//! Scopes, the model, and expression evaluation.

use std::cell::{Cell, RefCell};
use rustc_hash::FxHashMap;
use std::rc::Rc;
use std::sync::Arc;

use fairlightui_core::color::Color;
use fairlightui_core::geom::Size;
use fairlightui_core::node::{Edges, Id, Key};
use fairlightui_core::ui::Scheme;
use fairlightui_core::texture::SEED_MASK;
use fairlightui_core::text::Str;

use crate::ast::{Expr, ExprKind};
use crate::check::{Ty, conforms};
use crate::diag::{Diag, Span};
use crate::unit::Unit;
use crate::value::{Value, format_num};

/// What a lenient load does with a write of the wrong type.
pub(crate) const STORED: &str = "storing it, and whatever reads it repairs it";

/// What a lenient load does with a write to a slot it does not have.
pub(crate) const DROPPED: &str = "dropping the write, since a slot the document does not declare is drawn by nothing";

/// The state a document owns, or the state an application binds it against.
///
/// A flat map of slot name to value. The document is the single writer through
/// `bind`, and nothing else in a document writes anything.
#[derive(Clone, Debug, Default)]
pub struct Model {
    slots: Vec<(String, Value)>,
    /// Where each slot is in `slots`. Slots are only ever added, and a
    /// model holds every instance's own state as well as the document's, so
    /// a document of many instances would otherwise walk thousands of names
    /// for every slot an element reads.
    index: FxHashMap<String, usize>,
    /// The type each slot holds, written on it or worked out from what it
    /// starts as, which every write is held to.
    types: Vec<(String, Ty)>,
    /// Whether a write of the wrong type panics, as it does for a document
    /// loaded strictly, or is said and stored, as it is for one loaded to be
    /// edited: there an edit to a slot's type can make a host that was right
    /// wrong, and a save must not crash it.
    strict: bool,
    /// What was said of writes the document does not take, each once, and
    /// what of it the document has not yet handed over.
    mistakes: RefCell<(Vec<String>, Vec<String>)>,
}

impl Model {
    pub fn new() -> Self {
        Model::default()
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.index.get(name).map(|&i| &self.slots[i].1)
    }

    fn slot_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.index.get(name).map(|&i| &mut self.slots[i].1)
    }

    /// Write a slot the model has.
    ///
    /// A name it does not have is a misspelling, or a slot an edit to the
    /// document renamed or removed, and adding it would draw nothing and say
    /// nothing. Loaded strictly that panics, as `Scope::set` does; loaded to
    /// be edited it is said once and the write dropped.
    ///
    /// Panics, too, on a value not of the slot's type, written or worked
    /// out: the document was checked against that type, and a host writing
    /// another is a bug in the host.
    ///
    /// Leniently loaded, the value is stored anyway and the mistake said
    /// once, as any other repair is: whatever reads it then reads a value of
    /// the wrong type, and repairs that where it is read.
    pub fn set(&mut self, name: &str, v: Value) {
        if let Some((_, t)) = self.types.iter().find(|(k, _)| k == name)
            && !conforms(&v, t)
        {
            self.mistake(format!("`{name}` holds `{}`, and this is `{}`", t.written(), Ty::of(&v).widened().written()), STORED);
        }
        match self.slot_mut(name) {
            Some(slot) => *slot = v,
            None => {
                let names: Vec<&str> = self.names().collect();
                self.mistake(format!("the model has no slot `{name}`; it has {}", names.join(", ")), DROPPED);
            }
        }
    }

    /// Write a slot, adding it if the model does not have it yet: a
    /// document's own declarations, and an instance's slot on its first
    /// write.
    pub(crate) fn store(&mut self, name: &str, v: Value) {
        match self.slot_mut(name) {
            Some(slot) => *slot = v,
            None => {
                self.index.insert(name.to_string(), self.slots.len());
                self.slots.push((name.to_string(), v));
            }
        }
    }

    /// A host's or a controller's write the document does not take: a
    /// panic, strictly, and otherwise said once, with what was done instead.
    pub(crate) fn mistake(&self, what: String, instead: &str) {
        if self.strict {
            panic!("{what}");
        }
        let mut m = self.mistakes.borrow_mut();
        if !m.0.contains(&what) {
            m.0.push(what.clone());
            m.1.push(format!("Warning: {what}\n  = note: {instead}\n"));
        }
    }

    /// What was said of writes since this was last asked.
    pub(crate) fn take_mistakes(&self) -> Vec<String> {
        std::mem::take(&mut self.mistakes.borrow_mut().1)
    }

    pub(crate) fn is_strict(&self) -> bool {
        self.strict
    }

    pub(crate) fn set_strict(&mut self, strict: bool) {
        self.strict = strict;
    }

    /// The type a slot is held to, if the model has one for it.
    pub(crate) fn held(&self, name: &str) -> Option<&Ty> {
        self.types.iter().find(|(k, _)| k == name).map(|(_, t)| t)
    }

    /// Hold a slot to a type: what the check pass took it to hold.
    pub(crate) fn hold(&mut self, name: &str, ty: Ty) {
        self.types.retain(|(k, _)| k != name);
        self.types.push((name.to_string(), ty));
    }

    /// Take the value of every slot `old` has that this model also has.
    ///
    /// What a host keeps across a reload, so a save leaves the faders where
    /// they were; a slot only one of them has is left as it is, and so is one
    /// whose declared type the edit changed to one the old value is not of.
    pub fn carry(&mut self, old: &Model) {
        for (k, v) in &old.slots {
            let fits = self.types.iter().find(|(n, _)| n == k).is_none_or(|(_, t)| conforms(v, t));
            if fits && let Some(slot) = self.slot_mut(k) {
                *slot = v.clone();
            }
        }
    }

    /// Write element `i` of the list in slot `name`, leaving the rest.
    ///
    /// Panics if the slot is not a list or `i` is past its end: an element is
    /// checked against the list where it is bound, so either is a binding
    /// that outlived its frame.
    pub fn set_element(&mut self, name: &str, i: usize, v: Value) {
        if let Some(xs) = self.with_element(name, i, v) {
            self.set(name, xs);
        }
    }

    /// Write element `i` of the list in slot `name` unchecked, as
    /// [`Model::set_element`] does once it has checked it.
    pub(crate) fn store_element(&mut self, name: &str, i: usize, v: Value) {
        if let Some(xs) = self.with_element(name, i, v) {
            self.store(name, xs);
        }
    }

    /// The list in slot `name` with element `i` replaced, or nothing, said,
    /// if the model has no slot `name`.
    fn with_element(&self, name: &str, i: usize, v: Value) -> Option<Value> {
        let Some(slot) = self.get(name) else {
            let names: Vec<&str> = self.names().collect();
            self.mistake(format!("the model has no slot `{name}`; it has {}", names.join(", ")), DROPPED);
            return None;
        };
        let Value::List(xs) = slot else {
            panic!("`{name}` is no longer a list, though something is bound to its element {i}");
        };
        assert!(i < xs.len(), "element {i} of `{name}` is past its end, {}", xs.len());
        let mut xs = xs.to_vec();
        xs[i] = v;
        Some(Value::List(xs.into()))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().map(|(k, _)| k.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// A file's bindings, frozen once it has bound them all.
#[derive(Default)]
struct File {
    names: Vec<(String, Value)>,
    /// Where each name is in `names`, for a file with enough of them that
    /// hashing a name costs less than walking past the rest: most files bind
    /// a dozen, and a generated one may bind hundreds.
    index: Option<FxHashMap<String, usize>>,
}

impl File {
    /// Past this many, a name is found by its hash.
    const INDEXED: usize = 32;

    fn new(names: Vec<(String, Value)>) -> Self {
        // A later name shadows an earlier one of the same spelling, as on the
        // stack, which inserting in order does.
        let index = (names.len() > Self::INDEXED)
            .then(|| names.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect());
        File { names, index }
    }

    #[inline]
    fn get(&self, name: &str) -> Option<&Value> {
        match &self.index {
            Some(index) => index.get(name).map(|&i| &self.names[i].1),
            None => self.names.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v),
        }
    }
}

/// Lexical scope: a file's bindings, and whatever a `for` or `let` has
/// pushed in a block since.
#[derive(Clone)]
pub struct Env<'a> {
    /// What the frame is drawn from, read only through the methods below.
    inputs: Inputs<'a>,
    /// What blocks have bound, innermost last: a `Vec` because these are a
    /// handful of names deep and a map would cost more than it saves.
    locals: Vec<(String, Value)>,
    /// What the file bound, its palette, props and `let`s, once all are:
    /// read by every element beneath, and shared by an instance's body
    /// rather than copied.
    file: Rc<File>,
    /// Which component instance this is evaluating, if any.
    pub instance: Rc<Instance<'a>>,
    /// The theme in force: the prelude's entries with the document's
    /// replacements, which every instance in it sees. A component asks for
    /// `theme.bg_inset` as a role, and the document it is used in says what
    /// that role looks like.
    theme: Rc<Vec<(String, Value)>>,
    /// The prelude's palette, in every module's scope beneath its own names.
    shared: Rc<Vec<(String, Value)>>,
    /// Set when anything evaluated here read `t`, shared with every instance
    /// scope made from this one, so a host can tell a frame that moves with
    /// the clock from one that will look the same until something changes.
    clock_read: Rc<Cell<bool>>,
    /// The size `window` reads as: the viewport the scene is laid out in.
    /// Not a number until the frame knows it; see `Document::scene`.
    window: Size,
    /// What `window.inset` reads as: how far in from each edge of the
    /// window the system draws over it. Nothing unless the scene fills it.
    inset: Edges,
    /// Set when anything evaluated here read `window`, so a frame that
    /// guessed it knows whether the guess mattered.
    window_read: Rc<Cell<bool>>,
    /// Where in the document this is. See [`Path`].
    pub path: Path,
    /// Where what this scope reads is written down, while a pass is
    /// tracing what each element reads.
    trace: Option<&'a Trace>,
    /// Which scope this is, while tracing: each instance's is its own, and
    /// a copy of a scope is the same scope.
    scope: u64,
}

/// What the elements a pass is building have read from outside themselves.
///
/// An element's subtree is a function of what it reads that was not made
/// inside it -- the names bound before it began, the prelude's palette, and
/// the frame's inputs -- and of where it is. Each element open on the build
/// is a [`Frame`] here. A read goes to the innermost, if it is from outside
/// that; when an element closes, what it read goes on to the element around
/// it, if from outside that too. A later frame can ask the same questions of
/// the scope the element begins in, by [`Env::still`], and an element whose
/// answers are all the same would build the same nodes.
#[derive(Default)]
pub struct Trace {
    /// The last scope id given out.
    scopes: Cell<u64>,
    open: RefCell<Vec<Frame>>,
    /// Frames closed, kept for what they allocated.
    spare: RefCell<Vec<Frame>>,
}

impl Trace {
    fn fresh(&self) -> u64 {
        self.scopes.set(self.scopes.get() + 1);
        self.scopes.get()
    }
}

/// What an element read from outside itself, once it is built.
pub struct Closed {
    pub reads: Rc<[Rc<Read>]>,
    /// Whether it read something that cannot be asked again where it began:
    /// a name in a scope from outside it that is not the one it began in, as
    /// a component's `children` are, or every name there is, for a message.
    pub opaque: bool,
}

/// One element open on the build, and what it has read.
struct Frame {
    /// The scope it began in.
    scope: u64,
    /// How many names that scope had bound when it began: one bound since
    /// is the element's own.
    bound: usize,
    /// That scope's file, which is the element's own if the scope was not
    /// yet frozen when it began.
    file: Rc<File>,
    /// The last scope id given out when it began: a scope made since is
    /// inside it.
    born: u64,
    /// Shared, since what an element reads from outside the element around
    /// it is read by that too, as it is.
    reads: Vec<Rc<Read>>,
    /// The hash of each of `reads`' question, but for where it was read,
    /// which is the same for every element it goes to.
    bases: Vec<u64>,
    /// Where each of `reads` was read, for the element around this one to
    /// say whether it is from outside that too.
    wheres: Vec<Where>,
    /// Where in `reads` each question asked is, by a hash of the question.
    /// Within one pass a question has one answer, so it is written down
    /// once however often it is asked, which keeps what a container read --
    /// everything inside it read -- about as long as what it read once.
    asked: rustc_hash::FxHashMap<u64, u32>,
    opaque: bool,
}

/// Where a read was made, as an element asks whether it is its own.
#[derive(Clone, Copy, Debug)]
enum Where {
    /// Of the frame's inputs, from outside every element.
    Input,
    /// A name bound in scope `scope`: at `at` of its blocks, or in `file`.
    /// The pointer is only compared, with the file of an element open the
    /// whole time, which holds it.
    Bound { scope: u64, at: Option<usize>, file: *const File },
    /// A name no scope the reader saw bound, read in scope `scope`.
    Unbound { scope: u64 },
}

/// What a read is to one element.
enum Whose {
    /// Made from what the element made: not its input.
    Own,
    /// Its input; for a name no scope bound, whether it was read in the
    /// element's own scope.
    Input { scoped: bool },
    /// Of a scope from outside it that it cannot ask again.
    Foreign,
}

impl Frame {
    /// What a read made `at` is to this element.
    fn whose(&self, at: Where) -> Whose {
        match at {
            Where::Input => Whose::Input { scoped: false },
            Where::Bound { scope, at, file } if scope == self.scope => {
                let before = match at {
                    Some(i) => i < self.bound,
                    None => std::ptr::eq(file, Rc::as_ptr(&self.file)),
                };
                if before { Whose::Input { scoped: true } } else { Whose::Own }
            }
            Where::Unbound { scope } if scope == self.scope => Whose::Input { scoped: true },
            // A scope made inside this element.
            Where::Bound { scope, .. } | Where::Unbound { scope } if scope > self.born => match at {
                Where::Bound { .. } => Whose::Own,
                _ => Whose::Input { scoped: false },
            },
            Where::Bound { .. } | Where::Unbound { .. } => Whose::Foreign,
        }
    }

    /// Write down the read `make` makes, made `at`, unless it is this
    /// element's own or `q` is written down already.
    fn note(&mut self, q: Question<'_>, base: u64, at: Where, make: impl FnOnce(bool) -> Rc<Read>) {
        let scoped = match self.whose(at) {
            Whose::Own => return,
            Whose::Input { scoped } => scoped,
            Whose::Foreign => {
                self.opaque = true;
                false
            }
        };
        let q = q.scoped(scoped);
        use std::collections::hash_map::Entry;
        match self.asked.entry(q.hash(base)) {
            Entry::Occupied(e) if q.asks(&self.reads[*e.get() as usize]) => return,
            // Another question of the same hash: written down again rather
            // than in place of it, which only costs the asking.
            Entry::Occupied(_) => {}
            Entry::Vacant(e) => {
                e.insert(self.reads.len() as u32);
            }
        }
        self.reads.push(make(scoped));
        self.bases.push(base);
        self.wheres.push(at);
    }
}

/// What a [`Read`] asked, without the answer.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Question<'q> {
    Scoped(&'q str),
    Unscoped(&'q str, bool),
    Model(&'q str),
    Held(&'q str),
    Clock,
    Viewport,
    Host,
    Pointer(Id),
    Scheme,
    Theme,
}

impl<'q> Question<'q> {
    /// The question as an element asks it whose own scope the reader's is,
    /// or is not: which only a name no scope bound depends on.
    fn scoped(self, scoped: bool) -> Question<'q> {
        match self {
            Question::Unscoped(n, _) => Question::Unscoped(n, scoped),
            other => other,
        }
    }

    /// A hash of the question but for whether a name no scope bound was
    /// read in the asking element's own scope.
    fn base(self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = rustc_hash::FxHasher::default();
        std::mem::discriminant(&self).hash(&mut h);
        match self {
            Question::Scoped(n) | Question::Unscoped(n, _) | Question::Model(n) | Question::Held(n) => n.hash(&mut h),
            Question::Pointer(id) => id.hash(&mut h),
            Question::Clock | Question::Viewport | Question::Host | Question::Scheme | Question::Theme => {}
        }
        h.finish()
    }

    /// The question's hash, from its [`Question::base`].
    fn hash(self, base: u64) -> u64 {
        match self {
            Question::Unscoped(_, true) => base ^ 0x9e37_79b9_7f4a_7c15,
            _ => base,
        }
    }

    /// Whether `r` answers this question.
    fn asks(self, r: &Read) -> bool {
        self == r.question()
    }
}

/// One question an element asked of what was outside it, and the answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Read {
    /// A name its scope bound before it began.
    Scoped(String, Value),
    /// A name no scope the reader saw bound: the prelude's palette's, or
    /// nothing's. `scoped` is whether the reader was the element's own
    /// scope, so that a name bound there since would have been found.
    Unscoped { name: String, shared: Option<Value>, scoped: bool },
    /// What the model holds at a place.
    Model(String, Option<Value>),
    /// The type the model holds a place to.
    Held(String, Option<Ty>),
    Clock(f64),
    Viewport(Size, Edges),
    Host(Option<(Size, Edges)>),
    Pointer(Id, (bool, bool)),
    Scheme(Scheme),
    Theme(Rc<Vec<(String, Value)>>),
}

impl Read {
    /// The same read, made where `scoped` says.
    fn scoped(self: &Rc<Read>, scoped: bool) -> Rc<Read> {
        match &**self {
            Read::Unscoped { name, shared, scoped: was } if *was != scoped => {
                Rc::new(Read::Unscoped { name: name.clone(), shared: shared.clone(), scoped })
            }
            _ => self.clone(),
        }
    }

    fn question(&self) -> Question<'_> {
        match self {
            Read::Scoped(n, _) => Question::Scoped(n),
            Read::Unscoped { name, scoped, .. } => Question::Unscoped(name, *scoped),
            Read::Model(at, _) => Question::Model(at),
            Read::Held(at, _) => Question::Held(at),
            Read::Clock(_) => Question::Clock,
            Read::Viewport(..) => Question::Viewport,
            Read::Host(_) => Question::Host,
            Read::Pointer(id, _) => Question::Pointer(*id),
            Read::Scheme(_) => Question::Scheme,
            Read::Theme(_) => Question::Theme,
        }
    }
}

/// Where in a document an element is: every item index, `for` repetition,
/// `if` arm and component instance on the way to it, hashed, twice over.
///
/// `key` is which element this is, from frame to frame, and becomes the
/// [`Key`] of every node it builds. `seed` picks its texture's variant. The
/// two take every step together and are equal until a written `seed`
/// restarts `seed` alone: two elements given one seed are meant to match,
/// which for a texture is the point and for an identity would make two
/// elements one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Path {
    pub key: Key,
    pub seed: Key,
}

/// Where a written `seed` restarts a path's seed from.
const SEED_ROOT: Key = Key(0x5eed);

impl Path {
    /// The `n`th place under this one.
    pub fn then(self, n: u64) -> Path {
        Path { key: self.key.then(n), seed: self.seed.then(n) }
    }

    /// The same place, its seed restarted from a written `seed`.
    pub fn reseeded(self, seed: u64) -> Path {
        Path { key: self.key, seed: SEED_ROOT.then(seed) }
    }

    /// The seed as a texture seed.
    pub fn texture_seed(self) -> u32 {
        let s = self.seed.0;
        (s ^ (s >> 32)) as u32 & SEED_MASK
    }
}

/// Where a component instance keeps its state and its ids.
///
/// The model is one flat table whatever is instanced in it, so that a binding
/// is a name and `Document::apply` needs to know nothing about components. An
/// instance's own slot is stored under its path, `board/cells`; a slot its
/// caller passed is stored under whatever the caller's name for it is.
#[derive(Default)]
pub struct Instance<'a> {
    /// Prepended to every id and every own slot: `""` at the top, `board/`
    /// inside an instance whose id is `board`.
    pub prefix: std::rc::Rc<str>,
    /// What `id = self` is inside it.
    pub this: crate::props::This,
    /// The component's model slots, by the name the component uses, when this
    /// is an instance rather than the document itself.
    pub slots: Option<Vec<Slot>>,
    /// The module whose code this is.
    pub module: usize,
    /// What `children` builds: the caller's body, in the caller's scope.
    pub children: Option<(&'a [crate::ast::Item], Env<'a>)>,
}

/// One of a component's model slots, as one instance resolves it.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub name: String,
    /// The name in the model.
    pub stored: String,
    /// The element of the stored list this slot is, when the caller passed
    /// one: `slot = model.muted[i]`.
    pub index: Option<usize>,
    /// What it reads as before anything has written it.
    pub default: Value,
    pub flow: crate::ast::Flow,
    /// The type it holds, written or worked out, which a controller's writes
    /// are held to.
    pub ty: Option<Ty>,
    /// The type of the place it is stored in, whole: the caller's slot's,
    /// when the caller passed one, which the component's may be wider than.
    ///
    /// A component reading an `in` slot may take less than its caller holds,
    /// and so may one writing an `out` slot, which the checker allows. A write
    /// the place does not take is still a mistake, which this catches.
    pub held: Option<Ty>,
}

impl Slot {
    /// What the slot holds in `model`.
    pub fn read<'v>(&'v self, model: &'v Model) -> &'v Value {
        self.read_from(model.get(&self.stored))
    }

    /// What the slot holds, given what the model holds where it is stored.
    fn read_from<'v>(&'v self, stored: Option<&'v Value>) -> &'v Value {
        let Some(v) = stored else { return &self.default };
        let Some(i) = self.index else { return v };
        match v {
            Value::List(xs) => xs.get(i).unwrap_or_else(|| {
                panic!("element {i} of `{}` is past its end, {}, though `{}` is bound to it", self.stored, xs.len(), self.name)
            }),
            other => panic!("`{}` holds {}, though `{}` is bound to its element {i}", self.stored, other.described(), self.name),
        }
    }

    /// Write the slot in `model`: the whole stored slot, or its element.
    ///
    /// A value the place it is stored in does not hold is a mistake, said or
    /// panicked on as `Model::set` does, and stored anyway.
    pub fn write(&self, model: &mut Model, v: Value) {
        let held = match (&self.held, self.index) {
            (Some(t), None) => Some(t),
            (Some(Ty::List(t)), Some(_)) => Some(&**t),
            _ => None,
        };
        if let Some(t) = held
            && !conforms(&v, t)
        {
            model.mistake(
                format!("`{}` holds `{}`, and `{}` wrote `{}` into it", self.key(), t.written(), self.name, Ty::of(&v).widened().written()),
                STORED,
            );
        }
        self.store(model, v);
    }

    /// Write the slot in `model` unchecked, for a write already said to be
    /// a mistake.
    pub(crate) fn store(&self, model: &mut Model, v: Value) {
        match self.index {
            None => model.store(&self.stored, v),
            Some(i) => model.store_element(&self.stored, i, v),
        }
    }

    /// Where the slot is, as one string: `muted`, or `muted[1]` for an
    /// element, so two elements of one list are two places.
    pub fn key(&self) -> String {
        match self.index {
            None => self.stored.clone(),
            Some(i) => format!("{}[{i}]", self.stored),
        }
    }
}

/// What a frame is drawn from that is not the document.
///
/// Everything an evaluation reads that can differ from one frame to the next
/// is in here, and reached only through [`Env`]: whatever a frame's picture
/// depends on is something an `Env` was asked for.
#[derive(Clone, Copy)]
pub struct Inputs<'a> {
    pub model: &'a Model,
    /// Seconds since the host started. See [`eval`]'s reading of `t`.
    pub t: f64,
    pub scheme: Scheme,
    /// The host's window, in the scene's pixels, and how far in from each
    /// edge the system draws over it, if the host has a window.
    pub host: Option<(Size, Edges)>,
    /// The control under the pointer, as the host's router last said.
    pub hover: Option<Id>,
    /// The controls held down.
    pub pressed: &'a [Id],
}

impl<'a> Inputs<'a> {
    /// `model` at `t`, in the default scheme, with no window and no pointer:
    /// what a document is evaluated against at load.
    pub fn at(model: &'a Model, t: f64) -> Self {
        Inputs { model, t, scheme: Scheme::default(), host: None, hover: None, pressed: &[] }
    }
}

impl<'a> Env<'a> {
    pub fn new(inputs: Inputs<'a>) -> Self {
        Env {
            inputs,
            locals: Vec::new(),
            file: Rc::default(),
            instance: Rc::new(Instance::default()),
            theme: Rc::default(),
            shared: Rc::default(),
            clock_read: Rc::default(),
            window: Size::new(f32::NAN, f32::NAN),
            inset: Edges::ZERO,
            window_read: Rc::default(),
            path: Path::default(),
            trace: None,
            scope: 0,
        }
    }

    /// This scope, writing down what each element built in it reads.
    pub fn traced(self, trace: &'a Trace) -> Self {
        Env { trace: Some(trace), scope: trace.fresh(), ..self }
    }

    /// Begin an element: what is read from here until [`Env::close`] that
    /// was made outside it is its input.
    pub fn open(&self) {
        let Some(trace) = self.trace else { return };
        let frame = match trace.spare.borrow_mut().pop() {
            Some(f) => Frame { scope: self.scope, bound: self.locals.len(), file: self.file.clone(), born: trace.scopes.get(), ..f },
            None => Frame {
                scope: self.scope,
                bound: self.locals.len(),
                file: self.file.clone(),
                born: trace.scopes.get(),
                reads: Vec::new(),
                bases: Vec::new(),
                wheres: Vec::new(),
                asked: Default::default(),
                opaque: false,
            },
        };
        trace.open.borrow_mut().push(frame);
    }

    /// End the element [`Env::open`] began, and say what it read; what of
    /// that is from outside the element around it is that element's too.
    pub fn close(&self) -> Option<Closed> {
        let trace = self.trace?;
        let mut open = trace.open.borrow_mut();
        let mut f = open.pop().expect("an element closed is one opened");
        if let Some(around) = open.last_mut() {
            for ((r, &base), &at) in f.reads.iter().zip(&f.bases).zip(&f.wheres) {
                around.note(r.question(), base, at, |scoped| r.scoped(scoped));
            }
        }
        let closed = Closed { reads: f.reads.drain(..).collect(), opaque: f.opaque };
        f.bases.clear();
        f.wheres.clear();
        f.asked.clear();
        f.opaque = false;
        trace.spare.borrow_mut().push(f);
        Some(closed)
    }

    /// Whether this pass is tracing.
    pub fn tracing(&self) -> bool {
        self.trace.is_some()
    }

    /// Say that this scope, an instance's, has built its caller's body,
    /// which is in a scope its elements cannot ask again.
    pub fn built_children(&self) {
        let Some(trace) = self.trace else { return };
        for f in trace.open.borrow_mut().iter_mut().filter(|f| f.born >= self.scope) {
            f.opaque = true;
        }
    }

    /// Whether every question in `reads` has the same answer here, which is
    /// where the element that asked them begins this time.
    pub fn still(&self, reads: &[Rc<Read>]) -> bool {
        reads.iter().all(|r| match &**r {
            Read::Scoped(n, v) => self.find_scoped(n) == Some(v),
            Read::Unscoped { name, shared, scoped } => {
                (!scoped || self.find_scoped(name).is_none()) && self.find_shared(name) == shared.as_ref()
            }
            Read::Model(at, v) => self.inputs.model.get(at) == v.as_ref(),
            Read::Held(at, t) => self.inputs.model.held(at) == t.as_ref(),
            Read::Clock(t) => self.inputs.t.to_bits() == t.to_bits(),
            Read::Viewport(w, i) => (self.window, self.inset) == (*w, *i),
            Read::Host(h) => self.inputs.host == *h,
            Read::Pointer(id, at) => (self.inputs.hover == Some(*id), self.inputs.pressed.contains(id)) == *at,
            Read::Scheme(s) => self.inputs.scheme == *s,
            Read::Theme(t) => Rc::ptr_eq(t, &self.theme) || **t == *self.theme,
        })
    }

    /// Write down, for every open element, what an evaluation made once a
    /// pass and kept read, in a scope of its own: whoever uses what it made
    /// read it too.
    pub fn replay(&self, closed: &Closed) {
        let Some(trace) = self.trace else { return };
        if closed.opaque {
            self.read_unanswerable();
        }
        let mut open = trace.open.borrow_mut();
        let Some(f) = open.last_mut() else { return };
        for r in closed.reads.iter() {
            let at = match &**r {
                // Read in the evaluation's own scope, which is inside every
                // element open now.
                Read::Unscoped { .. } => Where::Unbound { scope: u64::MAX },
                Read::Scoped(..) => unreachable!("a scope of its own binds nothing before it begins"),
                _ => Where::Input,
            };
            f.note(r.question(), r.question().base(), at, |scoped| r.scoped(scoped));
        }
    }

    /// Ask again, here, what an element kept from the last frame asked when
    /// it was built, for the elements around it, which read it too.
    ///
    /// Through the readers, not by copying the reads: whether a name bound
    /// outside the kept element is from outside an element around it too is
    /// that element's question, and reading the clock or the window is what
    /// tells a host the frame moves with them.
    pub fn reask(&self, reads: &[Rc<Read>]) {
        for r in reads {
            match &**r {
                Read::Scoped(name, _) | Read::Unscoped { name, scoped: true, .. } => {
                    let _ = self.lookup(name);
                }
                // Read in a scope inside the kept element, and so inside
                // every element around it.
                Read::Unscoped { scoped: false, .. } => {
                    let Some(trace) = self.trace else { return };
                    if let Some(f) = trace.open.borrow_mut().last_mut() {
                        f.note(r.question(), r.question().base(), Where::Unbound { scope: u64::MAX }, |scoped| r.scoped(scoped));
                    }
                }
                Read::Model(at, _) => {
                    let _ = self.model_slot(at);
                }
                Read::Held(at, _) => {
                    let _ = self.held(at);
                }
                Read::Clock(_) => {
                    let _ = self.t();
                }
                Read::Viewport(..) => {
                    let _ = self.viewport();
                }
                Read::Host(_) => {
                    let _ = self.host();
                }
                Read::Pointer(id, _) => {
                    let _ = self.pointer(*id);
                }
                Read::Scheme(_) => {
                    let _ = self.scheme();
                }
                Read::Theme(_) => {
                    let _ = self.theme();
                }
            }
        }
    }

    /// Write down a read of the frame's inputs.
    #[inline]
    fn read_everywhere(&self, q: Question<'_>, read: impl Fn() -> Read) {
        if let Some(trace) = self.trace {
            Self::note_everywhere(trace, q, &read);
        }
    }

    #[inline(never)]
    fn note_everywhere(trace: &Trace, q: Question<'_>, read: &dyn Fn() -> Read) {
        if let Some(f) = trace.open.borrow_mut().last_mut() {
            f.note(q, q.base(), Where::Input, |_| Rc::new(read()));
        }
    }

    /// Write down that every open element asked something no later frame
    /// can ask again.
    fn read_unanswerable(&self) {
        let Some(trace) = self.trace else { return };
        for f in trace.open.borrow_mut().iter_mut() {
            f.opaque = true;
        }
    }

    /// Write down a name this scope bound, at `at` in its blocks or in its
    /// file, for each open element it was bound before.
    #[inline]
    fn read_scoped(&self, name: &str, at: Option<usize>, v: &Value) {
        if let Some(trace) = self.trace {
            self.note_scoped(trace, name, at, v);
        }
    }

    #[inline(never)]
    fn note_scoped(&self, trace: &Trace, name: &str, at: Option<usize>, v: &Value) {
        if let Some(f) = trace.open.borrow_mut().last_mut() {
            let at = Where::Bound { scope: self.scope, at, file: Rc::as_ptr(&self.file) };
            let q = Question::Scoped(name);
            f.note(q, q.base(), at, |_| Rc::new(Read::Scoped(name.to_string(), v.clone())));
        }
    }

    /// Write down a name no scope the reader sees bound.
    #[inline]
    fn read_unscoped(&self, name: &str, shared: Option<&Value>) {
        if let Some(trace) = self.trace {
            self.note_unscoped(trace, name, shared);
        }
    }

    #[inline(never)]
    fn note_unscoped(&self, trace: &Trace, name: &str, shared: Option<&Value>) {
        if let Some(f) = trace.open.borrow_mut().last_mut() {
            let q = Question::Unscoped(name, false);
            f.note(q, q.base(), Where::Unbound { scope: self.scope }, |scoped| {
                Rc::new(Read::Unscoped { name: name.to_string(), shared: shared.cloned(), scoped })
            });
        }
    }

    /// A fresh scope for a component instance: nothing of the caller's is in
    /// it, bar the model it is all stored in, the clock, the theme and the
    /// prelude's palette.
    pub fn instance(&self, instance: Instance<'a>) -> Self {
        Env {
            inputs: self.inputs,
            locals: Vec::new(),
            file: Rc::default(),
            instance: Rc::new(instance),
            theme: self.theme.clone(),
            shared: self.shared.clone(),
            clock_read: self.clock_read.clone(),
            window: self.window,
            inset: self.inset,
            window_read: self.window_read.clone(),
            path: self.path,
            trace: self.trace,
            scope: self.trace.map_or(0, |t| t.fresh()),
        }
    }

    /// The type the model holds the slot stored as `stored` to, if it has
    /// one.
    pub fn held(&self, stored: &str) -> Option<Ty> {
        let held = self.inputs.model.held(stored).cloned();
        self.read_everywhere(Question::Held(stored), || Read::Held(stored.to_string(), held.clone()));
        held
    }

    /// Whether the model has a slot stored as `stored` yet.
    pub fn is_stored(&self, stored: &str) -> bool {
        self.model_slot(stored).is_some()
    }

    /// What the model holds at `stored`, read as an input.
    fn model_slot(&self, stored: &str) -> Option<&'a Value> {
        let v = self.inputs.model.get(stored);
        self.read_everywhere(Question::Model(stored), || Read::Model(stored.to_string(), v.cloned()));
        v
    }

    /// Seconds since the host started, which marks the frame as moving with
    /// the clock.
    pub fn t(&self) -> f64 {
        self.clock_read.set(true);
        self.read_everywhere(Question::Clock, || Read::Clock(self.inputs.t));
        self.inputs.t
    }

    /// Whether anything evaluated in this scope, or one made from it, read
    /// the clock.
    pub fn reads_clock(&self) -> bool {
        self.clock_read.get()
    }

    pub fn scheme(&self) -> Scheme {
        self.read_everywhere(Question::Scheme, || Read::Scheme(self.inputs.scheme));
        self.inputs.scheme
    }

    /// The host's window and its insets, if it has one.
    pub fn host(&self) -> Option<(Size, Edges)> {
        self.read_everywhere(Question::Host, || Read::Host(self.inputs.host));
        self.inputs.host
    }

    /// Whether the pointer is over `id`, and whether it is holding it down.
    pub fn pointer(&self, id: Id) -> (bool, bool) {
        let at = (self.inputs.hover == Some(id), self.inputs.pressed.contains(&id));
        self.read_everywhere(Question::Pointer(id), || Read::Pointer(id, at));
        at
    }

    /// The viewport `window` reads as, and its insets, which marks the scope
    /// as having read them.
    pub fn viewport(&self) -> (Size, Edges) {
        self.window_read.set(true);
        self.read_everywhere(Question::Viewport, || Read::Viewport(self.window, self.inset));
        (self.window, self.inset)
    }

    /// Whether anything evaluated here read the viewport.
    pub fn reads_window(&self) -> bool {
        self.window_read.get()
    }

    /// Say what `window` reads as from here on.
    pub fn set_viewport(&mut self, window: Size, inset: Edges) {
        (self.window, self.inset) = (window, inset);
    }

    /// The theme in force.
    pub fn theme(&self) -> &Rc<Vec<(String, Value)>> {
        self.read_everywhere(Question::Theme, || Read::Theme(self.theme.clone()));
        &self.theme
    }

    pub fn set_theme(&mut self, theme: Rc<Vec<(String, Value)>>) {
        self.theme = theme;
    }

    /// Put the prelude's palette beneath every name this scope binds.
    pub fn set_shared(&mut self, shared: Rc<Vec<(String, Value)>>) {
        self.shared = shared;
    }

    /// Make everything bound so far the file's, which a block's `mark` and
    /// `truncate` then never reach.
    ///
    /// Done once, when a file has bound its names in order, each seeing
    /// those above it; a later name of the same spelling shadows an earlier,
    /// as it does on the stack.
    pub fn freeze(&mut self) {
        assert!(self.file.names.is_empty(), "a scope's file is bound once");
        self.file = Rc::new(File::new(std::mem::take(&mut self.locals)));
    }

    pub fn push(&mut self, name: &str, v: Value) {
        self.locals.push((name.to_string(), v));
    }

    pub fn mark(&self) -> usize {
        self.locals.len()
    }

    /// Drop everything bound since `mark`, which is how a block scope ends.
    pub fn truncate(&mut self, mark: usize) {
        self.locals.truncate(mark);
    }

    /// What `name` is bound to here, if anything.
    pub fn get(&self, name: &str) -> Option<Value> {
        self.lookup(name)
    }

    fn lookup(&self, name: &str) -> Option<Value> {
        // Innermost first, so a `for` binding shadows a document `let`, and
        // anything a file binds shadows the prelude's palette.
        if let Some(at) = self.locals.iter().rposition(|(k, _)| k == name) {
            let v = &self.locals[at].1;
            self.read_scoped(name, Some(at), v);
            return Some(v.clone());
        }
        if let Some(v) = self.file.get(name) {
            self.read_scoped(name, None, v);
            return Some(v.clone());
        }
        let shared = self.find_shared(name);
        self.read_unscoped(name, shared);
        shared.cloned()
    }

    /// What `name` is bound to by this scope's file or its blocks, read as
    /// nothing.
    fn find_scoped(&self, name: &str) -> Option<&Value> {
        match self.locals.iter().rev().find(|(k, _)| k == name) {
            Some((_, v)) => Some(v),
            None => self.file.get(name),
        }
    }

    /// What `name` is in the prelude's palette, read as nothing.
    fn find_shared(&self, name: &str) -> Option<&Value> {
        self.shared.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    pub fn local_names(&self) -> Vec<String> {
        self.read_unanswerable();
        self.file.names.iter().chain(&self.locals).map(|(k, _)| k.clone()).collect()
    }

    /// The name a model slot is stored under, and the element of it the slot
    /// is if it is one, if there is such a slot here.
    ///
    /// Inside an instance, a slot is one the component declares, wherever
    /// this instance keeps it.
    pub fn stored(&self, name: &str) -> Option<(String, Option<usize>)> {
        match &self.instance.slots {
            None => self.model_slot(name).map(|_| (name.to_string(), None)),
            Some(slots) => slots.iter().find(|s| s.name == name).map(|s| (s.stored.clone(), s.index)),
        }
    }

    /// What a model slot holds, by the name this scope knows it by.
    pub fn slot(&self, name: &str) -> Option<Value> {
        match &self.instance.slots {
            None => self.model_slot(name).cloned(),
            Some(slots) => {
                let s = slots.iter().find(|s| s.name == name)?;
                Some(s.read_from(self.model_slot(&s.stored)).clone())
            }
        }
    }

    /// Every slot this scope can name, for a suggestion.
    pub fn slot_names(&self) -> Vec<&str> {
        self.read_unanswerable();
        match &self.instance.slots {
            None => self.inputs.model.names().collect(),
            Some(slots) => slots.iter().map(|s| s.name.as_str()).collect(),
        }
    }
}

/// The closed set of functions a document may call.
pub const FUNCTIONS: &[&str] = &[
    "lerp", "clamp", "min", "max", "abs", "floor", "round", "sin", "cos", "sqrt", "format",
    "fill", "fixed", "signed",
];

/// How many leading arguments of a function must be one quantity, and which
/// argument, if any, is a bare fraction.
///
/// `min`, `max` and `clamp` compare what they are given, and `lerp` blends
/// between its first two by its third, so `min(10px, 5deg)` is refused as
/// `10px + 5deg` is. `check::call` and `call` both read this.
pub fn measured_args(name: &str) -> (usize, Option<usize>) {
    match name {
        "min" | "max" | "clamp" => (usize::MAX, None),
        "lerp" => (2, Some(2)),
        _ => (0, None),
    }
}

/// What a function says when two of its measured arguments disagree.
pub fn mixed_args(name: &str, first: Unit, other: Unit) -> String {
    format!(
        "`{name}`'s arguments are {} and {}, which are not the same quantity",
        first.quantity(),
        other.quantity()
    )
}

/// What `lerp` says when its fraction is not a bare number.
pub fn measured_fraction(name: &str, unit: Unit) -> String {
    format!("`{name}`'s fraction is a bare number, and this is {}", unit.quantity())
}

/// What an expression is, here.
///
/// A literal is answered at the call. Most of what a document writes is one,
/// and the general case has a frame of most of a kilobyte, which is more
/// work to set up than a literal is to read.
#[inline]
pub fn eval(e: &Expr, env: &Env<'_>) -> Result<Value, Diag> {
    match &e.kind {
        ExprKind::Num(v, u) => Ok(Value::Num(*v, *u)),
        ExprKind::Bool(b) => Ok(Value::Bool(*b)),
        ExprKind::Hex(v) => Ok(Value::Colour(Color::hex(*v))),
        ExprKind::Str { parts, holes } if holes.is_empty() => Ok(Value::Str(Str::Shared(parts[0].clone()))),
        _ => compound(e, env),
    }
}

#[inline(never)]
fn compound(e: &Expr, env: &Env<'_>) -> Result<Value, Diag> {
    match &e.kind {
        ExprKind::Num(..) | ExprKind::Bool(_) | ExprKind::Hex(_) => unreachable!("a literal is `eval`'s"),
        ExprKind::Str { parts, holes } => {
            let mut s = String::from(&*parts[0]);
            for (hole, part) in holes.iter().zip(&parts[1..]) {
                s.push_str(&eval(hole, env)?.display());
                s.push_str(part);
            }
            Ok(Value::Str(Str::from(s)))
        }

        ExprKind::Name(n) => {
            if let Some(v) = env.lookup(n) {
                return Ok(v);
            }
            if n == "t" {
                // A document's numbers are `f32`, so this is where the clock
                // loses precision: a step of a millisecond after two hours
                // or so, eight after a day. Enough for `sin(t)` to make a meter
                // move, which is what `t` is for; anything that has to keep
                // time is Rust, computed into the model.
                return Ok(Value::num(env.t() as f32));
            }
            // The viewport, in the scene's pixels: the host's window when the
            // scene says `fill`, and its `size` otherwise; and what of it the
            // system draws over.
            if n == "window" {
                let (window, i) = env.viewport();
                let px = |v: f32| Value::Num(v, Unit::Px);
                let inset = Value::Record(Arc::from([
                    ("left".to_string(), px(i.left)),
                    ("top".to_string(), px(i.top)),
                    ("right".to_string(), px(i.right)),
                    ("bottom".to_string(), px(i.bottom)),
                ]));
                return Ok(Value::Record(Arc::from([
                    ("w".to_string(), px(window.w)),
                    ("h".to_string(), px(window.h)),
                    ("inset".to_string(), inset),
                ])));
            }
            // Bound by an element with an `id` for itself and what is inside
            // it, and false anywhere else.
            if n == "pressed" || n == "hovered" {
                return Ok(Value::Bool(false));
            }
            // Anything else is a bare name whose meaning the receiving property
            // decides: `dome`, `own`, `center`, `matte_plastic`. Undefined
            // variables therefore cannot be caught here -- they surface where
            // the name fails to mean anything, which is the property.
            Ok(Value::Name(n.0.clone()))
        }

        ExprKind::Field(base, name) => {
            // `theme.x` and `model.x` are namespaces rather than values, so
            // they are resolved before the base is evaluated.
            if let ExprKind::Name(root) = &base.kind {
                if root == "theme" && env.lookup("theme").is_none() {
                    if let Some((_, v)) = env.theme().iter().find(|(k, _)| k == name) {
                        return Ok(v.clone());
                    }
                    return Err(Diag::new(e.span, format!("the theme has no `{name}`"))
                        .did_you_mean(name, env.theme().iter().map(|(k, _)| k.as_str())));
                }
                if root == "model" && env.lookup("model").is_none() {
                    return env.slot(name).ok_or_else(|| {
                        Diag::new(e.span, format!("no model slot named `{name}`"))
                            .did_you_mean(name, env.slot_names())
                    });
                }
            }
            let b = eval(base, env)?;
            b.field(name).ok_or_else(|| {
                let mut d = Diag::new(e.span, format!("no field `{name}` on {}", b.kind()));
                if let Value::Record(fs) = &b {
                    d = d.did_you_mean(name, fs.iter().map(|(k, _)| k.as_str()));
                }
                d
            })
        }

        ExprKind::Index(base, idx) => {
            let i = eval(idx, env)?;
            // `model[p.slot]` indexes the model by a computed name, which is
            // what lets a table of parameters drive a loop of sliders.
            if let ExprKind::Name(root) = &base.kind
                && root == "model"
                && env.lookup("model").is_none()
            {
                let Value::Str(name) = &i else {
                    return Err(Diag::new(idx.span, "a model slot is named by a string"));
                };
                return env.slot(name.as_str()).ok_or_else(|| {
                    Diag::new(idx.span, format!("no model slot named `{name}`"))
                        .did_you_mean(name.as_str(), env.slot_names())
                });
            }
            let b = eval(base, env)?;
            let n = i
                .as_num()
                .ok_or_else(|| Diag::new(idx.span, format!("expected an index, found {}", i.kind())))?;
            // Subscripting a bare name is an id rather than a lookup: a name
            // has no elements, and `cfg[i]` is how a repeated control is
            // addressed. See `botdocs/fairlightui-language.md`.
            if let Value::Name(text) = &b {
                return Ok(Value::Indexed(text.clone(), n.max(0.0) as usize));
            }
            b.index(n as usize).ok_or_else(|| {
                Diag::new(e.span, format!("index {} is past the end of {}", format_num(n), b.kind()))
            })
        }

        ExprKind::List(xs) => {
            let vs: Result<Vec<Value>, Diag> = xs.iter().map(|x| eval(x, env)).collect();
            Ok(Value::List(Arc::from(vs?)))
        }

        ExprKind::Record(fs) => {
            let mut out = Vec::with_capacity(fs.len());
            for (k, v) in fs {
                out.push((k.clone(), eval(v, env)?));
            }
            Ok(Value::Record(Arc::from(out)))
        }

        ExprKind::Range(lo, hi) => {
            let a = number(lo, env)?;
            let b = number(hi, env)?;
            Ok(Value::Range(a, b))
        }

        ExprKind::Unary(op, x) => {
            let v = eval(x, env)?;
            match (*op, &v) {
                ("-", Value::Num(n, u)) => Ok(Value::Num(-n, *u)),
                ("not", Value::Bool(b)) => Ok(Value::Bool(!b)),
                _ => Err(Diag::new(e.span, format!("cannot apply `{op}` to {}", v.kind()))),
            }
        }

        ExprKind::Binary(op, l, r) => binary(op, l, r, e.span, env),

        ExprKind::Cond(c, a, b) => {
            let c = eval(c, env)?;
            let taken = c
                .as_bool()
                .ok_or_else(|| Diag::new(e.span, format!("a condition is true or false, not {}", c.kind())))?;
            eval(if taken { a } else { b }, env)
        }

        ExprKind::Call(name, args) => call(name, args, e.span, env),
    }
}

fn number(e: &Expr, env: &Env<'_>) -> Result<f32, Diag> {
    let v = eval(e, env)?;
    v.as_num().ok_or_else(|| Diag::new(e.span, format!("expected a number, found {}", v.kind())))
}

/// The angle `sin` or `cos` was given, in radians, however it was written.
///
/// A bare number is refused: an angle has a unit, and which one it was meant
/// to be in is the whole question. The sentence is `check::call`'s, so the
/// two count as one complaint.
fn angle(name: &str, v: &Value, span: Span) -> Result<f32, Diag> {
    match *v {
        Value::Num(x, u) if u.is_angle() => Ok(u.to_radians(x)),
        _ => Err(Diag::new(span, format!("`{name}`'s argument is an angle, and this is {}", v.described()))
            .about(v.described())
            .help("an angle is written `55deg` or `1.5rad`")),
    }
}

fn binary(op: &str, l: &Expr, r: &Expr, span: Span, env: &Env<'_>) -> Result<Value, Diag> {
    // Short-circuit before evaluating the right side.
    if op == "and" || op == "or" {
        let a = eval(l, env)?;
        let a = a
            .as_bool()
            .ok_or_else(|| Diag::new(l.span, format!("expected true or false, found {}", a.kind())))?;
        if (op == "and" && !a) || (op == "or" && a) {
            return Ok(Value::Bool(a));
        }
        let b = eval(r, env)?;
        return b
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| Diag::new(r.span, format!("expected true or false, found {}", b.kind())));
    }

    let a = eval(l, env)?;
    let b = eval(r, env)?;

    // Whether a length equals an angle has no answer worth giving, and an
    // answer of false would hide the mistake, so it is refused as a sum is.
    if op == "==" || op == "!=" {
        if let Some((p, q)) = a.mismatch(&b) {
            return Err(Diag::new(span, format!("{} and {} are not the same quantity", p.quantity(), q.quantity())));
        }
        return Ok(Value::Bool(a.equals(&b) == (op == "==")));
    }

    // Scaling a finish scales its *light* and leaves its paint alone:
    // `theme.accent * 0.35` is the same lamp turned down, and a lens is
    // as dark as it is whatever sits behind it. Every other term of a surface
    // is a property of the surface rather than a level.
    if op == "*"
        && let (Value::Finish(f), Some(k)) = (&a, b.as_num())
    {
        return Ok(Value::Finish(f.with_emission(f.emission.scale(k))));
    }
    if op == "*"
        && let (Some(k), Value::Finish(f)) = (a.as_num(), &b)
    {
        return Ok(Value::Finish(f.with_emission(f.emission.scale(k))));
    }
    // A colour scales too, which is how a light is written from a hue: the
    // `emission` field takes the light itself, so `#4fc3f7 * 6` is an
    // indicator's worth of it.
    if op == "*"
        && let (Value::Colour(c), Some(k)) = (&a, b.as_num())
    {
        return Ok(Value::Colour(c.scale(k)));
    }
    if op == "*"
        && let (Some(k), Value::Colour(c)) = (a.as_num(), &b)
    {
        return Ok(Value::Colour(c.scale(k)));
    }
    // Concatenation, so a label can be built without an interpolation.
    if op == "+"
        && let (Value::Str(x), Value::Str(y)) = (&a, &b)
    {
        return Ok(Value::Str(Str::from(format!("{x}{y}"))));
    }

    // A travel of the control's own length less a thumb's,
    // `vertical(own - 48px)`, which is the one sum a name is in. Anywhere
    // but a travel it is a value no property takes.
    if op == "-"
        && matches!(&a, Value::Name(n) if &**n == "own")
        && matches!(b, Value::Num(_, Unit::Px))
    {
        return Ok(Value::Call(Arc::from("own"), Arc::from([b])));
    }

    let (&Value::Num(x, p), &Value::Num(y, q)) = (&a, &b) else {
        return Err(Diag::new(span, format!("cannot apply `{op}` to {} and {}", a.kind(), b.kind())));
    };
    // One quantity written in two units is still one quantity: the right
    // side is converted to the left's, so `10deg - 1rad` is in degrees,
    // `1rad - 10deg` in radians, and `1rad .< 30deg` compares like with like.
    let (y, q) = match q {
        q if q != p && p != Unit::None && q != Unit::None && p.same_quantity(q) => (q.convert(y, p), p),
        q => (y, q),
    };
    // Division is the one operator whose unit is not one of its operands'.
    // Like over like is a ratio -- `20px / 2px` is ten, not ten pixels -- and
    // a bare number over a measurement is an inverse of it, which is not a
    // quantity this language has.
    if op == "/" {
        return match (p, q) {
            (p, q) if p == q => Ok(Value::Num(x / y, Unit::None)),
            (p, Unit::None) => Ok(Value::Num(x / y, p)),
            (p, q) => Err(Diag::new(
                span,
                format!("{} divided by {} is not a quantity this language has", p.quantity(), q.quantity()),
            )),
        };
    }

    // A sum is of two of the same thing, and so is an ordering, and a product
    // scales a measurement by a bare number. `check::binary` says so at load; this is the same rule at
    // the value, in the same words, so a document the check pass warned about
    // does not then draw `10px + 5deg` or `10px + 5` as fifteen pixels.
    match op {
        "+" | "-" | "<" | "<=" | ">" | ">=" if p != q => {
            return Err(Diag::new(span, format!("{} and {} are not the same quantity", p.quantity(), q.quantity())));
        }
        "*" if p != Unit::None && q != Unit::None => {
            return Err(Diag::new(
                span,
                format!("{} times {} is not a quantity this language has", p.quantity(), q.quantity()),
            ));
        }
        _ => {}
    }
    let unit = if p == Unit::None { q } else { p };

    Ok(match op {
        "+" => Value::Num(x + y, unit),
        "-" => Value::Num(x - y, unit),
        "*" => Value::Num(x * y, unit),
        "<" => Value::Bool(x < y),
        "<=" => Value::Bool(x <= y),
        ">" => Value::Bool(x > y),
        ">=" => Value::Bool(x >= y),
        _ => return Err(Diag::new(span, format!("`{op}` is not an operator"))),
    })
}

fn call(name: &str, args: &[Expr], span: Span, env: &Env<'_>) -> Result<Value, Diag> {
    // `format` takes a string first and is variadic, so it is handled before
    // the arity table.
    if name == "format" {
        let mut out = String::new();
        for a in args {
            out.push_str(&eval(a, env)?.display());
        }
        return Ok(Value::Str(Str::from(out)));
    }

    // A number written with a fixed count of places, so a readout that changes
    // every frame keeps its width: `fixed(12, 1)` is `12.0` where `format`
    // says `12`. `signed` always writes the sign. A third argument pads the
    // whole, sign included, to that many characters with leading zeros, so
    // `signed(12.34, 1, 6)` is `+012.3`, Rust's `{:+06.1}`.
    if name == "fixed" || name == "signed" {
        let (v, places, width) = match args {
            [v, p] => (v, p, None),
            [v, p, w] => (v, p, Some(w)),
            _ => {
                return Err(Diag::new(span, format!("`{name}` takes a number, a count of places and, optionally, a width"))
                    .note(format!("`{name}(model.gain, 1)`, or `{name}(model.gain, 1, 6)` padded with zeros to six")));
            }
        };
        let whole = |e: &Expr, what: &str| -> Result<usize, Diag> {
            let n = number(e, env)?;
            if n < 0.0 || n.fract() != 0.0 || n > 32.0 {
                return Err(Diag::new(e.span, format!("{what} is a whole number up to 32, found {}", format_num(n))));
            }
            Ok(n as usize)
        };
        let v = number(v, env)?;
        let places = whole(places, "a count of places")?;
        let width = match width {
            Some(w) => whole(w, "a width")?,
            None => 0,
        };
        return Ok(Value::Str(Str::from(match name {
            "signed" => format!("{v:+0width$.places$}"),
            _ => format!("{v:0width$.places$}"),
        })));
    }

    // One value, `count` times: how a grid's worth of state is declared
    // without writing out a hundred zeros.
    if name == "fill" {
        let [value, count] = args else {
            return Err(Diag::new(span, "`fill` takes a value and a count: `fill(0, 100)`"));
        };
        let value = eval(value, env)?;
        let n = number(count, env)?;
        if n < 0.0 || n.fract() != 0.0 {
            return Err(Diag::new(count.span, format!("a count is a whole number, found {}", format_num(n))));
        }
        return Ok(Value::List(std::iter::repeat_n(value, n as usize).collect()));
    }

    if !FUNCTIONS.contains(&name) {
        // Not a function: a call in a value position that names no function is
        // a tagged value, which is how `bevel(2px)` and `vertical(200px)` are
        // written. The receiving property decides whether it means anything.
        let vs: Result<Vec<Value>, Diag> = args.iter().map(|a| eval(a, env)).collect();
        return Ok(Value::Call(Arc::from(name), Arc::from(vs?)));
    }

    let vs: Vec<Value> = args.iter().map(|a| eval(a, env)).collect::<Result<_, _>>()?;
    // An angle, in whatever unit it was written, and a ratio out.
    if name == "sin" || name == "cos" {
        let ([v], [a]) = (&vs[..], args) else {
            return Err(Diag::new(span, format!("`{name}` takes 1 arguments, given {}", vs.len())));
        };
        let r = angle(name, v, a.span)?;
        return Ok(Value::num(if name == "sin" { r.sin() } else { r.cos() }));
    }
    // A function that picks or blends between numbers gives back what they
    // were measured in: `lerp(-180deg, 180deg, t)` is an angle, and the rig
    // that reads it says so. The one that is not a measurement says so below.
    let unit = match vs.first() {
        Some(Value::Num(_, u)) => *u,
        _ => Unit::None,
    };
    let (measured, fraction) = measured_args(name);
    for (i, (a, v)) in args.iter().zip(&vs).enumerate() {
        let Value::Num(_, u) = *v else { continue };
        if i < measured && i > 0 && u != unit && !(u != Unit::None && unit != Unit::None && u.same_quantity(unit)) {
            return Err(Diag::new(a.span, mixed_args(name, unit, u)));
        }
        if fraction == Some(i) && u != Unit::None {
            return Err(Diag::new(a.span, measured_fraction(name, u)));
        }
    }
    // An argument in another unit of the same quantity is converted to that
    // one, as an operator's right side is: `min(90deg, 1rad)` is in degrees.
    let n: Vec<f32> = args
        .iter()
        .zip(&vs)
        .map(|(a, v)| match *v {
            Value::Num(x, u) if u != unit && u != Unit::None && u.same_quantity(unit) => Ok(u.convert(x, unit)),
            Value::Num(x, _) => Ok(x),
            ref other => Err(Diag::new(a.span, format!("expected a number, found {}", other.kind()))),
        })
        .collect::<Result<_, _>>()?;
    let unit = match name {
        // A root is not in the units of what went in.
        "sqrt" => Unit::None,
        _ => unit,
    };
    let want = |k: usize| -> Result<(), Diag> {
        if n.len() == k {
            Ok(())
        } else {
            Err(Diag::new(span, format!("`{name}` takes {k} arguments, given {}", n.len())))
        }
    };
    Ok(Value::Num(
        match name {
        "lerp" => {
            want(3)?;
            n[0] + (n[1] - n[0]) * n[2]
        }
        "clamp" => {
            want(3)?;
            n[0].clamp(n[1].min(n[2]), n[2].max(n[1]))
        }
        "min" => {
            want(2)?;
            n[0].min(n[1])
        }
        "max" => {
            want(2)?;
            n[0].max(n[1])
        }
        "abs" => {
            want(1)?;
            n[0].abs()
        }
        "floor" => {
            want(1)?;
            n[0].floor()
        }
        "round" => {
            want(1)?;
            n[0].round()
        }
        "sqrt" => {
            want(1)?;
            n[0].sqrt()
        }
        _ => unreachable!("checked against FUNCTIONS"),
        },
        unit,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_expr;

    fn ev(src: &str) -> Value {
        let e = parse_expr(src).unwrap();
        let m = Model::default();
        let env = Env::new(Inputs::at(&m, 0.0));
        eval(&e, &env).unwrap_or_else(|d| panic!("{}", d.render("t", src)))
    }

    fn err(src: &str) -> Diag {
        let e = parse_expr(src).unwrap();
        let m = Model::default();
        let env = Env::new(Inputs::at(&m, 0.0));
        eval(&e, &env).unwrap_err()
    }

    #[test]
    fn arithmetic_keeps_a_unit_if_either_side_had_one() {
        // `size * 1.28` has to stay pixels; `(i + 1) / 4` has to stay a plain
        // number, since it is a multiplier on an emitter's drive.
        assert!(matches!(ev("100px * 1.28"), Value::Num(v, Unit::Px) if (v - 128.0).abs() < 1e-4));
        assert!(matches!(ev("(1 + 1) / 4"), Value::Num(v, Unit::None) if v == 0.5));
    }

    #[test]
    fn arithmetic_refuses_what_the_check_pass_warns_about() {
        assert!(err("10px + 5deg").message.contains("not the same quantity"));
        assert!(err("2px * 3px").message.contains("not a quantity"));
        assert!(matches!(ev("10px + 5px"), Value::Num(v, Unit::Px) if v == 15.0));
        // A bare number is not a length either: the sum the check pass
        // warns about is not then drawn as fifteen pixels.
        assert_eq!(err("10px + 5").message, "a length and a bare number are not the same quantity");
        assert_eq!(err("5 - 10px").message, "a bare number and a length are not the same quantity");
        assert!(matches!(ev("10px * 2"), Value::Num(v, Unit::Px) if v == 20.0));
    }

    #[test]
    fn equality_is_between_one_quantity() {
        assert_eq!(err("10px == 10").message, "a length and a bare number are not the same quantity");
        assert_eq!(err("10px != 10deg").message, "a length and an angle are not the same quantity");
        assert!(err("[1px, 2px] == [1px, 2]").message.contains("a length and a bare number"));
        assert!(matches!(ev("0.5s == 500ms"), Value::Bool(true)));
        assert!(matches!(ev("4px != 5px"), Value::Bool(true)));
        assert!(matches!(ev("\"a\" == 1"), Value::Bool(false)));
    }

    #[test]
    fn an_ordering_is_between_one_quantity() {
        assert_eq!(err("10px .< 5deg").message, "a length and an angle are not the same quantity");
        assert_eq!(err("10px >= 5").message, "a length and a bare number are not the same quantity");
        assert!(matches!(ev("1rad .> 30deg"), Value::Bool(true)));
        assert!(matches!(ev("4px <= 5px"), Value::Bool(true)));
    }

    #[test]
    fn a_function_compares_one_quantity_as_an_operator_does() {
        assert_eq!(err("min(10px, 5deg)").message, "`min`'s arguments are a length and an angle, which are not the same quantity");
        assert_eq!(err("max(4px, 1)").message, "`max`'s arguments are a length and a bare number, which are not the same quantity");
        assert!(err("clamp(3px, 0px, 1rad)").message.contains("a length and an angle"));
        assert!(err("lerp(0, 8px, 0.5)").message.contains("a bare number and a length"));
        assert_eq!(err("lerp(0px, 8px, 2px)").message, "`lerp`'s fraction is a bare number, and this is a length");
        assert!(matches!(ev("min(90deg, 1rad)"), Value::Num(v, Unit::Deg) if (v - 57.29578).abs() < 1e-3));
        assert!(matches!(ev("lerp(0px, 8px, 0.5)"), Value::Num(v, Unit::Px) if v == 4.0));
        assert!(matches!(ev("clamp(2, 0, 1)"), Value::Num(v, Unit::None) if v == 1.0));
    }

    #[test]
    fn degrees_and_radians_are_one_quantity() {
        let pi = std::f32::consts::PI;
        // The result is in the left side's unit, the right converted to it.
        assert!(matches!(ev("180deg - 1rad"), Value::Num(v, Unit::Deg) if (v - (180.0 - 1f32.to_degrees())).abs() < 1e-3));
        assert!(matches!(ev("1rad + 90deg"), Value::Num(v, Unit::Rad) if (v - (1.0 + pi / 2.0)).abs() < 1e-6));
        assert!(matches!(ev("90deg / 1rad"), Value::Num(v, Unit::None) if (v - pi / 2.0).abs() < 1e-5));
        assert!(matches!(ev("1rad .< 30deg"), Value::Bool(false)));
        assert!(matches!(ev("1s - 250ms"), Value::Num(v, Unit::S) if v == 0.75));
        assert!(matches!(ev("max(90deg, 2rad)"), Value::Num(v, Unit::Deg) if (v - 2f32.to_degrees()).abs() < 1e-3));
    }

    #[test]
    fn sin_says_what_it_was_given() {
        let d = err("sin(1)");
        assert_eq!(d.message, "`sin`'s argument is an angle, and this is a bare number");
        assert_eq!(d.span(), crate::diag::Span::new(4, 5));
    }

    #[test]
    fn fixed_and_signed_keep_a_readout_the_same_width() {
        let s = |src: &str| match ev(src) {
            Value::Str(s) => s.as_str().to_string(),
            other => panic!("{src} is {other:?}"),
        };
        assert_eq!(s("fixed(12, 1)"), "12.0");
        assert_eq!(s("fixed(2.345, 2)"), "2.35");
        assert_eq!(s("fixed(-3.7, 0)"), "-4");
        assert_eq!(s("signed(12.34, 1, 6)"), "+012.3");
        assert_eq!(s("signed(-5, 1, 6)"), "-005.0");
        assert_eq!(s("signed(0, 1)"), "+0.0");
        // A unit is not written: the caller says what it is.
        assert_eq!(s("fixed(3db, 1)"), "3.0");
        assert!(err("fixed(1, 1.5)").message.contains("a count of places is a whole number"));
        assert!(err("signed(1)").message.contains("takes a number, a count of places"));
    }

    #[test]
    fn a_bare_name_survives_for_the_property_to_interpret() {
        assert!(matches!(ev("dome"), Value::Name(n) if &*n == "dome"));
        assert!(matches!(ev("bevel(2px)"), Value::Call(n, _) if &*n == "bevel"));
    }

    #[test]
    fn interpolation_reads_as_a_legend_would() {
        let Value::Str(s) = ev(r#""{5.0} ms and {0.5}""#) else { panic!() };
        assert_eq!(s.as_str(), "5 ms and 0.5");
    }

    #[test]
    fn a_missing_model_slot_names_the_slot_and_points_at_it() {
        let mut m = Model::default();
        m.store("attack", Value::num(0.1));
        let src = "model.attak";
        let e = parse_expr(src).unwrap();
        let env = Env::new(Inputs::at(&m, 0.0));
        let d = eval(&e, &env).unwrap_err();
        assert!(d.message.contains("no model slot named `attak`"), "{}", d.message);
        assert!(d.helps.iter().any(|h| h.contains("attack")), "{:?}", d.helps);
    }

    #[test]
    fn the_clock_is_in_scope_everywhere() {
        let m = Model::default();
        let env = Env::new(Inputs::at(&m, 2.0));
        let e = parse_expr("t * 3").unwrap();
        assert_eq!(eval(&e, &env).unwrap().as_num(), Some(6.0));
    }

    #[test]
    fn conditionals_choose_without_evaluating_the_other_side() {
        // The other arm would fail if it were evaluated, which is the point.
        assert_eq!(ev("if true { 1 } else { nope.field }").as_num(), Some(1.0));
        assert!(matches!(ev("false and nope.field"), Value::Bool(false)));
    }

    #[test]
    fn a_shadowed_binding_wins() {
        let m = Model::default();
        let mut env = Env::new(Inputs::at(&m, 0.0));
        env.push("x", Value::num(1.0));
        env.push("x", Value::num(2.0));
        let e = parse_expr("x").unwrap();
        assert_eq!(eval(&e, &env).unwrap().as_num(), Some(2.0));
        let mark = env.mark();
        env.push("x", Value::num(3.0));
        env.truncate(mark);
        assert_eq!(eval(&e, &env).unwrap().as_num(), Some(2.0));
    }
}
