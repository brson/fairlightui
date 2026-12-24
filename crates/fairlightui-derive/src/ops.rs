//! What each operator and builtin makes of the values it is given.
//!
//! The rules are `fairlightui_lang::env`'s, for the values this calculus
//! has: `binary_values`, the unary arm of `compound`, `call`, and indexing.
//! Evaluation and replay both make every value with these, so the two agree
//! to the bit.

use fairlightui_core::color::Color;

use crate::expr::{Binary, Builtin, Unary};
use crate::value::{Data, Unit, Value};

fn quantity_name(u: Unit) -> &'static str {
    match u {
        Unit::None => "a number",
        Unit::Px => "a length",
        Unit::Deg => "an angle",
    }
}

fn overflowed(op: &str) -> String {
    format!("`{op}` of these whole numbers is past the largest, {}", i64::MAX)
}

pub fn unary(op: Unary, v: &Value) -> Result<Data, String> {
    match (op, &v.data) {
        (Unary::Neg, Data::Num(n, u)) => Ok(Data::Num(-n, *u)),
        (Unary::Neg, Data::Int(n)) => n.checked_neg().map(Data::Int).ok_or_else(|| overflowed("-")),
        (Unary::Not, Data::Bool(b)) => Ok(Data::Bool(!b)),
        _ => Err(format!("cannot apply `{}` to {}", if op == Unary::Neg { "-" } else { "not" }, v.described())),
    }
}

/// Whether `and` or `or` is decided by its left side, which must be true or
/// false: `Some` of the answer if so.
pub fn decided(op: Binary, a: &Value) -> Result<Option<bool>, String> {
    let a = a.as_bool().ok_or_else(|| format!("expected true or false, found {}", a.described()))?;
    Ok(((op == Binary::And && !a) || (op == Binary::Or && a)).then_some(a))
}

/// `and` or `or` of a left side that did not decide it: the right side.
pub fn undecided(b: &Value) -> Result<Data, String> {
    b.as_bool().map(Data::Bool).ok_or_else(|| format!("expected true or false, found {}", b.described()))
}

/// `a op b`, of every operator but `and` and `or`.
pub fn binary(op: Binary, a: &Value, b: &Value) -> Result<Data, String> {
    let text = op.text();
    if op == Binary::Eq || op == Binary::Ne {
        if let Some((p, q)) = a.mismatch(b) {
            return Err(format!("{} and {} are not the same quantity", quantity_name(p), quantity_name(q)));
        }
        return Ok(Data::Bool(a.equals(b) == (op == Binary::Eq)));
    }
    if op == Binary::Mul {
        // A colour scales by a factor not below 0 and finite, as the
        // language's does.
        let amount = |k: f32| match k >= 0.0 && k.is_finite() {
            true => Ok(k),
            false => Err(format!("a colour scales by a factor that is not less than 0 and is finite, found {k}")),
        };
        if let (Data::Colour(c), Some((k, Unit::None))) = (&a.data, b.quantity()) {
            return Ok(Data::Colour(c.scale(amount(k)?)));
        }
        if let (Some((k, Unit::None)), Data::Colour(c)) = (a.quantity(), &b.data) {
            return Ok(Data::Colour(c.scale(amount(k)?)));
        }
    }
    if op == Binary::Add
        && let (Data::Str(x), Data::Str(y)) = (&a.data, &b.data)
    {
        return Ok(Data::Str(format!("{x}{y}").into()));
    }
    if let (&Data::Int(x), &Data::Int(y)) = (&a.data, &b.data) {
        let whole = |r: Option<i64>| r.map(Data::Int).ok_or_else(|| overflowed(text));
        match op {
            Binary::Add => return whole(x.checked_add(y)),
            Binary::Sub => return whole(x.checked_sub(y)),
            Binary::Mul => return whole(x.checked_mul(y)),
            Binary::Lt => return Ok(Data::Bool(x < y)),
            Binary::Le => return Ok(Data::Bool(x <= y)),
            Binary::Gt => return Ok(Data::Bool(x > y)),
            Binary::Ge => return Ok(Data::Bool(x >= y)),
            _ => {}
        }
    }
    let (Some((x, p)), Some((y, q))) = (a.quantity(), b.quantity()) else {
        return Err(format!("cannot apply `{text}` to {} and {}", a.described(), b.described()));
    };
    if op == Binary::Div {
        return match (p, q) {
            (p, q) if p == q => Ok(Data::Num(x / y, Unit::None)),
            (p, Unit::None) => Ok(Data::Num(x / y, p)),
            (p, q) => Err(format!("{} divided by {} is not a quantity this language has", quantity_name(p), quantity_name(q))),
        };
    }
    match op {
        Binary::Add | Binary::Sub | Binary::Lt | Binary::Le | Binary::Gt | Binary::Ge if p != q => {
            return Err(format!("{} and {} are not the same quantity", quantity_name(p), quantity_name(q)));
        }
        Binary::Mul if p != Unit::None && q != Unit::None => {
            return Err(format!("{} times {} is not a quantity this language has", quantity_name(p), quantity_name(q)));
        }
        _ => {}
    }
    let unit = if p == Unit::None { q } else { p };
    Ok(match op {
        Binary::Add => Data::Num(x + y, unit),
        Binary::Sub => Data::Num(x - y, unit),
        Binary::Mul => Data::Num(x * y, unit),
        Binary::Lt => Data::Bool(x < y),
        Binary::Le => Data::Bool(x <= y),
        Binary::Gt => Data::Bool(x > y),
        Binary::Ge => Data::Bool(x >= y),
        Binary::Div | Binary::Eq | Binary::Ne | Binary::And | Binary::Or => unreachable!("answered above"),
    })
}

/// `f(args)`.
pub fn call(f: Builtin, vs: &[Value]) -> Result<Data, String> {
    let name = f.name();
    if vs.len() != f.arity() {
        return Err(format!("`{name}` takes {} arguments, given {}", f.arity(), vs.len()));
    }
    if f == Builtin::Sin || f == Builtin::Cos {
        let Data::Num(x, Unit::Deg) = vs[0].data else {
            return Err(format!("`{name}`'s argument is an angle, and this is {}", vs[0].described()));
        };
        let r = x.to_radians();
        return Ok(Data::Num(if f == Builtin::Sin { r.sin() } else { r.cos() }, Unit::None));
    }
    let unit = vs[0].quantity().map_or(Unit::None, |(_, u)| u);
    let (measured, fraction) = match f {
        Builtin::Min | Builtin::Max | Builtin::Clamp => (usize::MAX, None),
        Builtin::Lerp => (2, Some(2)),
        _ => (0, None),
    };
    for (i, v) in vs.iter().enumerate() {
        let Some((_, u)) = v.quantity() else { continue };
        if i < measured && i > 0 && u != unit {
            return Err(format!("`{name}` is given {} and {}", quantity_name(unit), quantity_name(u)));
        }
        if fraction == Some(i) && u != Unit::None {
            return Err(format!("`{name}`'s fraction is a bare number, and this is {}", quantity_name(u)));
        }
    }
    let n: Vec<f32> = vs
        .iter()
        .map(|v| v.quantity().map(|(x, _)| x).ok_or_else(|| format!("expected a number, found {}", v.described())))
        .collect::<Result<_, _>>()?;
    let unit = if f == Builtin::Sqrt { Unit::None } else { unit };
    if matches!(f, Builtin::Min | Builtin::Max | Builtin::Abs | Builtin::Clamp)
        && let Some(k) = vs.iter().map(Value::as_int).collect::<Option<Vec<i64>>>()
    {
        return Ok(Data::Int(match f {
            Builtin::Min => k[0].min(k[1]),
            Builtin::Max => k[0].max(k[1]),
            Builtin::Abs => k[0].checked_abs().ok_or_else(|| overflowed(name))?,
            _ => k[0].clamp(k[1].min(k[2]), k[2].max(k[1])),
        }));
    }
    Ok(Data::Num(
        match f {
            Builtin::Lerp => n[0] + (n[1] - n[0]) * n[2],
            Builtin::Clamp => n[0].clamp(n[1].min(n[2]), n[2].max(n[1])),
            Builtin::Min => n[0].min(n[1]),
            Builtin::Max => n[0].max(n[1]),
            Builtin::Abs => n[0].abs(),
            Builtin::Sqrt => n[0].sqrt(),
            Builtin::Sin | Builtin::Cos => unreachable!("answered above"),
        },
        unit,
    ))
}

/// The element an index names, of a list `len` long.
pub fn element(i: &Value, len: usize) -> Result<usize, String> {
    let n = match i.data {
        Data::Int(n) => usize::try_from(n).map_err(|_| format!("an element is numbered from 0, found {n}"))?,
        Data::Num(..) => return Err(format!("an index is a whole number, and this is {}", i.described())),
        _ => return Err(format!("expected an index, found {}", i.described())),
    };
    if n >= len {
        return Err(format!("index {n} is past the end of a list"));
    }
    Ok(n)
}

/// The element of a list an index names, as it is held: with how it was
/// made.
pub fn index(container: &Value, i: &Value) -> Result<Value, String> {
    match &container.data {
        Data::List(xs) => Ok(xs[element(i, xs.len())?].clone()),
        Data::Word(_) => element(i, usize::MAX).and(Err("cannot index a name".into())),
        _ => element(i, usize::MAX).and(Err(format!("cannot index {}", container.described()))),
    }
}

/// The field of a record called `k`, as it is held.
pub fn field(container: &Value, k: &str) -> Result<Value, String> {
    match &container.data {
        Data::Record(fs) => fs.iter().find(|(j, _)| &**j == k).map(|(_, v)| v.clone()).ok_or_else(|| format!("no field `{k}`")),
        _ => Err(format!("{} has no field `{k}`", container.described())),
    }
}

/// A literal's value.
pub fn literal(lit: &crate::expr::Lit) -> Data {
    use crate::expr::Lit;
    match lit {
        Lit::Num(v, u) => Data::Num(*v, *u),
        Lit::Int(n) => Data::Int(*n),
        Lit::Bool(b) => Data::Bool(*b),
        Lit::Str(s) => Data::Str(s.clone()),
        Lit::Hex(v) => Data::Colour(Color::hex(*v)),
        Lit::Word(w) => Data::Word(w.clone()),
    }
}
