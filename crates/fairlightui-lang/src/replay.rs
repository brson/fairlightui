//! A derivation made again with one literal written otherwise, and where
//! that literal can go while what it feeds stays within a span.
//!
//! Each operator and function is the evaluator's own: a part is made again
//! by evaluating the operator or the call over names bound to its parts made
//! again, so a replay cannot disagree with a frame about what `lerp` or `*`
//! does. A part no literal fed, read from the model or the host, is read
//! back from what the derivation says it came to, which is rounded to
//! thousandths. A decision the edit would change, an `if` taken the other
//! way or an element read by an index the edit moved, is not made again,
//! and neither is anything the derivation does not say how to make: either
//! is no value, which is where a solve stops.
//!
//! See `botdocs/plan-derivations.md`, phase 3.

use std::sync::Arc;

use fairlightui_core::source::{Derived, How, Site};

use crate::ast::{Expr, ExprKind, Word};
use crate::diag::Span;
use crate::env::{Env, Inputs, Model, eval};
use crate::literal::Literal;
use crate::parse::parse_expr;
use crate::value::Value;

/// What `d` comes to with the literal at `at` written as `now`, if the edit
/// leaves every decision `d` made as it was.
pub fn replay(d: &Derived, at: &Site, now: &Value) -> Option<Value> {
    if !reaches(d, at) {
        return made(d);
    }
    let again = |p: &Derived| replay(p, at, now);
    match &d.how {
        How::Literal(site) => {
            assert!(same(site, at), "a literal reaches only itself");
            Some(now.clone())
        }
        How::Name => again(&d.parts[0]),
        // The element or field read, unless the edit is of what chose it, or
        // the read could not say which it was and keeps the container.
        How::Chosen => match d.parts[1..].iter().any(|p| reaches(p, at)) || d.parts[0].value != d.value {
            true => None,
            false => again(&d.parts[0]),
        },
        // The arm taken, while the test still takes it.
        How::Decided => {
            let test = again(&d.parts[0])?;
            match test.as_bool()? == (*d.parts[0].value == *"true") {
                true => again(&d.parts[1]),
                false => None,
            }
        }
        How::Op(_) | How::Call(_) => applied(d, d.parts.iter().map(|p| again(p)).collect::<Option<_>>()?),
        _ => None,
    }
}

/// Whether the literal at `at` is one `d` was made of, by the parts that
/// made it, which is all a replay makes again.
fn reaches(d: &Derived, at: &Site) -> bool {
    match &d.how {
        How::Literal(site) => same(site, at),
        _ => d.parts.iter().any(|p| reaches(p, at)),
    }
}

/// What `d` came to, made again with nothing edited: a literal as it is
/// written, and a read of the model or the host, or anything made that
/// says nothing of how, as the derivation says it came to.
fn made(d: &Derived) -> Option<Value> {
    match &d.how {
        How::Literal(site) => read(&site.text),
        // A name whose binding says nothing of how it was made, and a read
        // that could not say which element it was, as they came to.
        How::Name | How::Chosen => match d.parts.first() {
            Some(p) if p.value == d.value => made(p),
            _ => read(&d.value),
        },
        How::Decided => made(&d.parts[1]),
        How::Op(_) | How::Call(_) => applied(d, d.parts.iter().map(|p| made(p)).collect::<Option<_>>()?),
        How::Input | How::Made => read(&d.value),
        _ => None,
    }
}

/// The operator or the call `d` is, applied to `parts`.
fn applied(d: &Derived, parts: Vec<Value>) -> Option<Value> {
    let kind = match &d.how {
        How::Op(op) if parts.len() == 1 => ExprKind::Unary(operator(op), Box::new(bound(0))),
        How::Op(op) => ExprKind::Binary(operator(op), Box::new(bound(0)), Box::new(bound(1))),
        How::Call(name) => ExprKind::Call(Word(name.clone()), (0..parts.len()).map(bound).collect()),
        other => unreachable!("only an operator or a call is applied, not {other:?}"),
    };
    evaluated(kind, parts)
}

/// The value of text the derivation wrote: a literal, or what a value
/// came to as it shows it.
fn read(text: &str) -> Option<Value> {
    let e = parse_expr(text).ok()?;
    evaluated(e.kind, Vec::new())
}

/// `kind` evaluated, with `_0`, `_1` and so on bound to `parts`.
fn evaluated(kind: ExprKind, parts: Vec<Value>) -> Option<Value> {
    let model = Model::new();
    let mut env = Env::new(Inputs::at(&model, 0.0));
    for (i, v) in parts.into_iter().enumerate() {
        env.push(&name(i), v);
    }
    eval(&Expr { kind, span: Span::new(0, 0) }, &env).ok()
}

fn name(i: usize) -> String {
    format!("_{i}")
}

/// A reference to part `i`.
fn bound(i: usize) -> Expr {
    Expr { kind: ExprKind::Name(Word(Arc::from(name(i)))), span: Span::new(0, 0) }
}

/// The operator a derivation names, as the parser has it.
fn operator(op: &str) -> &'static str {
    const OPS: [&str; 13] = ["+", "-", "*", "/", "==", "!=", "<", "<=", ">", ">=", "and", "or", "not"];
    OPS.iter().find(|o| **o == op).unwrap_or_else(|| panic!("`{op}` is an operator")).to_owned()
}

fn same(a: &Site, b: &Site) -> bool {
    a.file == b.file && a.start == b.start
}

/// Where the number written at `at` can go while `d`, which it feeds,
/// stays from `lo` to `hi` and makes every decision as it did: as far
/// either side of where it is written as that holds, found by stepping out
/// and halving back. A side that holds as far as the search goes ends where
/// a slider about the number would, at nothing or at twice it; and `None`
/// where `d` is not in the span as written, the edit makes nothing, or the
/// number can go nowhere.
pub fn span(d: &Derived, at: &Site, (lo, hi): (f32, f32)) -> Option<(f32, f32)> {
    let (x0, whole, unit) = match Literal::read(&at.text) {
        Literal::Int(n) => (n as f32, true, crate::unit::Unit::None),
        Literal::Num(v, u) => (v, false, u),
        _ => return None,
    };
    let value = |x: f32| match whole {
        true => Value::Int(x.round() as i64),
        false => Value::Num(x, unit),
    };
    let within = |x: f32| {
        replay(d, at, &value(x)).and_then(|v| v.quantity()).is_some_and(|(y, _)| (lo..=hi).contains(&y))
    };
    if !within(x0) {
        return None;
    }
    let scale = x0.abs().max(1.0);
    let end = |dir: f32| -> f32 {
        let (mut good, mut step) = (x0, if whole { 1.0 } else { scale / 8.0 });
        let mut bad = None;
        for _ in 0..24 {
            let x = good + dir * step;
            if within(x) {
                good = x;
                step *= 2.0;
            } else {
                bad = Some(x);
                break;
            }
        }
        let Some(mut bad) = bad else {
            // As far as the search went: where a slider about it would end.
            return match (dir > 0.0, x0 >= 0.0) {
                (true, _) => x0 + scale,
                (false, true) => 0.0,
                (false, false) => x0 - scale,
            };
        };
        for _ in 0..32 {
            let mid = (good + bad) / 2.0;
            let mid = if whole { mid.round() } else { mid };
            if mid == good || mid == bad {
                break;
            }
            if within(mid) { good = mid } else { bad = mid }
        }
        good
    };
    let (a, b) = (end(-1.0), end(1.0));
    (b - a > scale * 1e-3).then_some((a, b))
}
