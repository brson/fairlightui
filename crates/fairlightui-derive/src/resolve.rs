//! Where each name in a program is bound, from the program alone.
//!
//! The rules are `fairlightui_lang::env::Env::lookup`'s: what a block bound,
//! innermost first; then what the file bound, the latest first, of those
//! bound before the use, its materials before its `let`s; then the
//! prelude's palette; then `t`; and a name
//! none of these has is a bare word. `theme.x` and `model.x` are the theme's
//! entry and the model's slot where nothing binds `theme` or `model`.
//!
//! The evaluator says which binder it found for every name it looked up,
//! and the resolution law is that this agrees with it, so the scoping an
//! editor reasons with is the scoping the program runs with.

use std::collections::HashMap;
use std::sync::Arc;

use crate::expr::{Binding, Expr, File, Kind, Program, Span};

/// What a name is bound to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Binder {
    /// A block's `let`, or a loop's item or (`index`) its index, by the span
    /// of the `let` or the loop.
    Local { at: Span, index: bool },
    /// A file's binding `index`: a document's `let`, a component's prop or
    /// `let` (props first), or the prelude's palette.
    File { file: File, index: u32 },
    /// The prelude theme's entry `index`.
    Theme(u32),
    /// The document's material `index`.
    Material(u32),
    Model(Arc<str>),
    Time,
    /// Nothing: a bare word.
    Word,
}

/// The names a use can see, innermost last in each.
#[derive(Clone, Default)]
struct Scope {
    locals: Vec<(Arc<str>, Binder)>,
    file: Vec<(Arc<str>, Binder)>,
    shared: Vec<(Arc<str>, Binder)>,
}

impl Scope {
    fn find(&self, n: &str) -> Option<Binder> {
        let found = |names: &[(Arc<str>, Binder)]| names.iter().rev().find(|(k, _)| &**k == n).map(|(_, b)| b.clone());
        found(&self.locals).or_else(|| found(&self.file)).or_else(|| found(&self.shared))
    }

    fn lookup(&self, n: &str) -> Binder {
        self.find(n).unwrap_or(if n == "t" { Binder::Time } else { Binder::Word })
    }
}

/// The binder of every name and every `theme.x` and `model.x` written in
/// `p`, by the span of the use.
pub fn resolve(p: &Program) -> HashMap<Span, Binder> {
    let mut out = HashMap::new();
    let palette: Vec<_> =
        p.palette.iter().enumerate().map(|(i, b)| (b.name.clone(), Binder::File { file: File::Prelude, index: i as u32 })).collect();

    // The prelude's palette, each entry seeing those before it; its theme,
    // seeing the palette.
    let mut s = Scope::default();
    for (i, b) in p.palette.iter().enumerate() {
        walk(&b.value, &s, p, &mut out);
        s.file.push(palette[i].clone());
    }
    for b in &p.theme {
        walk(&b.value, &s, p, &mut out);
    }

    let file = |bindings: &mut dyn Iterator<Item = &Binding>, f: File, out: &mut HashMap<Span, Binder>| {
        let mut s = Scope { shared: palette.clone(), ..Scope::default() };
        for (i, b) in bindings.enumerate() {
            walk(&b.value, &s, p, out);
            s.file.push((b.name.clone(), Binder::File { file: f, index: i as u32 }));
        }
        s
    };
    for (i, c) in p.components.iter().enumerate() {
        let s = file(&mut c.props.iter().chain(&c.lets), File::Component(i as u32), &mut out);
        walk(&c.body, &s, p, &mut out);
    }
    // A material's definition sees nothing.
    for b in &p.materials {
        walk(&b.value, &Scope::default(), p, &mut out);
    }
    let mut s = file(&mut std::iter::empty(), File::Main, &mut out);
    s.file.extend(p.materials.iter().enumerate().map(|(i, b)| (b.name.clone(), Binder::Material(i as u32))));
    for (i, b) in p.lets.iter().enumerate() {
        walk(&b.value, &s, p, &mut out);
        s.file.push((b.name.clone(), Binder::File { file: File::Main, index: i as u32 }));
    }
    walk(&p.main, &s, p, &mut out);
    out
}

fn walk(e: &Expr, s: &Scope, p: &Program, out: &mut HashMap<Span, Binder>) {
    match &e.kind {
        Kind::Name(n) => {
            out.insert(e.span, s.lookup(n));
        }
        Kind::Field(base, k)
            if let Kind::Name(root) = &base.kind
                && (&**root == "theme" || &**root == "model")
                && s.find(root).is_none() =>
        {
            if &**root == "model" {
                out.insert(e.span, Binder::Model(k.clone()));
            } else if let Some(i) = p.theme.iter().position(|b| b.name == *k) {
                out.insert(e.span, Binder::Theme(i as u32));
            }
        }
        Kind::Let(n, value, body) => {
            walk(value, s, p, out);
            let mut inner = s.clone();
            inner.locals.push((n.clone(), Binder::Local { at: e.span, index: false }));
            walk(body, &inner, p, out);
        }
        Kind::For { item, index, list, body } => {
            walk(list, s, p, out);
            let mut inner = s.clone();
            inner.locals.push((item.clone(), Binder::Local { at: e.span, index: false }));
            if let Some(index) = index {
                inner.locals.push((index.clone(), Binder::Local { at: e.span, index: true }));
            }
            walk(body, &inner, p, out);
        }
        _ => e.children().for_each(|c| walk(c, s, p, out)),
    }
}
