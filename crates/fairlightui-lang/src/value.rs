//! What an expression evaluates to.
//!
//! Dynamic, per the design doc's open question: a `Value` tree keeps the loop
//! fast and needs no codegen, and a typed binding to a Rust struct can come
//! later as a derive checked at load rather than at compile time.

use std::sync::Arc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::finish::Finish;
use fairlightui_core::material::MaterialId;
use fairlightui_core::text::Str;

use crate::diag::Span;
use crate::unit::Unit;

#[derive(Clone, Debug)]
pub enum Value {
    Num(f32, Unit),
    /// A whole number: a count, an index, a selection. It goes wherever a
    /// bare number goes, and is converted there; a number never goes where
    /// one of these must.
    Int(i64),
    Str(Str),
    Bool(bool),
    /// A colour, and only that: a quantity of light with no claim about what
    /// it means. Written as a hex literal, or read off a finish.
    ///
    /// It is not paint until a finish's `albedo` field says so, and not light
    /// until its `emission` field does. That is the whole of the language's
    /// colour typing: one kind of colour, and fields that say what a colour is
    /// being used for.
    ///
    /// With the literal it was written as, when it is one passed along
    /// unchanged; arithmetic makes a colour no literal is.
    Colour(Color, Option<Lit>),
    /// The paint, material and light of one drawn surface: what it reflects,
    /// what it is made of, and the light it makes. The unit of painting --
    /// every slot that paints takes one.
    ///
    /// With the literals its albedo and emission were, as a colour keeps its
    /// own.
    Finish(Finish, Option<Arc<FinishLits>>),
    /// A material, as a reference to its definition: what a material's name
    /// is bound to, resolved where it is written, so one passed to a
    /// component is the caller's whatever the component calls it.
    Material(MaterialId),
    Range(f32, f32),
    /// A list, of any length, what `[…]` and `fill` make.
    List(Arc<[Value]>),
    /// A tuple, what `(a, b, …)` makes: as many as were written, each in its
    /// place. Where a pair, edges, corners or an outline is read, and not a
    /// list, which is no tuple however many it holds.
    Tuple(Arc<[Value]>),
    Record(Arc<[(String, Value)]>),
    /// A bare identifier that named no binding: `dome`, `own`, `center`.
    /// What it means is the receiving property's business.
    Name(Arc<str>),
    /// A bare name subscripted, which is only ever an id: the language doc
    /// defines `cfg[i]` as `Id::new("cfg").indexed(i)`. Kept distinct from a list
    /// index because a name has no elements to index into.
    Indexed(Arc<str>, usize),
    /// `bevel(2px)`, `vertical(200px)` -- a name applied to arguments, kept
    /// unevaluated in the same sense: the property decides.
    Call(Arc<str>, Arc<[Value]>),
    Nil,
}

/// Where a literal is written: the module whose code it is, and its span
/// there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Lit {
    pub module: u32,
    pub start: u32,
    pub end: u32,
}

impl Lit {
    pub fn at(module: usize, span: Span) -> Lit {
        Lit { module: module as u32, start: span.start as u32, end: span.end as u32 }
    }
}

/// The literals a finish's colours were, each when it was one.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct FinishLits {
    pub albedo: Option<Lit>,
    pub emission: Option<Lit>,
}

impl FinishLits {
    /// What a finish made from `v`, a finish or a record of its fields,
    /// was written as. `None` when neither colour was a literal.
    pub fn of(v: &Value) -> Option<Arc<FinishLits>> {
        match v {
            Value::Finish(_, lits) => lits.clone(),
            Value::Record(fields) => {
                let lit = |name: &str| match fields.iter().find(|(k, _)| k == name) {
                    Some((_, Value::Colour(_, lit))) => *lit,
                    _ => None,
                };
                let lits = FinishLits { albedo: lit("albedo"), emission: lit("emission") };
                (lits != FinishLits::default()).then(|| Arc::new(lits))
            }
            _ => None,
        }
    }

    /// What a finish with its light scaled was written as: its albedo, and
    /// no longer its emission.
    pub fn scaled(lits: &Option<Arc<FinishLits>>) -> Option<Arc<FinishLits>> {
        let albedo = lits.as_ref()?.albedo?;
        Some(Arc::new(FinishLits { albedo: Some(albedo), emission: None }))
    }
}

/// Whether two values are the same value, written the same way.
///
/// Structural, and stricter than the language's own [`Value::equals`]: `200`
/// is not `200px` here either, but neither is `90deg` the same as its value
/// in radians, nor a record the same as one with its fields in another
/// order. It is what asks whether something a frame read has changed since
/// the last, where anything that could draw differently is a change.
impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Num(a, u), Value::Num(b, v)) => a.to_bits() == b.to_bits() && u == v,
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            // Where a value was written is not part of what it is: the same
            // colour from two literals draws the same.
            (Value::Colour(a, _), Value::Colour(b, _)) => a == b,
            (Value::Finish(a, _), Value::Finish(b, _)) => a == b,
            (Value::Material(a), Value::Material(b)) => a == b,
            (Value::Range(a, b), Value::Range(c, d)) => a.to_bits() == c.to_bits() && b.to_bits() == d.to_bits(),
            (Value::List(a), Value::List(b)) | (Value::Tuple(a), Value::Tuple(b)) => Arc::ptr_eq(a, b) || a[..] == b[..],
            (Value::Record(a), Value::Record(b)) => Arc::ptr_eq(a, b) || a[..] == b[..],
            (Value::Name(a), Value::Name(b)) => a == b,
            (Value::Indexed(a, i), Value::Indexed(b, j)) => a == b && i == j,
            (Value::Call(f, a), Value::Call(g, b)) => f == g && (Arc::ptr_eq(a, b) || a[..] == b[..]),
            (Value::Nil, Value::Nil) => true,
            _ => false,
        }
    }
}

impl Value {
    pub fn num(v: f32) -> Value {
        Value::Num(v, Unit::None)
    }

    pub fn int(n: i64) -> Value {
        Value::Int(n)
    }

    /// A number as one of some unit, a whole number being a bare one: what
    /// arithmetic and the comparisons see of either.
    pub fn quantity(&self) -> Option<(f32, Unit)> {
        match self {
            Value::Num(v, u) => Some((*v, *u)),
            Value::Int(n) => Some((*n as f32, Unit::None)),
            _ => None,
        }
    }

    /// This, with every whole number in it a bare number: what an `int`
    /// becomes where a number goes, a property that measures.
    pub fn widened(&self) -> Value {
        match self {
            Value::Int(n) => Value::num(*n as f32),
            Value::List(xs) if xs.iter().any(Value::holds_int) => Value::List(xs.iter().map(Value::widened).collect()),
            Value::Tuple(xs) if xs.iter().any(Value::holds_int) => Value::Tuple(xs.iter().map(Value::widened).collect()),
            Value::Record(fs) if fs.iter().any(|(_, v)| v.holds_int()) => {
                Value::Record(fs.iter().map(|(k, v)| (k.clone(), v.widened())).collect())
            }
            Value::Call(f, xs) if xs.iter().any(Value::holds_int) => Value::Call(f.clone(), xs.iter().map(Value::widened).collect()),
            other => other.clone(),
        }
    }

    /// Whether a whole number is anywhere in this.
    pub fn holds_int(&self) -> bool {
        match self {
            Value::Int(_) => true,
            Value::List(xs) | Value::Tuple(xs) | Value::Call(_, xs) => xs.iter().any(Value::holds_int),
            Value::Record(fs) => fs.iter().any(|(_, v)| v.holds_int()),
            _ => false,
        }
    }

    /// A short name for the kind, for "expected a number, found a list".
    /// What this is, in the words a diagnostic uses.
    ///
    /// The same sentence `check::Ty::describe` produces for the type of the
    /// expression that made it, because the check pass and the reader both
    /// report a mismatch and a complaint is counted once only if the two say
    /// the same thing.
    pub fn described(&self) -> String {
        match self {
            Value::Num(_, Unit::None) => "a bare number".to_string(),
            Value::Num(_, u) => format!("a number in {}", u.as_str()),
            // Wherever it lands it is read as one.
            Value::Int(_) => "a bare number".to_string(),
            Value::Name(n) => format!("`{n}`"),
            Value::Call(n, _) => format!("`{n}(…)`"),
            Value::Bool(_) => "true or false".to_string(),
            Value::Tuple(xs) => format!("a tuple of {}", xs.len()),
            other => other.kind().to_string(),
        }
    }

    /// A colour written as no literal.
    pub fn colour(c: Color) -> Value {
        Value::Colour(c, None)
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Value::Num(..) | Value::Int(_) => "a number",
            Value::Str(_) => "a string",
            Value::Bool(_) => "a boolean",
            Value::Colour(..) => "a colour",
            Value::Finish(..) => "a finish",
            Value::Material(_) => "a material",
            Value::Range(..) => "a range",
            Value::List(_) => "a list",
            Value::Tuple(_) => "a tuple",
            Value::Record(_) => "a record",
            Value::Name(_) | Value::Indexed(..) => "a name",
            Value::Call(..) => "a call",
            Value::Nil => "nothing",
        }
    }

    pub fn as_num(&self) -> Option<f32> {
        self.quantity().map(|(v, _)| v)
    }

    pub fn as_int(&self) -> Option<i64> {
        match self {
            Value::Int(n) => Some(*n),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn field(&self, name: &str) -> Option<Value> {
        match self {
            Value::Record(fs) => fs.iter().find(|(k, _)| k == name).map(|(_, v)| v.clone()),
            // A range answers to its two ends, so a component given one can
            // label a readout with them.
            Value::Range(lo, hi) => match name {
                "lo" => Some(Value::num(*lo)),
                "hi" => Some(Value::num(*hi)),
                _ => None,
            },
            // A finish is three named things, so it answers to their names,
            // its albedo as it was written, a colour or a gradient. This is
            // what lets one albedo be worn by several materials --
            // `{albedo:theme.knob_surface.albedo material:m}` -- without a
            // second kind of value to carry it.
            Value::Finish(f, lits) => match name {
                "albedo" => Some(match f.albedo {
                    Brush::Solid(c) => Value::Colour(c, lits.as_ref().and_then(|l| l.albedo)),
                    Brush::Linear { angle_deg, from, to } => Value::Call(
                        Arc::from("linear"),
                        Arc::from([Value::Num(angle_deg, Unit::Deg), Value::colour(from), Value::colour(to)]),
                    ),
                }),
                "emission" => Some(Value::Colour(f.emission, lits.as_ref().and_then(|l| l.emission))),
                "material" => Some(Value::Material(f.material)),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn index(&self, i: usize) -> Option<Value> {
        match self {
            Value::List(xs) => xs.get(i).cloned(),
            _ => None,
        }
    }

    /// Whether two values are the same, for `==` and for a tab row's
    /// `bind == value` lit test.
    ///
    /// Numbers of two quantities are never the same: `200` is not `200px`.
    /// `==` refuses to ask, by [`Value::mismatch`]; the host's own
    /// comparisons get the answer.
    pub fn equals(&self, other: &Value) -> bool {
        match (self, other) {
            // An angle in degrees against one in radians is converted, as it
            // is for `.<`.
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Num(..) | Value::Int(_), Value::Num(..) | Value::Int(_)) => {
                let ((a, u), (b, v)) = (self.quantity().expect("a number"), other.quantity().expect("a number"));
                u.same_quantity(v) && a == v.convert(b, u)
            }
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Colour(a, _), Value::Colour(b, _)) => a == b,
            (Value::Name(a), Value::Name(b)) => a == b,
            (Value::Indexed(a, i), Value::Indexed(b, j)) => a == b && i == j,
            (Value::Nil, Value::Nil) => true,
            (Value::List(a), Value::List(b)) | (Value::Tuple(a), Value::Tuple(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.equals(y))
            }
            (Value::Finish(a, _), Value::Finish(b, _)) => a == b,
            (Value::Material(a), Value::Material(b)) => a == b,
            (Value::Range(a, b), Value::Range(c, d)) => a == c && b == d,
            // By name rather than position: `{ a = 1, b = 2 }` and
            // `{ b = 2, a = 1 }` are the same record.
            (Value::Record(a), Value::Record(b)) => {
                a.len() == b.len()
                    && a.iter().all(|(k, x)| b.iter().find(|(j, _)| j == k).is_some_and(|(_, y)| x.equals(y)))
            }
            (Value::Call(f, a), Value::Call(g, b)) => {
                f == g && a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.equals(y))
            }
            _ => false,
        }
    }

    /// The first two numbers, in the same place in each value, that are not
    /// one quantity, as `(this side's, the other's)`.
    pub fn mismatch(&self, other: &Value) -> Option<(Unit, Unit)> {
        let pairs = |a: &[Value], b: &[Value]| a.iter().zip(b).find_map(|(x, y)| x.mismatch(y));
        match (self, other) {
            (Value::Num(..) | Value::Int(_), Value::Num(..) | Value::Int(_)) => {
                let ((_, u), (_, v)) = (self.quantity().expect("a number"), other.quantity().expect("a number"));
                (!u.same_quantity(v)).then_some((u, v))
            }
            (Value::List(a), Value::List(b)) | (Value::Tuple(a), Value::Tuple(b)) => pairs(a, b),
            (Value::Call(f, a), Value::Call(g, b)) if f == g => pairs(a, b),
            (Value::Record(a), Value::Record(b)) => a
                .iter()
                .find_map(|(k, x)| b.iter().find(|(j, _)| j == k).and_then(|(_, y)| x.mismatch(y))),
            _ => None,
        }
    }

    /// How the value reads inside an interpolated string.
    ///
    /// Numbers print without a trailing `.0`, because `"{n} ms"` with `n` at 5
    /// should say `5 ms` and not `5 ms` only by luck of formatting.
    pub fn display(&self) -> String {
        match self {
            Value::Num(v, _) => format_num(*v),
            Value::Int(n) => n.to_string(),
            Value::Str(s) => s.as_str().to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Colour(c, _) => {
                let [r, g, b, _] = c.to_srgb8();
                format!("#{r:02x}{g:02x}{b:02x}")
            }
            Value::Range(a, b) => format!("{} .. {}", format_num(*a), format_num(*b)),
            Value::Name(n) => n.to_string(),
            Value::Indexed(n, i) => format!("{n}[{i}]"),
            Value::List(xs) => {
                let parts: Vec<String> = xs.iter().map(|x| x.display()).collect();
                format!("[{}]", parts.join(" "))
            }
            Value::Tuple(xs) => {
                let parts: Vec<String> = xs.iter().map(|x| x.display()).collect();
                format!("({})", parts.join(", "))
            }
            Value::Finish(..) => "<finish>".to_string(),
            Value::Material(_) => "<material>".to_string(),
            Value::Record(_) => "<record>".to_string(),
            Value::Call(n, _) => format!("{n}(..)"),
            Value::Nil => String::new(),
        }
    }
}

impl Value {
    /// What this names a `for` repetition as: equal for equal values, and
    /// `None` for a value that is not a number, a string, a boolean or a name.
    ///
    /// The kind is part of it, so `1` and `"1"` are different keys. A number's
    /// unit is not: a list of ids has no business mixing `3px` and `3`.
    pub fn identity(&self) -> Option<u64> {
        use fairlightui_core::node::Key;
        let fnv = |bytes: &[u8]| bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ *b as u64).wrapping_mul(0x1000_0000_01b3));
        let (kind, h) = match self {
            // Zero is zero, whatever its sign.
            Value::Num(v, _) => (1, (*v + 0.0).to_bits() as u64),
            // The same key as the number it is, so a host's `3.0` and a
            // literal's `3` name one repetition.
            Value::Int(n) => (1, (*n as f32 + 0.0).to_bits() as u64),
            Value::Str(s) => (2, fnv(s.as_str().as_bytes())),
            Value::Bool(b) => (3, *b as u64),
            Value::Name(n) => (4, fnv(n.as_bytes())),
            _ => return None,
        };
        Some(Key(kind).then(h).0)
    }
}

/// Trim a float to something a legend would show.
pub fn format_num(v: f32) -> String {
    if v.fract() == 0.0 && v.abs() < 1e9 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_as_a_legend_would_show_them() {
        assert_eq!(format_num(5.0), "5");
        assert_eq!(format_num(0.5), "0.5");
        assert_eq!(format_num(-36.0), "-36");
        assert_eq!(format_num(1.25), "1.25");
    }

    #[test]
    fn numbers_of_two_quantities_are_not_equal() {
        assert!(!Value::Num(200.0, Unit::None).equals(&Value::Num(200.0, Unit::Px)));
        assert!(!Value::Num(1.0, Unit::Px).equals(&Value::Num(1.0, Unit::Deg)));
        assert!(Value::Num(200.0, Unit::Px).equals(&Value::Num(200.0, Unit::Px)));
        assert!(!Value::num(1.0).equals(&Value::num(2.0)));
    }

    #[test]
    fn a_mismatch_is_found_wherever_it_sits() {
        let px = |v| Value::Num(v, Unit::Px);
        assert_eq!(px(1.0).mismatch(&Value::num(1.0)), Some((Unit::Px, Unit::None)));
        assert_eq!(Value::Num(1.0, Unit::Rad).mismatch(&Value::Num(1.0, Unit::Deg)), None);
        let list = |xs: Vec<Value>| Value::List(xs.into());
        assert_eq!(list(vec![px(1.0), px(2.0)]).mismatch(&list(vec![px(1.0), Value::num(2.0)])), Some((Unit::Px, Unit::None)));
        let rec = |v| Value::Record([("a".to_string(), v)].into_iter().collect());
        assert_eq!(rec(px(1.0)).mismatch(&rec(Value::Num(1.0, Unit::Deg))), Some((Unit::Px, Unit::Deg)));
        assert_eq!(Value::Str("a".into()).mismatch(&Value::num(1.0)), None);
    }

    #[test]
    fn equality_converts_between_units_of_one_quantity() {
        assert!(Value::Num(0.5, Unit::S).equals(&Value::Num(500.0, Unit::Ms)));
        assert!(!Value::Num(1.0, Unit::Deg).equals(&Value::Num(1.0, Unit::Rad)));
    }

    #[test]
    fn a_compound_value_equals_itself() {
        let rec = |fs: &[(&str, f32)]| {
            Value::Record(fs.iter().map(|(k, v)| (k.to_string(), Value::num(*v))).collect())
        };
        assert!(rec(&[("a", 1.0), ("b", 2.0)]).equals(&rec(&[("b", 2.0), ("a", 1.0)])));
        assert!(!rec(&[("a", 1.0)]).equals(&rec(&[("a", 2.0)])));
        assert!(!rec(&[("a", 1.0)]).equals(&rec(&[("a", 1.0), ("b", 2.0)])));
        assert!(Value::Range(0.0, 1.0).equals(&Value::Range(0.0, 1.0)));
        assert!(!Value::Range(0.0, 1.0).equals(&Value::Range(0.0, 2.0)));
        let f = Finish::new(Color::hex(0x4fc3f7));
        assert!(Value::Finish(f, None).equals(&Value::Finish(f, None)));
        assert!(!Value::Finish(f, None).equals(&Value::Finish(Finish::new(Color::hex(0x000000)), None)));
        assert!(!Value::num(1.0).equals(&Value::Bool(true)));
    }
}
