//! The rules the Lean model in `formal/` transcribes, for
//! `fairlightui-formal-tests` to hold to it. Not part of the crate's API;
//! see `botdocs/formal.md`.

use std::rc::Rc;

use fairlightui_core::material::MaterialTable;

use crate::check::Ty;
use crate::diag::Span;
use crate::props::{Entry, Props};
use crate::schema::{Prop, Want};
use crate::value::Value;

pub fn join(a: Ty, b: Ty) -> Ty {
    a.join(b)
}

/// The type of `x op y` and whether the check pass says anything is wrong
/// with it.
pub fn binary_ty(op: &str, x: &Ty, y: &Ty) -> (Ty, bool) {
    crate::check::binary_alone(op, x.clone(), y.clone())
}

/// `a op b` with the operands evaluated, or `None` where the evaluator
/// refuses it. `and` and `or` are as in the run where the left side does not
/// decide them, which is how the model has them.
pub fn binary_values(op: &str, a: &Value, b: &Value) -> Option<Value> {
    match op {
        "and" | "or" => (matches!(a, Value::Bool(_)) && matches!(b, Value::Bool(_))).then(|| Value::Bool(true)),
        _ => crate::env::binary_values(op, a.clone(), b.clone(), Span::default()).ok(),
    }
}

/// The type the check pass gives the expression written `src`, with `vars`
/// in scope, and whether it says anything is wrong in it; and what the
/// evaluator makes of it with them holding `values`, `None` for a refusal.
pub fn expr(src: &str, vars: &[(String, Ty)], values: &[(String, Value)]) -> (Ty, bool, Option<Value>) {
    let e = crate::parse::parse_expr(src).unwrap_or_else(|d| panic!("`{src}` does not parse: {}", d.message));
    let (t, refused) = crate::check::synth_alone(vars, &e);
    (t, refused, crate::env::eval_alone(values, &e))
}

pub fn fits(got: &Ty, declared: &Ty) -> bool {
    crate::check::fits(got, declared)
}

pub fn widened(t: &Ty) -> Ty {
    t.widened()
}

pub fn of(v: &Value) -> Ty {
    Ty::of(v)
}

/// Whether the reader takes `v` where `want` is wanted, written on an
/// element in a document's own scope.
///
/// Only for the wants `Props::read` reads by the value alone, which are the
/// ones the model has; the others panic there.
///
/// The value is put in a property of the want's kind, since `Props::new`
/// widens a whole number for every property but a count's: a `seed` for
/// `Int`, and `w` for the rest.
pub fn accepts(want: Want, v: &Value) -> bool {
    let prop = if want == Want::Int { Prop::Seed } else { Prop::W };
    let entry = Entry { prop, value: v.clone(), span: Span::default() };
    let props = Props::new("stack", Span::default(), vec![entry], Rc::new(MaterialTable::new()));
    props.read(want, prop).is_ok()
}
