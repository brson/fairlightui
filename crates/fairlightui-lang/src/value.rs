//! What an expression evaluates to.
//!
//! Dynamic, per the design doc's open question: a `Value` tree keeps the loop
//! fast and needs no codegen, and a typed binding to a Rust struct can come
//! later as a derive checked at load rather than at compile time.

use std::sync::Arc;

use fairlightui_core::paint_kind::{Albedo, Emission};
use fairlightui_core::text::Str;

use crate::lex::Unit;

#[derive(Clone, Debug)]
pub enum Value {
    Num(f32, Unit),
    Str(Str),
    Bool(bool),
    /// A colour literal whose meaning has not been decided yet. `albedo:` reads
    /// it as reflectance and enforces the physical range; `emission:` reads it
    /// as the chromaticity of something that glows and does not.
    Hex(u32),
    Albedo(Albedo),
    Emission(Emission),
    Range(f32, f32),
    List(Arc<[Value]>),
    Record(Arc<[(String, Value)]>),
    /// A bare identifier that named no binding: `dome`, `own`, `center`,
    /// `matte-plastic`. What it means is the receiving property's business.
    Name(Arc<str>),
    /// A bare name subscripted, which is only ever an id: §3.5 defines
    /// `cfg[i]` as `Id::new("cfg").indexed(i)`. Kept distinct from a list
    /// index because a name has no elements to index into.
    Indexed(Arc<str>, usize),
    /// `bevel(2px)`, `vertical(200px)` -- a name applied to arguments, kept
    /// unevaluated in the same sense: the property decides.
    Call(Arc<str>, Arc<[Value]>),
    Nil,
}

impl Value {
    pub fn num(v: f32) -> Value {
        Value::Num(v, Unit::None)
    }

    /// A short name for the kind, for "expected a number, found a list".
    pub fn kind(&self) -> &'static str {
        match self {
            Value::Num(..) => "a number",
            Value::Str(_) => "a string",
            Value::Bool(_) => "a boolean",
            Value::Hex(_) => "a colour",
            Value::Albedo(_) => "an albedo",
            Value::Emission(_) => "an emission",
            Value::Range(..) => "a range",
            Value::List(_) => "a list",
            Value::Record(_) => "a record",
            Value::Name(_) | Value::Indexed(..) => "a name",
            Value::Call(..) => "a call",
            Value::Nil => "nothing",
        }
    }

    pub fn as_num(&self) -> Option<f32> {
        match self {
            Value::Num(v, _) => Some(*v),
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
    pub fn equals(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Num(a, _), Value::Num(b, _)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Hex(a), Value::Hex(b)) => a == b,
            (Value::Name(a), Value::Name(b)) => a == b,
            (Value::Indexed(a, i), Value::Indexed(b, j)) => a == b && i == j,
            (Value::Nil, Value::Nil) => true,
            (Value::List(a), Value::List(b)) => {
                a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| x.equals(y))
            }
            _ => false,
        }
    }

    /// How the value reads inside an interpolated string.
    ///
    /// Numbers print without a trailing `.0`, because `"{n} ms"` with `n` at 5
    /// should say `5 ms` and not `5 ms` only by luck of formatting.
    pub fn display(&self) -> String {
        match self {
            Value::Num(v, _) => format_num(*v),
            Value::Str(s) => s.as_str().to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Hex(v) => format!("#{v:06x}"),
            Value::Range(a, b) => format!("{} .. {}", format_num(*a), format_num(*b)),
            Value::Name(n) => n.to_string(),
            Value::Indexed(n, i) => format!("{n}[{i}]"),
            Value::List(xs) => {
                let parts: Vec<String> = xs.iter().map(|x| x.display()).collect();
                format!("[{}]", parts.join(" "))
            }
            Value::Albedo(_) | Value::Emission(_) => "<colour>".to_string(),
            Value::Record(_) => "<record>".to_string(),
            Value::Call(n, _) => format!("{n}(..)"),
            Value::Nil => String::new(),
        }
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
    fn equality_ignores_the_unit() {
        // `200` and `200px` are the same length, and a tab row comparing an
        // index against a model slot must not care how either was written.
        assert!(Value::Num(200.0, Unit::None).equals(&Value::Num(200.0, Unit::Px)));
        assert!(!Value::num(1.0).equals(&Value::num(2.0)));
        assert!(!Value::num(1.0).equals(&Value::Bool(true)));
    }
}
