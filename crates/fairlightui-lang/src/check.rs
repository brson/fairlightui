//! What can be decided about a document without running it.
//!
//! Everything else in this crate checks a value at the moment it is read,
//! which means a branch nobody took is never checked at all: `showcase.fui`
//! has five pages behind one `if`, and page four's mistakes wait for the tab
//! to be clicked. This walks the whole tree once, at load, and types the
//! expressions rather than the values.
//!
//! # Bidirectional, and why it has to be
//!
//! Two judgments. [`synth`] infers a type from an expression; [`check`]
//! verifies an expression against the [`Want`] a position declares, and falls
//! back to synthesis for anything it has no rule of its own for -- the usual
//! subsumption rule, and the thing that keeps it small.
//!
//! Synthesis alone cannot do it, because four of this language's constructs
//! have no type until a property receives them:
//!
//! - **a bare name**: `center` is `Ident("center")` and nothing more until the
//!   `Want::OneOf` it lands in says whether that is a word;
//! - **a tagged call**: `bevel(2px)`'s tag set, arity and argument wants all
//!   come from the position;
//! - **a record in a paint position**: `{ albedo = #202020 }` synthesizes to a
//!   record and the property wants a finish;
//! - **an empty list**: `data = []` has no element type until something asks.
//!
//! And one where checking is not required but is much better: pushing a want
//! into both arms of an `if` refuses the wrong one *at* the arm, rather than
//! shrugging at the join.
//!
//! # `Unknown` is load-bearing
//!
//! A checker that reports something it is not sure of is worse than no
//! checker: the first false positive on a document that draws correctly is the
//! end of anyone reading its output. Every rule below is written so that
//! [`Ty::Unknown`] on either side is silence.

use std::cell::Cell;

use crate::ast::{self, Expr, ExprKind, Item, Over};
use crate::diag::{Diag, Span};
use crate::env::{FUNCTIONS, measured_args, measured_fraction, mixed_args};
use crate::schema::{self, PropSpec, Want};
use crate::unit::Unit;
use fairlightui_core::motion::Animates;
use fairlightui_core::relief::MAX_CARVES;

/// What an expression is known to be.
#[derive(Clone, PartialEq, Debug)]
pub enum Ty {
    Num(UnitOf),
    /// A whole number, which goes wherever a bare number does.
    Int,
    Str,
    Bool,
    Colour,
    Finish,
    /// A list of any length, each element of the type.
    List(Box<Ty>),
    /// As many as there are types, each of its type: what a tuple literal
    /// makes, `(1px, theme.bg)`, so that a pair, edges, corners and an
    /// outline can say how many it holds and which is which. Never empty:
    /// a tuple has at least two.
    Tuple(Vec<Ty>),
    Record(Vec<(String, Ty)>),
    /// A bare name that resolved to nothing, carried so the position it lands
    /// in can say whether it is a word.
    Ident(String),
    /// Some word, which one not known: what a prop or slot whose default is
    /// a word holds, since a caller may give it another.
    Word,
    /// `bevel(2px)`, `vertical(own)`, `linear(90deg)`.
    Tagged(String, Vec<Ty>),
    /// A material: a reference to a definition, which a material's name is
    /// bound to.
    Material,
    /// A string whose text is known, which is what lets `model[p.slot]`
    /// over a table of slot names say which slots it reads.
    Lit(String),
    /// One of these, each a word, a call or a string of known text: what a
    /// list of `[sans, mono]` or a table of `{ p = flat }, { p = dome }`
    /// holds, so that each is still checked where it lands.
    Either(Vec<Ty>),
    /// Not decidable here, and never the subject of a diagnostic.
    Unknown,
}

/// What a number is measured in, where that is known.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum UnitOf {
    Known(Unit),
    Unknown,
}

/// Whether a value of type `t` can be a factor to scale by: a number with no
/// unit, as far as is known.
fn factor(t: &Ty) -> bool {
    matches!(t, Ty::Num(UnitOf::Known(Unit::None) | UnitOf::Unknown) | Ty::Int | Ty::Unknown)
}

impl Ty {
    fn num(u: Unit) -> Ty {
        Ty::Num(UnitOf::Known(u))
    }

    /// What a number of this type is measured in, a whole number being a
    /// bare one; `None` for what is no number.
    fn quantity(&self) -> Option<UnitOf> {
        match self {
            Ty::Num(u) => Some(*u),
            Ty::Int => Some(UnitOf::Known(Unit::None)),
            _ => None,
        }
    }

    /// The first two numbers, in the same place in each type, of different
    /// quantities, as `(this side's, the other's)`: `Value::mismatch` over
    /// types. A union is mismatched where any of its members is, since a
    /// value of that member would be.
    fn mismatch(&self, other: &Ty) -> Option<(Unit, Unit)> {
        match (self, other) {
            (Ty::Either(ts), y) => ts.iter().find_map(|t| t.mismatch(y)),
            (x, Ty::Either(ts)) => ts.iter().find_map(|t| x.mismatch(t)),
            (x, y) if x.numeric() && y.numeric() => match (x.quantity(), y.quantity()) {
                (Some(UnitOf::Known(p)), Some(UnitOf::Known(q))) if p != q => Some((p, q)),
                _ => None,
            },
            (Ty::List(a), Ty::List(b)) => a.mismatch(b),
            // Two tuples are compared place by place as far as the shorter
            // goes, as their values are.
            (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.iter().zip(ys).find_map(|(x, y)| x.mismatch(y)),
            (Ty::Record(a), Ty::Record(b)) => {
                a.iter().find_map(|(k, t)| b.iter().find(|(j, _)| j == k).and_then(|(_, u)| t.mismatch(u)))
            }
            (Ty::Tagged(f, xs), Ty::Tagged(g, ys)) if f == g => xs.iter().zip(ys).find_map(|(x, y)| x.mismatch(y)),
            _ => None,
        }
    }

    /// Whether this is a `linear(…)` of a gradient's arguments, which is
    /// what the evaluator scales stop by stop.
    fn is_gradient(&self) -> bool {
        matches!(self, Ty::Tagged(t, _) if t == "linear") && fits(self, &Ty::gradient(), true)
    }

    /// Whether this is a number of any kind.
    fn numeric(&self) -> bool {
        self.quantity().is_some()
    }

    /// The type `range`: a record of its two ends, bare numbers.
    fn range() -> Ty {
        Ty::Record(vec![("lo".into(), Ty::num(Unit::None)), ("hi".into(), Ty::num(Unit::None))])
    }

    /// The type `gradient`: `linear(angle, from, to)`, its angle in
    /// degrees.
    fn gradient() -> Ty {
        Ty::Tagged("linear".to_string(), vec![Ty::num(Unit::Deg), Ty::Colour, Ty::Colour])
    }

    /// The type `albedo`, what a finish paints: a colour or a gradient.
    fn albedo() -> Ty {
        Ty::Either(vec![Ty::Colour, Ty::gradient()])
    }

    pub(crate) fn describe(&self) -> String {
        match self {
            Ty::Num(UnitOf::Known(Unit::None)) => "a bare number".into(),
            Ty::Num(UnitOf::Known(u)) => format!("a number in {}", u.as_str()),
            Ty::Num(UnitOf::Unknown) => "a number".into(),
            // Wherever it lands it is read as one, and the reader says so.
            Ty::Int => "a bare number".into(),
            Ty::Str | Ty::Lit(_) => "a string".into(),
            Ty::Either(ts) if ts.iter().all(Ty::is_text) => "a string".into(),
            Ty::Either(ts) => {
                let each: Vec<String> = ts.iter().map(Ty::describe).collect();
                format!("one of {}", each.join(", "))
            }
            Ty::Bool => "true or false".into(),
            Ty::Colour => "a colour".into(),
            Ty::Finish => "a finish".into(),
            Ty::Material => "a material".into(),
            Ty::List(_) => "a list".into(),
            Ty::Tuple(ts) => format!("a tuple of {}", ts.len()),
            Ty::Record(_) => "a record".into(),
            Ty::Ident(n) => format!("`{n}`"),
            Ty::Word => "a word".into(),
            Ty::Tagged(n, _) => format!("`{n}(…)`"),
            Ty::Unknown => "something this pass cannot work out".into(),
        }
    }

    /// The type as what a position asks for, or a slot holds, which says of
    /// a whole number that it is one: what `describe` says of one landing
    /// anywhere is what it is read as there, a bare number.
    fn wanted(&self) -> String {
        match self {
            Ty::Int => "a whole number".into(),
            t => t.describe(),
        }
    }

    /// A type wanted and a type got, in words that tell them apart: as
    /// `wanted` and `describe` put them, or written out where those say the
    /// same, as two records of different fields do.
    fn contrasted(wanted: &Ty, got: &Ty) -> (String, String) {
        match (wanted.wanted(), got.describe()) {
            (w, g) if w == g => (format!("`{}`", wanted.written()), format!("`{}`", got.written())),
            pair => pair,
        }
    }

    /// What a value of this type is called, in the words
    /// [`crate::value::Value::kind`] uses, so that this pass and the
    /// evaluator say one thing of one mistake.
    fn kind(&self) -> &'static str {
        match self {
            Ty::Num(_) | Ty::Int => "a number",
            Ty::Str | Ty::Lit(_) => "a string",
            Ty::Either(ts) => ts[0].kind(),
            Ty::Bool => "a boolean",
            Ty::Colour => "a colour",
            Ty::Finish => "a finish",
            Ty::Material => "a material",
            Ty::List(_) => "a list",
            Ty::Tuple(_) => "a tuple",
            Ty::Record(_) => "a record",
            Ty::Ident(_) | Ty::Word => "a name",
            Ty::Tagged(..) => "a call",
            Ty::Unknown => "something this pass cannot work out",
        }
    }

    /// Whether this pass cannot say what this is, or what a number of it is
    /// measured in, or what a list of it holds.
    fn undecided(&self) -> bool {
        match self {
            Ty::Unknown | Ty::Num(UnitOf::Unknown) => true,
            Ty::List(t) => t.undecided(),
            Ty::Tuple(ts) => ts.iter().any(Ty::undecided),
            Ty::Record(fs) => fs.iter().any(|(_, t)| t.undecided()),
            _ => false,
        }
    }

    /// The type as a binding would be written with it, `[{ name: str }]`,
    /// which says what a list or a record holds where `describe` cannot.
    pub(crate) fn written(&self) -> String {
        match self {
            Ty::Num(UnitOf::Known(Unit::None)) => "number".into(),
            Ty::Num(UnitOf::Known(u)) => u.as_str().into(),
            Ty::Num(UnitOf::Unknown) => "number in some unit".into(),
            Ty::Int => "int".into(),
            Ty::Str => "str".into(),
            Ty::Lit(t) => format!("\"{t}\""),
            Ty::Bool => "bool".into(),
            Ty::Colour => "colour".into(),
            Ty::Finish => "finish".into(),
            Ty::Material => "material".into(),
            Ty::List(t) => format!("[{}]", t.written()),
            Ty::Tuple(ts) => format!("({})", ts.iter().map(Ty::written).collect::<Vec<_>>().join(", ")),
            Ty::Record(fs) => {
                let each: Vec<String> = fs.iter().map(|(k, t)| format!("{k}: {}", t.written())).collect();
                format!("{{ {} }}", each.join(", "))
            }
            Ty::Ident(n) => n.clone(),
            Ty::Word => "word".into(),
            Ty::Tagged(n, args) if args.is_empty() => format!("{n}(…)"),
            Ty::Tagged(n, args) => format!("{n}({})", args.iter().map(Ty::written).collect::<Vec<_>>().join(", ")),
            Ty::Either(ts) => ts.iter().map(Ty::written).collect::<Vec<_>>().join(" | "),
            Ty::Unknown => "anything".into(),
        }
    }

    /// The type of a value, as precisely as the value says it.
    pub(crate) fn of(v: &crate::value::Value) -> Ty {
        use crate::value::Value;
        match v {
            Value::Num(_, u) => Ty::num(*u),
            Value::Int(_) => Ty::Int,
            Value::Str(s) => Ty::Lit(s.as_str().to_string()),
            Value::Bool(_) => Ty::Bool,
            Value::Colour(..) => Ty::Colour,
            Value::Finish(..) => Ty::Finish,
            Value::Material(_) => Ty::Material,
            Value::List(xs) => Ty::List(Box::new(xs.iter().map(Ty::of).reduce(Ty::join).unwrap_or(Ty::Unknown).widened())),
            Value::Tuple(xs) => Ty::Tuple(xs.iter().map(|x| Ty::of(x).widened()).collect()),
            Value::Record(fs) => Ty::Record(fs.iter().map(|(k, v)| (k.clone(), Ty::of(v).widened())).collect()),
            Value::Name(n) => Ty::Ident(n.to_string()),
            Value::Call(n, args) => Ty::Tagged(n.to_string(), args.iter().map(|a| Ty::of(a).widened()).collect()),
            Value::Nil => Ty::Unknown,
        }
    }

    /// What an element of a list of this type is: a list's element type,
    /// and the join of each's of one of several lists; `None` where this is
    /// no list, or may be none. A tuple is no list: its places are its own,
    /// and it is not indexed.
    fn elem(&self) -> Option<Ty> {
        match self {
            Ty::List(t) => Some((**t).clone()),
            Ty::Either(ts) => ts.iter().map(Ty::elem).collect::<Option<Vec<Ty>>>()?.into_iter().reduce(Ty::join),
            _ => None,
        }
    }

    /// Whether this is a string, of known text or not.
    fn is_text(&self) -> bool {
        match self {
            Ty::Str | Ty::Lit(_) => true,
            Ty::Either(ts) => ts.iter().all(Ty::is_text),
            _ => false,
        }
    }

    /// The members of a union, or this alone.
    fn members(&self) -> Vec<Ty> {
        match self {
            Ty::Either(ts) => ts.clone(),
            t => vec![t.clone()],
        }
    }

    /// The same, forgetting which text a string has, which word a word is
    /// and that a number is whole: what a value says of the type of a list
    /// or a record holding it, and of a binding that may change, where a
    /// generic parameter takes its default's type.
    pub(crate) fn widened(&self) -> Ty {
        match self {
            Ty::Int => Ty::num(Unit::None),
            t if t.is_text() => Ty::Str,
            Ty::Ident(_) => Ty::Word,
            Ty::Either(ts) if ts.iter().all(|t| matches!(t, Ty::Ident(_))) => Ty::Word,
            Ty::List(t) => Ty::List(Box::new(t.widened())),
            Ty::Tuple(ts) => Ty::Tuple(ts.iter().map(Ty::widened).collect()),
            Ty::Record(fs) => Ty::Record(fs.iter().map(|(k, t)| (k.clone(), t.widened())).collect()),
            t => t.clone(),
        }
    }

    /// The type both of these are: one, a union of the two, or `Unknown`
    /// where one of them is anything.
    pub(crate) fn join(self, other: Ty) -> Ty {
        match (self, other) {
            (a, b) if a == b => a,
            // A whole number joined with a bare one is a bare number, as it
            // widens to one.
            (Ty::Int, Ty::Num(UnitOf::Known(Unit::None))) | (Ty::Num(UnitOf::Known(Unit::None)), Ty::Int) => Ty::num(Unit::None),
            // A number of some unit is any number, as an unknown is anything.
            (Ty::Num(UnitOf::Unknown), Ty::Num(_) | Ty::Int) | (Ty::Num(_) | Ty::Int, Ty::Num(UnitOf::Unknown)) => {
                Ty::Num(UnitOf::Unknown)
            }
            (a, b) if a.is_text() && b.is_text() && (a == Ty::Str || b == Ty::Str) => Ty::Str,
            (Ty::List(a), Ty::List(b)) => Ty::List(Box::new(a.join(*b))),
            // Lists of as many are each place's join; of different lengths,
            // or one of any length, they are one of the two, below, so that
            // each still says how many it holds.
            (Ty::Tuple(a), Ty::Tuple(b)) if a.len() == b.len() => {
                Ty::Tuple(a.into_iter().zip(b).map(|(x, y)| x.join(y)).collect())
            }
            // Records of the same fields are a record of each field's join.
            (Ty::Record(a), Ty::Record(b))
                if a.len() == b.len() && a.iter().all(|(k, _)| b.iter().any(|(j, _)| j == k)) =>
            {
                Ty::Record(
                    a.into_iter()
                        .map(|(k, t)| {
                            let u = b.iter().find(|(j, _)| *j == k).map(|(_, u)| u.clone()).expect("the same fields");
                            (k, t.join(u))
                        })
                        .collect(),
                )
            }
            // Otherwise, one of the two: `[sans, mono]`, `edge = ogee` and
            // `edge = none` in one table, and two numbers of different units,
            // `if wide { 1px } else { 1deg }`, which a position holds each of
            // to its rule. Only what is anything, an unknown or a number of
            // some unit, is left out.
            (a, b) if ![&a, &b].iter().any(|t| matches!(t, Ty::Num(UnitOf::Unknown) | Ty::Unknown)) => {
                let mut all = a.members();
                for t in b.members() {
                    if !all.contains(&t) {
                        all.push(t);
                    }
                }
                Ty::Either(all)
            }
            _ => Ty::Unknown,
        }
    }
}

/// Names in scope, and what they are.
pub struct Scope<'a> {
    model: &'a [(String, Ty)],
    locals: Vec<(String, Ty)>,
    /// The components in scope, by the element name each is used as.
    uses: &'a [(&'a str, &'a Component<'a>)],
    /// The document's model slots marked `in`, which nothing inside it may
    /// write.
    inputs: &'a [&'a str],
    /// The theme's entries, which the prelude declares.
    theme: &'a [String],
    /// The events the file declares, each with the types of what it carries.
    events: &'a [(String, Vec<Ty>)],
    /// Whether an expression this pass cannot type is itself a complaint;
    /// see [`crate::doc::Mode::Complete`].
    complete: bool,
    /// How many undecided expressions have been accounted for, so that one
    /// is said where it starts and not again at everything built on it.
    undecided: Cell<usize>,
}

/// What [`document`] found.
pub struct Checked {
    /// Everything it says of the document.
    pub said: Vec<Diag>,
}

/// A component as an instance of it is checked: what it is, and the type of
/// each argument it takes.
pub struct Component<'a> {
    pub ast: &'a ast::Document,
    /// Each prop, typed by its default.
    pub props: Vec<(String, Ty)>,
    /// Each model slot, typed as it says.
    pub slots: Vec<(String, Ty)>,
    /// The props and slots that are generic, in the groups that share a
    /// type; see `generics`.
    pub generic: Vec<Vec<Param>>,
    /// The props a control inside says, `says = says`, by index: what a
    /// caller gives one is an event of the caller's, checked there.
    pub said: Vec<usize>,
}

/// One of a component's parameters: a prop or a model slot, by index.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Param {
    Prop(usize),
    Slot(usize),
}

/// What every file can name without declaring it: the prelude's theme
/// entries and its palette.
pub struct Shared<'a> {
    pub theme: &'a [String],
    pub palette: &'a [String],
    /// The materials the module can name: the prelude's, then its own.
    pub materials: &'a [String],
}

impl<'a> Scope<'a> {
    fn get(&self, name: &str) -> Option<&Ty> {
        self.locals
            .iter()
            .rev()
            .find(|(k, _)| k == name)
            .map(|(_, t)| t)
    }

    fn push(&mut self, name: &str, t: Ty) {
        self.locals.push((name.to_string(), t));
    }


    fn mark(&self) -> usize {
        self.locals.len()
    }

    fn truncate(&mut self, n: usize) {
        self.locals.truncate(n);
    }
}

// ---------------------------------------------------------------------------
// Synthesis
// ---------------------------------------------------------------------------

/// The type of an expression, without being told what is wanted.
///
/// In a complete check, an expression whose type is undecided, and none of
/// whose parts already said so, is said to be. Nor is one in which anything
/// else was said, since a mistake leaves its type undecided too.
pub fn synth(scope: &Scope<'_>, e: &Expr, out: &mut Vec<Diag>) -> Ty {
    let (before, said) = (scope.undecided.get(), out.len());
    let ty = synth_inner(scope, e, out);
    if scope.complete && ty.undecided() && scope.undecided.get() == before && out.len() == said {
        out.push(undecided(e, &ty));
        scope.undecided.set(before + 1);
    }
    ty
}

/// The complaint of a complete check about an expression it cannot type.
fn undecided(e: &Expr, ty: &Ty) -> Diag {
    let why = match (&e.kind, ty) {
        (ExprKind::List(xs), _) if xs.is_empty() => "an empty list holds nothing that says what it holds",
        (ExprKind::Index(base, _), _) if matches!(&base.kind, ExprKind::Name(m) if m == "model") => {
            "a slot named by a computed string could be any slot, and the slots are of different types"
        }
        (_, Ty::Num(UnitOf::Unknown)) => "it is a number, but what it is measured in depends on what it is given",
        _ => "its type depends on what it is given",
    };
    Diag::new(e.span, "this pass cannot work out what this is before it runs")
        .about(ty.describe())
        .note(why)
        .note("a complete check holds every expression to a type known at load")
}

/// An expression's type, where [`synth`] adds what a complete check says.
fn synth_inner(scope: &Scope<'_>, e: &Expr, out: &mut Vec<Diag>) -> Ty {
    match &e.kind {
        ExprKind::Num(_, u) => Ty::num(*u),
        ExprKind::Int(_) => Ty::Int,
        ExprKind::Bool(_) => Ty::Bool,
        ExprKind::Hex(_) => Ty::Colour,

        ExprKind::Str { parts, holes } => {
            for h in holes {
                let t = synth(scope, h, out);
                // A bare word is what an unbound name evaluates to, and in a
                // string it shows as itself: `"{lable}"` says "lable".
                if let (ExprKind::Name(n), Ty::Ident(_)) = (&h.kind, &t)
                    && scope.get(n).is_none()
                {
                    out.push(
                        Diag::new(h.span, format!("`{n}` names nothing here"))
                            .about("not a binding in scope")
                            .note("in a string it would show as the word itself"),
                    );
                }
            }
            match holes.is_empty() {
                true => Ty::Lit(parts.concat()),
                false => Ty::Str,
            }
        }

        ExprKind::Name(n) => match scope.get(n) {
            Some(t) => inherited(scope, t),
            None if n == "t" || n == "text_scale" => Ty::num(Unit::None),
            None if n == "window" => {
                let px = || Ty::num(Unit::Px);
                let inset = ["left", "top", "right", "bottom"].map(|e| (e.into(), px()));
                Ty::Record(vec![("w".into(), px()), ("h".into(), px()), ("inset".into(), Ty::Record(inset.to_vec()))])
            }
            None if n == "pressed" || n == "hovered" || n == "enabled" => Ty::Bool,
            // A name that resolved to nothing is not yet wrong: `dome` and
            // `matte_plastic` are how a property is told which word it got.
            None => Ty::Ident(n.to_string()),
        },

        ExprKind::Field(base, name) => {
            if let ExprKind::Name(root) = &base.kind
                && scope.get(root).is_none()
            {
                if root == "theme" {
                    return match scope.theme.contains(name) {
                        true => Ty::Finish,
                        false => {
                            out.push(
                                Diag::new(e.span, format!("the theme has no `{name}`"))
                                    .about("not a theme entry")
                                    .did_you_mean(name, scope.theme.iter().map(String::as_str)),
                            );
                            Ty::Unknown
                        }
                    };
                }
                if root == "model" {
                    return match scope.model.iter().find(|(k, _)| k == name) {
                        Some((_, t)) => inherited(scope, t),
                        None => {
                            out.push(
                                Diag::new(e.span, format!("no model slot named `{name}`"))
                                    .about("not a slot this document declares")
                                    .did_you_mean(
                                        name,
                                        scope.model.iter().map(|(k, _)| k.as_str()),
                                    ),
                            );
                            Ty::Unknown
                        }
                    };
                }
            }
            match synth(scope, base, out) {
                Ty::Record(fs) => match fs.iter().find(|(k, _)| k == name) {
                    Some((_, t)) => t.clone(),
                    None => {
                        out.push(
                            Diag::new(e.span, format!("no field `{name}` here"))
                                .about("not a field of this record")
                                .did_you_mean(name, fs.iter().map(|(k, _)| k.as_str())),
                        );
                        Ty::Unknown
                    }
                },
                // A finish answers to the terms it is made of, its albedo as
                // it was written, a colour or a gradient.
                Ty::Finish if name == "albedo" => Ty::albedo(),
                Ty::Finish if name == "emission" => Ty::Colour,
                Ty::Finish if name == "material" => Ty::Material,
                Ty::Material if name == "name" => Ty::Str,
                Ty::Unknown => Ty::Unknown,
                // A field of one of several records is that field of each.
                Ty::Either(ts) => {
                    let each: Option<Vec<Ty>> = ts
                        .iter()
                        .map(|t| match t {
                            Ty::Record(fs) => fs.iter().find(|(k, _)| k == name).map(|(_, t)| t.clone()),
                            _ => None,
                        })
                        .collect();
                    match each {
                        Some(each) => each.into_iter().reduce(Ty::join).expect("a union has members"),
                        None => Ty::Unknown,
                    }
                }
                // The evaluator's sentence, so a branch that runs says it once.
                other => refused(scope, out, Diag::new(e.span, format!("no field `{name}` on {}", other.kind()))),
            }
        }

        ExprKind::Index(base, idx) => {
            let i = synth(scope, idx, out);
            if !i.is_text() {
                mixed(scope, out, idx.span, &i);
            }
            if let ExprKind::Name(root) = &base.kind
                && root == "model"
                && scope.get(root).is_none()
            {
                if !(i.is_text() || matches!(i, Ty::Unknown | Ty::Either(_))) {
                    return refused(scope, out, Diag::new(idx.span, "a model slot is named by a string").about(i.describe()));
                }
                // Named by strings of known text, it is one of those slots.
                let named: Vec<String> = i.members().into_iter().filter_map(|t| match t {
                    Ty::Lit(n) => Some(n),
                    _ => None,
                }).collect();
                if !named.is_empty() && named.len() == i.members().len() {
                    let mut held: Option<Ty> = None;
                    for n in &named {
                        match scope.model.iter().find(|(k, _)| k == n) {
                            Some((_, t)) => held = Some(match held {
                                None => inherited(scope, t),
                                Some(h) => h.join(inherited(scope, t)),
                            }),
                            None => {
                                return refused(scope, out, Diag::new(idx.span, format!("no model slot named `{n}`"))
                                    .about("not a slot this document declares")
                                    .did_you_mean(n, scope.model.iter().map(|(k, _)| k.as_str())));
                            }
                        }
                    }
                    return held.expect("named one at least");
                }
                // Anything is silence, and a parameter of a variable's type
                // used as a name is said where `generics` finds the use.
                if i == Ty::Unknown {
                    return Ty::Unknown;
                }
                return refused(scope, out, Diag::new(idx.span, "a model slot is named by a string the file writes, and this one's text is not known")
                    .about(i.describe())
                    .note("so which slot it is, and what it holds, is not known either")
                    .help("name the slots in a table, `{ slot = \"atk\" }`, and read `model[p.slot]` over it, or keep the values in a list slot and read `model.cells[i]`"));
            }
            if !(i.numeric() || matches!(i, Ty::Unknown | Ty::Either(_))) {
                out.push(Diag::new(idx.span, format!("expected an index, found {}", i.kind())).about(i.describe()));
            }
            whole(scope, &i, idx.span, "an index", out);
            let t = synth(scope, base, out);
            if let Some(each) = t.elem() {
                return each;
            }
            match t {
                Ty::Unknown | Ty::Either(_) => Ty::Unknown,
                Ty::Ident(_) | Ty::Word => refused(scope, out, Diag::new(e.span, "cannot index a name").about(t.describe()).note(INDEXED_ID)),
                other => refused(scope, out, Diag::new(e.span, format!("cannot index {}", other.kind())).about(other.describe())),
            }
        }

        ExprKind::Call(name, args) => call(scope, name, args, e.span, out),

        // A list's elements are of the join of their types, as an `if`'s
        // arms are; an empty one's are of no type yet.
        ExprKind::List(xs) => {
            let ts: Vec<Ty> = xs.iter().map(|x| synth(scope, x, out)).collect();
            Ty::List(Box::new(ts.into_iter().reduce(Ty::join).unwrap_or(Ty::Unknown)))
        }
        ExprKind::Tuple(xs) => Ty::Tuple(xs.iter().map(|x| synth(scope, x, out)).collect()),

        ExprKind::Record(fs) => Ty::Record(
            fs.iter().map(|(k, v)| (k.clone(), synth(scope, v, out))).collect(),
        ),

        ExprKind::Unary(op, x) => {
            let t = synth(scope, x, out);
            match (*op, &t) {
                ("-", Ty::Num(_) | Ty::Int | Ty::Unknown) => t,
                ("not", Ty::Bool | Ty::Unknown) => Ty::Bool,
                (_, Ty::Either(_)) => Ty::Unknown,
                _ => refused(scope, out, Diag::new(e.span, format!("cannot apply `{op}` to {}", t.kind())).about(t.describe())),
            }
        }

        ExprKind::Binary(op, a, b) => binary(scope, op, a, b, e.span, out),

        ExprKind::Cond(c, a, b) => {
            condition(scope, c, e.span, out);
            let a = synth(scope, a, out);
            let b = synth(scope, b, out);
            a.join(b)
        }
    }
}

/// The type of a binding read where it is used, which a complete check has
/// already said of where it was bound, if it is undecided.
fn inherited(scope: &Scope<'_>, t: &Ty) -> Ty {
    if t.undecided() {
        scope.undecided.set(scope.undecided.get() + 1);
    }
    t.clone()
}

/// Say `d`, and type what it is said of as undecided, without a complete
/// check saying that too.
fn refused(scope: &Scope<'_>, out: &mut Vec<Diag>, d: Diag) -> Ty {
    out.push(d);
    scope.undecided.set(scope.undecided.get() + 1);
    Ty::Unknown
}

/// In a complete check, say that `ty`, one of several types, is where only
/// one will do: an operand, a condition, an index or a sequence. Not a
/// mistake for certain, since the one it is when it runs may be the one.
fn mixed(scope: &Scope<'_>, out: &mut Vec<Diag>, span: Span, ty: &Ty) {
    if scope.complete && matches!(ty, Ty::Either(_)) {
        out.push(
            Diag::new(span, "this is one of several types, and only one will do here")
                .about(ty.describe())
                .note("a complete check holds every expression to a type known at load"),
        );
        scope.undecided.set(scope.undecided.get() + 1);
    }
}

/// A condition, of an `if` item or expression, which is true or false.
///
/// `span` is where the evaluator says it, which is the whole `if` for an
/// expression and the condition for an item.
fn condition(scope: &Scope<'_>, c: &Expr, span: Span, out: &mut Vec<Diag>) {
    let t = synth(scope, c, out);
    mixed(scope, out, c.span, &t);
    if !matches!(t, Ty::Bool | Ty::Unknown | Ty::Either(_)) {
        out.push(Diag::new(span, format!("a condition is true or false, not {}", t.kind())).about(t.describe()));
    }
}

/// Where only a whole number will do -- an index, a count -- a number of
/// some known unit is refused, in the evaluator's words. One of unknown unit
/// may be a whole number when it runs, and is left alone.
fn whole(scope: &Scope<'_>, t: &Ty, span: Span, what: &str, out: &mut Vec<Diag>) {
    // A number with no unit could be whole, and is taken where it is; a
    // complete check holds it to being one.
    if let Ty::Num(UnitOf::Known(u)) = t
        && (*u != Unit::None || scope.complete)
    {
        out.push(
            Diag::new(span, crate::env::not_whole(what, &t.describe()))
                .about(t.describe())
                .help("`floor` or `round` makes one, and a prop or slot that holds one says `int`"),
        );
    }
}

/// A call: a function from the closed set, or a tagged value.
fn call(scope: &Scope<'_>, name: &str, args: &[Expr], span: Span, out: &mut Vec<Diag>) -> Ty {
    if !FUNCTIONS.contains(&name) {
        let tys: Vec<Ty> = args.iter().map(|a| synth(scope, a, out)).collect();
        // An event the file declares carries what it says it does.
        if let Some((_, wants)) = scope.events.iter().find(|(n, _)| n == name) {
            if tys.len() != wants.len() {
                out.push(
                    Diag::new(span, format!("`{name}` carries {}, and this gives it {}", count(wants.len()), count(tys.len())))
                        .about("the wrong number of values"),
                );
            }
            for ((a, got), want) in args.iter().zip(&tys).zip(wants) {
                if !fits(got, want, scope.complete) {
                    let (w, g) = Ty::contrasted(want, got);
                    out.push(Diag::new(a.span, format!("`{name}` carries {w} here, and this is {g}")).about(got.describe()));
                }
            }
        }
        return Ty::Tagged(name.to_string(), tys);
    }

    let tys: Vec<Ty> = args.iter().map(|a| synth(scope, a, out)).collect();
    // A colour function: `env::colour_call` says what each argument is.
    if let Some(wants) = crate::env::colour_function(name) {
        let arity = wants.len();
        if tys.len() != arity {
            out.push(
                Diag::new(span, format!("`{name}` takes {arity} arguments, given {}", tys.len()))
                    .about("the wrong number of arguments"),
            );
        }
        for ((a, t), w) in args.iter().zip(&tys).zip(wants) {
            if let Err(d) = satisfies(&w.want, t, &format!("`{name}`'s {}", w.what), a.span) {
                out.push(d);
            }
        }
        return Ty::Colour;
    }
    // Which arguments are numbers, in the evaluator's sentence for one that
    // is not. `fill` repeats anything a number of times, and `sin` and `cos`
    // take an angle, said below.
    let numeric = |i: usize| match name {
        "sin" | "cos" => false,
        "fill" => i == 1,
        _ => true,
    };
    for (_, (a, t)) in args.iter().zip(&tys).enumerate().filter(|(i, _)| numeric(*i)) {
        mixed(scope, out, a.span, t);
        if !(t.numeric() || matches!(t, Ty::Unknown | Ty::Either(_))) {
            out.push(Diag::new(a.span, format!("expected a number, found {}", t.kind())).about(t.describe()));
        }
    }
    // A count and a number of places are whole.
    match name {
        "fill" => {
            if let (Some(a), Some(t)) = (args.get(1), tys.get(1)) {
                whole(scope, t, a.span, "a count", out);
            }
        }
        "fixed" | "signed" => {
            for ((a, t), what) in args.iter().zip(&tys).skip(1).zip(["a count of places", "a width"]) {
                whole(scope, t, a.span, what, out);
            }
        }
        _ => {}
    }
    let mut arity = |want: usize| {
        if tys.len() != want {
            out.push(
                Diag::new(span, format!("`{name}` takes {want} arguments, given {}", tys.len()))
                    .about("the wrong number of arguments"),
            );
        }
    };
    match name {
        "fixed" | "signed" => {
            if !(2..=3).contains(&tys.len()) {
                out.push(
                    Diag::new(span, format!("`{name}` takes a number, a count of places and, optionally, a width"))
                        .about("the wrong number of arguments"),
                );
            }
        }
        "lerp" | "clamp" => arity(3),
        "min" | "max" | "fill" => arity(2),
        _ => arity(1),
    }

    match name {
        "fixed" | "signed" => Ty::Str,
        "fill" => match tys.first() {
            Some(t) => Ty::List(Box::new(t.clone())),
            None => Ty::Unknown,
        },
        // An angle in, a ratio out. The argument's want is the reason `sin`
        // and `cos` stopped taking a bare number.
        "sin" | "cos" => {
            if let (Some(a), Some(ty)) = (args.first(), tys.first())
                && let Err(d) = satisfies(&Want::Angle, ty, &format!("`{name}`'s argument"), a.span)
            {
                out.push(d.help("an angle is written in degrees, `55deg`"));
            }
            Ty::num(Unit::None)
        }
        "sqrt" => Ty::num(Unit::None),
        // A whole number from a bare one; from a measured one it is still
        // measured, and so no whole number.
        "floor" | "round" if tys.first().is_some_and(|t| t.quantity() == Some(UnitOf::Known(Unit::None))) => Ty::Int,
        // Of whole numbers, a whole number.
        "min" | "max" | "abs" | "clamp" if !tys.is_empty() && tys.iter().all(|t| *t == Ty::Int) => Ty::Int,
        // The rest hand back what went in, measured the same way, which is
        // what `lerp(-180deg, 180deg, t)` being an angle depends on.
        _ => {
            let tys: Vec<Ty> = tys.iter().map(|t| t.quantity().map_or_else(|| t.clone(), Ty::Num)).collect();
            let (measured, fraction) = measured_args(name);
            let first = match tys.first() {
                Some(Ty::Num(UnitOf::Known(u))) => Some(*u),
                _ => None,
            };
            let mut mixed = false;
            for (i, (a, t)) in args.iter().zip(&tys).enumerate() {
                let Ty::Num(UnitOf::Known(u)) = *t else { continue };
                if i > 0
                    && i < measured
                    && let Some(p) = first
                    && u != p
                {
                    out.push(
                        Diag::new(a.span, mixed_args(name, p, u))
                            .about(u.quantity())
                            .and(args[0].span, p.quantity())
                            .note(format!("`{name}` needs what it compares measured the same way")),
                    );
                    mixed = true;
                }
                if fraction == Some(i) && u != Unit::None {
                    out.push(
                        Diag::new(a.span, measured_fraction(name, u))
                            .about(u.quantity())
                            .note("a fraction is 0 at the first end and 1 at the second"),
                    );
                    mixed = true;
                }
            }
            // An argument that is not a number leaves the result's unit
            // undecidable: asserting "bare number" there is the one place this
            // pass would report something it does not know, and it did.
            if mixed || tys.iter().any(|t| !matches!(t, Ty::Num(_))) {
                return Ty::Num(UnitOf::Unknown);
            }
            match tys.first() {
                Some(Ty::Num(u)) => Ty::Num(*u),
                _ => Ty::Num(UnitOf::Unknown),
            }
        }
    }
}

/// An operator, and the unit arithmetic that goes with it.
fn binary(
    scope: &Scope<'_>,
    op: &str,
    a: &Expr,
    b: &Expr,
    span: Span,
    out: &mut Vec<Diag>,
) -> Ty {
    let (x, y) = (synth(scope, a, out), synth(scope, b, out));
    binary_ty(scope, op, x, y, span, a.span, b.span, out)
}

/// `synth` in a normal check with only `vars` in scope, and a document of
/// these model slots and theme entries: the type of `e`, and whether the
/// pass says anything is wrong in it.
#[cfg(feature = "formal")]
pub(crate) fn synth_alone(vars: &[(String, Ty)], slots: &[(String, Ty)], theme: &[String], e: &Expr) -> (Ty, bool) {
    let mut scope = Scope { model: slots, locals: Vec::new(), uses: &[], inputs: &[], theme, events: &[], complete: false, undecided: Cell::new(0) };
    for (n, t) in vars {
        scope.push(n, t.clone());
    }
    let mut out = Vec::new();
    let t = synth(&scope, e, &mut out);
    (t, !out.is_empty())
}

/// `check`, complete or not, as `synth_alone` has the scope: whether it
/// says anything of `e` where `want` is wanted.
#[cfg(feature = "formal")]
pub(crate) fn check_alone(vars: &[(String, Ty)], slots: &[(String, Ty)], theme: &[String], want: &Want, e: &Expr, complete: bool) -> bool {
    let mut scope = Scope { model: slots, locals: Vec::new(), uses: &[], inputs: &[], theme, events: &[], complete, undecided: Cell::new(0) };
    for (n, t) in vars {
        scope.push(n, t.clone());
    }
    let mut out = Vec::new();
    check(&scope, e, want, "it", &mut out);
    !out.is_empty()
}

/// `count_end`, complete or not, over these names: whether it says
/// anything of `e` as a `for`'s end.
#[cfg(feature = "formal")]
pub(crate) fn count_end_alone(vars: &[(String, Ty)], slots: &[(String, Ty)], theme: &[String], e: &Expr, complete: bool) -> bool {
    let mut scope = Scope { model: slots, locals: Vec::new(), uses: &[], inputs: &[], theme, events: &[], complete, undecided: Cell::new(0) };
    for (n, t) in vars {
        scope.push(n, t.clone());
    }
    let mut out = Vec::new();
    count_end(&scope, e, &mut out);
    !out.is_empty()
}

/// `repetition_key`, complete or not, with `vars` in scope: whether it says
/// anything of `e` as a `for`'s key.
#[cfg(feature = "formal")]
pub(crate) fn repetition_key_alone(vars: &[(String, Ty)], slots: &[(String, Ty)], theme: &[String], e: &Expr, complete: bool) -> bool {
    let mut scope = Scope { model: slots, locals: Vec::new(), uses: &[], inputs: &[], theme, events: &[], complete, undecided: Cell::new(0) };
    for (n, t) in vars {
        scope.push(n, t.clone());
    }
    let mut out = Vec::new();
    repetition_key(&scope, e, &mut out);
    !out.is_empty()
}

/// `binary_ty` in a normal check with nothing in scope: the type of
/// `x op y`, and whether the pass says anything is wrong with it.
#[cfg(feature = "formal")]
pub(crate) fn binary_alone(op: &str, x: Ty, y: Ty) -> (Ty, bool) {
    let scope = Scope { model: &[], locals: Vec::new(), uses: &[], inputs: &[], theme: &[], events: &[], complete: false, undecided: Cell::new(0) };
    let mut out = Vec::new();
    let t = binary_ty(&scope, op, x, y, Span::default(), Span::default(), Span::default(), &mut out);
    (t, !out.is_empty())
}

/// The type of `x op y`, saying what is wrong with it into `out`: the
/// operator's rule over the types its operands synthesized, `a` and `b`
/// being where they are written.
#[allow(clippy::too_many_arguments)]
pub(crate) fn binary_ty(scope: &Scope<'_>, op: &str, x: Ty, y: Ty, span: Span, a: Span, b: Span, out: &mut Vec<Diag>) -> Ty {
    let cannot = |x: &Ty, y: &Ty| Diag::new(span, format!("cannot apply `{op}` to {} and {}", x.kind(), y.kind()));

    match op {
        "and" | "or" => {
            for (side, t) in [(a, &x), (b, &y)] {
                mixed(scope, out, side, t);
                if !matches!(t, Ty::Bool | Ty::Unknown | Ty::Either(_)) {
                    out.push(Diag::new(side, format!("expected true or false, found {}", t.kind())).about(t.describe()));
                }
            }
            return Ty::Bool;
        }
        // Two of anything compare, but a number inside each, in the same
        // place, is held to one quantity, as two numbers are: the evaluator
        // refuses `[1px] == [1deg]` by `Value::mismatch`, and this by the
        // same rule over types.
        "==" | "!=" if !(x.numeric() && y.numeric()) => {
            if let Some((p, q)) = x.mismatch(&y) {
                out.push(
                    Diag::new(span, format!("{} and {} are not the same quantity", p.quantity(), q.quantity()))
                        .about(p.quantity())
                        .and(b, q.quantity())
                        .note(format!("`{op}` compares the numbers in each, place by place")),
                );
            }
            return Ty::Bool;
        }
        // Scaling a finish or a colour turns its light down and is not
        // arithmetic on a number. It is by a factor, a number with no unit,
        // as the evaluator has it: a colour times a length is nothing.
        "*" if matches!((&x, &y), (Ty::Finish | Ty::Colour, _) | (_, Ty::Finish | Ty::Colour))
            && (factor(&x) || factor(&y)) =>
        {
            return if x == Ty::Finish || y == Ty::Finish { Ty::Finish } else { Ty::Colour };
        }
        // An albedo scales whichever it is, a gradient stop by stop, and is
        // still an albedo.
        "*" if (x.is_gradient() && factor(&y)) || (y.is_gradient() && factor(&x)) => {
            return Ty::gradient();
        }
        "*" if (x == Ty::albedo() && factor(&y)) || (y == Ty::albedo() && factor(&x)) => {
            return Ty::albedo();
        }
        "+" if x.is_text() && y.is_text() => return Ty::Str,
        // `vertical(own - 48px)`: a travel of the control's own length less a
        // thumb's, the one sum a name is in.
        "-" if x == Ty::Ident("own".into()) && matches!(y, Ty::Num(UnitOf::Known(Unit::Px)) | Ty::Unknown) => {
            return Ty::Tagged("own".into(), vec![y]);
        }
        _ => {}
    }

    let ordering = matches!(op, "<" | "<=" | ">" | ">=" | "==" | "!=");
    let (Some(ux), Some(uy)) = (x.quantity(), y.quantity()) else {
        // One of several may be a number when it runs, and a complete check
        // says this is undecided rather than that it is wrong.
        if [&x, &y].iter().any(|t| matches!(t, Ty::Unknown | Ty::Either(_))) {
            if ordering {
                mixed(scope, out, a, &x);
                mixed(scope, out, b, &y);
            }
            return if ordering { Ty::Bool } else { Ty::Unknown };
        }
        // The evaluator's sentence, so a branch that runs says it once.
        let d = cannot(&x, &y).about(x.describe()).and(b, y.describe());
        return match ordering {
            true => {
                out.push(d);
                Ty::Bool
            }
            false => refused(scope, out, d),
        };
    };
    // Two whole numbers added, taken away or multiplied are a whole number;
    // divided, they are a number, since `7 / 2` is `3.5`.
    if x == Ty::Int && y == Ty::Int && matches!(op, "+" | "-" | "*") {
        return Ty::Int;
    }
    match op {
        // A comparison is between two of the same thing, as a sum is:
        // `10px < 5deg` and `10px == 5` have no answer worth giving.
        _ if ordering => {
            if let (UnitOf::Known(p), UnitOf::Known(q)) = (ux, uy)
                && p != q
            {
                out.push(
                    Diag::new(span, format!("{} and {} are not the same quantity", p.quantity(), q.quantity()))
                        .about(p.quantity())
                        .and(b, q.quantity())
                        .note(format!("`{op}` needs both sides measured the same way")),
                );
            }
            Ty::Bool
        }
        // A sum is of two of the same thing, and a bare number is not the
        // same thing as a length: `10px + 5` is refused, as `10px + 5deg` is.
        "+" | "-" => match (ux, uy) {
            (UnitOf::Known(p), UnitOf::Known(q)) if p != q => {
                out.push(
                    Diag::new(span, format!("{} and {} are not the same quantity", p.quantity(), q.quantity()))
                        .about(p.quantity())
                        .and(b, q.quantity())
                        .note(format!("`{op}` needs both sides measured the same way")),
                );
                Ty::Num(UnitOf::Unknown)
            }
            (UnitOf::Known(p), _) | (_, UnitOf::Known(p)) => Ty::num(p),
            _ => Ty::Num(UnitOf::Unknown),
        },
        // A quantity times a bare number is that quantity; two quantities
        // multiplied is an area, which nothing here has a use for.
        "*" => match (ux, uy) {
            (UnitOf::Known(p), UnitOf::Known(q)) if p != Unit::None && q != Unit::None => {
                out.push(
                    Diag::new(span, format!("{} times {} is not a quantity this language has", p.quantity(), q.quantity()))
                        .about(p.quantity())
                        .and(b, q.quantity())
                        .note("a measurement is scaled by a bare number"),
                );
                Ty::Num(UnitOf::Unknown)
            }
            (UnitOf::Known(Unit::None), UnitOf::Known(q)) => Ty::num(q),
            (UnitOf::Known(p), UnitOf::Known(_)) => Ty::num(p),
            _ => Ty::Num(UnitOf::Unknown),
        },
        // Like over like is a ratio; a measurement over a bare number is that
        // measurement; a bare number over a measurement is an inverse of it,
        // which is not a quantity this language has. `env::binary` divides by
        // the same rule, and has to -- a pass that typed `20px / 2px` as a
        // ratio while the evaluator made it a length would report a document
        // that works.
        "/" => match (ux, uy) {
            (UnitOf::Known(p), UnitOf::Known(q)) if p == q => Ty::num(Unit::None),
            (UnitOf::Known(p), UnitOf::Known(Unit::None)) => Ty::num(p),
            (UnitOf::Known(p), UnitOf::Known(q)) => {
                out.push(
                    Diag::new(span, format!("{} divided by {} is not a quantity this language has", p.quantity(), q.quantity()))
                        .about(p.quantity())
                        .and(b, q.quantity())
                        .note("like over like is a ratio, and a measurement is scaled by a bare number"),
                );
                Ty::Num(UnitOf::Unknown)
            }
            _ => Ty::Num(UnitOf::Unknown),
        },
        _ => Ty::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------

/// Verify an expression against what its position wants.
pub fn check(scope: &Scope<'_>, e: &Expr, want: &Want, name: &str, out: &mut Vec<Diag>) {
    check_as(scope, e, want, name, &format!("`{name}`"), out)
}

/// [`check`], with what a mistake in the value's type calls the position:
/// `subject`, where `check` says the property's name.
fn check_as(scope: &Scope<'_>, e: &Expr, want: &Want, name: &str, subject: &str, out: &mut Vec<Diag>) {
    match (&e.kind, want) {
        // Both arms of a conditional are in the position the whole is, so a
        // bad one is refused where it is written rather than at the `if`.
        (ExprKind::Cond(c, a, b), _) => {
            condition(scope, c, e.span, out);
            check_as(scope, a, want, name, subject, out);
            check_as(scope, b, want, name, subject, out);
            // Its type, which the evaluator holds what it makes as, is not
            // otherwise worked out here. Said of nothing: the arms are.
            let undecided = scope.undecided.get();
            synth(scope, e, &mut Vec::new());
            scope.undecided.set(undecided);
        }

        // A count written as a number is known where it is written, and which
        // numbers are counts is `build.rs`'s to say, for the reader too.
        (ExprKind::Int(n), Want::Int) if matches!(name, "steps" | "lines" | "seed") => {
            let refused = match name {
                "steps" => crate::build::steps_count(*n, e.span).err(),
                "lines" => crate::build::lines_count(*n, e.span).err(),
                _ => crate::build::seed_of(*n, e.span).err(),
            };
            out.extend(refused);
        }

        // A bare name is only a word once something says which words there are.
        (ExprKind::Name(n), Want::OneOf(names)) if scope.get(n).is_none() => {
            if !names.contains(&n.as_str()) {
                out.push(
                    Diag::new(e.span, format!("`{name}` has no setting `{n}`"))
                        .about("not one of this property's settings")
                        .did_you_mean(n, names.iter().copied())
                        .note(format!("available: {}", names.join(" "))),
                );
            }
        }

        // A tagged call: the tag, the arity and each argument's own want all
        // come from the position.
        (ExprKind::Call(tag, args), Want::Profile) if !FUNCTIONS.contains(&tag.as_str()) => {
            tagged(scope, tag, args, e.span, name, PROFILE_FORMS, out);
        }
        (ExprKind::Call(tag, args), Want::Motion) if !FUNCTIONS.contains(&tag.as_str()) => {
            tagged(scope, tag, args, e.span, name, MOTION_FORMS, out);
        }
        (ExprKind::Name(n), Want::Motion) if scope.get(n).is_none() => {
            if n != "none" {
                out.push(
                    Diag::new(e.span, motion_forms(name))
                        .about("not a motion")
                        .did_you_mean(n, ["none", "spring"]),
                );
            }
        }
        (ExprKind::Call(tag, args), Want::Travel) if !FUNCTIONS.contains(&tag.as_str()) => {
            tagged(scope, tag, args, e.span, name, TRAVEL_FORMS, out);
        }
        (ExprKind::Name(n), Want::Profile) if scope.get(n).is_none() => {
            if n != "flat" && n != "dome" {
                out.push(
                    Diag::new(e.span, profile_forms(name))
                        .about("not a profile")
                        .did_you_mean(n, ["flat", "dome", "bevel", "groove", "cylinder", "edge"]),
                );
            }
        }

        // A record where a finish is wanted is a finish written out.
        (ExprKind::Record(fs), Want::Finish) => {
            // Said of the whole finish, where the reader says it, and so not
            // again of its field.
            let unknown = unknown_material(scope, &synth(scope, e, &mut Vec::new()), e.span);
            let said = unknown.is_some();
            out.extend(unknown);
            for (field, value) in fs {
                match schema::FINISH.iter().find(|p| p.name.name() == field) {
                    Some(_) if said && field == "material" => {}
                    Some(p) => check(scope, value, &p.want, field, out),
                    None => out.push(
                        Diag::new(value.span, format!("a finish has no `{field}`"))
                            .about("not a term of a surface")
                            .did_you_mean(field, schema::FINISH.iter().map(|p| p.name.name()))
                            .note("a finish is `albedo`, `emission` and `material`, in any order"),
                    ),
                }
            }
        }

        // A gradient is the one form `albedo` takes besides a colour.
        (ExprKind::Call(tag, args), Want::Albedo) if tag == "linear" => {
            if let [angle, from, to] = &args[..] {
                check(scope, angle, &Want::Angle, "a gradient's angle", out);
                check(scope, from, &Want::Colour, name, out);
                check(scope, to, &Want::Colour, name, out);
            } else {
                out.push(
                    Diag::new(e.span, format!("`albedo` is a colour or `linear(angle, from, to)`, found `linear(…)` with {} arguments", args.len()))
                        .about("the wrong number of arguments"),
                );
            }
        }
        (ExprKind::Tuple(xs), Want::Edges | Want::Pair | Want::Corners) => {
            let each = match want {
                Want::Edges | Want::Corners => Want::Length,
                _ => Want::Dim,
            };
            for x in xs {
                check(scope, x, &each, name, out);
            }
            // How many a literal holds is known here, and the readers' words
            // for too many or too few are `props.rs`'s.
            let n = xs.len();
            let refused = match want {
                Want::Pair if n != 2 => {
                    Some(Diag::new(e.span, format!("`{name}` is two lengths, and this is a tuple of {n}")).about(format!("a tuple of {n}")))
                }
                Want::Edges if !matches!(n, 1 | 2 | 4) => {
                    Some(Diag::new(e.span, format!("`{name}` takes one, two or four lengths, given {n}")))
                }
                Want::Corners if n != 4 => Some(
                    Diag::new(e.span, format!("`{name}` takes one length or four, given {n}"))
                        .note("four go round from the top left: `(12px, 2px, 12px, 2px)`"),
                ),
                _ => None,
            };
            out.extend(refused);
        }
        (ExprKind::Tuple(xs), Want::Outline) => {
            if let [width, finish] = &xs[..] {
                check(scope, width, &Want::Length, name, out);
                check(scope, finish, &Want::Finish, name, out);
            } else {
                out.push(
                    Diag::new(e.span, format!("`{name}` is a width and a finish"))
                        .about("not a width and a finish")
                        .note("`border = (1px, theme.bg_panel)`"),
                );
            }
        }

        // An empty list takes its element type from the position, so there is
        // nothing to disagree with.
        (ExprKind::List(xs), Want::List | Want::Animates) if xs.is_empty() => {}

        // Carves written out: how many is known here, and too many is said
        // in the reader's words, which say that before what each carve is.
        (ExprKind::List(xs), Want::Carve) if xs.len() > MAX_CARVES => {
            synth(scope, e, out);
            out.push(Diag::new(e.span, format!("a box has {} carves, and the most is {MAX_CARVES}", xs.len())));
        }

        // Everything else: synthesize, and see whether it fits. A material
        // named by a name or a string is said in the words that know what
        // is in scope, which `satisfies` has not.
        _ => {
            let ty = synth(scope, e, out);
            match satisfies(want, &ty, subject, e.span) {
                Err(d) => out.push(match want {
                    Want::Finish => unknown_material(scope, &ty, e.span).unwrap_or(d),
                    Want::Material => not_material(scope, &ty, e.span).unwrap_or(d),
                    _ => d,
                }),
                Ok(()) => {
                    out.extend(could_be(scope, want, &ty, subject, e.span));
                    // How many carves a list holds is known where it is
                    // written, and not of one held in a binding.
                    if scope.complete
                        && *want == Want::Carve
                        && !matches!(e.kind, ExprKind::List(_))
                        && ty.members().iter().any(|m| matches!(m, Ty::List(_)))
                    {
                        out.push(
                            Diag::new(e.span, format!("a box has at most {MAX_CARVES} carves, and how many this list holds is known only where it is written"))
                                .about(ty.describe())
                                .note("a complete check holds every expression to a type known at load"),
                        );
                        scope.undecided.set(scope.undecided.get() + 1);
                    }
                }
            }
        }
    }
}

/// A material a finish of type `ty` names that the document has no such
/// name for, which is certain.
///
/// Said of the finish, at `span`, as the reader says it, so that a frame
/// saying it again is the same complaint: a value does not know where in a
/// record it was written.
fn unknown_material(scope: &Scope<'_>, ty: &Ty, span: Span) -> Option<Diag> {
    let named: Vec<Ty> = ty
        .members()
        .into_iter()
        .flat_map(|t| match t {
            Ty::Record(fields) => fields.into_iter().filter(|(f, _)| f == "material").map(|(_, t)| t).collect(),
            _ => Vec::new(),
        })
        .collect();
    named.iter().find_map(|t| not_material(scope, t, span))
}

/// What is wrong with `ty` where a material goes, which nothing but a
/// material is: a name bound to none is one there is none of, and a string
/// names nothing. Said in the reader's words, so a frame saying it again is
/// the same complaint.
fn not_material(scope: &Scope<'_>, ty: &Ty, span: Span) -> Option<Diag> {
    ty.members().into_iter().find_map(|t| match t {
        Ty::Ident(n) => {
            let mut names: Vec<&str> = Vec::new();
            for (k, _) in scope.locals.iter().filter(|(_, t)| *t == Ty::Material) {
                if !names.contains(&k.as_str()) {
                    names.push(k);
                }
            }
            Some(
                crate::props::no_material(span, &n)
                    .did_you_mean(&n, names.iter().copied())
                    .note(format!("in scope: {}", names.join(" "))),
            )
        }
        Ty::Lit(text) => Some(crate::props::material_string(span, &text)),
        Ty::Str => Some(crate::props::material_string(span, "name")),
        _ => None,
    })
}

/// What a complete check says of a value `satisfies` lets through because
/// it could be right: a word or a string of unknown text where only some
/// are taken.
fn could_be(scope: &Scope<'_>, want: &Want, ty: &Ty, subject: &str, span: Span) -> Option<Diag> {
    let members = ty.members();
    if !scope.complete {
        return None;
    }
    // Where only some words are taken, and so some strings: `auto` for a
    // length, `none` for an edge.
    let some_words = matches!(
        want,
        Want::OneOf(_)
            | Want::Profile
            | Want::Travel
            | Want::Extent
            | Want::Grain
            | Want::Motion
            | Want::Dim
            | Want::Pair
            | Want::Edge
    );
    let some_strings = matches!(want, Want::OneOf(_));
    let takes = match want {
        Want::OneOf(_) => "is one of its settings",
        _ => "takes only some",
    };
    // A form's arguments, held in its type, each where its place is.
    for m in &members {
        if let Ty::Tagged(tag, args) = m
            && let Some(wants) = form_wants(want, tag)
            && let Some(d) = args.iter().zip(wants).find_map(|(a, (w, s))| could_be(scope, w, a, s, span))
        {
            return Some(d);
        }
    }
    // A pair's, edges' or corners' tuple, held in its type, each element
    // where `satisfies` holds it: the model's `Ty.sure` under `Want.each`.
    let each = match want {
        Want::Pair => Some(Want::Dim),
        Want::Edges | Want::Corners => Some(Want::Length),
        _ => None,
    };
    if let Some(each) = each {
        for m in &members {
            if let Ty::Tuple(ts) = m
                && let Some(d) = ts.iter().find_map(|t| could_be(scope, &each, t, subject, span))
            {
                return Some(d);
            }
        }
    }
    // A carve's fields, held in its type, each where its want is; a list's
    // carves are each of its members.
    if *want == Want::Carve {
        let carves = members.iter().flat_map(|m| match m {
            Ty::List(each) => each.members(),
            m => vec![m.clone()],
        });
        for m in carves {
            if let Ty::Record(fields) = &m
                && let Some(d) = fields.iter().find_map(|(field, t)| {
                    could_be(scope, &carve_want(field)?, t, &format!("a carve's `{field}`"), span)
                })
            {
                return Some(d);
            }
        }
    }
    // Some word, where a spring moves only five.
    if *want == Want::Animates
        && members.iter().any(|m| matches!(m, Ty::List(each) if each.members().contains(&Ty::Word)))
    {
        return Some(
            Diag::new(span, format!("{}, and this could be any word", spring_moves()))
                .about("a word")
                .help("say which in its type: `moves: [elevation | shape]`"),
        );
    }
    if some_words && members.contains(&Ty::Word) {
        return Some(
            Diag::new(span, format!("{subject} {takes}, and this could be any word"))
                .about("a word")
                .note("a prop or slot typed by its default holds whichever word it is given")
                .help("say which words in its type: `align: start | center | end = center`"),
        );
    }
    if let Some(d) = maybe_fraction(want, ty, subject, span) {
        return Some(d);
    }
    if some_strings && members.contains(&Ty::Str) {
        return Some(
            Diag::new(span, format!("{subject} {takes}, and this could be any string"))
                .about("a string")
                .note("a string's text is known only where it is written whole, as \"center\""),
        );
    }
    None
}

/// What a spring moves, in the reader's words.
fn spring_moves() -> String {
    let words: Vec<&str> = Animates::NAMED.iter().map(|(n, _)| *n).collect();
    format!("a spring moves {}", words.join(", "))
}

/// What a `for`'s count calls either of its ends, here and where it runs.
pub(crate) const END: &str = "a `for`'s end";

/// One end of a `for`'s count, which is a whole number as a property's is,
/// and is checked by `check`, the model's `checkAt .int`, in words of its
/// own.
fn count_end(scope: &Scope<'_>, x: &Expr, out: &mut Vec<Diag>) {
    check_as(scope, x, &Want::Int, END, END, out)
}

/// A `for`'s `key`, which names a repetition by `Value::identity`: a
/// number, a string, a flag or a name, in the evaluator's sentence for any
/// other. One of several is each of them, as where a property reads it.
fn repetition_key(scope: &Scope<'_>, k: &Expr, out: &mut Vec<Diag>) {
    let t = synth(scope, k, out);
    let keyless = |m: &Ty| {
        matches!(m, Ty::Colour | Ty::Finish | Ty::Material | Ty::List(_) | Ty::Tuple(_) | Ty::Record(_) | Ty::Tagged(..))
    };
    if let Some(m) = t.members().iter().find(|m| keyless(m)) {
        out.push(
            Diag::new(k.span, format!("a `for` key is a number, a string or a name, and this is {}", m.describe()))
                .about("not a key"),
        );
    }
}

/// Where a whole number is wanted, alone, as an id's index or as a carve's
/// `by`: the complaint for a number with no unit there, which could be one
/// or not, in the words a normal check once used for it.
fn maybe_fraction(want: &Want, ty: &Ty, subject: &str, span: Span) -> Option<Diag> {
    let bare = Ty::num(Unit::None);
    match want {
        Want::Int => ty.members().contains(&bare).then(|| {
            Diag::new(span, crate::env::not_whole(subject, &bare.describe())).about(bare.describe())
        }),
        Want::Ident => ty.members().iter().find_map(|m| match m {
            Ty::Tuple(ts) if ts.len() == 2 => maybe_fraction(&Want::Int, &ts[1], "an index", span),
            _ => None,
        }),
        Want::Carve => ty.members().iter().find_map(|m| match m {
            Ty::List(each) => maybe_fraction(want, each, subject, span),
            Ty::Tuple(ts) => ts.iter().find_map(|t| maybe_fraction(want, t, subject, span)),
            Ty::Record(fs) => fs.iter().find(|(k, _)| k == "by").and_then(|(_, t)| maybe_fraction(&Want::Ident, t, subject, span)),
            _ => None,
        }),
        _ => None,
    }
}

/// How a property's call forms read in a message.
fn forms(name: &str, tags: &[(&str, &[(Want, &str)])]) -> String {
    match tags.first().map(|(t, _)| *t) {
        Some("bevel") => profile_forms(name),
        Some("spring") => motion_forms(name),
        _ => format!("`{name}` is vertical(d) or horizontal(d)"),
    }
}

/// The sentence for a `profile` that is none of its forms, shared with the
/// reader so the two count as one complaint.
pub fn profile_forms(name: &str) -> String {
    format!(
        "`{name}` is flat, dome, dome(angle), bevel(w), groove(w), cylinder(axis), cylinder(axis, angle), edge(side) or edge(top, right, bottom, left)"
    )
}

/// The sentence for a `transition` that is none of its forms, shared with
/// the reader so the two count as one complaint.
pub fn motion_forms(name: &str) -> String {
    format!("`{name}` is none, spring(time) or spring(time, bounce)")
}

/// A form's arguments' wants and their names in a sentence, by the form's
/// tag: what `tagged` holds a form written to, `satisfies` holds a form's
/// type to, and the readers read by.
type Forms = &'static [(&'static str, &'static [(Want, &'static str)])];

const PROFILE_FORMS: Forms = &[
    ("bevel", &[(Want::Length, "a profile's width")]),
    ("groove", &[(Want::Length, "a profile's width")]),
    ("dome", &[(Want::Angle, "a dome's rim")]),
    ("cylinder", &[(Want::OneOf(&["horizontal", "vertical"]), "a cylinder's axis"), (Want::Angle, "a cylinder's rim")]),
    ("edge", &[
        (Want::Edge, "a side of an edge"),
        (Want::Edge, "a side of an edge"),
        (Want::Edge, "a side of an edge"),
        (Want::Edge, "a side of an edge"),
    ]),
];

const MOTION_FORMS: Forms = &[("spring", &[(Want::Duration, "a spring's time"), (Want::Ratio, "a spring's bounce")])];

const GRAIN_FORMS: Forms = &[("linear", &[(Want::Angle, "a grain's direction")])];

const TRAVEL_FORMS: Forms = &[
    ("vertical", &[(Want::Extent, "a travel's distance")]),
    ("horizontal", &[(Want::Extent, "a travel's distance")]),
];

/// The wants of form `tag`'s arguments where `want` is wanted, if `want`
/// has forms and `tag` is one.
pub(crate) fn form_wants(want: &Want, tag: &str) -> Option<&'static [(Want, &'static str)]> {
    let forms = match want {
        Want::Profile => PROFILE_FORMS,
        Want::Motion => MOTION_FORMS,
        Want::Travel => TRAVEL_FORMS,
        Want::Grain => GRAIN_FORMS,
        _ => return None,
    };
    forms.iter().find(|(t, _)| *t == tag).map(|(_, wants)| *wants)
}

/// Every word the language gives some place, of every element's and the
/// scene's properties, a material's fields and the forms' arguments: what a
/// word written anywhere could be switched to.
pub(crate) fn every_word() -> &'static [&'static str] {
    static WORDS: std::sync::LazyLock<Vec<&'static str>> = std::sync::LazyLock::new(|| {
        let specs = std::iter::once(&schema::SCENE).chain(schema::ELEMENTS).flat_map(|e| e.props());
        let forms = [PROFILE_FORMS, MOTION_FORMS, GRAIN_FORMS, TRAVEL_FORMS].into_iter().flatten().flat_map(|(_, args)| args.iter());
        let wants = specs.chain(schema::MATERIAL.iter().copied()).map(|p| p.want).chain(forms.map(|(w, _)| *w));
        let mut words: Vec<&'static str> = wants.flat_map(schema::words).copied().collect();
        words.sort_unstable();
        words.dedup();
        words
    });
    &WORDS
}

/// A form's arguments' types held to its wants, as `tagged` holds them
/// where it is written: one at least, no more than it takes, an `edge` of
/// one side or four, and each satisfying its place's want.
fn form_args(tag: &str, args: &[Ty], wants: &[(Want, &str)], span: Span, none: impl Fn() -> Diag) -> Result<(), Diag> {
    if args.is_empty() {
        return Err(none().about("no arguments"));
    }
    if args.len() > wants.len() {
        let most = match wants.len() {
            1 => "one argument".to_string(),
            n => format!("at most {n} arguments"),
        };
        return Err(Diag::new(span, format!("`{tag}` takes {most}, given {}", args.len())).about("too many arguments"));
    }
    if tag == "edge" && matches!(args.len(), 2 | 3) {
        return Err(Diag::new(span, format!("`edge` takes one side or four, given {}", args.len()))
            .about("neither one side nor four"));
    }
    args.iter().zip(wants).try_for_each(|(t, (w, subject))| satisfies(w, t, subject, span))
}

/// An edge's record type held to what `props::edge_side` reads: `cove`,
/// `round` and `meet`, each a length or a percentage, and an optional
/// `angle` and `plateau_radius`, in its sentences.
fn edge_fields(fields: &[(String, Ty)], span: Span) -> Result<(), Diag> {
    for (key, t) in fields {
        match key.as_str() {
            "cove" | "round" | "meet" => measure(key, t, span)?,
            "angle" => satisfies(&Want::Angle, t, "an edge's `angle`", span)?,
            "plateau_radius" => satisfies(&Want::Length, t, "an edge's `plateau_radius`", span)?,
            other => {
                return Err(Diag::new(span, format!("an edge has no `{other}`"))
                    .did_you_mean(other, ["cove", "round", "meet", "angle", "plateau_radius"])
                    .note("an edge is `cove`, `round`, `meet`, and an optional `angle` and `plateau_radius`"));
            }
        }
    }
    for key in ["cove", "round", "meet"] {
        if !fields.iter().any(|(k, _)| k == key) {
            return Err(Diag::new(span, format!("an edge needs a `{key}`"))
                .note("an edge is `cove`, `round`, `meet`, and an optional `angle` and `plateau_radius`"));
        }
    }
    Ok(())
}

/// An edge's measure: a length or a percentage; an unknown is silence, and
/// one of several is each of them, as everywhere `satisfies` looks.
fn measure(key: &str, t: &Ty, span: Span) -> Result<(), Diag> {
    match t {
        Ty::Unknown => Ok(()),
        Ty::Either(ts) => ts.iter().try_for_each(|m| measure(key, m, span)),
        _ => match t.quantity() {
            Some(UnitOf::Unknown | UnitOf::Known(Unit::Px | Unit::Pct)) => Ok(()),
            _ => Err(Diag::new(span, format!("an edge's `{key}` is a length or a percentage, and this is {}", t.describe()))
                .about(t.describe())),
        },
    }
}

/// The complaint of a form given more arguments than it takes, which the
/// check pass and the reader both make.
pub(crate) fn too_many(tag: &str, given: usize, most: usize, span: Span, name: &str) -> Diag {
    let most = match most {
        1 => "one argument".to_string(),
        n => format!("at most {n} arguments"),
    };
    Diag::new(span, format!("`{tag}` takes {most}, given {given}"))
        .about("too many arguments")
        .note(format!("`{name} = {tag}(…)` is a name and one measurement"))
}

fn tagged(
    scope: &Scope<'_>,
    tag: &str,
    args: &[Expr],
    span: Span,
    name: &str,
    tags: &[(&str, &[(Want, &str)])],
    out: &mut Vec<Diag>,
) {
    let Some((_, wants)) = tags.iter().find(|(t, _)| *t == tag) else {
        // The same sentence the reader uses, word for word. Both are right
        // and both fire on a branch that runs, and two spellings of one
        // complaint is one too many -- the warnings are deduplicated by span
        // and message, so agreeing is what makes them one.
        out.push(
            Diag::new(span, forms(name, tags))
                .about("not one of this property's forms")
                .did_you_mean(tag, tags.iter().map(|(t, _)| *t)),
        );
        return;
    };
    // Every argument past the first is optional, and the first is not. A
    // form with none is the reader's sentence for a form it has not, so the
    // two are one complaint.
    if args.is_empty() {
        out.push(Diag::new(span, forms(name, tags)).about("no arguments"));
    }
    if args.len() > wants.len() {
        out.push(too_many(tag, args.len(), wants.len(), span, name));
    }
    // An edge is of one side, or of all four; the reader's sentence.
    if tag == "edge" && matches!(args.len(), 2 | 3) {
        out.push(
            Diag::new(span, format!("`edge` takes one side or four, given {}", args.len()))
                .about("neither one side nor four")
                .note("four are top, right, bottom and left; one is all four"),
        );
    }
    // The reader has the call's value and not its arguments' spans, so it
    // complains of an argument at the call. This does too, in its words, so
    // the two count as one complaint; the argument is pointed at beside it.
    for (a, (arg_want, subject)) in args.iter().zip(wants.iter()) {
        let ty = synth(scope, a, out);
        let held = satisfies(arg_want, &ty, subject, a.span);
        if held.is_ok() {
            out.extend(could_be(scope, arg_want, &ty, subject, a.span));
        }
        if let Err(d) = held {
            let mut d = Diag::new(span, d.message).and(a.span, ty.describe());
            match arg_want {
                Want::Length => d = d.help("a length is written `2px`"),
                Want::Angle => d = d.help("an angle is written in degrees, `55deg`"),
                Want::Duration => d = d.help("a time is written in milliseconds, `150ms`"),
                _ => {}
            }
            if let Want::OneOf(names) = arg_want
                && let Ty::Ident(n) = &ty
            {
                d = d.did_you_mean(n, names.iter().copied());
            }
            out.push(d);
        }
    }
}

/// Whether a synthesized type is one the position accepts.
///
/// `subject` is what the position is called in the sentence: "`radius`", or
/// "a profile's width" for an argument of a tagged call. The counterpart of
/// `props::Props::read`, which asks the same question of a value.
/// `Ty::Unknown` fits everything, on purpose.
/// What an icon's `weight` is, said of anything else, by this pass and the
/// reader alike.
pub const LINE_WEIGHT: &str = "an icon's `weight` is grid units, `2`, or pixels, `1.5px`";

/// What an edge property is, said of a record that is not the four edges;
/// `props` says it in the same words, so the two are one warning.
/// How a repeated control's id is written, for where a name is indexed.
pub const INDEXED_ID: &str = "a name has no elements; a repeated control's id is written `(cell, i)`";

/// Whether `t` is of what names an id: a name, a word or a string.
fn names_one(t: &Ty) -> bool {
    match t {
        Ty::Ident(_) | Ty::Word | Ty::Str | Ty::Lit(_) | Ty::Unknown => true,
        Ty::Either(ts) => ts.iter().all(names_one),
        _ => false,
    }
}

pub const EDGES_RECORD: &str = "edge lengths, or a record of `left`, `top`, `right` and `bottom`";

/// Whether a record's fields are the four edges, as `window.inset`'s are:
/// what an edge property takes whole.
fn is_edges(fields: &[(String, Ty)]) -> bool {
    fields.len() == 4 && ["left", "top", "right", "bottom"].iter().all(|n| fields.iter().any(|(k, _)| k == n))
}

/// A carve's field's want, if a carve has the field.
fn carve_want(field: &str) -> Option<Want> {
    match field {
        "by" => Some(Want::Ident),
        "gap" | "fillet" => Some(Want::Length),
        "edge" => Some(Want::Edge),
        _ => None,
    }
}

pub fn satisfies(want: &Want, ty: &Ty, subject: &str, span: Span) -> Result<(), Diag> {
    if matches!(ty, Ty::Unknown) {
        return Ok(());
    }
    // Some word is any of them, so only a position that takes no word at all
    // refuses it; a complete check asks which, in `check`.
    if *ty == Ty::Word {
        return match want {
            Want::OneOf(_)
            | Want::Ident
            | Want::Profile
            | Want::Travel
            | Want::Extent
            | Want::Grain
            | Want::Motion
            | Want::Dim
            | Want::Pair
            | Want::Edge
            | Want::Slot
            | Want::Payload => Ok(()),
            _ => Err(Diag::new(span, format!("{subject} takes no word, and this is one")).about("a word")),
        };
    }
    // One of several is each of them where it lands.
    if let Ty::Either(ts) = ty {
        return ts.iter().try_for_each(|t| satisfies(want, t, subject, span));
    }
    // A string of known text is a string, except where its text is matched
    // against the words a setting has.
    if let Ty::Lit(text) = ty {
        return match want {
            Want::OneOf(names) if !names.contains(&text.as_str()) => Err(Diag::new(
                span,
                format!("{subject} is one of {}, and this is \"{text}\"", names.join(", ")),
            )
            .about("not one of this property's settings")),
            _ => satisfies(want, &Ty::Str, subject, span),
        };
    }
    let no = |wanted: &str| {
        let d = Diag::new(span, format!("{subject} is {wanted}, and this is {}", ty.describe())).about(ty.describe());
        // A name bound nowhere is a word, which is more often a misspelt
        // or missing binding than a word meant.
        Err(match ty {
            Ty::Ident(n) => d.note(format!("no `let`, palette entry or prop in scope is named `{n}`, so it is read as a word")),
            _ => d,
        })
    };
    let number = |ok: &[Unit], wanted: &str| match ty.quantity() {
        Some(UnitOf::Unknown) => Ok(()),
        Some(UnitOf::Known(u)) if ok.contains(&u) => Ok(()),
        _ => no(wanted),
    };

    match want {
        Want::Ratio => number(&[Unit::None], "a number with no unit"),
        // A number with no unit could be whole; `could_be` says so where a
        // check is complete.
        Want::Int => match ty {
            Ty::Int | Ty::Num(UnitOf::Unknown | UnitOf::Known(Unit::None)) => Ok(()),
            Ty::Num(UnitOf::Known(_)) => {
                Err(Diag::new(span, crate::env::not_whole(subject, &ty.describe())).about(ty.describe()))
            }
            _ => no("a whole number"),
        },
        Want::Length => number(&[Unit::Px], "a length"),
        Want::Dim => match ty {
            Ty::Ident(n) if n == "auto" => Ok(()),
            _ => number(&[Unit::Px, Unit::Pct], "a length"),
        },
        Want::Angle => number(&[Unit::Deg], "an angle"),
        Want::Duration => number(&[Unit::Ms], "a time"),
        // Text is a string and only a string: a number is made one with
        // `"{n}"`, `fixed` or `signed`, and a word is quoted.
        Want::Str => match ty {
            Ty::Str => Ok(()),
            _ => no("a string"),
        },
        Want::Bool => match ty {
            Ty::Bool => Ok(()),
            _ => no("true or false"),
        },
        Want::Colour => match ty {
            Ty::Colour => Ok(()),
            _ => no("a colour"),
        },
        // A gradient's arguments, wherever it came from.
        Want::Albedo => match ty {
            Ty::Colour => Ok(()),
            Ty::Tagged(t, args) if t == "linear" => match &args[..] {
                [angle, from, to] => {
                    satisfies(&Want::Angle, angle, "a gradient's angle", span)?;
                    satisfies(&Want::Colour, from, subject, span)?;
                    satisfies(&Want::Colour, to, subject, span)
                }
                _ => Err(Diag::new(span, format!("`albedo` is a colour or `linear(angle, from, to)`, found `linear(…)` with {} arguments", args.len()))
                    .about("the wrong number of arguments")),
            },
            _ => no("a colour or `linear(angle, from, to)`"),
        },
        Want::Finish => match ty {
            Ty::Finish => Ok(()),
            // A record *is* a finish written out, each field held to the
            // term it is, wherever the record came from.
            Ty::Record(fields) => fields.iter().try_for_each(|(field, t)| {
                match schema::FINISH.iter().find(|p| p.name.name() == field) {
                    Some(p) => satisfies(&p.want, t, &format!("a finish's `{field}`"), span),
                    None => Err(Diag::new(span, format!("a finish has no `{field}`"))
                        .about("not a term of a surface")
                        .did_you_mean(field, schema::FINISH.iter().map(|p| p.name.name()))
                        .note("a finish is `albedo`, `emission` and `material`, in any order")),
                }
            }),
            Ty::Colour => Err(Diag::new(
                span,
                format!("{subject} takes a finish, and this is a bare colour"),
            )
            .about("a colour")
            .note(
                "a colour says nothing about what it is for; a finish says: \
                 `{ albedo = #3f3f3f }`, or `{ emission = #4fc3f7 * 6 }` for a light",
            )),
            _ => no("a finish"),
        },
        // Both left to the layout, as the reader takes it.
        Want::Pair if matches!(ty, Ty::Ident(n) if n == "auto") => Ok(()),
        // Each edge is a length, as one written in a list is.
        Want::Edges if matches!(ty, Ty::Record(_)) => match ty {
            Ty::Record(fields) if is_edges(fields) => fields
                .iter()
                .try_for_each(|(edge, t)| satisfies(&Want::Length, t, &format!("{subject}'s `{edge}`"), span)),
            _ => no(EDGES_RECORD),
        },
        // Each of them, whether one or a tuple, is what a tuple literal's
        // elements are held to above: a pair's may be a percentage of the
        // parent, and an edge's or a corner's are pixels. A square written as
        // one number is still a length, so the unit is held to the same rule
        // it is inside a list. A list holds as many as the reader reads, which
        // a list of any length may not.
        Want::Edges | Want::Pair | Want::Corners => {
            let (each, counts, wanted): (Want, &[usize], &str) = match want {
                Want::Pair => (Want::Dim, &[2], "two lengths"),
                Want::Edges => (Want::Length, &[1, 2, 4], "one, two or four lengths"),
                _ => (Want::Length, &[4], "one length or four"),
            };
            match ty {
                Ty::Tuple(ts) if counts.contains(&ts.len()) => ts.iter().try_for_each(|t| satisfies(&each, t, subject, span)),
                Ty::Num(_) | Ty::Int => satisfies(&each, ty, subject, span),
                _ => no(wanted),
            }
        }
        Want::List => match ty {
            Ty::List(_) => Ok(()),
            _ => no("a list"),
        },
        // Each element a name of what a spring moves, as the reader reads
        // it; some word could be one.
        Want::Animates => match ty {
            Ty::List(each) => each.members().iter().try_for_each(|m| match m {
                Ty::Ident(n) if Animates::NAMED.iter().any(|(name, _)| name == n) => Ok(()),
                Ty::Word | Ty::Unknown => Ok(()),
                Ty::Ident(n) => Err(Diag::new(span, format!("{}, and not `{n}`", spring_moves())).about(m.describe())),
                m => Err(Diag::new(span, format!("{}, and not {}", spring_moves(), m.kind())).about(m.describe())),
            }),
            _ => no("a list"),
        },
        // A material is a material: a name bound to none names none, and a
        // string names nothing, as the reader says.
        Want::Material => match ty {
            Ty::Material => Ok(()),
            Ty::Ident(n) => Err(crate::props::no_material(span, n)),
            Ty::Lit(text) => Err(crate::props::material_string(span, text)),
            Ty::Str => Err(crate::props::material_string(span, "name")),
            _ => no("a material"),
        },
        // `props::identifier` takes a string as readily as a name, and
        // either with a whole number, `(cell, i)`.
        Want::Ident => match ty {
            Ty::Ident(_) | Ty::Str => Ok(()),
            Ty::Tuple(ts) => match &ts[..] {
                [n, i] if names_one(n) => satisfies(&Want::Int, i, "an index", span),
                _ => no(crate::props::AN_ID),
            },
            _ => no(crate::props::AN_ID),
        },
        Want::OneOf(names) => match ty {
            Ty::Ident(n) if names.contains(&n.as_str()) => Ok(()),
            Ty::Ident(_) => no(&format!("one of {}", names.join(", "))),
            // A string matches by its text, which this pass does not have --
            // `for m in ["start", "center"] { row { justify = m } }` is the
            // shape, and the reader checks the value when it has one.
            Ty::Str => Ok(()),
            _ => no("a name"),
        },
        // A record type names every field its values have, so a field a
        // carve does not take is certain to be refused; one it needs and the
        // type lacks, the reader says.
        Want::Carve => match ty {
            // The reader's sentence for a record without the one field it
            // needs, which every value of the type is without too.
            Ty::Record(fields) if !fields.iter().any(|(k, _)| k == "by") => Err(Diag::new(span, "a carve needs a `by`")
                .about(ty.describe())
                .note("`by` is the id of the node whose outline is cut out")),
            Ty::Record(fields) => fields.iter().try_for_each(|(field, t)| {
                let Some(want) = carve_want(field) else {
                    return Err(Diag::new(span, format!("a carve has no `{field}`"))
                        .about("not a field of a carve")
                        .did_you_mean(field, ["by", "gap", "edge", "fillet"])
                        .note("a carve is `by`, and an optional `gap`, `edge` and `fillet`"));
                };
                satisfies(&want, t, &format!("a carve's `{field}`"), span)
            }),
            Ty::List(each) => {
                each.members().iter().try_for_each(|m| match m {
                    Ty::Record(_) => satisfies(want, m, subject, span),
                    Ty::Unknown => Ok(()),
                    m => Err(Diag::new(span, format!("a carve is a record, and this is {}", m.describe())).about(m.describe())),
                })
            }
            _ => no("a record, or a list of them"),
        },
        // `own`, and `own` less a length, which only a travel's reader reads.
        Want::Extent => match ty {
            Ty::Ident(n) if n == "own" => Ok(()),
            // `own` less a length, which is how the evaluator makes one: of
            // one length, and nothing else, the reader reads.
            Ty::Tagged(t, args) if t == "own" => match &args[..] {
                [a] if satisfies(&Want::Length, a, subject, span).is_ok() => Ok(()),
                _ => no("a length, `own`, or `own` less a length"),
            },
            _ => number(&[Unit::Px], "a length, `own`, or `own` less a length"),
        },
        Want::Edge => match ty {
            Ty::Record(fields) => edge_fields(fields, span),
            Ty::Ident(n) if n == "none" => Ok(()),
            _ => no("a record or `none`"),
        },
        // A name or a call of one of the forms, a call's arguments each held
        // to its place's want, wherever it came from.
        Want::Profile | Want::Travel | Want::Grain | Want::Motion => {
            let names = schema::words(*want);
            let tags: &[&str] = match want {
                Want::Profile => &["bevel", "groove", "dome", "cylinder", "edge"],
                Want::Travel => &["vertical", "horizontal"],
                Want::Grain => &["linear"],
                _ => &["spring"],
            };
            let forms = || {
                let calls = tags.iter().map(|t| format!("{t}(…)"));
                names.iter().map(|n| n.to_string()).chain(calls).collect::<Vec<_>>().join(", ")
            };
            match ty {
                Ty::Ident(n) if !names.contains(&n.as_str()) => Err(Diag::new(span, format!("{subject} is {}, and this is `{n}`", forms()))
                    .about("not one of its forms")
                    .did_you_mean(n, names.iter().chain(tags).copied())),
                Ty::Tagged(t, _) if !tags.contains(&t.as_str()) => Err(Diag::new(span, format!("{subject} is {}, and this is `{t}(…)`", forms()))
                    .about("not one of its forms")
                    .did_you_mean(t, tags.iter().copied())),
                // A form's arguments, held to its table as where it is
                // written, wherever the form came from.
                Ty::Tagged(t, args) => match form_wants(want, t) {
                    Some(wants) => form_args(t, args, wants, span, || Diag::new(span, format!("{subject} is {}, and this is `{t}()`", forms()))),
                    None => Ok(()),
                },
                Ty::Ident(_) => Ok(()),
                _ => no("a name or a call"),
            }
        }
        // A width and a finish, in that order, as one written is.
        Want::Outline => match &ty {
            Ty::Tuple(ts) if ts.len() == 2 => {
                satisfies(&Want::Length, &ts[0], subject, span)?;
                satisfies(&Want::Finish, &ts[1], subject, span)
            }
            _ => no("a width and a finish"),
        },
        Want::Refused(why) => Err(Diag::new(span, *why).about("not taken here")),
        // The document's business, not the element's.
        Want::Slot | Want::Payload => Ok(()),
        // The reader's sentence, so a branch that runs says it once.
        Want::LineWeight => match ty {
            _ if matches!(ty.quantity(), Some(UnitOf::Known(Unit::None | Unit::Px) | UnitOf::Unknown)) => Ok(()),
            _ => Err(Diag::new(span, LINE_WEIGHT).about(ty.describe())),
        },
    }
}

// ---------------------------------------------------------------------------
// The walk
// ---------------------------------------------------------------------------

/// Check a whole document, and hand back everything it found, and the types
/// the evaluator holds values as.
///
/// Reporting only: nothing here refuses a frame or drops a property.
///
/// `uses` are the components it can use, by element name, and `defs` the
/// definitions, by the name they are read through, as [`exports`] types them.
pub fn document(
    ast: &ast::Document,
    uses: &[(&str, &Component<'_>)],
    defs: &[(&str, Ty)],
    shared: &Shared<'_>,
    complete: bool,
) -> Checked {
    let mut out = Vec::new();

    // The model's slots are typed as they say, which is what makes
    // everything downstream of `model.x` decidable.
    let empty: Vec<(String, Ty)> = Vec::new();
    let mut model: Vec<(String, Ty)> = Vec::new();
    for (name, init, _, _, ty) in &ast.model {
        let scope = Scope { model: &empty, locals: Vec::new(), uses, inputs: &[], theme: shared.theme, events: &[], complete, undecided: Cell::new(0) };
        let t = slot_type(&scope, name, init, ty, &mut out);
        model.push((name.clone(), t));
    }
    let inputs: Vec<&str> =
        ast.model.iter().filter(|(_, _, _, f, _)| *f == ast::Flow::In).map(|(n, ..)| n.as_str()).collect();

    // A parameter a variable makes generic is opaque, which is what lets a
    // caller give it any type.
    for (p, var, at) in generics(ast, uses).misused {
        let name = match p {
            Param::Prop(i) => ast.props[i].0.as_str(),
            Param::Slot(i) => ast.model[i].0.as_str(),
        };
        out.push(
            Diag::new(at, format!("`{name}` is `{var}`, which is whatever its caller gives, and this uses it as one type"))
                .about(format!("a use of `{var}`"))
                .note("a parameter of a variable's type is only written by a control, compared, interpolated or passed on to a generic one")
                .help(format!("give `{name}` a type of its own if the component needs one")),
        );
    }

    let events = events(ast, &mut out);
    let mut scope = Scope { model: &model, locals: Vec::new(), uses, inputs: &inputs, theme: shared.theme, events: &events, complete, undecided: Cell::new(0) };
    // The prelude's palette is beneath every file's own names, and its
    // materials and the file's own are bound before anything made of them.
    for name in shared.palette {
        scope.push(name, Ty::Finish);
    }
    for name in shared.materials {
        scope.push(name, Ty::Material);
    }

    // Every scheme's blocks after the shared ones, each checked once.
    let blocks = || std::iter::once(&ast.shared).chain(&ast.schemes);
    // Everything the file binds, in the order it is bound, so a name read
    // before its turn can be told from a word. Definitions are first of all
    // but the theme, which they are made from.
    let made_from_theme = "the theme is bound before definitions, which may be made from it, so it cannot read them; definitions read the theme instead, `theme.bg_panel`";
    let in_order = "a file binds its palette, then its props, then its `let`s, each seeing only those before it; a colour or a size a palette is made from goes in `defs`, read as `name.x`";
    let mut later: Vec<(&str, &str, &str)> = defs.iter().map(|(n, _)| (*n, "definitions", made_from_theme)).collect();
    later.extend(
        blocks()
            .flat_map(|b| &b.palette)
            .map(|(n, _)| (n.as_str(), "a palette entry"))
            .chain(ast.props.iter().map(|(n, ..)| (n.as_str(), "a prop")))
            .chain(ast.lets.iter().map(|(n, _)| (n.as_str(), "a `let`")))
            .map(|(n, what)| (n, what, in_order)),
    );
    for p in blocks().flat_map(|b| &b.theme) {
        unbound_yet(&scope, &p.value, &later, &mut out);
        match shared.theme.contains(&p.name) {
            true => check(&scope, &p.value, &Want::Finish, &p.name, &mut out),
            false => out.push(crate::doc::unknown_theme_entry(p, shared.theme)),
        }
    }
    for (name, t) in defs {
        scope.push(name, t.clone());
    }
    for (name, e) in blocks().flat_map(|b| &b.palette) {
        unbound_yet(&scope, e, &later, &mut out);
        check(&scope, e, &Want::Finish, name, &mut out);
        scope.push(name, Ty::Finish);
    }
    // A name only some schemes give is one the others do not have, and a
    // file reading it works until the host switches.
    let [dark, light] = &ast.schemes;
    for (here, there, other) in [(dark, light, ast::Scheme::Light), (light, dark, ast::Scheme::Dark)] {
        for (name, e) in &here.palette {
            let given = |b: &ast::Blocks| b.palette.iter().any(|(n, _)| n == name);
            if !given(&ast.shared) && !given(there) {
                out.push(
                    Diag::new(e.span, format!("`{name}` is given for one scheme, so under {other} there is no `{name}`"))
                        .note(format!("give it in a shared `palette`, or in `palette {other}` as well")),
                );
            }
        }
    }
    // A prop is a `let` its caller may override, typed by what is written on
    // it or by its default.
    for (name, e, _, ty) in &ast.props {
        unbound_yet(&scope, e, &later, &mut out);
        let t = binding_type(&scope, name, e, ty, &mut out);
        #[cfg(feature = "formal")]
        crate::formal::typed(e, name, &t);
        scope.push(name, t);
    }
    for (name, e) in &ast.lets {
        unbound_yet(&scope, e, &later, &mut out);
        let t = synth(&scope, e, &mut out);
        #[cfg(feature = "formal")]
        crate::formal::typed(e, name, &t);
        scope.push(name, t);
    }
    for b in blocks() {
        fields(&scope, &b.lighting, schema::LIGHTING, "the rig has no", &mut out);
    }
    for (_, props, ..) in &ast.materials {
        fields(&scope, props, schema::MATERIAL, "a material has no", &mut out);
    }

    if let Some(scene) = &ast.scene {
        element_props(&scope, "scene", scene.span, &scene.props, &mut out);
        items(&mut scope, &scene.body, None, &mut out);
    }
    Checked { said: out }
}

/// Say each name `e` reads that the file binds, but not yet.
///
/// A file binds its palette, then its props, then its `let`s, each seeing
/// only those bound before it. A name read before its turn evaluates as the
/// bare word it is spelt as, which is not what was meant and fails, if at
/// all, far from here: `albedo = orange * 0.15` in a palette, with `orange` a
/// `let` below.
fn unbound_yet(scope: &Scope<'_>, e: &Expr, later: &[(&str, &str, &str)], out: &mut Vec<Diag>) {
    let mut walk = |x: &Expr| unbound_yet(scope, x, later, out);
    match &e.kind {
        ExprKind::Name(n) => {
            if scope.get(n).is_none()
                && let Some((_, what, why)) = later.iter().find(|(k, ..)| *k == n.as_str())
            {
                out.push(Diag::new(e.span, format!("`{n}` is not bound yet here")).about(format!("{what}, bound later")).note(*why));
            }
        }
        ExprKind::Num(..) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Hex(_) => {}
        ExprKind::Str { holes, .. } => holes.iter().for_each(walk),
        ExprKind::Field(base, _) | ExprKind::Unary(_, base) => walk(base),
        ExprKind::Index(a, b) | ExprKind::Binary(_, a, b) => {
            walk(a);
            walk(b);
        }
        ExprKind::Call(_, xs) | ExprKind::List(xs) | ExprKind::Tuple(xs) => xs.iter().for_each(walk),
        ExprKind::Record(fields) => fields.iter().for_each(|(_, x)| walk(x)),
        ExprKind::Cond(c, a, b) => {
            walk(c);
            walk(a);
            walk(b);
        }
    }
}

/// What definitions define, as the record they are read through: each
/// palette entry a finish, and each `let` what it evaluates to.
///
/// Says nothing: `document` checks the same module and says it there.
pub fn exports(ast: &ast::Document, defs: &[(&str, Ty)], shared: &Shared<'_>) -> Ty {
    let mut quiet = Vec::new();
    let mut scope = Scope { model: &[], locals: Vec::new(), uses: &[], inputs: &[], theme: shared.theme, events: &[], complete: false, undecided: Cell::new(0) };
    for name in shared.palette {
        scope.push(name, Ty::Finish);
    }
    for name in shared.materials {
        scope.push(name, Ty::Material);
    }
    for (name, t) in defs {
        scope.push(name, t.clone());
    }
    let mut fields = Vec::new();
    for (name, _) in std::iter::once(&ast.shared).chain(&ast.schemes).flat_map(|b| &b.palette) {
        if !fields.iter().any(|(k, _): &(String, Ty)| k == name) {
            fields.push((name.clone(), Ty::Finish));
        }
    }
    for (name, e) in &ast.lets {
        let t = synth(&scope, e, &mut quiet);
        scope.push(name, t.clone());
        fields.retain(|(k, _)| k != name);
        fields.push((name.clone(), t));
    }
    Ty::Record(fields)
}

/// The type written on a binding. A type names no binding, so this needs no
/// scope.
pub fn declared(t: &ast::TypeExpr) -> Ty {
    match &t.kind {
        ast::TypeKind::Name(n) => match n.as_str() {
            "str" => Ty::Str,
            "bool" => Ty::Bool,
            "colour" => Ty::Colour,
            "finish" => Ty::Finish,
            "material" => Ty::Material,
            "range" => Ty::range(),
            "gradient" => Ty::gradient(),
            "albedo" => Ty::albedo(),
            "number" => Ty::num(Unit::None),
            "int" => Ty::Int,
            "word" => Ty::Word,
            n => match Unit::from_suffix(n) {
                Some(Unit::Sp) => unreachable!("the parser refuses `sp` as a type"),
                Some(u) => Ty::num(u),
                None => Ty::Ident(n.to_string()),
            },
        },
        // Opaque inside its component: what it is, is the caller's.
        ast::TypeKind::Var(_) => Ty::Unknown,
        // Where it is usefully moved is the editor's, and holds nothing.
        ast::TypeKind::Spanned(of, ..) => declared(of),
        ast::TypeKind::Call(n, args) => Ty::Tagged(n.clone(), args.iter().map(declared).collect()),
        ast::TypeKind::Lit(text) => Ty::Lit(text.clone()),
        ast::TypeKind::List(each) => Ty::List(Box::new(declared(each))),
        ast::TypeKind::Tuple(each) => Ty::Tuple(each.iter().map(declared).collect()),
        ast::TypeKind::Record(fs) => Ty::Record(fs.iter().map(|(k, t)| (k.clone(), declared(t))).collect()),
        ast::TypeKind::Either(ts) => {
            let mut all: Vec<Ty> = Vec::new();
            for t in ts.iter().flat_map(|t| declared(t).members()) {
                if !all.contains(&t) {
                    all.push(t);
                }
            }
            match all.len() {
                1 => all.pop().expect("one"),
                _ => Ty::Either(all),
            }
        }
    }
}

/// Whether a value is of a type, for holding a host's or a controller's
/// writes to a declared slot.
pub fn conforms(v: &crate::value::Value, t: &Ty) -> bool {
    use crate::value::Value;
    match (v, t) {
        (_, Ty::Unknown) => true,
        (_, Ty::Either(ts)) => ts.iter().any(|t| conforms(v, t)),
        (Value::Num(_, u), Ty::Num(UnitOf::Known(w))) => u == w,
        (Value::Num(..), Ty::Num(UnitOf::Unknown)) => true,
        // A whole number is a number with no unit, as it is written.
        (Value::Int(_), Ty::Int | Ty::Num(UnitOf::Known(Unit::None) | UnitOf::Unknown)) => true,
        (Value::Str(_), Ty::Str) => true,
        (Value::Str(s), Ty::Lit(text)) => s.as_str() == text,
        (Value::Bool(_), Ty::Bool) => true,
        (Value::Colour(..), Ty::Colour) => true,
        // A record bound to a finish is made one there, so a value of a
        // finish's type is a finish.
        (Value::Finish(..), Ty::Finish) => true,
        (Value::Material(_), Ty::Material) => true,
        (Value::List(xs), Ty::List(each)) => xs.iter().all(|x| conforms(x, each)),
        (Value::Tuple(xs), Ty::Tuple(ts)) => xs.len() == ts.len() && xs.iter().zip(ts).all(|(x, t)| conforms(x, t)),
        // Exactly its fields: a record type says what its values are.
        (Value::Record(fs), Ty::Record(wanted)) => {
            fs.len() == wanted.len()
                && wanted.iter().all(|(k, t)| fs.iter().find(|(j, _)| j == k).is_some_and(|(_, x)| conforms(x, t)))
        }
        (Value::Name(n), Ty::Ident(m)) => **n == **m,
        (Value::Name(_), Ty::Word) => true,
        // A call of the name, of as many arguments, each of its type.
        (Value::Call(f, xs), Ty::Tagged(g, ts)) => {
            **f == **g && xs.len() == ts.len() && xs.iter().zip(ts).all(|(x, t)| conforms(x, t))
        }
        _ => false,
    }
}

/// What a prop or a model slot that says no type is told, refusing the file:
/// every one says its type, since a default is not a declaration. The help
/// offers the type its default would make it, where that can be told from
/// the default alone.
pub(crate) fn untyped(name: &str, span: Span, default: &Expr) -> Diag {
    let d = Diag::new(span, format!("`{name}` says no type"))
        .about("no type")
        .note("a prop or a model slot says its type, since its default may not");
    let t = default_type(default);
    match &default.kind {
        ExprKind::Int(_) => d.help(format!("`{name}: int` if it counts or selects, `{name}: number` if it measures")),
        _ if t.undecided() || matches!(t, Ty::Either(_)) => d.help(format!("`{name}: type = …`")),
        _ => d.help(format!("`{name}: {}`", t.written())),
    }
}

/// The type a default makes a binding, as far as the default alone says:
/// what it reads of anything else is anything. Less the text of a string,
/// which word a word is and that a number is whole, since a binding may
/// change.
fn default_type(default: &Expr) -> Ty {
    let scope = Scope { model: &[], locals: Vec::new(), uses: &[], inputs: &[], theme: &[], events: &[], complete: false, undecided: Cell::new(0) };
    synth(&scope, default, &mut Vec::new()).widened()
}

/// The type of a binding: what is written on it, against which its value is
/// checked.
///
/// A finish is a prop's whole type or no part of it: a record given for a
/// `finish` prop is made a finish where it is bound, and one inside a list or
/// a record would stay a record, so that a value of a type saying `finish`
/// would be no finish. One written so is said, and taken as anything.
fn binding_type(scope: &Scope<'_>, name: &str, value: &Expr, ty: &ast::TypeExpr, out: &mut Vec<Diag>) -> Ty {
    let want = declared(ty);
    if want != Ty::Finish && has_finish(&want) {
        out.push(
            Diag::new(ty.span, format!("`{name}`'s type has a finish inside it, and a finish is only a prop's whole type"))
                .about("a finish inside a type")
                .note("a record given for a `finish` prop is made a finish where it is bound, and one inside a list or a record is not")
                .help("type the prop `finish`, or keep the parts of the look in a record and make the finish where it is used"),
        );
        return Ty::Unknown;
    }
    against(scope, value, &want, name, out);
    want
}

/// Whether a finish is any part of a type.
fn has_finish(t: &Ty) -> bool {
    match t {
        Ty::Finish => true,
        Ty::List(each) => has_finish(each),
        Ty::Tuple(ts) => ts.iter().any(has_finish),
        Ty::Record(fs) => fs.iter().any(|(_, t)| has_finish(t)),
        Ty::Either(ts) => ts.iter().any(has_finish),
        _ => false,
    }
}

/// The type of a model slot, which holds plain data: the state a document
/// shares with its host, which a host writes and reads back as it wrote it.
///
/// A finish and a material are the document's own, a material a reference
/// into its table, so a slot may not be typed either; one written so is
/// said, and taken as anything, so nothing built on it is said again.
fn slot_type(scope: &Scope<'_>, name: &str, value: &Expr, ty: &ast::TypeExpr, out: &mut Vec<Diag>) -> Ty {
    match presentation(&declared(ty)) {
        Some(what) => {
            out.push(
                Diag::new(ty.span, format!("`{name}` is a model slot, which holds plain data, and {what} is not"))
                    .about(what)
                    .note(format!("{what} is the document's own, and a slot is shared with its host"))
                    .help("keep a word or a flag in the slot and choose the look in the document, or type it as the record it holds"),
            );
            Ty::Unknown
        }
        None => binding_type(scope, name, value, ty, out),
    }
}

/// The first part of `t` that is no plain data, as a diagnostic names it.
fn presentation(t: &Ty) -> Option<&'static str> {
    match t {
        Ty::Finish => Some("a finish"),
        Ty::Material => Some("a material"),
        Ty::List(each) => presentation(each),
        Ty::Tuple(ts) => ts.iter().find_map(presentation),
        Ty::Record(fs) => fs.iter().find_map(|(_, t)| presentation(t)),
        Ty::Either(ts) => ts.iter().find_map(presentation),
        _ => None,
    }
}

/// A value against the type written on its binding, element by element and
/// field by field, so that `[]` is a list of what the type says.
fn against(scope: &Scope<'_>, e: &Expr, want: &Ty, name: &str, out: &mut Vec<Diag>) {
    match (&e.kind, want) {
        (ExprKind::List(xs), Ty::List(each)) => xs.iter().for_each(|x| against(scope, x, each, name, out)),
        (ExprKind::Tuple(xs), Ty::Tuple(ts)) if xs.len() == ts.len() => {
            xs.iter().zip(ts).for_each(|(x, t)| against(scope, x, t, name, out))
        }
        (ExprKind::Record(fs), Ty::Record(wanted)) => {
            for (k, t) in wanted {
                match fs.iter().find(|(j, _)| j == k) {
                    Some((_, x)) => against(scope, x, t, name, out),
                    None => out.push(
                        Diag::new(e.span, format!("`{name}`'s type has a field `{k}`, and this record has none"))
                            .about("a record without it"),
                    ),
                }
            }
            for (k, x) in fs.iter().filter(|(j, _)| !wanted.iter().any(|(k, _)| k == j)) {
                synth(scope, x, out);
                out.push(
                    Diag::new(x.span, format!("`{name}`'s type has no field `{k}`"))
                        .about("a field its type does not name")
                        .note("a record type names every field its values have"),
                );
            }
        }
        // Made a finish where it is bound, so held to what a finish property
        // takes.
        _ if *want == Ty::Finish => check(scope, e, &Want::Finish, name, out),
        _ => {
            let got = synth(scope, e, out);
            if !fits(&got, want, scope.complete) {
                out.push(
                    Diag::new(e.span, {
                        let (w, g) = Ty::contrasted(want, &got);
                        format!("`{name}` is {w}, as its type says, and this is {g}")
                    })
                        .about(got.describe()),
                );
            }
        }
    }
}

/// What a component takes, typed as `document` types it in its own scope.
///
/// Says nothing: `document` checks the same module and says it there.
///
/// `uses` are the interfaces of the components it uses, which say what a
/// parameter passed on to one of theirs is held to.
pub fn interface<'a>(
    ast: &'a ast::Document,
    uses: &[(&str, &Component<'_>)],
    defs: &[(&str, Ty)],
    shared: &Shared<'_>,
) -> Component<'a> {
    let mut quiet = Vec::new();
    let unbound = Scope { model: &[], locals: Vec::new(), uses: &[], inputs: &[], theme: shared.theme, events: &[], complete: false, undecided: Cell::new(0) };
    let slots: Vec<(String, Ty)> = ast
        .model
        .iter()
        .map(|(name, init, _, _, ty)| (name.clone(), slot_type(&unbound, name, init, ty, &mut quiet)))
        .collect();
    let mut props = Vec::new();
    {
        let mut scope = Scope { model: &slots, locals: Vec::new(), uses: &[], inputs: &[], theme: shared.theme, events: &[], complete: false, undecided: Cell::new(0) };
        for name in shared.palette {
            scope.push(name, Ty::Finish);
        }
        for name in shared.materials {
            scope.push(name, Ty::Material);
        }
        for (name, t) in defs {
            scope.push(name, t.clone());
        }
        for (name, _) in std::iter::once(&ast.shared).chain(&ast.schemes).flat_map(|b| &b.palette) {
            scope.push(name, Ty::Finish);
        }
        for (name, e, _, ty) in &ast.props {
            let t = binding_type(&scope, name, e, ty, &mut quiet);
            scope.push(name, t.clone());
            props.push((name.clone(), t));
        }
    }
    let Generics { groups: generic, said, .. } = generics(ast, uses);
    Component { ast, props, slots, generic, said }
}

/// Which of a component's props and slots are generic, grouped by the type
/// each group shares.
///
/// There is no trait system, so a generic parameter has to be opaque: the
/// body may do with it only what every value supports. That is four things,
/// and a parameter is generic when every use of it is one of them:
///
/// - written by a control: `bind = model.slot` on a box whose `value` (and
///   `alt_value`, if it says one) is a parameter, the payload it writes;
/// - compared: `model.slot == value`, either side a parameter;
/// - interpolated: `"{value}"`, which displays any value;
/// - passed on: given whole to a generic parameter of a component it uses,
///   which holds it as opaquely, by `uses`' interfaces.
///
/// All but the third say that the parameters involved hold one type, and put
/// them in one group. A parameter declared with a variable, `value: T`, is
/// generic because it says so, with every other naming `T`, and any other
/// use of it -- arithmetic, a field, a property, an argument to a component's
/// parameter of a type of its own, or to a generic one with a value -- is a
/// mistake.
fn generics(ast: &ast::Document, uses: &[(&str, &Component<'_>)]) -> Generics {
    let mut u = Uses {
        ast,
        uses,
        params: (0..ast.props.len()).map(Param::Prop).chain((0..ast.model.len()).map(Param::Slot)).collect(),
        parent: Vec::new(),
        concrete: Vec::new(),
        typed: Vec::new(),
        said: Vec::new(),
    };
    u.parent = (0..u.params.len()).collect();
    u.concrete = vec![None; u.params.len()];
    let written = |p: Param| match p {
        Param::Prop(i) => &ast.props[i].3,
        Param::Slot(i) => &ast.model[i].4,
    };
    // What a parameter says it is: a variable it shares with those naming
    // it, or a type of its own.
    let var = |p: Param| match &written(p).kind {
        ast::TypeKind::Var(v) => Some(v.clone()),
        _ => None,
    };
    let vars: Vec<Option<String>> = u.params.iter().map(|p| var(*p)).collect();
    u.typed = vars.iter().map(Option::is_none).collect();
    for i in 0..u.params.len() {
        if let Some(j) = (0..i).find(|&j| vars[j].is_some() && vars[j] == vars[i]) {
            u.join(i, j);
        }
    }

    for (_, e, ..) in &ast.props {
        u.expr(e);
    }
    for (_, e, ..) in &ast.model {
        u.expr(e);
    }
    for (_, e) in &ast.lets {
        u.expr(e);
    }
    for b in std::iter::once(&ast.shared).chain(&ast.schemes) {
        b.palette.iter().for_each(|(_, e)| u.expr(e));
        b.lighting.iter().chain(&b.theme).for_each(|p| u.expr(&p.value));
    }
    for (_, props, ..) in &ast.materials {
        props.iter().for_each(|p| u.expr(&p.value));
    }
    if let Some(scene) = &ast.scene {
        scene.props.iter().for_each(|p| u.expr(&p.value));
        u.items(&scene.body);
    }

    // A group a variable names is generic because it says so, and a use of
    // one of it at a type of its own is the component's mistake, said at
    // the use. A parameter typed otherwise is in no group.
    let n = u.params.len();
    let roots: Vec<usize> = (0..n).map(|i| u.find(i)).collect();
    let mut out = Generics::default();
    let mut groups: Vec<(usize, Vec<Param>)> = Vec::new();
    for i in 0..n {
        let Some(v) = &vars[i] else { continue };
        if let Some(at) = u.concrete[i] {
            out.misused.push((u.params[i], v.clone(), at));
        }
        match groups.iter_mut().find(|(r, _)| *r == roots[i]) {
            Some((_, g)) => g.push(u.params[i]),
            None => groups.push((roots[i], vec![u.params[i]])),
        }
    }
    out.groups = groups.into_iter().map(|(_, g)| g).collect();
    out.said = u.said;
    out
}

/// A component's generic parameters: the groups that share a type, and each
/// use of a parameter its variable makes generic at a type of its own.
#[derive(Default)]
struct Generics {
    groups: Vec<Vec<Param>>,
    misused: Vec<(Param, String, Span)>,
    /// The props a control says, directly or through a component's own.
    said: Vec<usize>,
}

/// The walk [`generics`] makes over a component, recording each use of a
/// parameter.
struct Uses<'a> {
    ast: &'a ast::Document,
    /// The components it uses, by element name.
    uses: &'a [(&'a str, &'a Component<'a>)],
    params: Vec<Param>,
    /// Whether each parameter says a type of its own rather than a variable.
    typed: Vec<bool>,
    /// A union-find over `params`: the parameters that hold one type.
    parent: Vec<usize>,
    /// Where a parameter was first used at a type of its own.
    concrete: Vec<Option<Span>>,
    /// The props a control says; see `Component::said`.
    said: Vec<usize>,
}

impl Uses<'_> {
    fn find(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        self.parent[a] = b;
    }

    /// The parameter `e` is the whole of, if any.
    fn param(&self, e: &Expr) -> Option<usize> {
        let p = match &e.kind {
            ExprKind::Name(n) => Param::Prop(self.ast.props.iter().position(|(k, ..)| k == n.as_str())?),
            ExprKind::Field(base, n) if matches!(&base.kind, ExprKind::Name(m) if m == "model") => {
                Param::Slot(self.ast.model.iter().position(|(k, ..)| k == n)?)
            }
            _ => return None,
        };
        self.params.iter().position(|q| *q == p)
    }

    /// Every parameter `e` uses, at a type of its own unless the use is one
    /// every value supports.
    fn expr(&mut self, e: &Expr) {
        if let Some(i) = self.param(e) {
            self.concrete[i].get_or_insert(e.span);
            return;
        }
        match &e.kind {
            ExprKind::Num(..) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Hex(_) | ExprKind::Name(_) => {}
            ExprKind::Str { holes, .. } => {
                for h in holes {
                    if self.param(h).is_none() {
                        self.expr(h);
                    }
                }
            }
            ExprKind::Binary(op, a, b) if *op == "==" || *op == "!=" => match (self.param(a), self.param(b)) {
                (Some(i), Some(j)) => self.join(i, j),
                _ => {
                    self.expr(a);
                    self.expr(b);
                }
            },
            // A slot chosen by a computed name could be any of them.
            ExprKind::Index(base, idx) if matches!(&base.kind, ExprKind::Name(m) if m == "model") => {
                for (i, p) in self.params.iter().enumerate() {
                    if matches!(p, Param::Slot(_)) {
                        self.concrete[i].get_or_insert(e.span);
                    }
                }
                self.expr(idx);
            }
            ExprKind::Field(x, _) | ExprKind::Unary(_, x) => self.expr(x),
            ExprKind::Index(a, b) | ExprKind::Binary(_, a, b) => {
                self.expr(a);
                self.expr(b);
            }
            ExprKind::Call(_, xs) | ExprKind::List(xs) | ExprKind::Tuple(xs) => xs.iter().for_each(|x| self.expr(x)),
            ExprKind::Record(fs) => fs.iter().for_each(|(_, x)| self.expr(x)),
            ExprKind::Cond(c, a, b) => {
                self.expr(c);
                self.expr(a);
                self.expr(b);
            }
        }
    }

    fn items(&mut self, body: &[Item]) {
        for item in body {
            match item {
                Item::Element(e) => {
                    self.element(e);
                    self.items(&e.body);
                }
                Item::Let(_, e) => self.expr(e),
                Item::If { cond, then, otherwise } => {
                    self.expr(cond);
                    self.items(then);
                    self.items(otherwise);
                }
                Item::For { seq, key, body, .. } => {
                    match seq {
                        Over::Each(e) => self.expr(e),
                        Over::Count(a, b) => {
                            self.expr(a);
                            self.expr(b);
                        }
                    }
                    if let Some(k) = key {
                        self.expr(k);
                    }
                    self.items(body);
                }
                Item::Children(_) => {}
            }
        }
    }

    /// An element's properties, where a box that writes a parameter into a
    /// slot parameter is the one use that is not an expression's.
    fn element(&mut self, e: &ast::Element) {
        if let Some(&(_, callee)) = self.uses.iter().find(|(n, _)| *n == e.name) {
            return self.instance(e, callee);
        }
        let get = |name: &str| e.props.iter().find(|p| p.name == name).map(|p| &p.value);
        let boxed = matches!(e.name.as_str(), "row" | "column" | "stack");
        let slot = get("bind").and_then(|b| self.param(b)).filter(|i| matches!(self.params[*i], Param::Slot(_)));
        let payloads: Vec<Option<usize>> = ["value", "alt_value"].iter().filter_map(|n| get(n)).map(|v| self.param(v)).collect();
        let written = boxed && slot.is_some() && !payloads.is_empty() && payloads.iter().all(Option::is_some);
        // A prop a box says is said by whoever gives it: it is passed on,
        // which a generic parameter may be.
        let says = get("says").filter(|_| boxed).and_then(|v| self.param(v)).filter(|i| matches!(self.params[*i], Param::Prop(_)));
        if let Some(i) = says {
            self.said.push(i);
        }
        for p in &e.props {
            let opaque = (written && matches!(p.name.as_str(), "bind" | "value" | "alt_value")) || (p.name == "says" && says.is_some());
            if !opaque {
                self.expr(&p.value);
            }
        }
        if written {
            let slot = slot.expect("written");
            for i in payloads.into_iter().flatten() {
                self.join(slot, i);
            }
        }
    }

    /// An instance's arguments. One that is a parameter passed whole to a
    /// generic parameter of the callee is passed on rather than used, since
    /// the callee holds it as opaquely, and the callee holds all it is given
    /// in one of its groups to one type: those that are parameters here of a
    /// variable's type join, and with anything else there, a value or a
    /// parameter of a type of its own, each is used at that type.
    fn instance(&mut self, e: &ast::Element, callee: &Component<'_>) {
        let group = |name: &str| {
            let q = (callee.ast.props.iter().position(|(n, ..)| n == name).map(Param::Prop))
                .or_else(|| callee.ast.model.iter().position(|(n, ..)| n == name).map(Param::Slot))?;
            callee.generic.iter().position(|g| g.contains(&q))
        };
        // Into each group of the callee's: the parameters of a variable's
        // type passed to it, and where it is given anything else.
        let mut into: Vec<(usize, Vec<usize>, Option<Span>)> = Vec::new();
        for p in &e.props {
            let Some(g) = group(&p.name) else {
                self.expr(&p.value);
                continue;
            };
            let at = match into.iter().position(|(h, ..)| *h == g) {
                Some(k) => k,
                None => {
                    into.push((g, Vec::new(), None));
                    into.len() - 1
                }
            };
            let said = callee.ast.props.iter().position(|(n, ..)| *n == p.name).is_some_and(|k| callee.said.contains(&k));
            match self.param(&p.value) {
                Some(i) if !self.typed[i] => {
                    if said && matches!(self.params[i], Param::Prop(_)) {
                        self.said.push(i);
                    }
                    into[at].1.push(i);
                }
                _ => {
                    self.expr(&p.value);
                    into[at].2.get_or_insert(p.value.span);
                }
            }
        }
        for (_, passed, other) in into {
            match other {
                Some(span) => passed.iter().for_each(|&i| {
                    self.concrete[i].get_or_insert(span);
                }),
                None => passed.windows(2).for_each(|w| self.join(w[0], w[1])),
            }
        }
    }
}

/// Whether an argument of type `got` can stand where the component declared
/// `declared`.
///
/// Sound rather than lenient: an argument is held to its parameter's type,
/// since the component's body was checked against that type and may do with
/// it anything that type allows. A record argument has the fields the
/// parameter's type names and no others, each of a type that fits.
pub(crate) fn fits(got: &Ty, declared: &Ty, complete: bool) -> bool {
    match (got, declared) {
        (Ty::Unknown, _) | (_, Ty::Unknown) => true,
        (Ty::Either(ts), _) => ts.iter().all(|t| fits(t, declared, complete)),
        (_, Ty::Either(ts)) => ts.iter().any(|t| fits(got, t, complete)),
        (Ty::Num(UnitOf::Known(a)), Ty::Num(UnitOf::Known(b))) => a == b,
        (Ty::Num(_), Ty::Num(_)) => true,
        (Ty::Int, Ty::Int | Ty::Num(UnitOf::Known(Unit::None) | UnitOf::Unknown)) => true,
        // A number of unknown unit may be a whole one when it runs, and so
        // may one of none, which a complete check holds to being one.
        (Ty::Num(UnitOf::Unknown), Ty::Int) => true,
        (Ty::Num(UnitOf::Known(Unit::None)), Ty::Int) => !complete,
        // A string of unknown text is not one of a set of texts, and some
        // word is not one of a set of words.
        (Ty::Str | Ty::Lit(_), Ty::Str) => true,
        (Ty::Lit(a), Ty::Lit(b)) => a == b,
        (Ty::Ident(a), Ty::Ident(b)) => a == b,
        (Ty::Ident(_) | Ty::Word, Ty::Word) => true,
        // A tagged value of the name declared, of as many arguments, each
        // fitting.
        (Ty::Tagged(a, xs), Ty::Tagged(b, ys)) => a == b && xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| fits(x, y, complete)),
        // A record given for a finish is made one where it is bound, which
        // `instance` and `against` check as a finish property is checked.
        (Ty::Finish, Ty::Finish) => true,
        (Ty::Material, Ty::Material) => true,
        (Ty::Record(a), Ty::Record(b)) => {
            a.len() == b.len() && b.iter().all(|(k, u)| a.iter().find(|(j, _)| j == k).is_some_and(|(_, t)| fits(t, u, complete)))
        }
        (Ty::List(a), Ty::List(b)) => fits(a, b, complete),
        (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| fits(x, y, complete)),
        (a, b) => a == b,
    }
}

/// The fields of a block that is not an element: the rig, and a material.
///
/// Neither has a `Props`, so neither went through the walk that checks an
/// element's properties -- which meant a misspelt rig field or material field
/// was a frame's complaint and nothing else's, with no diagnostic at load and
/// none at all for a `materials` block, which the pass did not visit.
fn fields(
    scope: &Scope<'_>,
    props: &[ast::Prop],
    declared: &'static [PropSpec],
    missing: &str,
    out: &mut Vec<Diag>,
) {
    let names: Vec<&str> = declared.iter().map(|s| s.name.name()).collect();
    for p in props {
        match declared.iter().find(|s| s.name.name() == p.name) {
            Some(spec) => check(scope, &p.value, &spec.want, &p.name, out),
            // The same sentence `doc.rs` uses, so the two are one complaint.
            None => out.push(
                Diag::new(p.name_span, format!("{missing} `{}`", p.name))
                    .about(match missing.starts_with("the rig") {
                        true => "not a field of the rig",
                        false => "not a field of a material",
                    })
                    .did_you_mean(&p.name, names.iter().copied())
                    .note(format!("available: {}", names.join(" "))),
            ),
        }
    }
}

/// Check a body, whose elements are laid out by `parent` when it is an
/// element rather than a scene or a component's caller.
fn items(scope: &mut Scope<'_>, body: &[Item], parent: Option<&ast::Element>, out: &mut Vec<Diag>) {
    let mark = scope.mark();
    for item in body {
        match item {
            Item::Let(name, e) => {
                let t = synth(scope, e, out);
                #[cfg(feature = "formal")]
                crate::formal::typed(e, name, &t);
                scope.push(name, t);
            }
            Item::Element(e) => {
                let comp = scope.uses.iter().find(|(alias, _)| *alias == e.name).map(|(_, c)| *c);
                match comp {
                    Some(comp) => {
                        if let Some(parent) = parent {
                            sizeless_instance(e, comp, parent, out);
                        }
                        instance(scope, e, comp, out)
                    }
                    None => {
                        if let Some(parent) = parent {
                            sizeless_stack(e, parent, out);
                        }
                        element_props(scope, &e.name, e.span, &e.props, out);
                        let kind = kinded(e, out);
                        if matches!(e.name.as_str(), "row" | "column" | "stack")
                            && let Some(p) = e.props.iter().find(|p| p.name == "says")
                        {
                            said(scope, &p.value, out);
                        }
                        if let Some(p) = e.props.iter().find(|p| p.name == "bind") {
                            writes_input(scope, &p.value, "a control bound to it writes it", out);
                            bound(scope, e, p, kind, out);
                        }
                        unheld(e, out);
                    }
                }
                // A component's children are the caller's, in the caller's
                // scope, which is this one, laid out wherever it puts them.
                items(scope, &e.body, if comp.is_some() { None } else { Some(e) }, out);
            }
            // Both arms, which is the whole point: a page behind an `if` is
            // checked at load rather than when the tab is clicked.
            Item::If { cond, then, otherwise } => {
                condition(scope, cond, cond.span, out);
                items(scope, then, parent, out);
                items(scope, otherwise, parent, out);
            }
            Item::For { index, binding, seq, key, body, span } => {
                let each = match seq {
                    Over::Each(e) => {
                        let ty = synth(scope, e, out);
                        // One of several lists is still a list of what each
                        // holds.
                        if ty.elem().is_none() {
                            mixed(scope, out, e.span, &ty);
                        }
                        match (ty.elem(), ty) {
                            (Some(t), _) => t,
                            (None, Ty::Unknown | Ty::Either(_)) => Ty::Unknown,
                            (None, other) => {
                                // The evaluator's sentence, at the evaluator's
                                // span.
                                let d = Diag::new(*span, format!("`for` needs a list, found {}", other.kind()))
                                    .note("`for i in a .. b` counts from `a` up to `b`");
                                refused(scope, out, d)
                            }
                        }
                    }
                    Over::Count(a, b) => {
                        count_end(scope, a, out);
                        count_end(scope, b, out);
                        Ty::Int
                    }
                };
                let inner = scope.mark();
                if let Some(i) = index {
                    #[cfg(feature = "formal")]
                    crate::formal::typed(seq.site(), i, &Ty::Int);
                    scope.push(i, Ty::Int);
                }
                #[cfg(feature = "formal")]
                crate::formal::typed(seq.site(), binding, &each);
                scope.push(binding, each);
                if let Some(k) = key {
                    repetition_key(scope, k, out);
                }
                items(scope, body, parent, out);
                scope.truncate(inner);
            }
            Item::Children(_) => {}
        }
    }
    scope.truncate(mark);
}

/// A bound element with no `id`, and a `field` with no `bind`, which the
/// builder refuses at every frame, and whether they are written is known
/// here.
fn unheld(e: &ast::Element, out: &mut Vec<Diag>) {
    let has = |name: &str| e.props.iter().any(|p| p.name == name);
    let field = e.name == "field";
    if has("says") && !has("bind") && !has("id") {
        out.push(
            Diag::new(e.span, format!("`{}` says an event, and needs an `id`", e.name))
                .about("no `id`")
                .note("the id is what a press is routed to while the display list is rebuilt"),
        );
    } else if has("bind") && !has("id") {
        let (said, why) = match field {
            true => ("a `field` is bound, and needs an `id`".to_string(), "the id is what holds the keyboard while the display list is rebuilt"),
            false => (format!("`{}` is bound, and needs an `id`", e.name), "the id is what a gesture holds onto while the display list is rebuilt"),
        };
        out.push(Diag::new(e.span, said).about("no `id`").note(why));
    } else if field && !has("bind") {
        out.push(
            Diag::new(e.span, "a `field` is typed into, and needs a `bind`")
                .about("no `bind`")
                .note("`bind = model.name`, a slot that holds a string"),
        );
    }
}

/// The events a file declares, each with the types of what it carries; and
/// what is wrong with them, said: one declared twice, or under a function's
/// name, which a call to it would be.
fn events(ast: &ast::Document, out: &mut Vec<Diag>) -> Vec<(String, Vec<Ty>)> {
    let mut events: Vec<(String, Vec<Ty>)> = Vec::new();
    for d in &ast.events {
        if FUNCTIONS.contains(&d.name.as_str()) {
            out.push(Diag::new(d.span, format!("`{}` is a function, and an event called it would be called instead", d.name)).about("a function's name"));
        } else if events.iter().any(|(n, _)| *n == d.name) {
            out.push(Diag::new(d.span, format!("`{}` is declared twice", d.name)).about("declared before"));
        } else {
            events.push((d.name.clone(), d.args.iter().map(declared).collect()));
        }
    }
    events
}

/// What a control says, against the events its file declares: an event,
/// `undo()`, which the file declares in `events`; or nothing, `""`, as a
/// component passes on an event it was not given. One whose type is not
/// known here, as a prop passed on is, is left to whoever gives it.
fn said(scope: &Scope<'_>, e: &Expr, out: &mut Vec<Diag>) {
    let mut quiet = Vec::new();
    match synth(scope, e, &mut quiet) {
        Ty::Tagged(name, _) if scope.events.iter().any(|(n, _)| *n == name) => {}
        Ty::Tagged(name, _) => out.push(
            Diag::new(e.span, format!("`{name}` is no event this file declares"))
                .about("an event not declared")
                .help(format!("declare it at the top of the file: `events {{ {name}() }}`, with the types of what it carries")),
        ),
        Ty::Lit(s) if s.is_empty() => {}
        t @ (Ty::Str | Ty::Lit(_)) => out.push(
            Diag::new(e.span, "a control says an event its file declares, not a string")
                .about(t.describe())
                .help("`says = undo()`, with `events { undo() }` at the top of the file"),
        ),
        _ => {}
    }
}

/// `one value`, `2 values`, for a count of what an event carries.
fn count(n: usize) -> String {
    match n {
        0 => "nothing".to_string(),
        1 => "one value".to_string(),
        n => format!("{n} values"),
    }
}

/// The kind of control a box is, which its `role` says, and what else it is
/// written with is held to: see `build::kind_for`. `None` for no control,
/// one whose role is worked out rather than named, which is left to the
/// frame, and one that is wrong, which is said.
fn kinded(e: &ast::Element, out: &mut Vec<Diag>) -> Option<crate::build::Kind> {
    let get = |name: &str| e.props.iter().find(|p| p.name == name);
    if !matches!(e.name.as_str(), "row" | "column" | "stack") || (get("bind").is_none() && get("says").is_none()) {
        return None;
    }
    let role = match get("role") {
        None => None,
        Some(p) => match &p.value.kind {
            ExprKind::Name(n) => Some(&**n),
            _ => return None,
        },
    };
    let writes = crate::build::Writes { value: get("value").is_some() || get("alt_value").is_some(), says: get("says").is_some() };
    match crate::build::kind_for(&e.name, role, writes) {
        Ok(kind) => Some(kind),
        Err((said, help, at)) => {
            let span = match at {
                crate::build::At::Element => None,
                crate::build::At::Role => get("role").map(|p| p.value.span),
                crate::build::At::Value => get("value").or_else(|| get("alt_value")).map(|p| p.value.span),
                crate::build::At::Says => get("says").map(|p| p.value.span),
            };
            out.push(Diag::new(span.unwrap_or(e.span), said).about("its kind").help(help));
            None
        }
    }
}

/// What a bound control's slot holds, against what the control writes to it.
///
/// A `field` writes text; a pressed box writes its `value` or `alt_value`, so
/// the slot holds the payload's type; a toggled one flips true and false;
/// and a dragged one writes a bare number from 0 to 1. A box whose kind is
/// not known here, its role being worked out, is left to the frame.
fn bound(scope: &Scope<'_>, e: &ast::Element, bind: &ast::Prop, kind: Option<crate::build::Kind>, out: &mut Vec<Diag>) {
    use crate::build::Kind;
    let mut quiet = Vec::new();
    let held = synth(scope, &bind.value, &mut quiet);
    if held == Ty::Unknown {
        return;
    }
    if e.name == "field" {
        if !held.is_text() {
            out.push(
                Diag::new(bind.value.span, format!("a `field` writes text, and this slot holds {}", held.describe()))
                    .about(held.describe())
                    .note("a field holds text: start the slot as a string, `name = \"\"`"),
            );
        }
        return;
    }
    match kind {
        None => {}
        Some(Kind::Toggled) => {
            if held != Ty::Bool {
                out.push(Diag::new(bind.value.span, crate::doc::toggled_holds(&held.wanted())).about(held.wanted()));
            }
        }
        Some(Kind::Dragged) => {
            if !matches!(held, Ty::Num(UnitOf::Known(Unit::None) | UnitOf::Unknown)) {
                out.push(
                    Diag::new(bind.value.span, crate::doc::adjusted_holds(&held.wanted()))
                        .about(held.wanted())
                        .help(crate::doc::ADJUSTED_HELP),
                );
            }
        }
        Some(Kind::Pressed) => {
            for p in e.props.iter().filter(|p| p.name == "value" || p.name == "alt_value") {
                let written = synth(scope, &p.value, &mut quiet);
                let (written, held) = (&written.widened(), &held.widened());
                if !(fits(written, held, scope.complete) && fits(held, written, scope.complete)) {
                    out.push(
                        Diag::new(p.value.span, format!(
                            "this control writes its `{}` into its slot, so the two hold one type, and here the slot holds {} and `{}` is {}",
                            p.name, held.describe(), p.name, written.describe()
                        ))
                        .about(written.describe())
                        .and(bind.value.span, held.describe()),
                    );
                }
            }
        }
    }
}

/// An instance's arguments, against the interface of the component it is of.
///
/// The sentences are `doc.rs`'s, so the two count as one complaint.
fn instance(scope: &Scope<'_>, e: &ast::Element, comp: &Component<'_>, out: &mut Vec<Diag>) {
    let index = |of: &[(String, Ty)], name: &str| of.iter().position(|(n, _)| n == name);
    let generic = |p: Param| comp.generic.iter().any(|g| g.contains(&p));
    // What each generic parameter was given, for holding each group to one type.
    let mut given: Vec<(Param, Ty, Span)> = Vec::new();
    for p in &e.props {
        // A prop a control inside says is an event of this file's.
        if let Some(i) = index(&comp.props, &p.name)
            && comp.said.contains(&i)
        {
            said(scope, &p.value, out);
        }
        if p.name == "id" {
            // Read as a control's is, a name or one with a whole number.
            check(scope, &p.value, &Want::Ident, &p.name, out);
        } else if let Some(i) = index(&comp.props, &p.name)
            && comp.props[i].1 == Ty::Finish
        {
            // Made a finish where it is bound, so held to what a finish
            // property takes: a finish, or a record of a finish's fields.
            check(scope, &p.value, &Want::Finish, &format!("{}'s `{}`", e.name, p.name), out);
        } else if let Some(i) = index(&comp.props, &p.name) {
            let declared = &comp.props[i].1;
            let got = synth(scope, &p.value, out);
            if generic(Param::Prop(i)) {
                given.push((Param::Prop(i), got, p.value.span));
            } else if !fits(&got, declared, scope.complete) {
                let (w, g) = Ty::contrasted(declared, &got);
                out.push(
                    Diag::new(p.value.span, format!("`{}`'s `{}` is {w}, and this is {g}", e.name, p.name))
                        .about(got.describe())
                        .note("a prop is held to its type"),
                );
            }
        } else if let Some(i) = index(&comp.slots, &p.name) {
            let declared = &comp.slots[i].1;
            let ast = comp.ast;
            // One element of a list is a place too: `slot = model.muted[i]`.
            let whole = match &p.value.kind {
                ExprKind::Index(base, _) if is_slot(base) => base,
                _ => &p.value,
            };
            match is_slot(whole) {
                true => {
                    let got = synth(scope, &p.value, out);
                    let flow = ast.model.iter().find(|(n, ..)| *n == p.name).map(|(_, _, _, f, _)| *f);
                    let flow = flow.expect("an index into the slots is a slot");
                    // A slot is a place both sides may use: what the
                    // component reads must be what the caller holds, and what
                    // it writes must be what the caller takes. An `out` slot
                    // is read inside as well, by the component's own
                    // expressions, so only an `in` slot may differ.
                    let read = fits(&got, declared, scope.complete);
                    let written = !flow.writes() || fits(declared, &got, scope.complete);
                    if generic(Param::Slot(i)) {
                        given.push((Param::Slot(i), got, p.value.span));
                    } else if !(read && written) {
                        let why = match flow {
                            ast::Flow::In => "an `in` slot is only read, so it may hold less than the caller's, never more",
                            ast::Flow::Out => "an `out` slot is written by the component and read by it as well, so it holds just what the caller's does",
                            ast::Flow::Both => "a slot both read and written holds just what the caller's does",
                        };
                        let (w, g) = Ty::contrasted(declared, &got);
                        out.push(
                            Diag::new(p.value.span, format!("`{}`'s `{}` holds {w}, and this slot holds {g}", e.name, p.name))
                                .about(got.describe())
                                .note(why),
                        );
                    }
                    if flow.writes() {
                        let why = format!("`{}`'s `{}` writes it", e.name, p.name);
                        writes_input(scope, &p.value, &why, out);
                    }
                }
                false => out.push(Diag::new(p.value.span, "this names no model slot").note(format!(
                    "`{}` is a model slot of `{}`, so it is passed a place: `model.x` or `model.xs[i]`",
                    p.name, e.name
                ))),
            }
        } else if let Some(declared) = schema::Prop::from_name(&p.name)
            .filter(|_| schema::places(&p.name))
            .and_then(|n| schema::element_spec("stack").and_then(|s| s.prop(n)))
        {
            check(scope, &p.value, &declared.want, &p.name, out);
        } else if p.name == "seed" {
            // An instance is seeded as an element is, which `doc::instance`
            // reads alongside placement.
            check(scope, &p.value, &Want::Int, "seed", out);
        } else if p.name == "enabled" {
            // And turned off as one is, everything in it with it.
            check(scope, &p.value, &Want::Bool, "enabled", out);
        } else {
            out.push(crate::doc::not_an_argument(e, comp.ast, p));
        }
    }

    // A generic group holds one type, which is whatever its first member is
    // given here, or its default makes it.
    let name = |p: Param| match p {
        Param::Prop(i) => &comp.props[i].0,
        Param::Slot(i) => &comp.slots[i].0,
    };
    let default = |p: Param| match p {
        Param::Prop(i) => default_type(&comp.ast.props[i].1),
        Param::Slot(i) => default_type(&comp.ast.model[i].1),
    };
    for group in &comp.generic {
        let at: Vec<(Param, Ty, Option<Span>)> = group
            .iter()
            .map(|&p| match given.iter().find(|(q, ..)| *q == p) {
                Some((_, t, span)) => (p, t.clone(), Some(*span)),
                None => (p, default(p), None),
            })
            .collect();
        let Some((first, ty, first_span)) = at.iter().find(|(_, t, _)| *t != Ty::Unknown) else { continue };
        for (p, t, span) in &at {
            let (wt, wty) = (t.widened(), ty.widened());
            if p == first || fits(&wt, &wty, scope.complete) && fits(&wty, &wt, scope.complete) {
                continue;
            }
            // Said at whichever of the two was passed here, the later first.
            let Some((span, held)) = span.map(|s| (s, t)).or(first_span.map(|s| (s, ty))) else { continue };
            let says = |p: Param, t: &Ty| match p {
                Param::Prop(_) => format!("`{}` is {}", name(p), t.describe()),
                Param::Slot(_) => format!("`{}` holds {}", name(p), t.describe()),
            };
            out.push(
                Diag::new(span, format!(
                    "`{}`'s `{}` and `{}` hold one type, and here {} and {}",
                    e.name, name(*first), name(*p), says(*first, ty), says(*p, t)
                ))
                .about(held.describe())
                .note(format!(
                    "`{}` writes one into the other or compares them, so either may be anything, but both the same",
                    e.name
                )),
            );
            break;
        }
    }
}

/// Complain of a `stack` that a `row` or `column` gives no length on an axis
/// and that gives itself none.
///
/// A stack places its children by their own insets, so it takes no size from
/// them: unsized in a row, it is a box of no width, and what is in it hangs
/// off its corner -- or off the middle of the row, when the row centres it.
/// Only what the source says for certain is complained of: a stack in a box
/// whose `align` is computed, or one positioned itself, is left alone.
fn sizeless_stack(e: &ast::Element, parent: &ast::Element, out: &mut Vec<Diag>) {
    if e.name != "stack" || e.body.is_empty() {
        return;
    }
    let props: Vec<&ast::Prop> = e.props.iter().collect();
    if let Some((axis, why)) = unsized_in(&props, parent) {
        out.push(
            Diag::new(e.span, format!("this `stack` has no {axis}: it takes none from what is in it, and {why}"))
                .about(format!("no {axis}"))
                .note("a stack lays its children over its own box; give it a size, or use a `row` or `column`, which is sized by what is in it"),
        );
    }
}

/// Complain of an instance whose component is a `stack` at its top, with
/// children, that neither the component nor the caller gives a length on an
/// axis its `row` or `column` leaves to it: [`sizeless_stack`], across the
/// boundary.
///
/// The top's own `pin`, `at` and the like are dropped where it is used, so
/// they do not count; the caller's placement does. Only a component whose
/// top is one element written outright is looked at, which is what the
/// source says for certain.
fn sizeless_instance(e: &ast::Element, comp: &Component<'_>, parent: &ast::Element, out: &mut Vec<Diag>) {
    let Some(scene) = &comp.ast.scene else { return };
    let mut tops = scene.body.iter().filter(|i| !matches!(i, Item::Let(..)));
    let (Some(Item::Element(top)), None) = (tops.next(), tops.next()) else { return };
    if top.name != "stack" || top.body.is_empty() {
        return;
    }
    let positioned = ["pin", "pin_x", "at", "place_x", "place_y"];
    let props: Vec<&ast::Prop> = top
        .props
        .iter()
        .filter(|p| !positioned.contains(&p.name.as_str()))
        .chain(e.props.iter().filter(|p| schema::places(&p.name)))
        .collect();
    if let Some((axis, why)) = unsized_in(&props, parent) {
        out.push(
            Diag::new(
                e.span,
                format!("`{}` has no {axis}: its top is a `stack`, which takes none from what is in it, and {why}", e.name),
            )
            .about(format!("no {axis}"))
            .note("give it a size here, or give the component's top one, or make that a `row` or `column`, which is sized by what is in it"),
        );
    }
}

/// The axis a stack with `props`, in `parent`, has no length on, and why,
/// if the source says so for certain: a stack in a box whose `align` is
/// computed, or one positioned itself, is left alone.
fn unsized_in(props: &[&ast::Prop], parent: &ast::Element) -> Option<(&'static str, String)> {
    let row = match parent.name.as_str() {
        "row" => true,
        "column" => false,
        _ => return None,
    };
    let says = |names: &[&str]| props.iter().any(|p| names.contains(&p.name.as_str()));
    if says(&["pin", "pin_x", "at"]) {
        return None;
    }
    let both = ["size", "aspect", "square"];
    let (main, cross) = if row { (["w", "min_w"], ["h", "min_h"]) } else { (["h", "min_h"], ["w", "min_w"]) };
    let sized = |axis: [&str; 2]| says(&axis) || says(&both);
    // What the parent aligns its children to, when it is written as a word
    // other than the default.
    let aligned = parent.props.iter().find(|p| p.name == "align").and_then(|p| match &p.value.kind {
        ExprKind::Name(n) if n != "stretch" => Some(n.as_str()),
        _ => None,
    });
    let (word, cross_word) = if row { ("width", "height") } else { ("height", "width") };
    if !sized(main) && !says(&["grow"]) {
        Some((word, format!("the `{}` around it gives it none unless it grows", parent.name)))
    } else if !sized(cross)
        && let Some(a) = aligned
    {
        Some((cross_word, format!("the `{}` around it, at `align = {a}`, does not stretch it", parent.name)))
    } else {
        None
    }
}

/// Whether `e` is written as a whole model slot: `model.x` or `model[name]`.
fn is_slot(e: &ast::Expr) -> bool {
    matches!(
        &e.kind,
        ExprKind::Field(base, _) | ExprKind::Index(base, _)
            if matches!(&base.kind, ExprKind::Name(r) if r == "model")
    )
}

/// Complain if `place` is one of the document's inputs, which `why` writes.
///
/// One element of a slot is the slot, as far as who writes it goes.
fn writes_input(scope: &Scope<'_>, place: &ast::Expr, why: &str, out: &mut Vec<Diag>) {
    let place = match &place.kind {
        ExprKind::Index(base, _) if is_slot(base) => base,
        _ => place,
    };
    let model = |base: &ast::Expr| matches!(&base.kind, ExprKind::Name(r) if r == "model") && scope.get("model").is_none();
    // The slots it may be: the one written, or those a name of known text
    // names, `model[r.slot]` over a table, as `synth` finds them. What it
    // says of the name it said already.
    let names: Vec<String> = match &place.kind {
        ExprKind::Field(base, name) if model(base) => vec![name.clone()],
        ExprKind::Index(base, key) if model(base) => synth(scope, key, &mut Vec::new())
            .members()
            .into_iter()
            .filter_map(|t| match t {
                Ty::Lit(n) => Some(n),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    for name in names.iter().filter(|n| scope.inputs.contains(&n.as_str())) {
        out.push(
            Diag::new(place.span, format!("`{name}` is an input, and {why}"))
                .about("an input")
                .note("an `in` slot is the caller's to write; mark it neither `in` nor `out` if both write it"),
        );
    }
}

fn element_props(
    scope: &Scope<'_>,
    element: &str,
    span: Span,
    props: &[ast::Prop],
    out: &mut Vec<Diag>,
) {
    let Some(spec) = schema::element_spec(element) else {
        // An element nobody knows, said here as well as where it would have
        // been built -- the same sentence, so the two count as one.
        out.push(
            Diag::new(span, format!("`{element}` is not an element"))
                .about("not an element")
                .did_you_mean(element, crate::build::ELEMENTS.iter().copied())
                .note(format!("available: {}", crate::build::ELEMENTS.join(" "))),
        );
        return;
    };
    let names = spec.names();

    // A property with no default and nothing written is element-scope damage,
    // and it is decidable here -- which means it is decidable for the pages
    // nobody has turned to as well as the one on screen. The sentence is the
    // schema's, so that this and the reader that would have read it say the
    // same thing and are counted as one complaint.
    for declared in spec.props() {
        if let schema::Default_::Required { say, because } = declared.default
            && !props.iter().any(|p| p.name == declared.name.name())
        {
            let mut d = Diag::new(span, format!("`{element}` {say}"))
                .about(format!("`{}` is not written here", declared.name));
            if !because.is_empty() {
                d = d.note(because);
            }
            out.push(d);
        }
    }

    // A property written twice is read once -- the first -- and the second
    // said nothing and did nothing. Nowhere else can see this: by the time the
    // readers run, the bag is a list they look names up in.
    for (i, p) in props.iter().enumerate() {
        if let Some(first) = props[..i].iter().find(|q| q.name == p.name) {
            out.push(
                Diag::new(p.name_span, format!("`{}` is written twice", p.name))
                    .about("this one is discarded")
                    .and(first.name_span, "the one that is read")
                    .note("a property is read once, and the first is the one that counts"),
            );
        }
    }

    // `animates` says what the `transition` beside it moves, and is said
    // where there is none, in the reader's words.
    if let Some(a) = props.iter().find(|p| p.name == "animates")
        && !props.iter().any(|p| p.name == "transition")
    {
        out.push(
            Diag::new(a.value.span, "`animates` says what the `transition` beside it moves, and there is none")
                .about("no `transition` on this element")
                .help("`transition = spring(120ms); animates = [elevation, finish]`"),
        );
    }

    // A path's commands, where their text is known: written whole, or held
    // in a binding of strings written whole. Built by interpolation, they
    // are known only when it runs, as a magnitude is.
    if element == "path"
        && let Some(d) = props.iter().find(|p| p.name == "d")
    {
        let t = synth(scope, &d.value, &mut Vec::new());
        let said = t.members().into_iter().find_map(|m| match m {
            Ty::Lit(text) => crate::build::parse_path(&text, d.value.span).err(),
            _ => None,
        });
        out.extend(said);
    }

    for p in props {
        match schema::Prop::from_name(&p.name).and_then(|n| spec.prop(n)) {
            Some(declared) => check(scope, &p.value, &declared.want, &p.name, out),
            // A name the element does not have, caught here rather than at
            // the element, so that a misspelling on a page nobody has turned
            // to is still a misspelling.
            None => out.push(
                Diag::new(p.name_span, format!("`{element}` has no property `{}`", p.name))
                    .about("not a property of this element")
                    .did_you_mean(&p.name, names.iter().copied())
                    .note(format!("available: {}", names.join(" "))),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything this pass has to say about a document.
    fn found(src: &str) -> Vec<String> {
        let ast = crate::parse::parse(src).unwrap_or_else(|d| panic!("{}", d.render("t.fui", src)));
        let text = crate::files::read_prelude().expect("the prelude");
        let pre = crate::parse::parse(&text).expect("the prelude parses");
        let dark = pre.shared.resolved(&pre.schemes[crate::ast::Scheme::Dark.index()]);
        let theme: Vec<String> = dark.theme.iter().map(|p| p.name.clone()).collect();
        let palette: Vec<String> = dark.palette.iter().map(|(n, _)| n.clone()).collect();
        let materials: Vec<String> = pre.materials.iter().map(|(n, ..)| n.clone()).collect();
        let shared = Shared { theme: &theme, palette: &palette, materials: &materials };
        document(&ast, &[], &[], &shared, false).said.iter().map(|d| d.render("t.fui", src)).collect()
    }

    fn one(src: &str) -> String {
        let all = found(src);
        assert_eq!(all.len(), 1, "wanted one complaint, got {}:\n{}", all.len(), all.join("\n"));
        all.into_iter().next().expect("checked by the caller")
    }

    /// Everything a document says when it is loaded and drawn once, as
    /// `--check` reports it: this pass and the property readers together.
    fn said(src: &str) -> Vec<String> {
        let path = format!("{}/t.fui", env!("CARGO_MANIFEST_DIR"));
        let doc = crate::Document::parse(path, src).unwrap_or_else(|e| panic!("{e}"));
        let mut all = doc.take_warnings();
        let _ = doc.scene(0.0, &mut fairlightui_core::text::FixedMetrics::default());
        all.extend(doc.take_warnings());
        all
    }

    fn said_once(src: &str) -> String {
        let all = said(src);
        assert_eq!(all.len(), 1, "wanted one complaint, got {}:\n{}", all.len(), all.join("\n"));
        all.into_iter().next().expect("checked above")
    }

    /// The bar this pass has to clear before it is worth having: the
    /// documents in the tree draw correctly, so it must say nothing about
    /// them. A checker that cries wolf on working documents is not read.
    ///
    /// Loaded as a viewer loads them, so the components they use are checked
    /// with them, and checked against.
    #[test]
    fn the_checked_in_documents_are_quiet() {
        for path in [
            "examples/swatches.fui",
            "examples/compressor.fui",
            "../fairlightui-view/examples/showcase/showcase.fui",
        ] {
            let full = format!("{}/{path}", env!("CARGO_MANIFEST_DIR"));
            let doc = crate::Document::open(&full).unwrap_or_else(|e| panic!("{e}"));
            let all = doc.take_warnings();
            assert!(all.is_empty(), "{path} is clean and this pass complained:\n{}", all.join("\n"));
        }
    }

    /// §1.1: a branch nobody took, which nothing checked before.
    #[test]
    fn a_branch_that_is_false_at_load_is_still_checked() {
        let out = one(
            "model { page: number = 0 }\n\
             scene {\n\
             \x20   size = (10px, 10px)\n\
             \x20   if model.page == 1 { stack { radius = 4 } }\n\
             }\n",
        );
        assert!(out.contains("`radius` is a length"), "{out}");
        assert!(out.contains("bare number"), "{out}");
    }

    /// And a `for` body over a list that happens to be empty.
    #[test]
    fn a_loop_body_is_checked_without_running_it() {
        let out = one(
            "let xs = []\n\
             scene {\n\
             \x20   size = (10px, 10px)\n\
             \x20   for x in xs { stack { gap = 1 } }\n\
             }\n",
        );
        assert!(out.contains("`gap` is a length"), "{out}");
    }

    /// §1.2: an angle added to a length, which drew fifteen pixels.
    #[test]
    fn a_length_and_an_angle_are_not_added() {
        let out = one("scene { size = (10px, 10px)\n  stack { w = 10px + 5deg } }\n");
        assert!(out.contains("not the same quantity"), "{out}");
        // Both spans, each saying what it is. This is the diagnostic the
        // second label exists for.
        assert!(out.contains("a length"), "{out}");
        assert!(out.contains("an angle"), "{out}");
    }

    #[test]
    fn a_percentage_and_a_length_are_not_added() {
        let out = one("scene { size = (10px, 10px)\n  stack { w = 50pct + 10px } }\n");
        assert!(out.contains("not the same quantity"), "{out}");
    }

    #[test]
    fn a_length_times_a_length_is_not_a_length() {
        let out = one("scene { size = (10px, 10px)\n  stack { w = 10px * 2px } }\n");
        assert!(out.contains("not a quantity this language has"), "{out}");
    }

    /// The arithmetic that has to keep working, or the pass is unusable.
    #[test]
    fn the_arithmetic_a_document_actually_writes_is_quiet() {
        assert!(found(
            "model { pos: number = 0.35, az: number = 0.5 }\n\
             let angle = -240deg + model.pos * 300deg\n\
             let level = sin(t * 34.3775deg) * 0.5 + 0.5\n\
             lighting { key_azimuth = lerp(-180deg, 180deg, model.az) }\n\
             scene {\n\
             \x20   size = (30px, 30px)\n\
             \x20   stack { w = 100px * 1.28; gap = (1 + 1) * 2px; dim = (1 + 1) / 4 }\n\
             }\n"
        )
        .is_empty());
    }

    /// A want pushed into both arms lands on the arm that is wrong, rather
    /// than shrugging at the join.
    #[test]
    fn a_conditional_is_checked_arm_by_arm() {
        let out = one(
            "model { on: bool = true }\n\
             scene { size = (10px, 10px)\n\
             \x20 stack { finish = if model.on { theme.accent } else { #202020 } } }\n",
        );
        assert!(out.contains("bare colour"), "{out}");
        // At the literal, not at the whole conditional: the column is where
        // `#202020` starts, which is 56 on that line.
        assert!(out.contains("t.fui:3:56"), "{out}");
    }

    /// A bare name is a word only where the position says which words exist.
    #[test]
    fn a_setting_is_checked_against_the_set_the_schema_declares() {
        let out = one("scene { size = (10px, 10px)\n  row { justify = middle } }\n");
        assert!(out.contains("has no setting `middle`"), "{out}");
        assert!(out.contains("available: start center end space_between"), "{out}");
        // And a name that is a setting elsewhere is still wrong here.
        assert!(found("scene { size = (10px, 10px)\n  row { justify = center } }\n").is_empty());
        let out = one("scene { size = (10px, 10px)\n  row { justify = stretch } }\n");
        assert!(out.contains("has no setting `stretch`"), "{out}");
    }

    /// A tagged call's tag, and its argument's own want.
    #[test]
    fn a_tagged_value_is_checked_by_tag_and_by_argument() {
        let out = one("scene { size = (10px, 10px)\n  stack { profile = bevel(2) } }\n");
        assert!(out.contains("is a length"), "{out}");
        let out = one("scene { size = (10px, 10px)\n  stack { profile = chamfer(2px) } }\n");
        assert!(out.contains("is flat, dome, dome(angle), bevel(w), groove(w), cylinder(axis), cylinder(axis, angle), edge(side) or edge(top, right, bottom, left)"), "{out}");
        // `chamfer` is five edits from `bevel`, so nothing is suggested --
        // guessing there would be worse than silence.
        assert!(!out.contains("did you mean"), "{out}");
        // `own` is the length only the layout knows, and is not a mistake.
        assert!(found(
            "model { x: number = 0.5 }\nscene { size = (10px, 10px)\n  \
             stack { id = s; role = slider; bind = model.x; travel = horizontal(own) } }\n"
        )
        .is_empty());
    }

    /// A record in a paint position is a finish written out.
    #[test]
    fn a_finish_written_out_is_checked_field_by_field() {
        let out = one(
            "scene { size = (10px, 10px)\n  stack { finish = { glow = #4fc3f7 } } }\n",
        );
        assert!(out.contains("a finish has no `glow`"), "{out}");
        let out = one(
            "scene { size = (10px, 10px)\n  stack { finish = { albedo = 4px } } }\n",
        );
        assert!(out.contains("is a colour"), "{out}");
    }

    /// A slot and a theme entry that do not exist, found without a frame.
    #[test]
    fn a_name_that_resolves_to_nothing_is_named() {
        let out = one("model { attack: number = 0.1 }\nscene { size = (10px, 10px)\n  \
                       stack { dim = model.attak } }\n");
        assert!(out.contains("no model slot named `attak`"), "{out}");
        assert!(out.contains("did you mean `attack`?"), "{out}");

        let out = one("scene { size = (10px, 10px)\n  stack { finish = theme.bg_pannel } }\n");
        assert!(out.contains("the theme has no `bg_pannel`"), "{out}");

        // A bare name bound nowhere is a word, which a finish is not.
        let out = one("palette { pal0 = theme.accent }\nscene { size = (10px, 10px)\n  stack { finish = pal9 } }\n");
        assert!(out.contains("no `let`, palette entry or prop in scope is named `pal9`"), "{out}");
    }

    /// A table of records gives its binding a type, so the body is checkable
    /// without running the loop once.
    #[test]
    fn a_for_over_a_table_types_its_binding() {
        let out = one(
            "let rows = [{ w = 4px, label = \"a\" }, { w = 6px, label = \"b\" }]\n\
             scene { size = (10px, 10px)\n\
             \x20 for r in rows { stack { gap = r.label } } }\n",
        );
        assert!(out.contains("`gap` is a length"), "{out}");

        // And the field that is there is fine.
        assert!(found(
            "let rows = [{ w = 4px }]\n\
             scene { size = (10px, 10px)\n  for r in rows { stack { gap = r.w } } }\n"
        )
        .is_empty());
    }

    /// Nothing is said about what cannot be worked out.
    #[test]
    fn an_undecidable_expression_is_left_alone() {
        // A slot indexed by a computed name joins to whatever the slots agree
        // on, and to nothing when they do not.
        assert!(found(
            "model { a: px = 1px, b: str = \"x\" }\n\
             let k = \"a\"\n\
             scene { size = (10px, 10px)\n  stack { gap = model[k] } }\n"
        )
        .is_empty());
    }

    /// A stack takes no size from what is in it, which in a row is a box of
    /// no width, or of no height when the row centres it.
    #[test]
    fn a_stack_a_row_gives_no_size_is_said() {
        let row = |align: &str, stack: &str| {
            format!("scene {{ size = (100px, 40px)\n  row {{ w = 100px; {align}\n    stack {{ {stack} text {{ content = \"x\" }} }} }} }}\n")
        };
        let out = one(&row("align = center", "grow = 1;"));
        assert!(out.contains("this `stack` has no height"), "{out}");
        assert!(out.contains("at `align = center`, does not stretch it"), "{out}");
        let out = one(&row("", ""));
        assert!(out.contains("this `stack` has no width"), "{out}");
        let out = one("scene { size = (100px, 40px)\n  column { stack { text { content = \"x\" } } } }\n");
        assert!(out.contains("this `stack` has no height"), "{out}");

        // Stretched, sized, grown, positioned, empty, or aligned by a
        // computed word: none is said.
        for ok in [
            row("", "grow = 1;"),
            row("align = center", "grow = 1; h = 20px;"),
            row("align = center", "size = (20px, 20px);"),
            row("align = center", "pin = 0px;"),
            row("align = if true { center } else { stretch }", "grow = 1;"),
            "scene { size = (100px, 40px)\n  row { align = center; stack { } } }\n".to_string(),
            "scene { size = (100px, 40px)\n  stack { stack { text { content = \"x\" } } } }\n".to_string(),
        ] {
            assert!(found(&ok).is_empty(), "{ok}");
        }
    }

    /// The same, across a component's boundary: a component whose top is a
    /// stack, used in a row with no size, is a box of no width wherever it
    /// is used, and its own `pin` no longer fills anything.
    #[test]
    fn an_instance_whose_top_is_a_stack_nothing_sizes_is_said() {
        let dir = rmx::tempfile::tempdir().expect("a temporary directory");
        let comp = dir.path().join("dot.fui");
        // Forward slashes, since a backslash in a `use` path's string escapes.
        let named = comp.display().to_string().replace('\\', "/");
        let body = |top: &str| format!("scene {{ size = (10px, 10px)\n  stack {{ {top} text {{ content = \"x\" }} }} }}\n");
        let doc = |placed: &str| {
            format!("use \"{named}\" as dot\nscene {{ size = (100px, 40px)\n  row {{ w = 100px; dot {{ {placed} }} }} }}\n")
        };
        std::fs::write(&comp, body("pin = 0px;")).unwrap();
        let out = said_once(&doc(""));
        assert!(out.contains("`dot` has no width: its top is a `stack`"), "{out}");
        // Sized by the caller, or grown, or placed: nothing to say.
        for ok in ["w = 20px", "grow = 1", "size = (10px, 10px)", "at = (0px, 0px)"] {
            let all = said(&doc(ok));
            assert!(all.is_empty(), "{ok}: {}", all.join("\n"));
        }
        // Sized by itself: nothing either.
        std::fs::write(&comp, body("size = (10px, 10px);")).unwrap();
        assert!(said(&doc("")).is_empty());
    }

    /// An instance takes a `seed` as an element does, and the evaluator
    /// reads one; this pass said the component had no such thing.
    #[test]
    fn an_instance_takes_a_seed() {
        let src = "use uilib/button as lib_button\n\
                   model { tab: number = 0 }\n\
                   scene { size = (60px, 28px)\n  lib_button { id = b; slot = model.tab; seed = 3 } }\n";
        let all = said(src);
        assert!(all.is_empty(), "{}", all.join("\n"));
        let out = said_once(&src.replace("seed = 3", "seed = 3px"));
        assert!(out.contains("`seed` is a whole number, and this is a number in px"), "{out}");
        let out = said_once(&src.replace("seed = 3", "seed = 2.5"));
        assert!(out.contains("`seed` is a whole number, and this is a bare number"), "{out}");
        let out = said_once(&src.replace("seed = 3", "seed = -1"));
        assert!(out.contains("`seed` picks a texture's variant, and -1 is not one"), "{out}");
    }

    #[test]
    fn a_seed_is_a_whole_number() {
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; seed = 2.5 } }\n");
        assert!(out.contains("`seed` is a whole number, and this is a bare number"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; seed = -1 } }\n");
        assert!(out.contains("`seed` picks a texture's variant, and -1 is not one"), "{out}");
    }

    /// Each quantity has one unit, so an angle is in degrees and a time in
    /// milliseconds, and radians and seconds are no units at all.
    #[test]
    fn a_quantity_has_one_unit() {
        for (src, says) in [("1.5rad", "`1rad` is `57.2958deg`"), ("0.2s", "`1s` is `1000ms`")] {
            let Err(d) = crate::parse::parse(&format!("let a = {src}\nscene {{ size = (10px, 10px) }}\n")) else {
                panic!("{src} parsed");
            };
            assert!(d.message.contains("is not a unit") && d.helps.iter().any(|h| h.contains(says)), "{d:?}");
        }
    }

    /// An adjusted control writes a bare number from 0 to 1, which a slot
    /// of whole numbers cannot hold: the check pass and the frame both say
    /// so, once, and say a whole number as one.
    #[test]
    fn a_slider_on_a_slot_of_whole_numbers_is_refused_once() {
        let out = said_once("model { n: int = 2 }\nscene { size = (10px, 10px)\n  stack { id = s; role = slider; bind = model.n; w = 4px; h = 4px } }\n");
        assert!(out.contains("so its slot holds a bare number, and this holds a whole number"), "{out}");
    }

    /// A length plus a bare number is refused by both layers, in one
    /// sentence, rather than warned about here and drawn as a length there.
    #[test]
    fn a_length_plus_a_bare_number_is_refused_once() {
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 10px + 5; h = 4px } }\n");
        assert!(out.contains("a length and a bare number are not the same quantity"), "{out}");
    }

    /// A tagged call's argument and `sin`'s are each complained of once, in
    /// words about the argument rather than the property.
    #[test]
    fn a_wrong_argument_is_said_once() {
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; profile = bevel(2) } }\n");
        assert!(out.contains("a profile's width is a length, and this is a bare number"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; profile = dome(10) } }\n");
        assert!(out.contains("a dome's rim is an angle, and this is a bare number"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; profile = cylinder(diagonal) } }\n");
        assert!(out.contains("a cylinder's axis is one of horizontal, vertical, and this is `diagonal`"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; transition = spring(150) } }\n");
        assert!(out.contains("a spring's time is a time, and this is a bare number"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  text { content = \"{sin(1)}\" } }\n");
        assert!(out.contains("`sin`'s argument is an angle, and this is a bare number"), "{out}");
    }

    #[test]
    fn an_ordering_of_two_quantities_is_refused_once() {
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; visible = 10px < 5deg } }\n");
        assert!(out.contains("a length and an angle are not the same quantity"), "{out}");
        assert!(out.contains("`<` needs both sides"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; visible = 10px > 5 } }\n");
        assert!(out.contains("a length and a bare number"), "{out}");
        assert!(said("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; visible = 57.2958deg > 30deg } }\n").is_empty());
    }

    #[test]
    fn equality_of_two_quantities_is_refused_once() {
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; visible = 10px == 10 } }\n");
        assert!(out.contains("a length and a bare number are not the same quantity"), "{out}");
        assert!(out.contains("`==` needs both sides"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; visible = [1px] != [1deg] } }\n");
        assert!(out.contains("a length and an angle"), "{out}");
        assert!(said("scene { size = (10px, 10px)\n  stack { w = 4px; h = 4px; visible = 500ms == 500ms } }\n").is_empty());
    }

    /// What `min`, `max`, `clamp` and `lerp` compare or blend between is one
    /// quantity, as a sum's two sides are, and is complained of once.
    #[test]
    fn a_function_of_two_quantities_is_refused_once() {
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = min(10px, 5deg); h = 4px } }\n");
        assert!(out.contains("`min`'s arguments are a length and an angle, which are not the same quantity"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = max(4px, 1); h = 4px } }\n");
        assert!(out.contains("a length and a bare number"), "{out}");
        let out = said_once("scene { size = (10px, 10px)\n  stack { w = lerp(0px, 8px, 2px); h = 4px } }\n");
        assert!(out.contains("`lerp`'s fraction is a bare number, and this is a length"), "{out}");
        assert!(said("scene { size = (10px, 10px)\n  stack { w = lerp(0px, 8px, 0.5); h = clamp(4px, 0px, 1px) } }\n").is_empty());
    }
}
