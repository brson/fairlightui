//! How a value was made: a DAG over the literals and inputs it came from.
//!
//! A derivation is built by a traced evaluation, each node from the nodes of
//! the values it was made from. Two things are asked of one:
//!
//! - its **leaves**, the literals that can change the value, every one of
//!   them (the completeness law), and as few others as can be told apart;
//! - its **replay**, the value made again from its leaves, perhaps edited,
//!   which is the value the edited program makes so long as every `if` and
//!   loop it passed through goes the same way (the local-edits law).
//!
//! A container's *shape* -- which list or record it is, its length, its
//! fields -- is told apart from what it holds: an element read out of a list
//! depends on that element and on whatever decided which list it was, and not
//! on its neighbours. Replay is as lazy: it finds a container's elements
//! reading only what decides its shape, and replays the one read. So a
//! replay reads no literal that is not a leaf, which is what makes the
//! completeness law follow from the other two.

use std::collections::BTreeSet;
use std::rc::Rc;
use std::sync::Arc;

use crate::expr::{Binary, Builtin, Lit, Span, Unary};
use crate::ops;
use crate::resolve::Binder;
use crate::value::{Data, Value};

#[derive(Clone, Debug)]
pub struct Derivation(Rc<How>);

/// What made a value, one step.
#[derive(Debug)]
pub enum How {
    /// A literal written in a file: the one thing an editor can change.
    Literal { at: Span, lit: Lit },
    /// A value from outside the program, or a bare name: shown, not edited.
    Input { at: Span, input: Input, value: Data },
    /// A name as written, and what it is bound to.
    Name { at: Span, name: Arc<str>, binder: Binder, of: Derivation },
    Unary { at: Span, op: Unary, arg: Derivation },
    Binary { at: Span, op: Binary, a: Derivation, b: Derivation },
    /// `and` or `or` decided by its left side, the right not evaluated.
    Decided { at: Span, op: Binary, a: Derivation },
    Call { at: Span, f: Builtin, args: Vec<Derivation> },
    List { at: Span, items: Vec<Derivation> },
    Record { at: Span, fields: Vec<(Arc<str>, Derivation)> },
    /// `record.key`: the field read, `from`, out of the record.
    Field { at: Span, key: Arc<str>, record: Derivation, from: Derivation },
    /// `list[index]`: element `i`, `from`, read out of the list. Which
    /// element is a decision, as an `if`'s branch is: a replay whose index
    /// names another diverges.
    Index { at: Span, list: Derivation, index: Derivation, i: usize, from: Derivation },
    /// `if`: its test, and the branch taken.
    Cond { at: Span, test: Derivation, taken: bool, branch: Derivation },
    /// A loop, as the list of what its body made of each element.
    For { at: Span, list: Derivation, bodies: Vec<Derivation> },
    /// A loop's index: element `i`'s place in the list, which depends on
    /// nothing written.
    Position { at: Span, list: Derivation, i: usize },
    /// An instance of a component, as what its body made.
    Use { at: Span, component: u32, body: Derivation },
    /// The document's material `index`, made of its definition's record:
    /// opaque, as a call is, so every field's literal is a leaf.
    Material { at: Span, index: u32, record: Derivation },
}

/// What a value from outside the program is.
#[derive(Clone, PartialEq, Debug)]
pub enum Input {
    Time,
    Model(Arc<str>),
    /// A bare name that named no binding.
    Word(Arc<str>),
}

/// What a container is made of, for a replay to read one element of.
#[derive(Clone, Debug)]
pub enum Elements {
    List(Vec<Derivation>),
    Record(Vec<(Arc<str>, Derivation)>),
    /// No container traced element by element: replayed whole.
    Whole(Value),
}

/// Why a replay has no value.
#[derive(Clone, PartialEq, Debug)]
pub enum Replay {
    /// An `if`, a loop or an `and` or `or` would go another way than it went,
    /// at this span, and what the other way makes was never traced.
    Diverged(Span),
    /// An operator refused what it was given, as evaluation would.
    Failed(String),
}

impl Derivation {
    pub fn new(how: How) -> Derivation {
        Derivation(Rc::new(how))
    }

    pub fn how(&self) -> &How {
        &self.0
    }

    /// Whether two handles are the one node.
    pub fn same(&self, other: &Derivation) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Every literal that can change the value, by span.
    pub fn leaves(&self) -> BTreeSet<Span> {
        let mut out = BTreeSet::new();
        self.leaves_into(&mut out);
        out
    }

    fn leaves_into(&self, out: &mut BTreeSet<Span>) {
        match self.how() {
            How::Literal { at, .. } => {
                out.insert(*at);
            }
            How::Input { .. } => {}
            How::Name { of, .. } => of.leaves_into(out),
            How::Unary { arg, .. } => arg.leaves_into(out),
            How::Binary { a, b, .. } => {
                a.leaves_into(out);
                b.leaves_into(out);
            }
            How::Decided { a, .. } => a.leaves_into(out),
            How::Call { args, .. } => args.iter().for_each(|d| d.leaves_into(out)),
            How::List { items, .. } => items.iter().for_each(|d| d.leaves_into(out)),
            How::Record { fields, .. } => fields.iter().for_each(|(_, d)| d.leaves_into(out)),
            How::Field { record, from, .. } => {
                from.leaves_into(out);
                record.shape_into(out);
            }
            How::Index { list, index, from, .. } => {
                from.leaves_into(out);
                index.leaves_into(out);
                list.shape_into(out);
            }
            How::Cond { test, branch, .. } => {
                test.leaves_into(out);
                branch.leaves_into(out);
            }
            How::For { list, bodies, .. } => {
                list.shape_into(out);
                bodies.iter().for_each(|d| d.leaves_into(out));
            }
            // A loop's index is its place, whatever the list is; the loop's
            // own value, the only way out of it, depends on the list's shape.
            How::Position { .. } => {}
            How::Use { body, .. } => body.leaves_into(out),
            How::Material { record, .. } => record.leaves_into(out),
        }
    }

    /// The literals that can change the shape of a container this made --
    /// which list or record it is, how long, with which fields -- and not
    /// what it holds.
    fn shape_into(&self, out: &mut BTreeSet<Span>) {
        match self.how() {
            // Written out, a list's length and a record's fields are syntax.
            How::List { .. } | How::Record { .. } | How::Input { .. } | How::Literal { .. } => {}
            How::Name { of, .. } => of.shape_into(out),
            How::Field { record, from, .. } => {
                from.shape_into(out);
                record.shape_into(out);
            }
            How::Index { list, index, from, .. } => {
                from.shape_into(out);
                index.leaves_into(out);
                list.shape_into(out);
            }
            How::Cond { test, branch, .. } => {
                test.leaves_into(out);
                branch.shape_into(out);
            }
            How::For { list, .. } => list.shape_into(out),
            How::Use { body, .. } => body.shape_into(out),
            // None of these makes a container; all of what made it is the
            // safe answer should one ever be indexed.
            How::Unary { .. }
            | How::Binary { .. }
            | How::Decided { .. }
            | How::Call { .. }
            | How::Position { .. }
            | How::Material { .. } => {
                self.leaves_into(out)
            }
        }
    }

    /// The value made again from the leaves, each as written or as `edit`
    /// rewrites it.
    pub fn replay(&self, edit: &dyn Fn(Span) -> Option<Lit>) -> Result<Value, Replay> {
        let data = |r: Result<Data, String>| r.map(Value::plain).map_err(Replay::Failed);
        match self.how() {
            How::Literal { at, lit } => Ok(Value::plain(ops::literal(&edit(*at).unwrap_or_else(|| lit.clone())))),
            How::Input { value, .. } => Ok(Value::plain(value.clone())),
            How::Name { of, .. } => of.replay(edit),
            How::Unary { op, arg, .. } => data(ops::unary(*op, &arg.replay(edit)?)),
            How::Binary { op: op @ (Binary::And | Binary::Or), a, b, .. } => {
                let a = a.replay(edit)?;
                match ops::decided(*op, &a).map_err(Replay::Failed)? {
                    Some(answer) => Ok(Value::plain(Data::Bool(answer))),
                    None => data(ops::undecided(&b.replay(edit)?)),
                }
            }
            How::Binary { op, a, b, .. } => {
                let a = a.replay(edit)?;
                data(ops::binary(*op, &a, &b.replay(edit)?))
            }
            How::Decided { at, op, a } => match ops::decided(*op, &a.replay(edit)?).map_err(Replay::Failed)? {
                Some(answer) => Ok(Value::plain(Data::Bool(answer))),
                None => Err(Replay::Diverged(*at)),
            },
            How::Call { f, args, .. } => {
                let vs = args.iter().map(|d| d.replay(edit)).collect::<Result<Vec<_>, _>>()?;
                data(ops::call(*f, &vs))
            }
            How::List { items, .. } => {
                let vs = items.iter().map(|d| d.replay(edit)).collect::<Result<Vec<_>, _>>()?;
                Ok(Value::plain(Data::List(vs.into())))
            }
            How::Record { fields, .. } => {
                let fs = fields.iter().map(|(k, d)| Ok((k.clone(), d.replay(edit)?))).collect::<Result<Vec<_>, _>>()?;
                Ok(Value::plain(Data::Record(fs.into())))
            }
            How::Field { key, record, .. } => match record.elements(edit)? {
                Elements::Record(fields) => match fields.iter().find(|(k, _)| k == key) {
                    Some((_, d)) => d.replay(edit),
                    None => Err(Replay::Failed(format!("no field `{key}`"))),
                },
                Elements::List(_) => Err(Replay::Failed(format!("a list has no field `{key}`"))),
                Elements::Whole(v) => ops::field(&v, key).map_err(Replay::Failed),
            },
            How::Index { at, list, index, i, .. } => match self.select(*at, list, index, *i, edit)? {
                Elements::Whole(v) => Ok(v),
                Elements::List(_) | Elements::Record(_) => unreachable!("an element is selected whole"),
            },
            How::Cond { at, test, taken, branch } => {
                let t = test.replay(edit)?;
                let t = t.as_bool().ok_or_else(|| Replay::Failed(format!("a condition is true or false, not {}", t.described())))?;
                if t != *taken {
                    return Err(Replay::Diverged(*at));
                }
                branch.replay(edit)
            }
            How::For { at, list, bodies } => {
                let n = match list.elements(edit)? {
                    Elements::List(items) => items.len(),
                    Elements::Whole(Value { data: Data::List(xs), .. }) => xs.len(),
                    Elements::Record(_) => return Err(Replay::Failed("a loop runs over a list, not a record".into())),
                    Elements::Whole(v) => return Err(Replay::Failed(format!("a loop runs over a list, not {}", v.described()))),
                };
                if n != bodies.len() {
                    return Err(Replay::Diverged(*at));
                }
                let vs = bodies.iter().map(|d| d.replay(edit)).collect::<Result<Vec<_>, _>>()?;
                Ok(Value::plain(Data::List(vs.into())))
            }
            How::Position { i, .. } => Ok(Value::plain(Data::Int(*i as i64))),
            How::Use { body, .. } => body.replay(edit),
            How::Material { index, record, .. } => match record.replay(edit)?.data {
                Data::Record(fields) => Ok(Value::plain(Data::Material(*index, fields))),
                _ => unreachable!("a material's definition is a record written out"),
            },
        }
    }

    /// The elements of the container this made, as the derivations of each,
    /// found reading only what decides its shape; or, of a value that is no
    /// container or holds none traced, the value whole.
    pub fn elements(&self, edit: &dyn Fn(Span) -> Option<Lit>) -> Result<Elements, Replay> {
        match self.how() {
            How::List { items, .. } => Ok(Elements::List(items.clone())),
            How::Record { fields, .. } => Ok(Elements::Record(fields.clone())),
            How::Name { of, .. } => of.elements(edit),
            How::Cond { at, test, taken, branch } => {
                let t = test.replay(edit)?;
                let t = t.as_bool().ok_or_else(|| Replay::Failed(format!("a condition is true or false, not {}", t.described())))?;
                if t != *taken {
                    return Err(Replay::Diverged(*at));
                }
                branch.elements(edit)
            }
            How::For { at, list, bodies } => {
                let n = match list.elements(edit)? {
                    Elements::List(items) => items.len(),
                    Elements::Whole(Value { data: Data::List(xs), .. }) => xs.len(),
                    _ => return Err(Replay::Failed("a loop runs over a list".into())),
                };
                if n != bodies.len() {
                    return Err(Replay::Diverged(*at));
                }
                Ok(Elements::List(bodies.clone()))
            }
            How::Field { key, record, .. } => match record.elements(edit)? {
                Elements::Record(fields) => match fields.iter().find(|(k, _)| k == key) {
                    Some((_, d)) => d.elements(edit),
                    None => Err(Replay::Failed(format!("no field `{key}`"))),
                },
                Elements::List(_) => Err(Replay::Failed(format!("a list has no field `{key}`"))),
                Elements::Whole(v) => ops::field(&v, key).map(Elements::Whole).map_err(Replay::Failed),
            },
            How::Use { body, .. } => body.elements(edit),
            How::Index { at, list, index, i, .. } => {
                let elements = list.elements(edit)?;
                let n = ops::element(&index.replay(edit)?, usize::MAX).map_err(Replay::Failed)?;
                if n != *i {
                    return Err(Replay::Diverged(*at));
                }
                match elements {
                    Elements::List(items) if *i < items.len() => items[*i].elements(edit),
                    Elements::List(_) => Err(Replay::Failed(format!("index {i} is past the end of a list"))),
                    _ => Ok(Elements::Whole(self.replay(edit)?)),
                }
            }
            How::Literal { .. }
            | How::Input { .. }
            | How::Unary { .. }
            | How::Binary { .. }
            | How::Decided { .. }
            | How::Call { .. }
            | How::Position { .. }
            | How::Material { .. } => Ok(Elements::Whole(self.replay(edit)?)),
        }
    }

    /// Element `i` of what `list` made, replayed whole, where `index` still
    /// names it.
    fn select(
        &self,
        at: Span,
        list: &Derivation,
        index: &Derivation,
        i: usize,
        edit: &dyn Fn(Span) -> Option<Lit>,
    ) -> Result<Elements, Replay> {
        let elements = list.elements(edit)?;
        let index = index.replay(edit)?;
        let len = match &elements {
            Elements::List(items) => items.len(),
            Elements::Whole(Value { data: Data::List(xs), .. }) => xs.len(),
            Elements::Record(_) => return Err(Replay::Failed("cannot index a record".into())),
            Elements::Whole(v) => return ops::index(v, &index).map(Elements::Whole).map_err(Replay::Failed),
        };
        if ops::element(&index, usize::MAX).map_err(Replay::Failed)? != i {
            return Err(Replay::Diverged(at));
        }
        ops::element(&index, len).map_err(Replay::Failed)?;
        Ok(Elements::Whole(match elements {
            Elements::List(items) => items[i].replay(edit)?,
            Elements::Whole(v) => ops::index(&v, &index).map_err(Replay::Failed)?,
            Elements::Record(_) => unreachable!("refused above"),
        }))
    }

    /// Every node reachable, this one first, each once.
    pub fn nodes(&self) -> Vec<Derivation> {
        let mut out: Vec<Derivation> = Vec::new();
        let mut stack = vec![self.clone()];
        while let Some(d) = stack.pop() {
            if out.iter().any(|o| o.same(&d)) {
                continue;
            }
            stack.extend(d.children().into_iter().rev());
            out.push(d);
        }
        out
    }

    /// The nodes this one was made from.
    pub fn children(&self) -> Vec<Derivation> {
        match self.how() {
            How::Literal { .. } | How::Input { .. } => Vec::new(),
            How::Name { of, .. } => vec![of.clone()],
            How::Unary { arg, .. } => vec![arg.clone()],
            How::Binary { a, b, .. } => vec![a.clone(), b.clone()],
            How::Decided { a, .. } => vec![a.clone()],
            How::Call { args, .. } => args.clone(),
            How::List { items, .. } => items.clone(),
            How::Record { fields, .. } => fields.iter().map(|(_, d)| d.clone()).collect(),
            How::Field { record, from, .. } => vec![record.clone(), from.clone()],
            How::Index { list, index, from, .. } => vec![list.clone(), index.clone(), from.clone()],
            How::Cond { test, branch, .. } => vec![test.clone(), branch.clone()],
            How::For { list, bodies, .. } => std::iter::once(list.clone()).chain(bodies.iter().cloned()).collect(),
            How::Position { list, .. } => vec![list.clone()],
            How::Use { body, .. } => vec![body.clone()],
            How::Material { record, .. } => vec![record.clone()],
        }
    }
}
