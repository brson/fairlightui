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
    let (x0, whole, unit) = number(at)?;
    let within = |x: f32| {
        replay(d, at, &value(x, whole, unit)).and_then(|v| v.quantity()).is_some_and(|(y, _)| (lo..=hi).contains(&y))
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

/// The number to write at `at` for `d`, which it feeds, to come to
/// `target`, every decision as it was: found by stepping out from where it
/// is written toward the target, doubling while it comes nearer and halving
/// where a step would change a decision, and halving back once past it.
/// Where nothing it could be within those decisions comes to the target,
/// the nearest the search found; `None` where `d` is not made again as
/// written, or the number does not move it.
///
/// So solving for what `d` comes to now gives what is written (GetPut), and
/// a frame made with what it gives comes to the target where any number
/// does (PutGet), which `tests/explain.rs` holds of the evaluator.
pub fn solve(d: &Derived, at: &Site, target: f32) -> Option<f32> {
    let (x0, whole, unit) = number(at)?;
    let f = |x: f32| replay(d, at, &value(x, whole, unit)).and_then(|v| v.quantity()).map(|(y, _)| y);
    let y0 = f(x0)?;
    let scale = x0.abs().max(1.0);
    if (y0 - target).abs() <= f32::EPSILON * target.abs().max(1.0) {
        return Some(x0);
    }
    // Which way moves it toward the target.
    let probe = if whole { 1.0 } else { scale * 1e-3 };
    let toward = |x: f32| f(x).is_some_and(|y| (y - y0).signum() == (target - y0).signum() && y != y0);
    let dir = match (toward(x0 + probe), toward(x0 - probe)) {
        (true, _) => 1.0,
        (false, true) => -1.0,
        (false, false) => return None,
    };
    let miss = |y: f32| (y - target).abs();
    let (mut good, mut at_good) = (x0, y0);
    let mut step = if whole { 1.0 } else { scale / 8.0 };
    // A step that changes a decision, or comes no nearer, is halved and
    // taken again, so the search stops at a decision only where it must.
    let least = if whole { 1.0 } else { scale * 1e-6 };
    let mut past = None;
    for _ in 0..96 {
        let x = good + dir * step;
        match f(x) {
            Some(y) if (y - target).signum() != (at_good - target).signum() => {
                past = Some(x);
                break;
            }
            Some(y) if miss(y) < miss(at_good) => {
                (good, at_good) = (x, y);
                step *= 2.0;
            }
            _ if step / 2.0 < least => break,
            _ => step /= 2.0,
        }
    }
    let Some(mut bad) = past else { return Some(good) };
    for _ in 0..48 {
        let mid = (good + bad) / 2.0;
        let mid = if whole { mid.round() } else { mid };
        if mid == good || mid == bad {
            break;
        }
        let Some(y) = f(mid) else { break };
        match (y - target).signum() == (at_good - target).signum() {
            true => (good, at_good) = (mid, y),
            false => bad = mid,
        }
    }
    // Of the two either side of the target, the nearer.
    match f(bad) {
        Some(y) if miss(y) < miss(at_good) => Some(bad),
        _ => Some(good),
    }
}

/// The number written at `at`, whether it is whole, and its unit.
fn number(at: &Site) -> Option<(f32, bool, crate::unit::Unit)> {
    match Literal::read(&at.text) {
        Literal::Int(n) => Some((n as f32, true, crate::unit::Unit::None)),
        Literal::Num(v, u) => Some((v, false, u)),
        _ => None,
    }
}

/// `x` as the literal it replaces would be: whole, or in its unit.
fn value(x: f32, whole: bool, unit: crate::unit::Unit) -> Value {
    match whole {
        true => Value::Int(x.round() as i64),
        false => Value::Num(x, unit),
    }
}

/// What `d` came to, as a number, made again from what it was made of.
pub fn quantity(d: &Derived) -> Option<(f32, crate::unit::Unit)> {
    made(d)?.quantity()
}
