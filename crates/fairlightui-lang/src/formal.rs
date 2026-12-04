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
pub fn accepts(want: Want, v: &Value) -> bool {
    let entry = Entry { prop: Prop::W, value: v.clone(), span: Span::default() };
    let props = Props::new("scene", Span::default(), vec![entry], Rc::new(MaterialTable::new()));
    props.read(want, Prop::W).is_ok()
}
