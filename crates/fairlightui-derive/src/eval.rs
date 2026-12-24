//! Evaluation, traced or not.
//!
//! One evaluator: traced, each value it makes carries a [`Derivation`] built
//! from its operands'; untraced, none does, and nothing else differs (the
//! erasure law). A bound name holds the value it was given, derivation and
//! all, so what a `let`, a loop's item, a prop or a palette entry was made
//! from travels with it by the evaluator's own rules.
//!
//! Every file's bindings are evaluated, in order, before what reads them,
//! as the language does; a component's props and `let`s once per instance.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use crate::derivation::{Derivation, How, Input};
use crate::expr::{Binary, Expr, File, Kind, Lit, Program, Span};
use crate::ops;
use crate::resolve::Binder;
use crate::value::{Data, Value};

/// What a program reads from outside: the clock and the model.
#[derive(Clone, Debug, Default)]
pub struct Inputs {
    pub t: f32,
    pub model: Vec<(Arc<str>, Data)>,
}

/// Why a program has no value.
#[derive(Clone, PartialEq, Debug)]
pub struct Error {
    pub at: Span,
    pub what: String,
}

/// A program's value, and the binder of every name looked up making it.
#[derive(Debug)]
pub struct Evaluated {
    pub value: Value,
    pub names: Vec<(Span, Binder)>,
}

#[derive(Clone)]
struct Bound {
    name: Arc<str>,
    value: Value,
    binder: Binder,
}

struct Cx<'p> {
    p: &'p Program,
    inputs: &'p Inputs,
    trace: bool,
    palette: Rc<Vec<Bound>>,
    theme: Vec<Value>,
    names: RefCell<Vec<(Span, Binder)>>,
}

#[derive(Clone)]
struct Env {
    locals: Vec<Bound>,
    file: Rc<Vec<Bound>>,
    /// The prelude's palette, after the file; empty in the prelude itself.
    shared: Rc<Vec<Bound>>,
}

impl Env {
    fn find(&self, n: &str) -> Option<&Bound> {
        fn found<'a>(bs: &'a [Bound], n: &str) -> Option<&'a Bound> {
            bs.iter().rev().find(|b| &*b.name == n)
        }
        found(&self.locals, n).or_else(|| found(&self.file, n)).or_else(|| found(&self.shared, n))
    }
}

/// `p`'s value, of `inputs`, traced or not.
pub fn eval(p: &Program, inputs: &Inputs, trace: bool) -> Result<Evaluated, Error> {
    let mut cx = Cx { p, inputs, trace, palette: Rc::default(), theme: Vec::new(), names: RefCell::default() };
    let mut palette = Vec::new();
    for (i, b) in p.palette.iter().enumerate() {
        let env = Env { locals: Vec::new(), file: Rc::new(palette.clone()), shared: Rc::default() };
        let value = cx.eval(&b.value, &env)?;
        palette.push(Bound { name: b.name.clone(), value, binder: Binder::File { file: File::Prelude, index: i as u32 } });
    }
    let palette = Rc::new(palette);
    let env = Env { locals: Vec::new(), file: palette.clone(), shared: Rc::default() };
    for b in &p.theme {
        let v = cx.eval(&b.value, &env)?;
        cx.theme.push(v);
    }
    cx.palette = palette;
    let mut env = Env { locals: Vec::new(), file: Rc::default(), shared: cx.palette.clone() };
    // The materials first, each made in a scope that binds nothing.
    for (i, b) in p.materials.iter().enumerate() {
        let nothing = Env { locals: Vec::new(), file: Rc::default(), shared: Rc::default() };
        let record = cx.eval(&b.value, &nothing)?;
        let Data::Record(fields) = &record.data else {
            return Err(Error { at: b.value.span, what: format!("a material is a record of its fields, not {}", record.described()) });
        };
        let at = b.value.span;
        let value = cx.made(Data::Material(i as u32, fields.clone()), || How::Material { at, index: i as u32, record: Cx::why(&record) });
        Rc::make_mut(&mut env.file).push(Bound { name: b.name.clone(), value, binder: Binder::Material(i as u32) });
    }
    for (i, b) in p.lets.iter().enumerate() {
        let value = cx.eval(&b.value, &env)?;
        Rc::make_mut(&mut env.file).push(Bound {
            name: b.name.clone(),
            value,
            binder: Binder::File { file: File::Main, index: i as u32 },
        });
    }
    let value = cx.eval(&p.main, &env)?;
    Ok(Evaluated { value, names: cx.names.into_inner() })
}

impl Cx<'_> {
    fn how(&self, how: impl FnOnce() -> How) -> Option<Derivation> {
        self.trace.then(|| Derivation::new(how()))
    }

    /// `data`, made as `how` says.
    fn made(&self, data: Data, how: impl FnOnce() -> How) -> Value {
        Value { data, why: self.how(how) }
    }

    /// The derivation of a value made by a traced evaluation.
    fn why(v: &Value) -> Derivation {
        v.why.clone().expect("a traced evaluation traces every value")
    }

    fn fail(at: Span) -> impl FnOnce(String) -> Error {
        move |what| Error { at, what }
    }

    fn named(&self, at: Span, b: &Bound) -> Value {
        self.names.borrow_mut().push((at, b.binder.clone()));
        self.made(b.value.data.clone(), || How::Name { at, name: b.name.clone(), binder: b.binder.clone(), of: Self::why(&b.value) })
    }

    /// A value from outside, and every value it holds, each made by it.
    fn input(&self, at: Span, input: Input, data: Data) -> Value {
        if !self.trace {
            return Value::plain(data);
        }
        let data = match data {
            Data::List(xs) => Data::List(xs.iter().map(|x| self.input(at, input.clone(), x.data.clone())).collect()),
            Data::Record(fs) => {
                Data::Record(fs.iter().map(|(k, x)| (k.clone(), self.input(at, input.clone(), x.data.clone()))).collect())
            }
            other => other,
        };
        let value = Value::plain(data.clone()).stripped().data;
        self.made(data, || How::Input { at, input, value })
    }

    fn eval(&self, e: &Expr, env: &Env) -> Result<Value, Error> {
        let at = e.span;
        match &e.kind {
            Kind::Lit(lit) => Ok(self.made(ops::literal(lit), || How::Literal { at, lit: lit.clone() })),
            Kind::Name(n) => {
                if let Some(b) = env.find(n) {
                    return Ok(self.named(at, b));
                }
                if &**n == "t" {
                    self.names.borrow_mut().push((at, Binder::Time));
                    return Ok(self.input(at, Input::Time, Data::Num(self.inputs.t, crate::value::Unit::None)));
                }
                self.names.borrow_mut().push((at, Binder::Word));
                let lit = Lit::Word(n.clone());
                Ok(self.made(ops::literal(&lit), || How::Literal { at, lit }))
            }
            Kind::Field(base, k)
                if let Kind::Name(root) = &base.kind
                    && &**root == "theme"
                    && env.find(root).is_none() =>
            {
                let i = self.p.theme.iter().position(|b| b.name == *k).ok_or_else(|| Error { at, what: format!("the theme has no `{k}`") })?;
                let b = Bound { name: k.clone(), value: self.theme[i].clone(), binder: Binder::Theme(i as u32) };
                Ok(self.named(at, &b))
            }
            Kind::Field(base, k)
                if let Kind::Name(root) = &base.kind
                    && &**root == "model"
                    && env.find(root).is_none() =>
            {
                let (_, data) = self.inputs.model.iter().find(|(n, _)| n == k).ok_or_else(|| Error { at, what: format!("no model slot named `{k}`") })?;
                self.names.borrow_mut().push((at, Binder::Model(k.clone())));
                Ok(self.input(at, Input::Model(k.clone()), data.clone()))
            }
            Kind::Field(base, k) => {
                let record = self.eval(base, env)?;
                let v = ops::field(&record, k).map_err(Self::fail(at))?;
                Ok(Value {
                    data: v.data.clone(),
                    why: self.how(|| How::Field { at, key: k.clone(), record: Self::why(&record), from: Self::why(&v) }),
                })
            }
            Kind::Index(base, i) => {
                let index = self.eval(i, env)?;
                let list = self.eval(base, env)?;
                let v = ops::index(&list, &index).map_err(Self::fail(at))?;
                let i = index.as_int().expect("an index that names an element is whole") as usize;
                Ok(Value {
                    data: v.data.clone(),
                    why: self.how(|| How::Index { at, list: Self::why(&list), index: Self::why(&index), i, from: Self::why(&v) }),
                })
            }
            Kind::List(es) => {
                let vs = es.iter().map(|x| self.eval(x, env)).collect::<Result<Vec<_>, _>>()?;
                let items = || vs.iter().map(Self::why).collect();
                let why = self.how(|| How::List { at, items: items() });
                Ok(Value { data: Data::List(vs.into()), why })
            }
            Kind::Record(fs) => {
                let vs = fs.iter().map(|(k, x)| Ok((k.clone(), self.eval(x, env)?))).collect::<Result<Vec<_>, Error>>()?;
                let why = self.how(|| How::Record { at, fields: vs.iter().map(|(k, v)| (k.clone(), Self::why(v))).collect() });
                Ok(Value { data: Data::Record(vs.into()), why })
            }
            Kind::Unary(op, x) => {
                let v = self.eval(x, env)?;
                let data = ops::unary(*op, &v).map_err(Self::fail(at))?;
                Ok(self.made(data, || How::Unary { at, op: *op, arg: Self::why(&v) }))
            }
            Kind::Binary(op @ (Binary::And | Binary::Or), l, r) => {
                let a = self.eval(l, env)?;
                if let Some(answer) = ops::decided(*op, &a).map_err(Self::fail(l.span))? {
                    return Ok(self.made(Data::Bool(answer), || How::Decided { at, op: *op, a: Self::why(&a) }));
                }
                let b = self.eval(r, env)?;
                let data = ops::undecided(&b).map_err(Self::fail(r.span))?;
                Ok(self.made(data, || How::Binary { at, op: *op, a: Self::why(&a), b: Self::why(&b) }))
            }
            Kind::Binary(op, l, r) => {
                let a = self.eval(l, env)?;
                let b = self.eval(r, env)?;
                let data = ops::binary(*op, &a, &b).map_err(Self::fail(at))?;
                Ok(self.made(data, || How::Binary { at, op: *op, a: Self::why(&a), b: Self::why(&b) }))
            }
            Kind::Cond(c, a, b) => {
                let test = self.eval(c, env)?;
                let taken =
                    test.as_bool().ok_or_else(|| Error { at, what: format!("a condition is true or false, not {}", test.described()) })?;
                let v = self.eval(if taken { a } else { b }, env)?;
                Ok(Value { data: v.data.clone(), why: self.how(|| How::Cond { at, test: Self::why(&test), taken, branch: Self::why(&v) }) })
            }
            Kind::Call(f, args) => {
                let vs = args.iter().map(|x| self.eval(x, env)).collect::<Result<Vec<_>, _>>()?;
                let data = ops::call(*f, &vs).map_err(Self::fail(at))?;
                Ok(self.made(data, || How::Call { at, f: *f, args: vs.iter().map(Self::why).collect() }))
            }
            Kind::Let(n, value, body) => {
                let value = self.eval(value, env)?;
                let mut inner = env.clone();
                inner.locals.push(Bound { name: n.clone(), value, binder: Binder::Local { at, index: false } });
                self.eval(body, &inner)
            }
            Kind::For { item, index, list, body } => {
                let l = self.eval(list, env)?;
                let Data::List(xs) = &l.data else {
                    return Err(Error { at, what: format!("a loop runs over a list, not {}", l.described()) });
                };
                let mut bodies = Vec::with_capacity(xs.len());
                for (i, x) in xs.iter().enumerate() {
                    let mut inner = env.clone();
                    inner.locals.push(Bound { name: item.clone(), value: x.clone(), binder: Binder::Local { at, index: false } });
                    if let Some(index) = index {
                        let place = self.made(Data::Int(i as i64), || How::Position { at, list: Self::why(&l), i });
                        inner.locals.push(Bound { name: index.clone(), value: place, binder: Binder::Local { at, index: true } });
                    }
                    bodies.push(self.eval(body, &inner)?);
                }
                let why = self.how(|| How::For { at, list: Self::why(&l), bodies: bodies.iter().map(Self::why).collect() });
                Ok(Value { data: Data::List(bodies.into()), why })
            }
            Kind::Use { component, args } => {
                let c = self.p.components.get(*component as usize).ok_or_else(|| Error { at, what: format!("no component {component}") })?;
                if let Some((k, _)) = args.iter().find(|(k, _)| !c.props.iter().any(|p| p.name == *k)) {
                    return Err(Error { at, what: format!("the component has no prop `{k}`") });
                }
                let file = File::Component(*component);
                let mut own = Env { locals: Vec::new(), file: Rc::default(), shared: self.palette.clone() };
                for (i, b) in c.props.iter().chain(&c.lets).enumerate() {
                    let passed = (i < c.props.len()).then(|| args.iter().find(|(k, _)| *k == b.name)).flatten();
                    let value = match passed {
                        Some((_, arg)) => self.eval(arg, env)?,
                        None => self.eval(&b.value, &own)?,
                    };
                    Rc::make_mut(&mut own.file).push(Bound { name: b.name.clone(), value, binder: Binder::File { file, index: i as u32 } });
                }
                let v = self.eval(&c.body, &own)?;
                Ok(Value { data: v.data.clone(), why: self.how(|| How::Use { at, component: *component, body: Self::why(&v) }) })
            }
        }
    }
}
