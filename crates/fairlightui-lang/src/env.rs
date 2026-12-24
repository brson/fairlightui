//! Scopes, the model, and expression evaluation.

use std::cell::{Cell, RefCell};
use rmx::rustc_hash::FxHashMap;
use std::rc::Rc;
use std::sync::Arc;

use fairlightui_core::color::Color;
use fairlightui_core::geom::Size;
use fairlightui_core::material::MaterialTable;
use fairlightui_core::node::{Edges, Id, Key};
use fairlightui_core::source::Derived;
use fairlightui_core::ui::Scheme;
use fairlightui_core::texture::SEED_MASK;
use fairlightui_core::text::Str;

use crate::ast::{Expr, ExprKind};
use crate::check::{Ty, conforms};
use crate::diag::{Diag, Span};
use crate::schema::Want;
use crate::unit::Unit;
use crate::value::{FinishLits, Lit, Value, format_num};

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
    /// The type each slot holds, as written on it, which every write is held
    /// to.
    types: Vec<(String, Ty)>,
    /// Whether a write of the wrong type panics, as it does for a document
    /// loaded strictly, or is said and stored, as it is for one loaded to be
    /// edited: there an edit to a slot's type can make a host that was right
    /// wrong, and a save must not crash it.
    strict: bool,
    /// What was said of writes the document does not take, each once, and
    /// what of it the document has not yet handed over.
    mistakes: RefCell<(Vec<String>, Vec<String>)>,
    /// How many writes have changed what a slot holds; see
    /// [`Model::version`].
    version: u64,
}

impl Model {
    pub fn new() -> Self {
        Model::default()
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.index.get(name).map(|&i| &self.slots[i].1)
    }

    /// Write slot `name` if the model has it, counting the write if it
    /// changes what the slot holds, and say whether it had it.
    fn put(&mut self, name: &str, v: Value) -> bool {
        let Some(&i) = self.index.get(name) else { return false };
        let slot = &mut self.slots[i].1;
        if !slot.equals(&v) {
            self.version += 1;
        }
        *slot = v;
        true
    }

    /// How many writes have changed what a slot holds, by anyone: the host,
    /// a controller, a control's binding. Equal at two times, the model was
    /// the same at both, which is what a host keeping the scene it built
    /// compares.
    pub fn version(&self) -> u64 {
        self.version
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
        if !self.put(name, v) {
            let names: Vec<&str> = self.names().collect();
            self.mistake(format!("the model has no slot `{name}`; it has {}", names.join(", ")), DROPPED);
        }
    }

    /// Write a slot, adding it if the model does not have it yet: a
    /// document's own declarations, and an instance's slot on its first
    /// write.
    pub(crate) fn store(&mut self, name: &str, v: Value) {
        if !self.put(name, v.clone()) {
            self.index.insert(name.to_string(), self.slots.len());
            self.slots.push((name.to_string(), v));
            self.version += 1;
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
            if fits {
                self.put(k, v.clone());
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

/// How the names of a scope were made, beside them: each `None` where
/// nothing explained it, and padded only as far as anything was, so a scope
/// that explains nothing keeps nothing.
#[derive(Clone, Default)]
struct Explained {
    locals: Vec<Option<Arc<Derived>>>,
    file: Rc<Vec<Option<Arc<Derived>>>>,
    theme: Rc<Vec<Option<Arc<Derived>>>>,
    shared: Rc<Vec<Option<Arc<Derived>>>>,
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
        self.position(name).map(|i| &self.names[i].1)
    }

    #[inline]
    fn position(&self, name: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(name).copied(),
            None => self.names.iter().rposition(|(k, _)| k == name),
        }
    }
}

/// Where a value repaired while evaluating is said: in a pass's warnings,
/// against the module whose code is running.
#[derive(Clone, Copy)]
pub struct Repairs<'a> {
    pub current: &'a Cell<usize>,
    pub warnings: &'a RefCell<Vec<(usize, Diag)>>,
}

/// What each expression evaluated in a scope came to, for as long as
/// something asks the same of one expression and its parts again and
/// again; a scope copied remembers nothing.
#[derive(Default)]
struct Remembered {
    on: Cell<bool>,
    values: RefCell<rmx::rustc_hash::FxHashMap<*const Expr, Result<Value, Diag>>>,
}

impl Clone for Remembered {
    fn clone(&self) -> Self {
        Remembered::default()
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
    /// How each name was made, where a pass explains its values.
    explained: Explained,
    /// The document's materials, which say what a material's name is.
    /// Static, so reading one is not a read a pass writes down.
    materials: Option<Rc<MaterialTable>>,
    /// Set when anything evaluated here read `t`, shared with every instance
    /// scope made from this one, so a host can tell a frame that moves with
    /// the clock from one that will look the same until something changes.
    clock_read: Rc<Cell<bool>>,
    /// Set when anything evaluated here read the host's window or its
    /// insets, shared as `clock_read` is, so a host can tell a frame laid out
    /// to its window from one that is the same at any size.
    host_read: Rc<Cell<bool>>,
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
    /// Where a value repaired is said; `None` where what is evaluated was
    /// said already, as by a frame, and is evaluated again to be explained.
    repairs: Option<Repairs<'a>>,
    /// What each expression came to, while [`Env::remembering`].
    remembered: Remembered,
}

/// What the elements a pass is building have read from outside themselves.
///
/// An element's subtree is a function of what it reads that was not made
/// inside it -- the names bound before it began, the prelude's palette, and
/// the frame's inputs -- and of where it is. Each element open on the build
/// is a `Frame` here. A read goes to the innermost, if it is from outside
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
    asked: rmx::rustc_hash::FxHashMap<u64, u32>,
    /// The scopes of the callers whose bodies are this element's
    /// `children`, nearest first, and how much of each was bound when it
    /// began: an instance holds its caller's scope, so an element can ask
    /// again what it read there.
    callers: Vec<Caller>,
    opaque: bool,
}

/// A caller's scope an element can reach through the instance it is in.
struct Caller {
    scope: u64,
    bound: usize,
    file: Rc<File>,
}

/// Which scope a name was read in, as the element it is an input of asks
/// it again: its own, `Some(0)`, or the scope of its `k`th caller,
/// `Some(k)`. A name no scope bound read in a scope made inside the element
/// is `None`, and so is one in a scope it cannot ask, which makes it opaque.
pub type Hop = Option<u8>;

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
    /// Its input, read where `hop` says.
    Input { hop: Hop },
    /// Of a scope from outside it that it cannot ask again.
    Foreign,
}

impl Frame {
    /// What a read made `at` is to this element.
    fn whose(&self, at: Where) -> Whose {
        let (scope, bound, file) = match at {
            Where::Input => return Whose::Input { hop: None },
            Where::Bound { scope, at, file } => (scope, Some(at), file),
            Where::Unbound { scope } => (scope, None, std::ptr::null()),
        };
        // Its own scope, or a caller's, and how much of it was bound when
        // the element began.
        let asked = std::iter::once((self.scope, self.bound, &self.file))
            .chain(self.callers.iter().map(|c| (c.scope, c.bound, &c.file)))
            .enumerate()
            .find(|(_, (s, ..))| *s == scope);
        match (asked, bound) {
            (Some((k, (_, before, its_file))), Some(at)) => {
                let bound_before = match at {
                    Some(i) => i < before,
                    None => std::ptr::eq(file, Rc::as_ptr(its_file)),
                };
                if bound_before { Whose::Input { hop: Some(k as u8) } } else { Whose::Own }
            }
            (Some((k, _)), None) => Whose::Input { hop: Some(k as u8) },
            // A scope made inside this element.
            (None, Some(_)) if scope > self.born => Whose::Own,
            (None, None) if scope > self.born => Whose::Input { hop: None },
            (None, _) => Whose::Foreign,
        }
    }

    /// Write down the read `make` makes, made `at`, unless it is this
    /// element's own or `q` is written down already.
    fn note(&mut self, q: Question<'_>, base: u64, at: Where, make: impl FnOnce(Hop) -> Rc<Read>) {
        let hop = match self.whose(at) {
            Whose::Own => return,
            Whose::Input { hop } => hop,
            // Written down all the same, for the elements around it.
            Whose::Foreign => {
                self.opaque = true;
                None
            }
        };
        let q = q.at(hop);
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
        self.reads.push(make(hop));
        self.bases.push(base);
        self.wheres.push(at);
    }
}

/// What the model holds at a place, as much as says what its elements are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Absent,
    List(usize),
    Other,
}

impl Shape {
    fn of(v: Option<&Value>) -> Shape {
        match v {
            None => Shape::Absent,
            Some(Value::List(xs)) => Shape::List(xs.len()),
            Some(_) => Shape::Other,
        }
    }
}

/// What a [`Read`] asked, without the answer.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Question<'q> {
    Scoped(&'q str, Hop),
    Unscoped(&'q str, Hop),
    Model(&'q str),
    Element(&'q str, usize),
    Shape(&'q str),
    Stored(&'q str),
    Defaulted(&'q str),
    Held(&'q str),
    Clock,
    Viewport,
    Host,
    Pointer(Id),
    Scheme,
    TextScale,
    Theme,
}

impl<'q> Question<'q> {
    /// The question as an element asks it to which the reader's scope is
    /// `hop` away: which only a name depends on.
    fn at(self, hop: Hop) -> Question<'q> {
        match self {
            Question::Scoped(n, _) => Question::Scoped(n, hop),
            Question::Unscoped(n, _) => Question::Unscoped(n, hop),
            other => other,
        }
    }

    /// A hash of the question but for which scope a name was read in.
    fn base(self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = rmx::rustc_hash::FxHasher::default();
        std::mem::discriminant(&self).hash(&mut h);
        match self {
            Question::Scoped(n, _)
            | Question::Unscoped(n, _)
            | Question::Model(n)
            | Question::Shape(n)
            | Question::Stored(n)
            | Question::Defaulted(n)
            | Question::Held(n) => n.hash(&mut h),
            Question::Element(n, i) => (n, i).hash(&mut h),
            Question::Pointer(id) => id.hash(&mut h),
            Question::Clock
            | Question::Viewport
            | Question::Host
            | Question::Scheme
            | Question::TextScale
            | Question::Theme => {}
        }
        h.finish()
    }

    /// The question's hash, from its [`Question::base`].
    fn hash(self, base: u64) -> u64 {
        match self {
            Question::Scoped(_, hop) | Question::Unscoped(_, hop) => {
                base ^ (hop.map_or(0, |k| k as u64 + 1)).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            }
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
    /// A name bound before the element began, in its own scope or a
    /// caller's, as `hop` says, and how what it is bound to was made, where
    /// that was explained: an element that says how its values were made
    /// says it of the binding too.
    Scoped { name: String, value: Value, how: Option<Arc<Derived>>, hop: Hop },
    /// A name no scope the reader saw bound: the prelude's palette's, or
    /// nothing's, and how the palette's was made, as for `Scoped`. `hop`
    /// says which scope that was, where the element can ask it, so that a
    /// name bound there since would be found.
    Unscoped { name: String, shared: Option<Value>, how: Option<Arc<Derived>>, hop: Hop },
    /// What the model holds at a place.
    Model(String, Option<Value>),
    /// Element `i` of what the model holds at a place, where that is a list
    /// that long, and the default the place reads as until it is stored, if
    /// it is an instance's own.
    Element(String, usize, Option<Value>, Option<Value>),
    /// Whether the model holds a list at a place, and how long, with the
    /// place's default as for an element.
    Shape(String, Shape, Option<Value>),
    /// Whether the model has a place.
    Stored(String, bool),
    /// What an instance's slot holds, which is its place's default, the
    /// second, until it is stored: read as the value, so that storing the
    /// default changes nothing.
    Defaulted(String, Value, Option<Value>),
    /// The type the model holds a place to.
    Held(String, Option<Ty>),
    Clock(f64),
    Viewport(Size, Edges),
    Host(Option<(Size, Edges)>),
    Pointer(Id, (bool, bool)),
    Scheme(Scheme),
    TextScale(f32),
    /// The theme, and how each of its entries was made, where that was
    /// explained.
    Theme(Rc<Vec<(String, Value)>>, Rc<Vec<Option<Arc<Derived>>>>),
}

impl Read {
    /// The same read, made where `hop` says.
    fn at(self: &Rc<Read>, hop: Hop) -> Rc<Read> {
        match &**self {
            Read::Scoped { name, value, how, hop: was } if *was != hop => {
                Rc::new(Read::Scoped { name: name.clone(), value: value.clone(), how: how.clone(), hop })
            }
            Read::Unscoped { name, shared, how, hop: was } if *was != hop => {
                Rc::new(Read::Unscoped { name: name.clone(), shared: shared.clone(), how: how.clone(), hop })
            }
            _ => self.clone(),
        }
    }

    fn question(&self) -> Question<'_> {
        match self {
            Read::Scoped { name, hop, .. } => Question::Scoped(name, *hop),
            Read::Unscoped { name, hop, .. } => Question::Unscoped(name, *hop),
            Read::Model(at, _) => Question::Model(at),
            Read::Element(at, i, ..) => Question::Element(at, *i),
            Read::Shape(at, ..) => Question::Shape(at),
            Read::Stored(at, _) => Question::Stored(at),
            Read::Defaulted(at, ..) => Question::Defaulted(at),
            Read::Held(at, _) => Question::Held(at),
            Read::Clock(_) => Question::Clock,
            Read::Viewport(..) => Question::Viewport,
            Read::Host(_) => Question::Host,
            Read::Pointer(id, _) => Question::Pointer(*id),
            Read::Scheme(_) => Question::Scheme,
            Read::TextScale(_) => Question::TextScale,
            Read::Theme(..) => Question::Theme,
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
    /// What the place it is stored in holds, whole, before anything has
    /// written it: the component's default for a slot of the instance's own,
    /// and the caller's for a slot of an instance the caller passed. A slot of
    /// the file's model is stored when the file loads, and has none.
    pub default: Option<Value>,
    pub flow: crate::ast::Flow,
    /// The type it holds, written or worked out, which a controller's writes
    /// are held to.
    pub ty: Option<Ty>,
    /// The type of the place it is stored in, whole: the caller's slot's,
    /// when the caller passed one, which the component's may be wider than.
    ///
    /// A component reading an `in` slot may take less than its caller holds,
    /// which the checker allows. A write the place does not take is still a
    /// mistake, which this catches.
    pub held: Option<Ty>,
}

impl Slot {
    /// What the slot holds in `model`.
    pub fn read<'v>(&'v self, model: &'v Model) -> &'v Value {
        self.read_from(model.get(&self.stored))
    }

    /// What the slot holds, given what the model holds where it is stored.
    fn read_from<'v>(&'v self, stored: Option<&'v Value>) -> &'v Value {
        let v = stored.or(self.default.as_ref()).expect("a slot of the file's model is stored when it loads");
        let Some(i) = self.index else { return v };
        match v {
            Value::List(xs) => xs.get(i).unwrap_or_else(|| {
                panic!("element {i} of `{}` is past its end, {}, though `{}` is bound to it", self.stored, xs.len(), self.name)
            }),
            other => panic!("`{}` holds {}, though `{}` is bound to its element {i}", self.stored, other.described(), self.name),
        }
    }

    /// The type of the place it writes: the slot's, or its element's.
    pub(crate) fn place_ty(&self) -> Option<&Ty> {
        match (&self.held, self.index) {
            (Some(t), None) => Some(t),
            (Some(Ty::List(t)), Some(_)) => Some(&**t),
            _ => None,
        }
    }

    /// Write the slot in `model`: the whole stored slot, or its element.
    ///
    /// A value the place it is stored in does not hold is a mistake, said or
    /// panicked on as `Model::set` does, and stored anyway.
    pub fn write(&self, model: &mut Model, v: Value) {
        let held = self.place_ty();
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
    /// How much larger than written the reader wants text: what
    /// `text_scale` reads. One unless the host says otherwise; see
    /// [`Env::text_scale`].
    pub text_scale: f32,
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
        Inputs { model, t, scheme: Scheme::default(), text_scale: 1.0, host: None, hover: None, pressed: &[] }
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
            explained: Explained::default(),
            materials: None,
            clock_read: Rc::default(),
            host_read: Rc::default(),
            window: Size::new(f32::NAN, f32::NAN),
            inset: Edges::ZERO,
            window_read: Rc::default(),
            path: Path::default(),
            trace: None,
            scope: 0,
            repairs: None,
            remembered: Remembered::default(),
        }
    }

    /// This scope, saying each value it repairs in `repairs`.
    /// Run `f`, every expression evaluated here in it evaluated once: an
    /// expression binds nothing, so in one scope it comes to one thing.
    ///
    /// For what evaluates an expression and then each of its parts, as an
    /// explanation does, which is otherwise as many evaluations of a part
    /// as there are expressions around it.
    pub fn remembering<R>(&self, f: impl FnOnce() -> R) -> R {
        if self.remembered.on.get() {
            return f();
        }
        self.remembered.on.set(true);
        let r = f();
        self.remembered.on.set(false);
        self.remembered.values.borrow_mut().clear();
        r
    }

    pub fn repairing(self, repairs: Repairs<'a>) -> Self {
        Env { repairs: Some(repairs), ..self }
    }

    /// Say that a value was repaired rather than refused, and what it was
    /// drawn as instead.
    fn repaired(&self, d: Diag, instead: &str) {
        if let Some(r) = self.repairs {
            r.warnings.borrow_mut().push((r.current.get(), d.lowered().note(instead)));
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
        let mut frame = match trace.spare.borrow_mut().pop() {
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
                callers: Vec::new(),
                opaque: false,
            },
        };
        let mut at = self;
        while let Some((_, caller)) = &at.instance.children {
            frame.callers.push(Caller { scope: caller.scope, bound: caller.locals.len(), file: caller.file.clone() });
            at = caller;
        }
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
                around.note(r.question(), base, at, |hop| r.at(hop));
            }
        }
        let closed = Closed { reads: f.reads.drain(..).collect(), opaque: f.opaque };
        f.bases.clear();
        f.wheres.clear();
        f.asked.clear();
        f.callers.clear();
        f.opaque = false;
        trace.spare.borrow_mut().push(f);
        Some(closed)
    }

    /// Whether this pass is tracing.
    pub fn tracing(&self) -> bool {
        self.trace.is_some()
    }

    /// Whether an element is open on the build, which one built now is
    /// inside.
    pub fn inside_element(&self) -> bool {
        self.trace.is_some_and(|t| !t.open.borrow().is_empty())
    }

    /// The scope of this one's `k`th caller, whose body its instance's
    /// `children` are: itself, for 0.
    fn caller(&self, k: u8) -> Option<&Env<'a>> {
        match k {
            0 => Some(self),
            _ => self.instance.children.as_ref()?.1.caller(k - 1),
        }
    }

    /// Whether every question in `reads` has the same answer here, which is
    /// where the element that asked them begins this time.
    pub fn still(&self, reads: &[Rc<Read>]) -> bool {
        reads.iter().all(|r| match &**r {
            Read::Scoped { name, value, how, hop } => hop
                .and_then(|k| self.caller(k))
                .is_some_and(|e| e.find_scoped(name) == Some(value) && e.explained_scoped(name) == *how),
            Read::Unscoped { name, shared, how, hop } => {
                hop.is_none_or(|k| self.caller(k).is_some_and(|e| e.find_scoped(name).is_none()))
                    && self.find_shared(name) == shared.as_ref()
                    && self.explained_shared(name) == *how
            }
            Read::Model(at, v) => self.inputs.model.get(at) == v.as_ref(),
            Read::Element(at, i, v, default) => {
                self.inputs.model.get(at).or(default.as_ref()).and_then(|x| x.index(*i)) == *v
            }
            Read::Shape(at, shape, default) => Shape::of(self.inputs.model.get(at).or(default.as_ref())) == *shape,
            Read::Stored(at, there) => self.inputs.model.get(at).is_some() == *there,
            Read::Defaulted(at, v, default) => self.inputs.model.get(at).or(default.as_ref()) == Some(v),
            Read::Held(at, t) => self.inputs.model.held(at) == t.as_ref(),
            Read::Clock(t) => self.inputs.t.to_bits() == t.to_bits(),
            Read::Viewport(w, i) => (self.window, self.inset) == (*w, *i),
            Read::Host(h) => self.inputs.host == *h,
            Read::Pointer(id, at) => (self.inputs.hover == Some(*id), self.inputs.pressed.contains(id)) == *at,
            Read::Scheme(s) => self.inputs.scheme == *s,
            Read::TextScale(k) => self.inputs.text_scale.to_bits() == k.to_bits(),
            Read::Theme(t, how) => {
                (Rc::ptr_eq(t, &self.theme) || **t == *self.theme)
                    && (Rc::ptr_eq(how, &self.explained.theme) || **how == *self.explained.theme)
            }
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
                Read::Scoped { .. } => unreachable!("a scope of its own binds nothing before it begins"),
                _ => Where::Input,
            };
            f.note(r.question(), r.question().base(), at, |hop| r.at(hop));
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
                Read::Scoped { name, hop: Some(k), .. } | Read::Unscoped { name, hop: Some(k), .. } => {
                    let _ = self.caller(*k).expect("asked there to keep it").lookup(name);
                }
                Read::Scoped { hop: None, .. } => unreachable!("an element that read where it cannot ask is not kept"),
                // Read in a scope inside the kept element, and so inside
                // every element around it.
                Read::Unscoped { hop: None, .. } => {
                    let Some(trace) = self.trace else { return };
                    if let Some(f) = trace.open.borrow_mut().last_mut() {
                        f.note(r.question(), r.question().base(), Where::Unbound { scope: u64::MAX }, |hop| r.at(hop));
                    }
                }
                Read::Model(at, _) => {
                    let _ = self.model_slot(at);
                }
                Read::Element(at, i, _, default) => {
                    let _ = self.model_element(at, *i, default.as_ref());
                }
                Read::Shape(at, _, default) => {
                    let _ = self.model_shape(at, default.as_ref());
                }
                Read::Stored(at, _) => {
                    let _ = self.has_stored(at);
                }
                Read::Defaulted(at, _, default) => {
                    let _ = self.defaulted(at, default.as_ref());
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
                Read::TextScale(_) => {
                    let _ = self.text_scale();
                }
                Read::Theme(..) => {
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
            let q = Question::Scoped(name, None);
            let how = match at {
                Where::Bound { at: Some(i), .. } => self.explained.locals.get(i).cloned().flatten(),
                _ => self.file.position(name).and_then(|i| self.explained.file.get(i).cloned().flatten()),
            };
            f.note(q, q.base(), at, |hop| Rc::new(Read::Scoped { name: name.to_string(), value: v.clone(), how: how.clone(), hop }));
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
            let q = Question::Unscoped(name, None);
            f.note(q, q.base(), Where::Unbound { scope: self.scope }, |hop| {
                Rc::new(Read::Unscoped { name: name.to_string(), shared: shared.cloned(), how: self.explained_shared(name), hop })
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
            explained: Explained {
                theme: self.explained.theme.clone(),
                shared: self.explained.shared.clone(),
                ..Explained::default()
            },
            materials: self.materials.clone(),
            clock_read: self.clock_read.clone(),
            host_read: self.host_read.clone(),
            window: self.window,
            inset: self.inset,
            window_read: self.window_read.clone(),
            path: self.path,
            trace: self.trace,
            scope: self.trace.map_or(0, |t| t.fresh()),
            repairs: self.repairs,
            remembered: Remembered::default(),
        }
    }

    /// The type the model holds the slot stored as `stored` to, if it has
    /// one.
    pub fn held(&self, stored: &str) -> Option<Ty> {
        let held = self.inputs.model.held(stored).cloned();
        self.read_everywhere(Question::Held(stored), || Read::Held(stored.to_string(), held.clone()));
        held
    }

    fn has_stored(&self, at: &str) -> bool {
        let there = self.inputs.model.get(at).is_some();
        self.read_everywhere(Question::Stored(at), || Read::Stored(at.to_string(), there));
        there
    }

    /// Element `i` of what the model holds at `at`, if it holds a list that
    /// long, read as that element alone.
    fn model_element(&self, at: &str, i: usize, default: Option<&Value>) -> Option<Value> {
        let v = self.inputs.model.get(at).or(default).and_then(|x| x.index(i));
        self.read_everywhere(Question::Element(at, i), || Read::Element(at.to_string(), i, v.clone(), default.cloned()));
        v
    }

    /// Whether the model holds a list at `at`, and how long.
    fn model_shape(&self, at: &str, default: Option<&Value>) -> Shape {
        let shape = Shape::of(self.inputs.model.get(at).or(default));
        self.read_everywhere(Question::Shape(at), || Read::Shape(at.to_string(), shape, default.cloned()));
        shape
    }

    /// What the model holds at `stored`, read as an input.
    fn model_slot(&self, stored: &str) -> Option<&'a Value> {
        let v = self.inputs.model.get(stored);
        self.read_everywhere(Question::Model(stored), || Read::Model(stored.to_string(), v.cloned()));
        v
    }

    /// What the model holds at `at`, or `default` where it holds nothing yet.
    fn defaulted<'d>(&self, at: &str, default: Option<&'d Value>) -> &'d Value
    where
        'a: 'd,
    {
        let v = self.inputs.model.get(at).or(default).expect("a slot of the file's model is stored when it loads");
        self.read_everywhere(Question::Defaulted(at), || Read::Defaulted(at.to_string(), v.clone(), default.cloned()));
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

    /// Whether anything evaluated in this scope, or one made from it, read
    /// the host's window or its insets.
    pub fn reads_host(&self) -> bool {
        self.host_read.get()
    }

    pub fn scheme(&self) -> Scheme {
        self.read_everywhere(Question::Scheme, || Read::Scheme(self.inputs.scheme));
        self.inputs.scheme
    }

    /// How much larger than written the reader wants text, as the host
    /// says: the system's text size setting, or the user's choice.
    ///
    /// A bare number, which a document multiplies into what should follow
    /// it -- its type sizes, and the heights of the boxes that hold one line
    /// of type -- and into nothing else: `7px * text_scale`.
    pub fn text_scale(&self) -> f32 {
        self.read_everywhere(Question::TextScale, || Read::TextScale(self.inputs.text_scale));
        self.inputs.text_scale
    }

    /// The host's window and its insets, if it has one, which marks the
    /// frame as laid out to them.
    pub fn host(&self) -> Option<(Size, Edges)> {
        self.host_read.set(true);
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
        self.read_everywhere(Question::Theme, || Read::Theme(self.theme.clone(), self.explained.theme.clone()));
        &self.theme
    }

    pub fn set_theme(&mut self, theme: Rc<Vec<(String, Value)>>) {
        self.theme = theme;
    }

    pub fn set_materials(&mut self, materials: Rc<MaterialTable>) {
        self.materials = Some(materials);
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
        self.explained.file = Rc::new(std::mem::take(&mut self.explained.locals));
    }

    pub fn push(&mut self, name: &str, v: Value) {
        self.locals.push((name.to_string(), v));
    }

    /// Bind `name` to `v`, made as `how` says.
    pub fn push_explained(&mut self, name: &str, v: Value, how: Option<Arc<Derived>>) {
        if how.is_some() {
            self.explained.locals.resize(self.locals.len(), None);
            self.explained.locals.push(how);
        }
        self.push(name, v);
    }

    /// How what `name` is bound to here was made, where that was explained;
    /// found as [`Env::get`] finds the value, and read as nothing.
    pub fn explained(&self, name: &str) -> Option<Arc<Derived>> {
        if let Some(at) = self.locals.iter().rposition(|(k, _)| k == name) {
            return self.explained.locals.get(at).cloned().flatten();
        }
        if let Some(at) = self.file.position(name) {
            return self.explained.file.get(at).cloned().flatten();
        }
        let at = self.shared.iter().rposition(|(k, _)| k == name)?;
        self.explained.shared.get(at).cloned().flatten()
    }

    /// How what `name` is bound to by this scope's file or its blocks was
    /// made, where that was explained, read as nothing.
    fn explained_scoped(&self, name: &str) -> Option<Arc<Derived>> {
        if let Some(at) = self.locals.iter().rposition(|(k, _)| k == name) {
            return self.explained.locals.get(at).cloned().flatten();
        }
        self.explained.file.get(self.file.position(name)?).cloned().flatten()
    }

    /// How what `name` is in the prelude's palette was made, where that was
    /// explained, read as nothing.
    fn explained_shared(&self, name: &str) -> Option<Arc<Derived>> {
        let at = self.shared.iter().rposition(|(k, _)| k == name)?;
        self.explained.shared.get(at).cloned().flatten()
    }

    /// How the theme's entry `name` was made, where that was explained.
    pub fn explained_theme(&self, name: &str) -> Option<Arc<Derived>> {
        let at = self.theme.iter().position(|(k, _)| k == name)?;
        self.explained.theme.get(at).cloned().flatten()
    }

    /// How each entry of the theme was made, beside [`Env::set_theme`].
    pub fn set_theme_explained(&mut self, how: Rc<Vec<Option<Arc<Derived>>>>) {
        self.explained.theme = how;
    }

    /// How each entry of the prelude's palette was made, beside
    /// [`Env::set_shared`].
    pub fn set_shared_explained(&mut self, how: Rc<Vec<Option<Arc<Derived>>>>) {
        self.explained.shared = how;
    }

    /// Whether what is being built is turned on: false inside an element or
    /// an instance given `enabled = false`, and true anywhere else.
    ///
    /// Kept as a binding a document cannot name, so a prop or `let` called
    /// `enabled` does not shadow it, and read as one, so an element built
    /// inside a turned-off one is rebuilt when that changes.
    pub fn enabled(&self) -> bool {
        match self.lookup(ENABLED) {
            None => true,
            Some(Value::Bool(on)) => on,
            Some(v) => unreachable!("`enabled` is kept as a bool, not {v:?}"),
        }
    }

    /// Turn what is built from here on, until the next `truncate`, on or
    /// off, made as `how` says, where that was explained.
    pub fn set_enabled(&mut self, on: bool, how: Option<Arc<Derived>>) {
        self.push_explained(ENABLED, Value::Bool(on), how);
    }

    /// Whether something around what is being built said whether it is
    /// turned on, on or off.
    pub fn enabled_said(&self) -> bool {
        self.lookup(ENABLED).is_some()
    }

    /// How whether what is being built is turned on was made, where
    /// something turned it on or off and that was explained.
    pub fn enabled_explained(&self) -> Option<Arc<Derived>> {
        self.explained(ENABLED)
    }

    pub fn mark(&self) -> usize {
        self.locals.len()
    }

    /// Drop everything bound since `mark`, which is how a block scope ends.
    pub fn truncate(&mut self, mark: usize) {
        self.locals.truncate(mark);
        self.explained.locals.truncate(mark);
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

    /// Whether `name` is bound to anything here, read as nothing.
    pub fn binds(&self, name: &str) -> bool {
        self.find_scoped(name).is_some() || self.find_shared(name).is_some()
    }

    /// What `name` is in the prelude's palette, read as nothing.
    fn find_shared(&self, name: &str) -> Option<&Value> {
        self.shared.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    /// Every name that reaches a material here, innermost first, read as
    /// nothing: what a `material` written here could be written as.
    pub fn materials_named(&self) -> Vec<Arc<str>> {
        let names = self.locals.iter().rev().chain(self.file.names.iter().rev()).chain(self.shared.iter().rev());
        let mut seen: Vec<&str> = Vec::new();
        let mut out = Vec::new();
        for (name, v) in names {
            if seen.contains(&name.as_str()) {
                continue;
            }
            seen.push(name);
            if matches!(v, Value::Material(_)) {
                out.push(Arc::from(name.as_str()));
            }
        }
        out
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
            None => self.has_stored(name).then(|| (name.to_string(), None)),
            Some(slots) => slots.iter().find(|s| s.name == name).map(|s| (s.stored.clone(), s.index)),
        }
    }

    /// The type a model slot holds, by the name this scope knows it by: what
    /// the model declares, or what the component that has it says.
    pub(crate) fn slot_ty(&self, name: &str) -> Option<&Ty> {
        match &self.instance.slots {
            None => self.inputs.model.held(name),
            Some(slots) => slots.iter().find(|s| s.name == name)?.ty.as_ref(),
        }
    }

    /// What a model slot holds, by the name this scope knows it by.
    pub fn slot(&self, name: &str) -> Option<Value> {
        match &self.instance.slots {
            None => self.model_slot(name).cloned(),
            Some(slots) => {
                let s = slots.iter().find(|s| s.name == name)?;
                // A slot passed one element of a list reads that element.
                if let Some(i) = s.index
                    && let Some(v) = self.model_element(&s.stored, i, None)
                {
                    return Some(v);
                }
                match s.index {
                    None => Some(self.defaulted(&s.stored, s.default.as_ref()).clone()),
                    Some(_) => Some(s.read_from(self.model_slot(&s.stored)).clone()),
                }
            }
        }
    }

    /// Element `i` of the list a model slot holds, by the name this scope
    /// knows it by, read as that element alone: `None` where the slot does
    /// not hold a list that long, which reading it whole says how.
    ///
    /// An instance's slot not stored yet holds its default.
    pub fn slot_element(&self, name: &str, i: usize) -> Option<Value> {
        let (at, default) = match &self.instance.slots {
            None => (name, None),
            Some(slots) => match slots.iter().find(|s| s.name == name)? {
                s if s.index.is_none() => (s.stored.as_str(), s.default.as_ref()),
                // One element of a list already.
                _ => return None,
            },
        };
        self.model_element(at, i, default)
    }

    /// How many elements the list a model slot holds has, by the name this
    /// scope knows it by: `None` where it does not hold a list, which
    /// reading it whole says how.
    pub fn slot_len(&self, name: &str) -> Option<usize> {
        let (at, default) = match &self.instance.slots {
            None => (name, None),
            Some(slots) => match slots.iter().find(|s| s.name == name)? {
                s if s.index.is_none() => (s.stored.as_str(), s.default.as_ref()),
                _ => return None,
            },
        };
        match self.model_shape(at, default) {
            Shape::List(n) => Some(n),
            Shape::Absent | Shape::Other => None,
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

/// The name [`Env::enabled`] is kept under, which no document can write.
const ENABLED: &str = "\0enabled";

/// The closed set of functions a document may call.
pub const FUNCTIONS: &[&str] = &[
    "lerp", "clamp", "min", "max", "abs", "floor", "round", "sin", "cos", "sqrt", "fill", "fixed",
    "signed", "oklch", "linear_rgb", "mix", "lighten", "darken", "saturate", "desaturate", "metal",
];

/// One argument of a colour function.
pub struct ColourArg {
    pub want: Want,
    /// What it is called, in what is said of it.
    pub what: &'static str,
    /// Whether it is a fraction, from 0 to 1: a lightness, how much of a
    /// mix, how far to lighten, past which is white, or how far to saturate,
    /// past which is more than any display shows.
    pub fraction: bool,
}

const fn arg(want: Want, what: &'static str, fraction: bool) -> ColourArg {
    ColourArg { want, what, fraction }
}

/// The functions that make a colour, and the arguments each takes.
pub fn colour_function(name: &str) -> Option<&'static [ColourArg]> {
    const OKLCH: &[ColourArg] = &[arg(Want::Ratio, "lightness", true), arg(Want::Ratio, "chroma", false), arg(Want::Angle, "hue", false)];
    const LINEAR_RGB: &[ColourArg] = &[arg(Want::Ratio, "red", false), arg(Want::Ratio, "green", false), arg(Want::Ratio, "blue", false)];
    const MIX: &[ColourArg] =
        &[arg(Want::Colour, "first colour", false), arg(Want::Colour, "second colour", false), arg(Want::Ratio, "fraction", true)];
    const SHIFT: &[ColourArg] = &[arg(Want::Colour, "colour", false), arg(Want::Ratio, "amount", true)];
    const METAL: &[ColourArg] = &[arg(Want::Colour, "colour", false)];
    match name {
        "oklch" => Some(OKLCH),
        "linear_rgb" => Some(LINEAR_RGB),
        "mix" => Some(MIX),
        "lighten" | "darken" | "saturate" | "desaturate" => Some(SHIFT),
        "metal" => Some(METAL),
        _ => None,
    }
}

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
        ExprKind::Int(n) => Ok(Value::Int(*n)),
        ExprKind::Bool(b) => Ok(Value::Bool(*b)),
        ExprKind::Hex(v) => Ok(Value::Colour(Color::hex(*v), Some(Lit::at(env.instance.module, e.span)))),
        ExprKind::Str { parts, holes } if holes.is_empty() => Ok(Value::Str(Str::Shared(parts[0].clone()))),
        _ if env.remembered.on.get() => remembered(e, env),
        _ => compound(e, env),
    }
}

#[inline(never)]
fn remembered(e: &Expr, env: &Env<'_>) -> Result<Value, Diag> {
    if let Some(v) = env.remembered.values.borrow().get(&(e as *const Expr)) {
        return v.clone();
    }
    let v = compound(e, env);
    env.remembered.values.borrow_mut().insert(e, v.clone());
    v
}

#[inline(never)]
fn compound(e: &Expr, env: &Env<'_>) -> Result<Value, Diag> {
    match &e.kind {
        ExprKind::Num(..) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Hex(_) => unreachable!("a literal is `eval`'s"),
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
            if n == "text_scale" {
                return Ok(Value::num(env.text_scale()));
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
            if n == "enabled" {
                return Ok(Value::Bool(env.enabled()));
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
            // A material answers with the name it was defined by, which only
            // the table knows.
            if let Value::Material(m) = &b
                && name == "name"
            {
                let table = env.materials.as_ref().expect("a scope a material is bound in has the document's materials");
                return Ok(Value::Str(table.get(*m).name.clone()));
            }
            let v = b.field(name).ok_or_else(|| {
                let mut d = Diag::new(e.span, format!("no field `{name}` on {}", b.kind()));
                if let Value::Record(fs) = &b {
                    d = d.did_you_mean(name, fs.iter().map(|(k, _)| k.as_str()));
                }
                d
            })?;
            Ok(v)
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
                let v = env.slot(name.as_str()).ok_or_else(|| {
                    Diag::new(idx.span, format!("no model slot named `{name}`"))
                        .did_you_mean(name.as_str(), env.slot_names())
                })?;
                return Ok(v);
            }
            let n = element_number(&i).map_err(|m| Diag::new(idx.span, m))?;
            // An element of a slot's list is read as that element, so a
            // change to another does not reach what reads this one.
            if let ExprKind::Field(root, name) = &base.kind
                && matches!(&root.kind, ExprKind::Name(r) if r == "model")
                && env.lookup("model").is_none()
                && let Some(v) = env.slot_element(name, n)
            {
                return Ok(v);
            }
            let b = eval(base, env)?;
            if let Value::Name(_) = &b {
                return Err(Diag::new(e.span, "cannot index a name").note(crate::check::INDEXED_ID));
            }
            // The check pass's sentence: a tuple's places are its own.
            if let Value::Tuple(_) = &b {
                return Err(Diag::new(e.span, "cannot index a tuple"));
            }
            let v = b.index(n).ok_or_else(|| Diag::new(e.span, format!("index {n} is past the end of {}", b.kind())))?;
            Ok(v)
        }

        ExprKind::List(xs) => {
            let vs: Result<Vec<Value>, Diag> = xs.iter().map(|x| eval(x, env)).collect();
            Ok(Value::List(Arc::from(vs?)))
        }
        ExprKind::Tuple(xs) => {
            let vs: Result<Vec<Value>, Diag> = xs.iter().map(|x| eval(x, env)).collect();
            Ok(Value::Tuple(Arc::from(vs?)))
        }

        ExprKind::Record(fs) => {
            let mut out = Vec::with_capacity(fs.len());
            for (k, v) in fs {
                out.push((k.clone(), eval(v, env)?));
            }
            Ok(Value::Record(Arc::from(out)))
        }

        ExprKind::Unary(op, x) => {
            let v = eval(x, env)?;
            match (*op, &v) {
                ("-", Value::Num(n, u)) => Ok(Value::Num(-n, *u)),
                ("-", Value::Int(n)) => n.checked_neg().map(Value::Int).ok_or_else(|| Diag::new(e.span, overflowed("-"))),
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
            let v = eval(if taken { a } else { b }, env)?;
            Ok(v)
        }

        ExprKind::Call(name, args) if FUNCTIONS.contains(&name.as_str()) => Ok(call(name, args, e.span, env)?),
        ExprKind::Call(name, args) => call(name, args, e.span, env),
    }
}

/// What `e` makes, as a number, or the complaint that it is not one.
pub(crate) fn number(e: &Expr, env: &Env<'_>) -> Result<f32, Diag> {
    let v = eval(e, env)?;
    v.as_num().ok_or_else(|| Diag::new(e.span, format!("expected a number, found {}", v.kind())))
}

/// The angle `sin` or `cos` was given, in radians, however it was written.
///
/// A bare number is refused: an angle is in degrees, and a bare number may
/// have been meant as radians. The sentence is `check::call`'s, so the
/// two count as one complaint.
fn angle(name: &str, v: &Value, span: Span) -> Result<f32, Diag> {
    match *v {
        Value::Num(x, Unit::Deg) => Ok(x.to_radians()),
        _ => Err(Diag::new(span, format!("`{name}`'s argument is an angle, and this is {}", v.described()))
            .about(v.described())
            .help("an angle is written in degrees, `55deg`")),
    }
}

/// The most elements a `fill` makes and the most steps a `for` takes.
///
/// Numbers are `f32`, and a count of `1e30` is a whole number: unbounded, it
/// asked the allocator for more than there is, and the process stopped.
/// Thousands of controls is a large document; this is well past that.
pub const MOST: usize = 1 << 16;

/// The element an index names: a whole number from 0, or what it says.
///
/// A cast would take `-1` and `NaN` to element 0 and `1.7` to element 1,
/// which reads the wrong element rather than saying so.
pub fn element_number(i: &Value) -> Result<usize, String> {
    match i {
        Value::Int(n) => usize::try_from(*n).map_err(|_| format!("an element is numbered from 0, found {n}")),
        Value::Num(..) => Err(not_whole("an index", &i.described())),
        other => Err(format!("expected an index, found {}", other.kind())),
    }
}

/// The whole number a float holds, where it holds one an `i64` can: not
/// `NaN`, not infinite, not past 2^63.
pub fn whole_of(x: f32) -> Option<i64> {
    (x.fract() == 0.0 && x.abs() < 9.2e18).then_some(x as i64)
}

/// What arithmetic on whole numbers says when the answer is past an `i64`.
pub fn overflowed(op: &str) -> String {
    format!("`{op}` of these whole numbers is past the largest, {}", i64::MAX)
}

/// What a number says where only a whole number will do: `what` is "an
/// index" or "a count", and `this` the number's description.
pub fn not_whole(what: &str, this: &str) -> String {
    format!("{what} is a whole number, and this is {this}")
}

/// A colour function of the values `vs`, written as `args`: `oklch(l, c,
/// h)` of a lightness from 0 to 1, a chroma and a hue in degrees, `mix(a,
/// b, t)` of two colours and a fraction, `lighten(c, by)` and `darken(c,
/// by)` of a colour and how far to move its lightness, and `saturate(c, by)`
/// and `desaturate(c, by)` of one and how far to move its chroma, and
/// `metal(c)` of one made as light or dark as a metal can be. All are in
/// OKLCH and give the nearest colour the display shows: see
/// [`Color::oklch`] and [`Color::as_metal`].
///
/// `linear_rgb(r, g, b)` is the colour of those amounts of red, green and
/// blue light, linear, as the renderer has them, none below 0 and any above
/// 1, which is a light: the one spelling of every colour, which a hex
/// literal is only of those at eight bits that are no brighter than white,
/// and so what a colour a document computed is written as where it is
/// written out to be read again.
///
/// A colour given is one the display shows, no brighter than white: a light
/// is made by scaling a colour after, `lighten(c, 0.1) * 6`.
///
/// A number past where its argument goes is a colour out of range, and is
/// repaired to the nearest it can be, said in `env`: a lightness dragged
/// below 0 is black, not a colour that is not there.
fn colour_call(name: &str, vs: &[Value], args: &[Expr], span: Span, env: &Env<'_>) -> Result<Color, Diag> {
    let arity = colour_function(name).expect("a colour function").len();
    if vs.len() != arity {
        return Err(Diag::new(span, format!("`{name}` takes {arity} arguments, given {}", vs.len())));
    }
    let number = |i: usize, what: &str| -> Result<f32, Diag> {
        match vs[i].quantity() {
            Some((k, Unit::None)) => Ok(k),
            Some((_, u)) => Err(Diag::new(args[i].span, format!("`{name}`'s {what} is a bare number, and this is {}", u.quantity()))),
            None => Err(Diag::new(args[i].span, format!("expected a number, found {}", vs[i].kind()))),
        }
    };
    let within = |i: usize, what: &str, v: f32| -> Result<f32, Diag> {
        if !v.is_finite() {
            return Err(Diag::new(args[i].span, format!("`{name}`'s {what} is a finite number, found {v}")));
        }
        let to = v.clamp(0.0, 1.0);
        if to != v {
            env.repaired(Diag::new(args[i].span, format!("`{name}`'s {what} is from 0 to 1, found {v}")), &format!("drawing it as {to}"));
        }
        Ok(to)
    };
    let not_below_none = |i: usize, what: &str, v: f32| -> f32 {
        if v < 0.0 {
            env.repaired(Diag::new(args[i].span, format!("`{name}`'s {what} is not less than 0, found {v}")), "drawing it as 0");
            return 0.0;
        }
        v
    };
    // A division by nothing makes an endless one, which no chroma has.
    let finite = |i: usize, what: &str, v: f32| -> Result<f32, Diag> {
        match v.is_finite() {
            true => Ok(v),
            false => Err(Diag::new(args[i].span, format!("`{name}`'s {what} is a finite number, found {v}"))),
        }
    };
    let colour = |i: usize| -> Result<Color, Diag> {
        match &vs[i] {
            Value::Colour(c, _) if !c.is_over_white() => Ok(*c),
            Value::Colour(..) => Err(Diag::new(args[i].span, format!("`{name}` is given a light brighter than white"))
                .note("make the colour first and scale it into a light after: `lighten(c, 0.1) * 6`")),
            v => Err(Diag::new(args[i].span, format!("expected a colour, found {}", v.kind()))),
        }
    };
    Ok(match name {
        "oklch" => {
            let l = within(0, "lightness", number(0, "lightness")?)?;
            let c = finite(1, "chroma", number(1, "chroma")?)?;
            let c = not_below_none(1, "chroma", c);
            let h = match vs[2] {
                Value::Num(h, Unit::Deg) => h,
                _ => {
                    return Err(Diag::new(args[2].span, format!("`oklch`'s hue is an angle, and this is {}", vs[2].kind()))
                        .help("an angle is written in degrees, `250deg`"));
                }
            };
            Color::oklch(l, c, h)
        }
        "linear_rgb" => {
            let channel = |i: usize, what: &str| -> Result<f32, Diag> {
                let v = finite(i, what, number(i, what)?)?;
                Ok(not_below_none(i, what, v))
            };
            Color::linear(channel(0, "red")?, channel(1, "green")?, channel(2, "blue")?, 1.0)
        }
        "mix" => {
            let t = within(2, "fraction", number(2, "fraction")?)?;
            colour(0)?.mixed(colour(1)?, t)
        }
        "lighten" => colour(0)?.lightened(number(1, "amount")?),
        "darken" => colour(0)?.lightened(-number(1, "amount")?),
        "saturate" => colour(0)?.saturated(finite(1, "amount", number(1, "amount")?)?),
        "desaturate" => colour(0)?.saturated(-finite(1, "amount", number(1, "amount")?)?),
        "metal" => colour(0)?.as_metal(),
        _ => unreachable!("every colour function is answered"),
    })
}

/// `v` as a factor to scale by: a number with no unit.
fn factor(v: &Value) -> Option<f32> {
    v.quantity().filter(|(_, u)| *u == Unit::None).map(|(k, _)| k)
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
    binary_values(op, a, b, span)
}

/// `e` evaluated with only `vars` bound, the model holding `slots` and the
/// theme `theme`, or `None` where the evaluator refuses it.
#[cfg(feature = "formal")]
pub(crate) fn eval_alone(
    vars: &[(String, Value)],
    slots: &[(String, Value)],
    theme: &[(String, Value)],
    e: &Expr,
) -> Option<Value> {
    let mut m = Model::default();
    for (n, v) in slots {
        m.store(n, v.clone());
    }
    let mut env = Env::new(Inputs::at(&m, 0.0));
    env.set_theme(Rc::new(theme.to_vec()));
    for (n, v) in vars {
        env.push(n, v.clone());
    }
    eval(e, &env).ok()
}

/// `a op b`, the operands evaluated: every operator but the two that
/// short-circuit, which are `binary`'s.
pub(crate) fn binary_values(op: &str, a: Value, b: Value, span: Span) -> Result<Value, Diag> {
    // Whether a length equals an angle has no answer worth giving, and an
    // answer of false would hide the mistake, so it is refused as a sum is.
    if op == "==" || op == "!=" {
        if let Some((p, q)) = a.mismatch(&b) {
            return Err(Diag::new(span, format!("{} and {} are not the same quantity", p.quantity(), q.quantity())));
        }
        return Ok(Value::Bool(a.equals(&b) == (op == "==")));
    }

    // Each of these scales by a plain number, a factor: a colour times a
    // length is nothing. Nor is a colour scaled below none, nor endlessly:
    // a factor below 0 or endless, `1 / 0`, or `0 / 0`, is refused.
    let amount = |k: f32| -> Result<f32, Diag> {
        match k >= 0.0 && k.is_finite() {
            true => Ok(k),
            false => Err(Diag::new(span, format!("a colour scales by a factor that is not less than 0 and is finite, found {k}"))),
        }
    };
    //
    // Scaling a finish scales its *light* and leaves its paint alone:
    // `theme.accent * 0.35` is the same lamp turned down, and a lens is
    // as dark as it is whatever sits behind it. Every other term of a surface
    // is a property of the surface rather than a level.
    if op == "*"
        && let (Value::Finish(f, lits), Some(k)) = (&a, factor(&b))
    {
        return Ok(Value::Finish(f.with_emission(f.emission.scale(amount(k)?)), FinishLits::scaled(lits)));
    }
    if op == "*"
        && let (Some(k), Value::Finish(f, lits)) = (factor(&a), &b)
    {
        return Ok(Value::Finish(f.with_emission(f.emission.scale(amount(k)?)), FinishLits::scaled(lits)));
    }
    // A colour scales too, which is how a light is written from a hue: the
    // `emission` field takes the light itself, so `#4fc3f7 * 6` is an
    // indicator's worth of it.
    if op == "*"
        && let (Value::Colour(c, _), Some(k)) = (&a, factor(&b))
    {
        return Ok(Value::colour(c.scale(amount(k)?)));
    }
    if op == "*"
        && let (Some(k), Value::Colour(c, _)) = (factor(&a), &b)
    {
        return Ok(Value::colour(c.scale(amount(k)?)));
    }
    // A gradient is an albedo as a colour is, and scales as one, stop by
    // stop, so `face.albedo * 1.4` is a lighter face whichever it holds.
    if op == "*"
        && let Some((g, k)) = match (&a, &b) {
            (Value::Call(..), _) => factor(&b).map(|k| (&a, k)),
            (_, Value::Call(..)) => factor(&a).map(|k| (&b, k)),
            _ => None,
        }
        && let Value::Call(tag, args) = g
        && &**tag == "linear"
        && let [angle @ Value::Num(_, u), Value::Colour(from, _), Value::Colour(to, _)] = &args[..]
        && *u == Unit::Deg
    {
        let k = amount(k)?;
        return Ok(Value::Call(tag.clone(), Arc::from([angle.clone(), Value::colour(from.scale(k)), Value::colour(to.scale(k))])));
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

    // Two whole numbers are worked out whole, so a count or an index does
    // not pass through a float; a sum past an `i64` is said, not wrapped.
    // Division leaves them, since `7 / 2` is `3.5`.
    if let (&Value::Int(x), &Value::Int(y)) = (&a, &b) {
        let whole = |r: Option<i64>| r.map(Value::Int).ok_or_else(|| Diag::new(span, overflowed(op)));
        match op {
            "+" => return whole(x.checked_add(y)),
            "-" => return whole(x.checked_sub(y)),
            "*" => return whole(x.checked_mul(y)),
            "<" => return Ok(Value::Bool(x < y)),
            "<=" => return Ok(Value::Bool(x <= y)),
            ">" => return Ok(Value::Bool(x > y)),
            ">=" => return Ok(Value::Bool(x >= y)),
            _ => {}
        }
    }
    let (Some((x, p)), Some((y, q))) = (a.quantity(), b.quantity()) else {
        return Err(Diag::new(span, format!("cannot apply `{op}` to {} and {}", a.kind(), b.kind())));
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
    // A number written with a fixed count of places, so a readout that changes
    // every frame keeps its width: `fixed(12, 1)` is `12.0` where `"{12}"`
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
            match eval(e, env)? {
                Value::Int(n) if (0..=32).contains(&n) => Ok(n as usize),
                Value::Int(n) => Err(Diag::new(e.span, format!("{what} is from 0 to 32, found {n}"))),
                v @ Value::Num(..) => Err(Diag::new(e.span, not_whole(what, &v.described()))),
                v => Err(Diag::new(e.span, format!("expected a number, found {}", v.kind()))),
            }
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
        let n = match eval(count, env)? {
            Value::Int(n) if (0..=MOST as i64).contains(&n) => n as usize,
            Value::Int(n) => return Err(Diag::new(count.span, format!("a count is from 0 to {MOST}, found {n}"))),
            v @ Value::Num(..) => return Err(Diag::new(count.span, not_whole("a count", &v.described()))),
            v => return Err(Diag::new(count.span, format!("expected a number, found {}", v.kind()))),
        };
        return Ok(Value::List(std::iter::repeat_n(value, n).collect()));
    }

    if !FUNCTIONS.contains(&name) {
        // Not a function: a call in a value position that names no function is
        // a tagged value, which is how `bevel(2px)` and `vertical(200px)` are
        // written. The receiving property decides whether it means anything.
        let vs: Result<Vec<Value>, Diag> = args.iter().map(|a| eval(a, env)).collect();
        return Ok(Value::Call(Arc::from(name), Arc::from(vs?)));
    }

    let vs: Vec<Value> = args.iter().map(|a| eval(a, env)).collect::<Result<_, _>>()?;
    // An angle, in degrees, and a ratio out.
    if name == "sin" || name == "cos" {
        let ([v], [a]) = (&vs[..], args) else {
            return Err(Diag::new(span, format!("`{name}` takes 1 arguments, given {}", vs.len())));
        };
        let r = angle(name, v, a.span)?;
        return Ok(Value::num(if name == "sin" { r.sin() } else { r.cos() }));
    }
    if colour_function(name).is_some() {
        return colour_call(name, &vs, args, span, env).map(Value::colour);
    }
    // A function that picks or blends between numbers gives back what they
    // were measured in: `lerp(-180deg, 180deg, t)` is an angle, and the rig
    // that reads it says so. The one that is not a measurement says so below.
    let unit = match vs.first().and_then(Value::quantity) {
        Some((_, u)) => u,
        None => Unit::None,
    };
    let (measured, fraction) = measured_args(name);
    for (i, (a, v)) in args.iter().zip(&vs).enumerate() {
        let Some((_, u)) = v.quantity() else { continue };
        if i < measured && i > 0 && u != unit {
            return Err(Diag::new(a.span, mixed_args(name, unit, u)));
        }
        if fraction == Some(i) && u != Unit::None {
            return Err(Diag::new(a.span, measured_fraction(name, u)));
        }
    }
    let n: Vec<f32> = args
        .iter()
        .zip(&vs)
        .map(|(a, v)| match v.quantity() {
            Some((x, _)) => Ok(x),
            None => Err(Diag::new(a.span, format!("expected a number, found {}", v.kind()))),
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
    // Of whole numbers, a whole number, worked out whole.
    if matches!(name, "min" | "max" | "abs" | "clamp")
        && let Some(k) = vs.iter().map(Value::as_int).collect::<Option<Vec<i64>>>()
    {
        return Ok(Value::Int(match name {
            "min" => {
                want(2)?;
                k[0].min(k[1])
            }
            "max" => {
                want(2)?;
                k[0].max(k[1])
            }
            "abs" => {
                want(1)?;
                k[0].checked_abs().ok_or_else(|| Diag::new(span, overflowed(name)))?
            }
            _ => {
                want(3)?;
                k[0].clamp(k[1].min(k[2]), k[2].max(k[1]))
            }
        }));
    }
    // A bare number rounded is a whole number; a measured one is still
    // measured.
    if matches!(name, "floor" | "round") && unit == Unit::None {
        want(1)?;
        let r = if name == "floor" { n[0].floor() } else { n[0].round() };
        return whole_of(r).map(Value::Int).ok_or_else(|| {
            Diag::new(span, format!("`{name}` of {} is no whole number", format_num(n[0])))
        });
    }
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

    /// `src` evaluated, and what was repaired doing it.
    fn repaired(src: &str) -> (Value, Vec<String>) {
        let e = parse_expr(src).unwrap();
        let m = Model::default();
        let (current, said) = (Cell::new(0), RefCell::new(Vec::new()));
        let env = Env::new(Inputs::at(&m, 0.0)).repairing(Repairs { current: &current, warnings: &said });
        let v = eval(&e, &env).unwrap_or_else(|d| panic!("{}", d.render("t", src)));
        (v, said.take().into_iter().map(|(_, d)| d.message).collect())
    }

    /// A colour function given a number past where its argument goes draws
    /// the nearest colour it can, and says so, rather than none: a lightness
    /// dragged below 0 is black.
    #[test]
    fn a_colour_out_of_range_is_repaired() {
        for (src, is, said) in [
            ("oklch(-0.2, 0.1, 23deg)", "oklch(0, 0.1, 23deg)", "`oklch`'s lightness is from 0 to 1, found -0.2"),
            ("oklch(1.5, 0, 0deg)", "oklch(1, 0, 0deg)", "`oklch`'s lightness is from 0 to 1, found 1.5"),
            ("oklch(0.5, -0.1, 23deg)", "oklch(0.5, 0, 23deg)", "`oklch`'s chroma is not less than 0, found -0.1"),
            ("mix(#ff0000, #0000ff, 2)", "#0000ff", "`mix`'s fraction is from 0 to 1, found 2"),
            ("linear_rgb(0.5, -0.1, 0.5)", "linear_rgb(0.5, 0, 0.5)", "`linear_rgb`'s green is not less than 0, found -0.1"),
        ] {
            let (v, says) = repaired(src);
            assert!(v.equals(&ev(is)), "{src} is {v:?}, not {is}");
            assert_eq!(says, [said], "{src}");
        }
        assert!(repaired("oklch(0.5, 0.1, 23deg)").1.is_empty());
    }

    /// A colour scales by a factor, a number with no unit, and by nothing
    /// else: a colour times a length is nothing.
    #[test]
    fn a_colour_scales_by_a_plain_number_alone() {
        assert!(matches!(ev("#ff0000 * 2"), Value::Colour(..)));
        assert!(matches!(ev("0.5 * #ff0000"), Value::Colour(..)));
        assert!(matches!(ev("#ff0000 * 0"), Value::Colour(..)));
        assert!(!err("#ff0000 * 2px").message.is_empty());
        assert!(!err("2deg * #ff0000").message.is_empty());
    }

    /// A colour and a gradient scale by a factor not below 0 and not
    /// endless: neither is less than none, or endless. A finish's light is
    /// `tests/documents.rs`'s, which has a theme.
    #[test]
    fn a_colour_is_not_scaled_below_none_or_endlessly() {
        for scaled in [
            "#ff0000 * -1",
            "-0.5 * #ff0000",
            "#ff0000 * (1 / 0)",
            "#ff0000 * (0 / 0)",
            "linear(90deg, #ff0000, #0000ff) * -1",
            "-1 * linear(90deg, #ff0000, #0000ff)",
        ] {
            let said = err(scaled).message;
            assert!(said.contains("scales by a factor that is not less than 0 and is finite"), "{scaled}: {said}");
        }
    }

    /// A chroma is finite: an endless one, which a division by nothing makes, is
    /// refused, where it sent the gamut mapping looking for the edge of an
    /// endless range and the frame never came.
    #[test]
    fn an_endless_chroma_is_refused() {
        assert!(err("oklch(0.5, 1 / 0, 250deg)").message.contains("chroma is a finite number, found inf"));
        assert!(err("oklch(0.5, -1 / 0, 250deg)").message.contains("chroma is a finite number, found -inf"));
        assert!(matches!(ev("oklch(0.5, 1000000, 250deg)"), Value::Colour(..)));
    }

    /// `linear_rgb` is the colour of its channels exactly, a hex colour's
    /// among them, and any brighter than white, which is a light; a channel
    /// is a bare number, not endless, and one below 0 is repaired.
    #[test]
    fn linear_rgb_is_its_channels_exactly() {
        let c = Color::hex(0x336699);
        let written = format!("linear_rgb({}, {}, {}) == #336699", c.r, c.g, c.b);
        assert!(matches!(ev(&written), Value::Bool(true)), "{written}");
        match ev("linear_rgb(0.1234567, 6, 0)") {
            Value::Colour(c, _) => assert_eq!(c, Color::linear(0.1234567, 6.0, 0.0, 1.0)),
            v => panic!("{}", v.kind()),
        }
        assert!(matches!(ev("linear_rgb(0.5, 0.5, 0.5) * 2 == linear_rgb(1, 1, 1)"), Value::Bool(true)));
        assert!(err("linear_rgb(0.5, 0.5, 1 / 0)").message.contains("`linear_rgb`'s blue is a finite number"));
        assert!(err("linear_rgb(0 / 0, 0.5, 0.5)").message.contains("`linear_rgb`'s red is a finite number"));
        assert!(err("linear_rgb(0.5px, 0.5, 0.5)").message.contains("red is a bare number"));
        assert!(err("linear_rgb(0.5, 0.5)").message.contains("takes 3 arguments"));
    }

    /// `saturate` and `desaturate` move the chroma each its own way, and
    /// refuse an endless amount as `oklch` does an endless chroma.
    #[test]
    fn saturating_and_desaturating_are_opposite() {
        let chroma = |src: &str| match ev(src) {
            Value::Colour(c, _) => c.to_oklch()[1],
            v => panic!("{src} is {}", v.kind()),
        };
        let c = chroma("#b67c55");
        assert!((chroma("saturate(#b67c55, 0.04)") - c - 0.04).abs() < 0.005);
        assert!((chroma("desaturate(#b67c55, 0.04)") - c + 0.04).abs() < 0.005);
        assert!(matches!(ev("saturate(#b67c55, 0) == #b67c55"), Value::Bool(true)));
        assert!(chroma("desaturate(#b67c55, 1)") < 1e-4);
        for f in ["saturate", "desaturate"] {
            for by in ["1 / 0", "-1 / 0", "0 / 0"] {
                let said = err(&format!("{f}(#b67c55, {by})")).message;
                assert!(said.contains(&format!("`{f}`'s amount is a finite number")), "{said}");
            }
            assert!(err(&format!("{f}(#b67c55, 4px)")).message.contains("amount is a bare number"));
            assert!(err(&format!("{f}(#b67c55 * 6, 0.1)")).message.contains("brighter than white"));
        }
    }

    /// `metal` makes a colour one a metal can be, and leaves one that is.
    #[test]
    fn metal_makes_a_colour_a_metals() {
        let brightest = |src: &str| match ev(src) {
            Value::Colour(c, _) => c.r.max(c.g).max(c.b),
            v => panic!("{src} is {}", v.kind()),
        };
        assert!(brightest("metal(#202840)") >= fairlightui_core::lighting::METAL_BASE_FLOOR);
        assert!(brightest("metal(#ffffff)") <= fairlightui_core::lighting::ALBEDO_CEILING);
        assert!(matches!(ev("metal(#d4d6d8) == #d4d6d8"), Value::Bool(true)));
        assert!(matches!(ev("metal(#000000) == #bcbcbc"), Value::Bool(true)));
        assert!(err("metal(#8090f0 * 6)").message.contains("brighter than white"));
        assert!(err("metal(0.5)").message.contains("expected a colour"));
        assert!(err("metal(#202840, 1)").message.contains("takes 1 arguments"));
    }

    /// Digits alone are a whole number, worked out whole; a point, an
    /// exponent or a unit makes a number, and so does dividing.
    #[test]
    fn whole_numbers_are_worked_out_whole() {
        assert!(matches!(ev("1"), Value::Int(1)));
        assert!(matches!(ev("-3"), Value::Int(-3)));
        assert!(matches!(ev("1.0"), Value::Num(v, Unit::None) if v == 1.0));
        assert!(matches!(ev("1e3"), Value::Num(v, Unit::None) if v == 1000.0));
        assert!(matches!(ev("2 + 3 * 4"), Value::Int(14)));
        assert!(matches!(ev("2 - 5"), Value::Int(-3)));
        assert!(matches!(ev("7 / 2"), Value::Num(v, Unit::None) if v == 3.5));
        assert!(matches!(ev("2 + 0.5"), Value::Num(v, Unit::None) if v == 2.5));
        assert!(matches!(ev("3 * 20px"), Value::Num(v, Unit::Px) if v == 60.0));
        assert!(matches!(ev("floor(2.7)"), Value::Int(2)));
        assert!(matches!(ev("round(-2.5)"), Value::Int(-3)));
        assert!(matches!(ev("floor(2.7px)"), Value::Num(v, Unit::Px) if v == 2.0));
        assert!(matches!(ev("max(2, 7)"), Value::Int(7)));
        assert!(matches!(ev("max(2, 7.5)"), Value::Num(v, Unit::None) if v == 7.5));
        assert!(matches!(ev("1 == 1.0"), Value::Bool(true)));
        assert!(matches!(ev("9007199254740993 > 9007199254740992"), Value::Bool(true)));
        assert!(err("9223372036854775807 + 1").message.contains("past the largest"));
        assert!(err("-9223372036854775807 - 2").message.contains("past the largest"));
        assert!(err("floor(1 / 0)").message.contains("is no whole number"));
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
        assert!(matches!(ev("500ms == 500ms"), Value::Bool(true)));
        assert!(matches!(ev("4px != 5px"), Value::Bool(true)));
        assert!(matches!(ev("\"a\" == 1"), Value::Bool(false)));
    }

    #[test]
    fn an_ordering_is_between_one_quantity() {
        assert_eq!(err("10px < 5deg").message, "a length and an angle are not the same quantity");
        assert_eq!(err("10px >= 5").message, "a length and a bare number are not the same quantity");
        assert!(matches!(ev("57.2958deg > 30deg"), Value::Bool(true)));
        assert!(matches!(ev("4px <= 5px"), Value::Bool(true)));
    }

    #[test]
    fn a_function_compares_one_quantity_as_an_operator_does() {
        assert_eq!(err("min(10px, 5deg)").message, "`min`'s arguments are a length and an angle, which are not the same quantity");
        assert_eq!(err("max(4px, 1)").message, "`max`'s arguments are a length and a bare number, which are not the same quantity");
        assert!(err("clamp(3px, 0px, 57.2958deg)").message.contains("a length and an angle"));
        assert!(err("lerp(0, 8px, 0.5)").message.contains("a bare number and a length"));
        assert_eq!(err("lerp(0px, 8px, 2px)").message, "`lerp`'s fraction is a bare number, and this is a length");
        assert!(matches!(ev("min(90deg, 57.2958deg)"), Value::Num(v, Unit::Deg) if (v - 57.29578).abs() < 1e-3));
        assert!(matches!(ev("lerp(0px, 8px, 0.5)"), Value::Num(v, Unit::Px) if v == 4.0));
        assert!(matches!(ev("clamp(2, 0, 1)"), Value::Int(1)));
        assert!(matches!(ev("clamp(2.5, 0, 1)"), Value::Num(v, Unit::None) if v == 1.0));
    }

    #[test]
    fn an_angle_is_in_degrees() {
        assert!(matches!(ev("sin(90deg)"), Value::Num(v, Unit::None) if (v - 1.0).abs() < 1e-6));
        assert!(matches!(ev("max(90deg, 120deg)"), Value::Num(v, Unit::Deg) if v == 120.0));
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
