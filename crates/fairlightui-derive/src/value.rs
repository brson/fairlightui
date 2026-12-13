//! Values, each with how it was made when that is being traced.

use std::rc::Rc;
use std::sync::Arc;

use fairlightui_core::color::Color;

use crate::derivation::Derivation;

/// What a number measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    None,
    Px,
    Deg,
}

#[derive(Clone, Debug)]
pub struct Value {
    pub data: Data,
    /// How it was made, on a traced evaluation.
    pub why: Option<Derivation>,
}

/// What a value is, apart from how it was made.
#[derive(Clone, Debug)]
pub enum Data {
    Num(f32, Unit),
    /// A whole number, which goes wherever a bare number goes.
    Int(i64),
    Bool(bool),
    Str(Arc<str>),
    Colour(Color),
    List(Rc<[Value]>),
    Record(Rc<[(Arc<str>, Value)]>),
    /// A bare name that named no binding.
    Word(Arc<str>),
    /// The document's material `index`, and its fields as its definition
    /// made them: the language holds a material by its entry in a table,
    /// whose fields the definition gives.
    Material(u32, Rc<[(Arc<str>, Value)]>),
}

/// Values are the same when what they are is, however they were made, and
/// numbers are the same when their bits are: the equality memoising and
/// reuse compare by, and the one the laws are stated in.
impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        self.data == other.data
    }
}

impl PartialEq for Data {
    fn eq(&self, other: &Data) -> bool {
        let colour = |c: &Color| [c.r, c.g, c.b, c.a].map(f32::to_bits);
        match (self, other) {
            (Data::Num(a, u), Data::Num(b, v)) => a.to_bits() == b.to_bits() && u == v,
            (Data::Int(a), Data::Int(b)) => a == b,
            (Data::Bool(a), Data::Bool(b)) => a == b,
            (Data::Str(a), Data::Str(b)) | (Data::Word(a), Data::Word(b)) => a == b,
            (Data::Colour(a), Data::Colour(b)) => colour(a) == colour(b),
            (Data::List(a), Data::List(b)) => a == b,
            (Data::Record(a), Data::Record(b)) => a == b,
            (Data::Material(i, a), Data::Material(j, b)) => i == j && a == b,
            _ => false,
        }
    }
}

impl Value {
    pub fn plain(data: Data) -> Value {
        Value { data, why: None }
    }

    /// The value with no derivation, in it or in anything it holds.
    pub fn stripped(&self) -> Value {
        let data = match &self.data {
            Data::List(xs) => Data::List(xs.iter().map(Value::stripped).collect()),
            Data::Record(fs) => Data::Record(fs.iter().map(|(k, v)| (k.clone(), v.stripped())).collect()),
            Data::Material(i, fs) => Data::Material(*i, fs.iter().map(|(k, v)| (k.clone(), v.stripped())).collect()),
            other => other.clone(),
        };
        Value::plain(data)
    }

    /// Whether it or anything it holds has a derivation.
    pub fn traced(&self) -> bool {
        self.why.is_some()
            || match &self.data {
                Data::List(xs) => xs.iter().any(Value::traced),
                Data::Record(fs) | Data::Material(_, fs) => fs.iter().any(|(_, v)| v.traced()),
                _ => false,
            }
    }

    /// A number and what it measures, of a number or a whole number.
    pub fn quantity(&self) -> Option<(f32, Unit)> {
        match self.data {
            Data::Num(v, u) => Some((v, u)),
            Data::Int(n) => Some((n as f32, Unit::None)),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self.data {
            Data::Bool(b) => Some(b),
            _ => None,
        }
    }

    pub fn as_int(&self) -> Option<i64> {
        match self.data {
            Data::Int(n) => Some(n),
            _ => None,
        }
    }

    /// The language's `==`: numbers by quantity, whatever their kind of
    /// number.
    pub fn equals(&self, other: &Value) -> bool {
        match (&self.data, &other.data) {
            (Data::Int(a), Data::Int(b)) => a == b,
            (Data::Num(..) | Data::Int(_), Data::Num(..) | Data::Int(_)) => {
                let ((a, u), (b, v)) = (self.quantity().expect("a number"), other.quantity().expect("a number"));
                u == v && a == b
            }
            (Data::Str(a), Data::Str(b)) | (Data::Word(a), Data::Word(b)) => a == b,
            (Data::Bool(a), Data::Bool(b)) => a == b,
            (Data::Colour(a), Data::Colour(b)) => a == b,
            (Data::List(a), Data::List(b)) => a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.equals(y)),
            (Data::Record(a), Data::Record(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|((j, x), (k, y))| j == k && x.equals(y))
            }
            // The language compares a material's entry in its table, and one
            // entry is always one definition's fields.
            (Data::Material(i, a), Data::Material(j, b)) => {
                i == j && a.len() == b.len() && a.iter().zip(b.iter()).all(|((j, x), (k, y))| j == k && x.equals(y))
            }
            _ => false,
        }
    }

    /// The units of the first two numbers, anywhere in the two, that are not
    /// the same quantity, for `==` to refuse.
    pub fn mismatch(&self, other: &Value) -> Option<(Unit, Unit)> {
        match (&self.data, &other.data) {
            (Data::Num(..) | Data::Int(_), Data::Num(..) | Data::Int(_)) => {
                let ((_, u), (_, v)) = (self.quantity().expect("a number"), other.quantity().expect("a number"));
                (u != v).then_some((u, v))
            }
            (Data::List(a), Data::List(b)) => a.iter().zip(b.iter()).find_map(|(x, y)| x.mismatch(y)),
            (Data::Record(a), Data::Record(b)) => {
                a.iter().find_map(|(k, x)| b.iter().find(|(j, _)| j == k).and_then(|(_, y)| x.mismatch(y)))
            }
            _ => None,
        }
    }

    /// What it is, for a complaint.
    pub fn described(&self) -> &'static str {
        match self.data {
            Data::Num(_, Unit::None) => "a number",
            Data::Num(_, Unit::Px) => "a length",
            Data::Num(_, Unit::Deg) => "an angle",
            Data::Int(_) => "a whole number",
            Data::Bool(_) => "true or false",
            Data::Str(_) => "text",
            Data::Colour(_) => "a colour",
            Data::List(_) => "a list",
            Data::Record(_) => "a record",
            Data::Material(..) => "a material",
            Data::Word(_) => "a name",
        }
    }
}
