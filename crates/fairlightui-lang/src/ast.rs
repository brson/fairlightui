//! The shape a document parses to.
//!
//! Every node carries a span, which is what lets an error name a character in
//! the file rather than an offset in a re-parsed string.

use crate::diag::Span;
use crate::lex::Unit;

#[derive(Clone, Debug)]
pub struct Document {
    pub lighting: Vec<Prop>,
    /// Extra materials, by name, added to the standard table.
    pub materials: Vec<(String, Vec<Prop>, Span)>,
    /// Named colours, each declaring whether it is reflectance or emission.
    pub palette: Vec<(String, PaletteKind, Expr)>,
    /// The state the document owns, with its initial value.
    pub model: Vec<(String, Expr, Span)>,
    /// Document-scope `let`s, in order, since a later one may use an earlier.
    pub lets: Vec<(String, Expr)>,
    pub scene: Option<Scene>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaletteKind {
    Albedo,
    Emission,
}

#[derive(Clone, Debug)]
pub struct Scene {
    pub width: Expr,
    pub height: Expr,
    pub props: Vec<Prop>,
    pub body: Vec<Item>,
    pub span: Span,
}

/// One `name: value` pair. A bare name is `: true`, so `clip` and `square`
/// read as flags.
#[derive(Clone, Debug)]
pub struct Prop {
    pub name: String,
    pub value: Expr,
    pub name_span: Span,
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
        seq: Expr,
        body: Vec<Item>,
        span: Span,
    },
}

#[derive(Clone, Debug)]
pub struct Element {
    pub name: String,
    /// Positional arguments, as in `text "RESPONSE"` and `heading "IN"`.
    pub args: Vec<Expr>,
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
    /// A string, possibly with `{expr}` interpolations spliced between the
    /// literal parts. `parts.len()` is always `holes.len() + 1`.
    Str { parts: Vec<String>, holes: Vec<Expr> },
    Bool(bool),
    Hex(u32),
    /// A bare identifier: a variable, or a name like `dome` or `own` whose
    /// meaning is decided by the property that receives it.
    Name(String),
    Field(Box<Expr>, String),
    Index(Box<Expr>, Box<Expr>),
    Call(String, Vec<Expr>),
    List(Vec<Expr>),
    Record(Vec<(String, Expr)>),
    Range(Box<Expr>, Box<Expr>),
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
