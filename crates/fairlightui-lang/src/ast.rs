//! The shape a document parses to.
//!
//! Every node carries a span, which is what lets an error name a character in
//! the file rather than an offset in a re-parsed string.

use std::sync::Arc;

use crate::diag::Span;
use crate::unit::Unit;

/// A name as an expression holds it.
///
/// Shared, because a bare name evaluates to itself, `Value::Name`, more often
/// than to anything bound: `center`, `dome`, a material. Every element of
/// every frame does that, and a count is cheaper than a copy.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Word(pub Arc<str>);

impl Word {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::ops::Deref for Word {
    type Target = str;
    fn deref(&self) -> &str {
        &self.0
    }
}

impl PartialEq<str> for Word {
    fn eq(&self, other: &str) -> bool {
        *self.0 == *other
    }
}

impl PartialEq<&str> for Word {
    fn eq(&self, other: &&str) -> bool {
        *self.0 == **other
    }
}

impl std::fmt::Display for Word {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<String> for Word {
    fn from(s: String) -> Word {
        Word(Arc::from(s))
    }
}

#[derive(Clone, Debug)]
pub struct Document {
    /// The `lighting`, `palette` and `theme` blocks written for every scheme.
    pub shared: Blocks,
    /// The same three written for one scheme, `theme light { … }`, indexed
    /// by `Scheme::index`.
    pub schemes: [Blocks; 2],
    /// Extra materials, by name, added to the standard table: each name,
    /// its fields, where its name is written and where its record is.
    pub materials: Vec<(String, Vec<Prop>, Span, Span)>,
    /// The state the document owns, with its initial value. Used as a
    /// component, these are the slots a caller may bind, and which way each
    /// carries state. Each says its type.
    pub model: Vec<(String, Expr, Span, Flow, TypeExpr)>,
    /// The values a caller may pass when this is used as a component, with
    /// what they are when it is not. Each is a `let` the caller may override,
    /// and says its type.
    pub props: Vec<(String, Expr, Span, TypeExpr)>,
    /// The events a control in this file may say, `events { undo(); open(int) }`:
    /// each one's name and the types of what it carries.
    pub events: Vec<EventDecl>,
    /// The components this document uses.
    pub uses: Vec<Use>,
    /// The components and definitions written inside it, in order, since
    /// each sees those above it.
    pub locals: Vec<Local>,
    /// Document-scope `let`s, in order, since a later one may use an earlier.
    pub lets: Vec<(String, Expr)>,
    pub scene: Option<Scene>,
}

/// One event of an `events` block: `open(int)`.
#[derive(Clone, Debug)]
pub struct EventDecl {
    pub name: String,
    pub args: Vec<TypeExpr>,
    pub span: Span,
}

/// The three blocks that may differ between light and dark.
#[derive(Clone, Debug, Default)]
pub struct Blocks {
    pub lighting: Vec<Prop>,
    /// Named finishes: a table of surfaces, which is what a palette is once
    /// paint, material and light travel together.
    pub palette: Vec<(String, Expr)>,
    /// Entries of the theme replaced for this document and every component
    /// it uses, by `theme` name. Ignored in a component, as `lighting` is.
    pub theme: Vec<Prop>,
}

impl Blocks {
    /// What one scheme sees: these shared blocks with `own`, the scheme's,
    /// written over them.
    ///
    /// A theme or palette entry the scheme gives is put where the shared one
    /// of that name stands, so an entry below that reads it sees the scheme's.
    /// One the shared blocks do not have follows them. A rig field the scheme
    /// gives follows the shared ones, and so replaces them, the last of a
    /// name being the one that counts.
    pub fn resolved(&self, own: &Blocks) -> Blocks {
        fn over<T: Clone>(shared: &[T], own: &[T], name: impl Fn(&T) -> &str) -> Vec<T> {
            let mut out: Vec<T> = shared
                .iter()
                .map(|e| own.iter().rev().find(|o| name(o) == name(e)).unwrap_or(e).clone())
                .collect();
            out.extend(own.iter().filter(|o| !shared.iter().any(|e| name(e) == name(o))).cloned());
            out
        }
        Blocks {
            lighting: self.lighting.iter().chain(&own.lighting).cloned().collect(),
            palette: over(&self.palette, &own.palette, |(n, _)| n.as_str()),
            theme: over(&self.theme, &own.theme, |p| p.name.as_str()),
        }
    }
}

pub use fairlightui_core::ui::Scheme;

/// `use uilib/button as button`, or `use "parts/fader.fui" as fader`.
#[derive(Clone, Debug)]
pub struct Use {
    pub target: UseTarget,
    /// The element name it is used by.
    pub alias: String,
    pub span: Span,
}

/// What a `use` names.
#[derive(Clone, Debug)]
pub enum UseTarget {
    /// A file, as written, relative to the file that says it.
    File(String),
    /// A module of a library, by the library's name and the module's path in
    /// it without the `.fui`: `uilib/button` is library `uilib`, module
    /// `button`.
    Library {
        library: String,
        library_span: Span,
        module: String,
        module_span: Span,
    },
}

/// `component fader { … }` or `defs sizes { … }`: a component or a set of
/// definitions written inside a file rather than in one of its own.
///
/// What is inside the braces is what a file holds, so moving it to a file of
/// its own is a cut and a `use`.
#[derive(Clone, Debug)]
pub struct Local {
    pub kind: LocalKind,
    pub name: String,
    pub doc: Document,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LocalKind {
    Component,
    /// Values read by name, `sizes.label`, and drawing nothing.
    Defs,
}

impl LocalKind {
    pub fn word(self) -> &'static str {
        match self {
            LocalKind::Component => "component",
            LocalKind::Defs => "defs",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub props: Vec<Prop>,
    pub body: Vec<Item>,
    pub span: Span,
}

/// One `name = value` member. A bare name is `= true`, so `clip` and `square`
/// read as flags.
#[derive(Clone, Debug)]
pub struct Prop {
    pub name: String,
    pub value: Expr,
    pub name_span: Span,
    /// `in` or `out` before the name, which only a `model` slot may say.
    pub flow: Option<(Flow, Span)>,
    /// `name: type = value`, which only a model slot or a prop may say.
    pub ty: Option<TypeExpr>,
}

/// A type written on a binding: `items: [{ name: str, char: str }] = []`.
///
/// What it may say is what the check pass can: a string, a flag, a colour, a
/// finish, a range, a number in a unit, a list, a record, and one of several,
/// which with words is a set of settings: `align: start | center | end`.
#[derive(Clone, Debug, PartialEq)]
pub struct TypeExpr {
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeKind {
    /// `str`, `bool`, `colour`, `finish`, `range`, `number`, `int`, `word`,
    /// or a unit, `px`; or, being none of those, a word: `center`.
    Name(String),
    /// A name starting with a capital, `T`: a type variable, which the
    /// parameters naming it share.
    Var(String),
    /// `bevel(px)`: a tagged value, its arguments of these types.
    Call(String, Vec<TypeExpr>),
    /// `"left"`: a string of this text.
    Lit(String),
    /// `[T]`.
    List(Box<TypeExpr>),
    /// `(T, U, …)`: a tuple of as many, each of its type.
    Tuple(Vec<TypeExpr>),
    /// `{ name: T, … }`: a record with at least these fields.
    Record(Vec<(String, TypeExpr)>),
    /// `T | U`.
    Either(Vec<TypeExpr>),
    /// `number(0..2)`: a number of the type, usefully from the first to the
    /// second, which a slider over a literal of it runs across. Not a limit,
    /// and not checked; see `schema::Bounds::Span`.
    Spanned(Box<TypeExpr>, f32, f32),
}

/// Which way a component's model slot carries state between the instance and
/// its caller.
///
/// A slot is written `in fresh = 0`, `out solved = false`, or with neither for
/// both. What it constrains is the component's controller: it may not write
/// an input, and it is not told when an output changes, since it is what
/// changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    In,
    Out,
    Both,
}

impl Flow {
    /// Whether the component reads the slot, and so hears when it changes.
    pub fn reads(self) -> bool {
        self != Flow::Out
    }

    /// Whether the component writes the slot.
    pub fn writes(self) -> bool {
        self != Flow::In
    }
}

#[derive(Clone, Debug)]
pub enum Item {
    Element(Element),
    /// `let name = expr`, scoped to the rest of the enclosing block.
    Let(String, Expr),
    If {
        cond: Expr,
        then: Vec<Item>,
        /// An `else if` chain is an `else` holding one `If`.
        otherwise: Vec<Item>,
    },
    For {
        /// `for (i, x) in ...` binds an index as well.
        index: Option<String>,
        binding: String,
        seq: Over,
        /// `for x in xs key x.id` names each repetition by what it is rather
        /// than where it is in the list, so one that moves keeps its identity.
        key: Option<Expr>,
        body: Vec<Item>,
        span: Span,
    },
    /// Where a component puts its caller's body.
    Children(Span),
}

/// What a `for` repeats over.
#[derive(Clone, Debug)]
pub enum Over {
    /// `for x in xs`: each element of a list.
    Each(Expr),
    /// `for i in a .. b`: each whole number from `a` up to, and not
    /// including, `b`. Only a `for` counts; a range as a value is the record
    /// `{ lo = a, hi = b }`.
    Count(Expr, Expr),
}

impl Over {
    /// Where the loop says what it repeats over.
    pub fn span(&self) -> Span {
        match self {
            Over::Each(e) => e.span,
            Over::Count(a, b) => a.span.to(b.span),
        }
    }

    /// The expression its bindings are recorded against, for the formal
    /// oracle: the list, or the count's first end.
    pub fn site(&self) -> &Expr {
        match self {
            Over::Each(e) | Over::Count(e, _) => e,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Element {
    pub name: String,
    pub props: Vec<Prop>,
    pub body: Vec<Item>,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Num(f32, Unit),
    /// Digits with no point, no exponent and no unit: a whole number.
    Int(i64),
    /// A string, possibly with `{expr}` interpolations spliced between the
    /// literal parts. `parts.len()` is always `holes.len() + 1`. Shared, so
    /// that one with no holes evaluates without a copy.
    Str { parts: Vec<Arc<str>>, holes: Vec<Expr> },
    Bool(bool),
    Hex(u32),
    /// A bare identifier: a variable, or a name like `dome` or `own` whose
    /// meaning is decided by the property that receives it.
    Name(Word),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call(Word, Vec<Expr>),
    /// `[a, b, …]`: a list, of any length, its elements one type.
    List(Vec<Expr>),
    /// `(a, b, …)`: a tuple, as many as are written, each its own type.
    Tuple(Vec<Expr>),
    Record(Vec<(String, Expr)>),
    Unary(&'static str, Box<Expr>),
    Binary(&'static str, Box<Expr>, Box<Expr>),
    /// `if c { a } else { b }` in a value position. Without this a component
    /// cannot vary a property by state without duplicating its whole body,
    /// which is what a lit button needs three times over.
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
}

impl Expr {
    pub fn new(kind: ExprKind, span: Span) -> Self {
        Expr { kind, span }
    }
}
