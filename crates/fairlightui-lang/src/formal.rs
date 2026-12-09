//! The rules the Lean model in `formal/` transcribes, for
//! `fairlightui-formal-tests` to hold to it. Not part of the crate's API;
//! see `botdocs/formal.md`.

use std::cell::RefCell;
use std::rc::Rc;

use fairlightui_core::material::MaterialTable;

use crate::ast::Expr;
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
        "and" | "or" => (matches!(a, Value::Bool(_)) && matches!(b, Value::Bool(_))).then_some(Value::Bool(true)),
        _ => crate::env::binary_values(op, a.clone(), b.clone(), Span::default()).ok(),
    }
}

/// What an expression reads besides its variables: the document's model
/// slots, each of a type and holding a value of it, and the theme's entries.
#[derive(Default)]
pub struct Globals {
    pub slots: Vec<(String, Ty, Value)>,
    pub theme: Vec<(String, Value)>,
}

/// The type the check pass gives the expression written `src`, with `vars`
/// in scope, and whether it says anything is wrong in it; and what the
/// evaluator makes of it with them holding `values`, `None` for a refusal.
pub fn expr(src: &str, vars: &[(String, Ty)], values: &[(String, Value)], globals: &Globals) -> (Ty, bool, Option<Value>) {
    let e = crate::parse::parse_expr(src).unwrap_or_else(|d| panic!("`{src}` does not parse: {}", d.message));
    let slots: Vec<(String, Ty)> = globals.slots.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect();
    let held: Vec<(String, Value)> = globals.slots.iter().map(|(n, _, v)| (n.clone(), v.clone())).collect();
    let theme: Vec<String> = globals.theme.iter().map(|(n, _)| n.clone()).collect();
    let (t, refused) = crate::check::synth_alone(vars, &slots, &theme, &e);
    (t, refused, crate::env::eval_alone(values, &held, &globals.theme, &e))
}

/// Whether the check pass, complete or not, says anything of the
/// expression written `src` where `want` is wanted, with `vars` in scope.
pub fn check(src: &str, vars: &[(String, Ty)], globals: &Globals, want: Want, complete: bool) -> bool {
    let e = crate::parse::parse_expr(src).unwrap_or_else(|d| panic!("`{src}` does not parse: {}", d.message));
    let slots: Vec<(String, Ty)> = globals.slots.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect();
    let theme: Vec<String> = globals.theme.iter().map(|(n, _)| n.clone()).collect();
    crate::check::check_alone(vars, &slots, &theme, &want, &e, complete)
}

/// Whether the check pass, complete or not, says anything of `src` as one
/// end of a `for`'s count, which the model has as `checkAt` at `.int`.
pub fn count_end(src: &str, vars: &[(String, Ty)], globals: &Globals, complete: bool) -> bool {
    let e = crate::parse::parse_expr(src).unwrap_or_else(|d| panic!("`{src}` does not parse: {}", d.message));
    let slots: Vec<(String, Ty)> = globals.slots.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect();
    let theme: Vec<String> = globals.theme.iter().map(|(n, _)| n.clone()).collect();
    crate::check::count_end_alone(vars, &slots, &theme, &e, complete)
}

/// Whether the check pass, complete or not, says anything of `src` as a
/// `for`'s key, which the model has as `keySays`.
pub fn key(src: &str, vars: &[(String, Ty)], globals: &Globals, complete: bool) -> bool {
    let e = crate::parse::parse_expr(src).unwrap_or_else(|d| panic!("`{src}` does not parse: {}", d.message));
    let slots: Vec<(String, Ty)> = globals.slots.iter().map(|(n, t, _)| (n.clone(), t.clone())).collect();
    let theme: Vec<String> = globals.theme.iter().map(|(n, _)| n.clone()).collect();
    crate::check::repetition_key_alone(vars, &slots, &theme, &e, complete)
}

/// Whether `v` names a repetition of a `for`, which the model has as
/// `Value.isKey`.
pub fn is_key(v: &Value) -> bool {
    v.identity().is_some()
}

pub fn fits(got: &Ty, declared: &Ty) -> bool {
    crate::check::fits(got, declared, true)
}

pub fn widened(t: &Ty) -> Ty {
    t.widened()
}

pub fn of(v: &Value) -> Ty {
    Ty::of(v)
}

/// Whether the reader takes `v` where `want` is wanted, written on an
/// element in a document's own scope, and says nothing of it.
///
/// Only for the wants the model has: those `Props::read` reads, the parts of
/// a form or a finish, and a travel, an outline and a carve, read by the
/// accessors that read them. The others panic in `Props::read`.
///
/// What the reader says of a value it reads anyway is a refusal here, as it
/// is in the model: a name where a material goes, read as the default. It
/// says, too, of a colour no surface can be, which is a magnitude the model
/// has not, so the tests write none.
///
/// The value is put in `w`, which reads it by the want asked for, but a
/// travel, which `Props::control` finds by its name.
pub fn accepts(want: Want, v: &Value) -> bool {
    let prop = match want {
        Want::Travel => Prop::Travel,
        _ => Prop::W,
    };
    let entry = Entry { prop, value: v.clone(), span: Span::default() };
    let props = Props::new("stack", Span::default(), vec![entry], Rc::new(MaterialTable::new()));
    let read = match want {
        // A part of a form or a finish, which no property is, read as the
        // reader of the whole reads it.
        Want::Colour | Want::Albedo | Want::Edge => {
            let v = props.raw(prop).expect("the value was written");
            match want {
                Want::Colour => props.colour_value(v, Span::default(), "it").is_ok(),
                Want::Albedo => props.albedo_brush(v, Span::default()).is_ok(),
                _ => crate::props::edge_side(Span::default(), v).is_ok(),
            }
        }
        Want::Extent => crate::props::extent_of(props.raw(prop).expect("the value was written"), Span::default()).is_ok(),
        Want::Travel => props.control().is_ok(),
        Want::Outline => crate::build::outline_of(&props, props.raw(prop).expect("the value was written"), Span::default(), prop).is_ok(),
        Want::Carve => props.carves(prop).is_ok(),
        _ => props.read(want, prop).is_ok(),
    };
    read && props.take_warnings().is_empty()
}

/// The bindings a document made, as the check pass typed them and as the
/// evaluator bound them, each by the expression it binds: a `let`'s or a
/// prop's, or a `for`'s sequence, whose loop variable and index it binds.
/// Both read the same AST, so an expression's address names one binding.
#[derive(Default, Debug)]
pub struct Bindings {
    pub typed: Vec<(usize, String, Ty)>,
    pub held: Vec<(usize, String, Value)>,
}

thread_local! {
    static BINDINGS: RefCell<Option<Bindings>> = const { RefCell::new(None) };
}

/// Run `f`, writing down every binding the check pass types and the
/// evaluator makes while it runs.
pub fn recording<R>(f: impl FnOnce() -> R) -> (R, Bindings) {
    BINDINGS.with(|b| *b.borrow_mut() = Some(Bindings::default()));
    let r = f();
    let got = BINDINGS.with(|b| b.borrow_mut().take()).expect("recording");
    (r, got)
}

/// The check pass typed the binding of `name` by `site` as `t`.
pub(crate) fn typed(site: &Expr, name: &str, t: &Ty) {
    BINDINGS.with(|b| {
        if let Some(b) = b.borrow_mut().as_mut() {
            b.typed.push((site as *const Expr as usize, name.to_string(), t.clone()));
        }
    });
}

/// The evaluator bound `name` by `site` to `v`.
pub(crate) fn held(site: &Expr, name: &str, v: &Value) {
    BINDINGS.with(|b| {
        if let Some(b) = b.borrow_mut().as_mut() {
            b.held.push((site as *const Expr as usize, name.to_string(), v.clone()));
        }
    });
}
