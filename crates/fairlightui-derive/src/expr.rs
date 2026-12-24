//! Programs: a prelude, a document, and the components it uses.
//!
//! A program is built with the constructors here and then
//! [`numbered`](Program::numbered), which gives every expression a span of
//! its own. A span is how a literal is known: it is what a derivation's leaf
//! names and what an edit replaces.

use std::sync::Arc;

use crate::value::Unit;

/// The file a span is in.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum File {
    /// The prelude: its palette and theme.
    Prelude,
    /// The document.
    Main,
    /// Component `i`'s file.
    Component(u32),
}

/// Where an expression is written: its file and its place there.
///
/// Programs built here have no text, so a place is a number unique in the
/// file, given by [`Program::numbered`].
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Span {
    pub file: File,
    pub at: u32,
}

impl Span {
    /// The span of an expression not yet numbered.
    pub const NONE: Span = Span { file: File::Main, at: u32::MAX };
}

/// A literal, as written.
#[derive(Clone, PartialEq, Debug)]
pub enum Lit {
    Num(f32, Unit),
    Int(i64),
    Bool(bool),
    Str(Arc<str>),
    /// `#rrggbb`, sRGB.
    Hex(u32),
    /// A bare word: a name written where nothing binds it, which
    /// [`resolve()`](crate::resolve()) says before anything is evaluated. Rewritten to
    /// another word, it is a literal still only where that word too is bound
    /// to nothing.
    Word(Arc<str>),
}

/// A unary operator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unary {
    Neg,
    Not,
}

/// A binary operator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Binary {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

impl Binary {
    pub const ALL: [Binary; 12] = [
        Binary::Add,
        Binary::Sub,
        Binary::Mul,
        Binary::Div,
        Binary::Lt,
        Binary::Le,
        Binary::Gt,
        Binary::Ge,
        Binary::Eq,
        Binary::Ne,
        Binary::And,
        Binary::Or,
    ];

    /// As the language writes it.
    pub fn text(self) -> &'static str {
        match self {
            Binary::Add => "+",
            Binary::Sub => "-",
            Binary::Mul => "*",
            Binary::Div => "/",
            Binary::Lt => "<",
            Binary::Le => "<=",
            Binary::Gt => ">",
            Binary::Ge => ">=",
            Binary::Eq => "==",
            Binary::Ne => "!=",
            Binary::And => "and",
            Binary::Or => "or",
        }
    }
}

/// A function the language defines, of those that compute a number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Builtin {
    Lerp,
    Clamp,
    Min,
    Max,
    Abs,
    Sqrt,
    Sin,
    Cos,
}

impl Builtin {
    pub const ALL: [Builtin; 8] =
        [Builtin::Lerp, Builtin::Clamp, Builtin::Min, Builtin::Max, Builtin::Abs, Builtin::Sqrt, Builtin::Sin, Builtin::Cos];

    pub fn name(self) -> &'static str {
        match self {
            Builtin::Lerp => "lerp",
            Builtin::Clamp => "clamp",
            Builtin::Min => "min",
            Builtin::Max => "max",
            Builtin::Abs => "abs",
            Builtin::Sqrt => "sqrt",
            Builtin::Sin => "sin",
            Builtin::Cos => "cos",
        }
    }

    /// How many arguments it takes.
    pub fn arity(self) -> usize {
        match self {
            Builtin::Lerp | Builtin::Clamp => 3,
            Builtin::Min | Builtin::Max => 2,
            Builtin::Abs | Builtin::Sqrt | Builtin::Sin | Builtin::Cos => 1,
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Expr {
    pub kind: Kind,
    pub span: Span,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Kind {
    Lit(Lit),
    /// A name: a binding, `t`, or a bare word that names none.
    Name(Arc<str>),
    /// `e.k`. Of the names `theme` and `model`, where no binding has them,
    /// an entry of the theme or a slot of the model.
    Field(Box<Expr>, Arc<str>),
    Index(Box<Expr>, Box<Expr>),
    List(Vec<Expr>),
    Record(Vec<(Arc<str>, Expr)>),
    Unary(Unary, Box<Expr>),
    Binary(Binary, Box<Expr>, Box<Expr>),
    Cond(Box<Expr>, Box<Expr>, Box<Expr>),
    Call(Builtin, Vec<Expr>),
    /// `let name = value` in a block, and what follows it.
    Let(Arc<str>, Box<Expr>, Box<Expr>),
    /// `for (index, item) in list { body }`, as the list of what the body
    /// makes of each element. The index's name is optional.
    For { item: Arc<str>, index: Option<Arc<str>>, list: Box<Expr>, body: Box<Expr> },
    /// An instance of component `component`, with the props passed, as
    /// what its body makes.
    Use { component: u32, args: Vec<(Arc<str>, Expr)> },
}

/// A name bound in a file: a `let`, a prop, an entry of the palette or the
/// theme.
#[derive(Clone, PartialEq, Debug)]
pub struct Binding {
    pub name: Arc<str>,
    pub value: Expr,
}

/// A component: its props, each with a default, then its `let`s, then the
/// body. A prop's default and a `let` see the props and `let`s before them.
#[derive(Clone, PartialEq, Debug)]
pub struct Component {
    pub props: Vec<Binding>,
    pub lets: Vec<Binding>,
    pub body: Expr,
}

/// A prelude, a document and its components.
#[derive(Clone, PartialEq, Debug)]
pub struct Program {
    /// The prelude's palette: names every file sees, after its own.
    pub palette: Vec<Binding>,
    /// The prelude's theme, `theme.x`, which sees the palette.
    pub theme: Vec<Binding>,
    pub components: Vec<Component>,
    /// The document's `materials` block: each a record of its fields, made
    /// in a scope that binds nothing, and bound by name before the `let`s.
    pub materials: Vec<Binding>,
    /// The document's `let`s, each seeing those before it.
    pub lets: Vec<Binding>,
    pub main: Expr,
}

impl Program {
    /// A program of `main` alone.
    pub fn of(main: Expr) -> Program {
        Program { palette: Vec::new(), theme: Vec::new(), components: Vec::new(), materials: Vec::new(), lets: Vec::new(), main }
    }

    /// The program with every expression given a span of its own.
    pub fn numbered(mut self) -> Program {
        fn walk(e: &mut Expr, file: File, n: &mut u32) {
            e.span = Span { file, at: *n };
            *n += 1;
            e.children_mut().for_each(|c| walk(c, file, n));
        }
        let mut n = 0;
        for b in self.palette.iter_mut().chain(&mut self.theme) {
            walk(&mut b.value, File::Prelude, &mut n);
        }
        for (i, c) in self.components.iter_mut().enumerate() {
            let mut n = 0;
            let file = File::Component(i as u32);
            for b in c.props.iter_mut().chain(&mut c.lets) {
                walk(&mut b.value, file, &mut n);
            }
            walk(&mut c.body, file, &mut n);
        }
        let mut n = 0;
        for b in self.materials.iter_mut().chain(&mut self.lets) {
            walk(&mut b.value, File::Main, &mut n);
        }
        walk(&mut self.main, File::Main, &mut n);
        self
    }

    /// Every expression, in no particular order.
    pub fn exprs(&self) -> Vec<&Expr> {
        fn walk<'a>(e: &'a Expr, out: &mut Vec<&'a Expr>) {
            out.push(e);
            e.children().for_each(|c| walk(c, out));
        }
        let mut out = Vec::new();
        let files = self.palette.iter().chain(&self.theme).chain(&self.materials).chain(&self.lets);
        let components = self.components.iter().flat_map(|c| c.props.iter().chain(&c.lets));
        for b in files.chain(components) {
            walk(&b.value, &mut out);
        }
        for c in &self.components {
            walk(&c.body, &mut out);
        }
        walk(&self.main, &mut out);
        out
    }

    /// The literals written in the program, by span.
    pub fn literals(&self) -> Vec<(Span, Lit)> {
        let resolved = crate::resolve(self);
        self.exprs()
            .into_iter()
            .filter_map(|e| match &e.kind {
                Kind::Lit(l) => Some((e.span, l.clone())),
                Kind::Name(n) if resolved.get(&e.span) == Some(&crate::Binder::Word) => Some((e.span, Lit::Word(n.clone()))),
                _ => None,
            })
            .collect()
    }

    /// The program with the literal at `span` written as `now`: a word as
    /// the name it is, which reads a binding where one is in scope.
    pub fn with_literal(&self, span: Span, now: Lit) -> Program {
        fn walk(e: &mut Expr, span: Span, now: &Lit) -> bool {
            if e.span == span {
                assert!(matches!(e.kind, Kind::Lit(_) | Kind::Name(_)), "{span:?} is not a literal");
                e.kind = match now {
                    Lit::Word(w) => Kind::Name(w.clone()),
                    _ => Kind::Lit(now.clone()),
                };
                return true;
            }
            e.children_mut().any(|c| walk(c, span, now))
        }
        let mut p = self.clone();
        let found = {
            let Program { palette, theme, components, materials, lets, main } = &mut p;
            let mut all = palette.iter_mut().chain(theme).chain(materials).chain(lets).map(|b| &mut b.value).collect::<Vec<_>>();
            for c in components.iter_mut() {
                all.extend(c.props.iter_mut().chain(&mut c.lets).map(|b| &mut b.value));
                all.push(&mut c.body);
            }
            all.push(main);
            all.into_iter().any(|e| walk(e, span, &now))
        };
        assert!(found, "no expression at {span:?}");
        p
    }
}

impl Expr {
    pub fn new(kind: Kind) -> Expr {
        Expr { kind, span: Span::NONE }
    }

    pub fn children(&self) -> Box<dyn Iterator<Item = &Expr> + '_> {
        match &self.kind {
            Kind::Lit(_) | Kind::Name(_) => Box::new(std::iter::empty()),
            Kind::Field(e, _) | Kind::Unary(_, e) => Box::new(std::iter::once(&**e)),
            Kind::Index(a, b) | Kind::Binary(_, a, b) | Kind::Let(_, a, b) => Box::new([&**a, &**b].into_iter()),
            Kind::For { list, body, .. } => Box::new([&**list, &**body].into_iter()),
            Kind::Cond(c, a, b) => Box::new([&**c, &**a, &**b].into_iter()),
            Kind::List(es) | Kind::Call(_, es) => Box::new(es.iter()),
            Kind::Record(fs) | Kind::Use { args: fs, .. } => Box::new(fs.iter().map(|(_, e)| e)),
        }
    }

    fn children_mut(&mut self) -> Box<dyn Iterator<Item = &mut Expr> + '_> {
        match &mut self.kind {
            Kind::Lit(_) | Kind::Name(_) => Box::new(std::iter::empty()),
            Kind::Field(e, _) | Kind::Unary(_, e) => Box::new(std::iter::once(&mut **e)),
            Kind::Index(a, b) | Kind::Binary(_, a, b) | Kind::Let(_, a, b) => Box::new([&mut **a, &mut **b].into_iter()),
            Kind::For { list, body, .. } => Box::new([&mut **list, &mut **body].into_iter()),
            Kind::Cond(c, a, b) => Box::new([&mut **c, &mut **a, &mut **b].into_iter()),
            Kind::List(es) | Kind::Call(_, es) => Box::new(es.iter_mut()),
            Kind::Record(fs) | Kind::Use { args: fs, .. } => Box::new(fs.iter_mut().map(|(_, e)| e)),
        }
    }
}

/// Constructors, for writing programs in tests.
pub mod build {
    use super::*;

    pub fn num(v: f32) -> Expr {
        Expr::new(Kind::Lit(Lit::Num(v, Unit::None)))
    }

    pub fn px(v: f32) -> Expr {
        Expr::new(Kind::Lit(Lit::Num(v, Unit::Px)))
    }

    pub fn deg(v: f32) -> Expr {
        Expr::new(Kind::Lit(Lit::Num(v, Unit::Deg)))
    }

    pub fn int(v: i64) -> Expr {
        Expr::new(Kind::Lit(Lit::Int(v)))
    }

    pub fn boolean(v: bool) -> Expr {
        Expr::new(Kind::Lit(Lit::Bool(v)))
    }

    pub fn string(v: &str) -> Expr {
        Expr::new(Kind::Lit(Lit::Str(Arc::from(v))))
    }

    pub fn hex(v: u32) -> Expr {
        Expr::new(Kind::Lit(Lit::Hex(v)))
    }

    pub fn name(n: &str) -> Expr {
        Expr::new(Kind::Name(Arc::from(n)))
    }

    pub fn field(e: Expr, k: &str) -> Expr {
        Expr::new(Kind::Field(Box::new(e), Arc::from(k)))
    }

    pub fn index(e: Expr, i: Expr) -> Expr {
        Expr::new(Kind::Index(Box::new(e), Box::new(i)))
    }

    pub fn list(es: Vec<Expr>) -> Expr {
        Expr::new(Kind::List(es))
    }

    pub fn record(fs: Vec<(&str, Expr)>) -> Expr {
        Expr::new(Kind::Record(fs.into_iter().map(|(k, e)| (Arc::from(k), e)).collect()))
    }

    pub fn unary(op: Unary, e: Expr) -> Expr {
        Expr::new(Kind::Unary(op, Box::new(e)))
    }

    pub fn binary(op: Binary, a: Expr, b: Expr) -> Expr {
        Expr::new(Kind::Binary(op, Box::new(a), Box::new(b)))
    }

    pub fn cond(c: Expr, a: Expr, b: Expr) -> Expr {
        Expr::new(Kind::Cond(Box::new(c), Box::new(a), Box::new(b)))
    }

    pub fn call(f: Builtin, args: Vec<Expr>) -> Expr {
        Expr::new(Kind::Call(f, args))
    }

    pub fn let_in(n: &str, value: Expr, body: Expr) -> Expr {
        Expr::new(Kind::Let(Arc::from(n), Box::new(value), Box::new(body)))
    }

    pub fn for_in(item: &str, index: Option<&str>, list: Expr, body: Expr) -> Expr {
        Expr::new(Kind::For { item: Arc::from(item), index: index.map(Arc::from), list: Box::new(list), body: Box::new(body) })
    }

    pub fn use_of(component: u32, args: Vec<(&str, Expr)>) -> Expr {
        Expr::new(Kind::Use { component, args: args.into_iter().map(|(k, e)| (Arc::from(k), e)).collect() })
    }

    pub fn binding(n: &str, value: Expr) -> Binding {
        Binding { name: Arc::from(n), value }
    }
}
