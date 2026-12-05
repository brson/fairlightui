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
