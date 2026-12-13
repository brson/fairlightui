//! How a value was made, for an editor to show: an expression's
//! [`Derived`], down to the literals that fed it.
//!
//! This follows the calculus of `crates/fairlightui-derive`, whose laws are
//! proved in `formal/Fairlight/Derive/`. It does not evaluate anything of its
//! own: every value it shows, and every choice it follows -- which branch of
//! an `if`, which element of a list, whether `and` was decided by its left
//! side -- is what [`eval`] makes in the same scope, so what it says a value
//! is cannot differ from what the value is. What it adds is the structure:
//! which parts the value was made from, through every name to what the name
//! is bound to, as the scope explained it when it bound the name.
//!
//! An element read out of a list or a record is made from that element, and
//! from whatever chose it: the index, and whatever decided which container it
//! was. Its neighbours are not among its parts.

use std::rc::Rc;
use std::sync::Arc;

use fairlightui_core::material::MaterialId;
use fairlightui_core::source::{Derived, How, Site};

use crate::ast::{Expr, ExprKind};
use crate::diag::Span;
use crate::env::{Env, Inputs, Instance, Model, eval};

use crate::value::Value;

use super::{Program, shown};

/// What a value is, as an explanation shows it: as the browser does, and a
/// finish by its paint and light and a record by its fields, which the
/// browser leaves to its own panes.
fn described(v: &Value) -> String {
    match v {
        Value::Finish(f, _) => {
            let [r, g, b, _] = f.solid().to_srgb8();
            let mut s = format!("albedo #{r:02x}{g:02x}{b:02x}");
            if f.emission != fairlightui_core::color::Color::BLACK {
                let e = f.emission;
                s.push_str(&format!(" emission {:.3} {:.3} {:.3}", e.r, e.g, e.b));
            }
            s
        }
        Value::Record(fs) => {
            let fields: Vec<String> = fs.iter().map(|(k, v)| format!("{k}: {}", described(v))).collect();
            format!("{{{}}}", fields.join(", "))
        }
        other => shown(other),
    }
}

/// Where `span` is written in module `m`.
fn site(prog: &Program, m: usize, span: Span) -> Site {
    let module = &prog.modules[m];
    let text = module.src.get(span.start..span.end).unwrap_or_default();
    let line = module.src[..span.start].matches('\n').count() as u32 + 1;
    Site { file: Arc::from(module.path.as_str()), start: span.start as u32, end: span.end as u32, line, text: Arc::from(text) }
}

/// How `e`, evaluated in `env`, was made.
pub(super) fn explain(prog: &Program, e: &Expr, env: &Env<'_>) -> Arc<Derived> {
    let m = env.instance.module;
    let written: Arc<str> = Arc::from(prog.modules[m].src.get(e.span.start..e.span.end).unwrap_or_default());
    let made = eval(e, env);
    let value: Arc<str> = Arc::from(match &made {
        Ok(v) => described(v),
        Err(d) => format!("will not read: {}", d.message),
    });
    let bare = made.as_ref().is_ok_and(Value::is_bare);
    let chose = |parts: Vec<Arc<Derived>>, untaken: Vec<Arc<Derived>>| {
        Arc::new(Derived { written: written.clone(), value: value.clone(), bare, how: How::Decided, parts, untaken })
    };
    let node = |how: How, parts: Vec<Arc<Derived>>| {
        Arc::new(Derived { written: written.clone(), value: value.clone(), bare, how, parts, untaken: Vec::new() })
    };
    let sub = |x: &Expr| explain(prog, x, env);
    match &e.kind {
        ExprKind::Num(..) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Hex(_) => {
            node(How::Literal(site(prog, m, e.span)), Vec::new())
        }
        ExprKind::Str { holes, .. } if holes.is_empty() => node(How::Literal(site(prog, m, e.span)), Vec::new()),
        ExprKind::Str { holes, .. } => node(How::Made, holes.iter().map(sub).collect()),
        ExprKind::Name(n) => match env.get(n) {
            // A material by its name, which the materials in scope could be,
            // made of its definition.
            Some(Value::Material(id)) if env.explained(n).is_none() => node(
                How::Material { at: site(prog, m, e.span), names: env.materials_named() },
                vec![definition(prog, id)],
            ),
            // A binding nothing explained has no parts: one bound where the
            // pass was not explaining.
            Some(_) => node(How::Name, env.explained(n).into_iter().collect()),
            None => node(How::Input, Vec::new()),
        },
        ExprKind::Field(base, name)
            if let ExprKind::Name(root) = &base.kind
                && (root == "theme" || root == "model")
                && env.get(root).is_none() =>
        {
            match root.as_str() {
                "theme" => node(How::Name, env.explained_theme(name).into_iter().collect()),
                _ => node(How::Input, Vec::new()),
            }
        }
        ExprKind::Field(base, name) => {
            let container = sub(base);
            chosen(node, &container, element_named(&container, name), Vec::new())
        }
        ExprKind::Index(base, _) if reads_model(base, env) => node(How::Input, Vec::new()),
        ExprKind::Index(base, i) => {
            let index = sub(i);
            let container = sub(base);
            let n = eval(i, env).ok().and_then(|v| crate::env::element_number(&v).ok());
            let element = n.and_then(|n| element_at(&container, n));
            chosen(node, &container, element, vec![index])
        }
        ExprKind::List(xs) | ExprKind::Tuple(xs) => node(How::List, xs.iter().map(sub).collect()),
        ExprKind::Record(fs) => node(
            How::Record(fs.iter().map(|(k, _)| Arc::from(k.as_str())).collect()),
            fs.iter().map(|(_, x)| sub(x)).collect(),
        ),
        ExprKind::Unary(op, x) => node(How::Op(Arc::from(*op)), vec![sub(x)]),
        ExprKind::Binary(op, l, r) if *op == "and" || *op == "or" => {
            let left = eval(l, env).ok().and_then(|v| v.as_bool());
            let decided = matches!((*op, left), ("and", Some(false)) | ("or", Some(true)));
            match decided {
                true => chose(vec![sub(l)], vec![sub(r)]),
                false => node(How::Op(Arc::from(*op)), vec![sub(l), sub(r)]),
            }
        }
        ExprKind::Binary(op, l, r) => node(How::Op(Arc::from(*op)), vec![sub(l), sub(r)]),
        ExprKind::Cond(c, a, b) => match eval(c, env).ok().and_then(|v| v.as_bool()) {
            Some(true) => chose(vec![sub(c), sub(a)], vec![sub(b)]),
            Some(false) => chose(vec![sub(c), sub(b)], vec![sub(a)]),
            None => chose(vec![sub(c)], vec![sub(a), sub(b)]),
        },
        ExprKind::Call(f, args) => node(How::Call(Arc::from(f.as_str())), args.iter().map(sub).collect()),
    }
}

/// How the material `id` was defined: a record of the fields its entry in a
/// `materials` block writes, each explained in the scope load evaluated it
/// in, which binds nothing.
fn definition(prog: &Program, id: MaterialId) -> Arc<Derived> {
    let &(_, mi, entry) =
        prog.material_defs.iter().find(|(m, ..)| *m == id).expect("every material is made by a definition");
    let (name, props, span) = &prog.modules[mi].ast.materials[entry];
    let empty = Model::new();
    let mut env = Env::new(Inputs::at(&empty, 0.0));
    env.instance = Rc::new(Instance { module: mi, ..Instance::default() });
    Arc::new(Derived {
        written: site(prog, mi, *span).text,
        value: Arc::from(name.as_str()),
        bare: false,
        how: How::Record(props.iter().map(|p| Arc::from(p.name.as_str())).collect()),
        parts: props.iter().map(|p| explain(prog, &p.value, &env)).collect(),
        untaken: Vec::new(),
    })
}

/// Whether `base` indexed is a model slot read by a computed name, or an
/// element of one, which is the model's and no literal's.
fn reads_model(base: &Expr, env: &Env<'_>) -> bool {
    let model = |e: &Expr| matches!(&e.kind, ExprKind::Name(r) if r == "model") && env.get("model").is_none();
    model(base) || matches!(&base.kind, ExprKind::Field(root, _) if model(root))
}

/// One element of `container`: made from `element`, where the container
/// was traced element by element, or else from the whole of it; and from
/// whatever chose it, `by`, and whatever decided which container it was.
fn chosen(
    node: impl Fn(How, Vec<Arc<Derived>>) -> Arc<Derived>,
    container: &Arc<Derived>,
    element: Option<Arc<Derived>>,
    by: Vec<Arc<Derived>>,
) -> Arc<Derived> {
    let mut parts = vec![element.unwrap_or_else(|| container.clone())];
    parts.extend(by);
    parts.extend(deciders(container));
    node(How::Chosen, parts)
}

/// What decided which container `d` made, and its shape, and not what it
/// holds.
fn deciders(d: &Arc<Derived>) -> Vec<Arc<Derived>> {
    match &d.how {
        How::List | How::Record(_) | How::Literal(_) | How::Material { .. } | How::Input => Vec::new(),
        How::Name => d.parts.first().map(deciders).unwrap_or_default(),
        How::Decided => {
            let mut out = vec![d.parts[0].clone()];
            out.extend(d.parts.get(1).map(deciders).unwrap_or_default());
            out
        }
        How::Chosen => {
            let mut out = deciders(&d.parts[0]);
            out.extend(d.parts[1..].iter().cloned());
            out
        }
        // Made some other way, all of it might decide.
        How::Op(_) | How::Call(_) | How::Made => vec![d.clone()],
    }
}

/// The derivation of element `n` of the list `d` made, where it was traced.
pub(super) fn element_at(d: &Arc<Derived>, n: usize) -> Option<Arc<Derived>> {
    match &d.how {
        How::List => d.parts.get(n).cloned(),
        How::Name | How::Chosen => element_at(d.parts.first()?, n),
        How::Decided => element_at(d.parts.get(1)?, n),
        _ => None,
    }
}

/// The derivation of the field `name` of the record `d` made, where it was
/// traced.
fn element_named(d: &Arc<Derived>, name: &str) -> Option<Arc<Derived>> {
    match &d.how {
        How::Record(keys) => keys.iter().position(|k| &**k == name).and_then(|i| d.parts.get(i).cloned()),
        How::Name | How::Chosen => element_named(d.parts.first()?, name),
        How::Decided => element_named(d.parts.get(1)?, name),
        _ => None,
    }
}

/// How element `n` of a list made as `list` says was made: as traced, or
/// from the whole list.
pub(super) fn element(list: &Arc<Derived>, n: usize, value: &crate::value::Value) -> Arc<Derived> {
    element_at(list, n).unwrap_or_else(|| {
        Arc::new(Derived {
            written: Arc::from(format!("{}[{n}]", list.written)),
            value: Arc::from(described(value)),
            bare: value.is_bare(),
            how: How::Chosen,
            parts: std::iter::once(list.clone()).chain(deciders(list)).collect(),
            untaken: Vec::new(),
        })
    })
}

/// How a loop's index was made: by the element's place, which nothing
/// written decides.
pub(super) fn place(name: &str, i: usize) -> Arc<Derived> {
    Arc::new(Derived {
        written: Arc::from(name),
        value: Arc::from(i.to_string()),
        bare: true,
        how: How::Made,
        parts: Vec::new(),
        untaken: Vec::new(),
    })
}
