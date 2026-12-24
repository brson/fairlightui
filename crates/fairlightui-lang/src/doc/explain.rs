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
use fairlightui_core::source::{Derived, How, Insertion, Site};

use crate::ast::{Expr, ExprKind, Prop};
use crate::check::every_word;
use crate::diag::Span;
use crate::env::{Env, FUNCTIONS, Inputs, Instance, Model, eval};

use crate::value::Value;

use super::{Program, shown};

/// What a value is, as an explanation shows it: as the browser does, but a
/// number exactly, and a finish by its paint and light and a record by its
/// fields, which the browser leaves to its own panes.
///
/// A replay reads a value no literal fed back from this, so what it writes
/// is the value exactly, or is not read at all (`tests/read_back.rs`): a
/// colour as the hex literal that is it, or else as its channels of light,
/// and a tuple of one so that nothing reads it.
pub fn described(v: &Value) -> String {
    match v {
        // Exactly, for a replay to read back; a page rounds it to show it.
        Value::Num(x, u) => format!("{}{}", crate::value::exact_num(*x), u.as_str()),
        Value::Colour(c, _) => crate::value::exact_colour(*c),
        Value::List(xs) => format!("[{}]", xs.iter().map(described).collect::<Vec<_>>().join(", ")),
        Value::Tuple(xs) if xs.len() == 1 => format!("one of ({})", described(&xs[0])),
        Value::Tuple(xs) => format!("({})", xs.iter().map(described).collect::<Vec<_>>().join(", ")),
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

/// How whether something is turned on was made: of `own`, what its own
/// `enabled` came to, and `outer`, whether what it is in is turned on, where
/// something around it said. Turned off around it, it is off whatever its
/// own says, which is the part not taken, as an `and` its left side
/// settled; and turned on around it, both.
pub(super) fn turned_on(own: Arc<Derived>, outer: Option<Arc<Derived>>) -> Arc<Derived> {
    let Some(outer) = outer else { return own };
    let node = |value: &str, how: How, parts: Vec<Arc<Derived>>, untaken: Vec<Arc<Derived>>| {
        Arc::new(Derived { written: Arc::from("enabled"), value: Arc::from(value), bare: false, how, parts, untaken })
    };
    match &*outer.value {
        "false" => node("false", How::Decided, vec![outer], vec![own]),
        _ => {
            let value = own.value.clone();
            node(&value, How::Op(Arc::from("and")), vec![outer, own], Vec::new())
        }
    }
}

/// Where `span` is written in module `m`.
fn site(prog: &Program, m: usize, span: Span) -> Site {
    let module = &prog.modules[m];
    let text = module.src.get(span.start..span.end).unwrap_or_default();
    let line = module.line_of(span.start);
    Site { file: Arc::from(module.path.as_str()), start: span.start as u32, end: span.end as u32, line, text: Arc::from(text) }
}

/// How `e`, evaluated in `env`, was made.
pub(super) fn explain(prog: &Program, e: &Expr, env: &Env<'_>) -> Arc<Derived> {
    let x = prog.expression(e, env);
    match &x.constant {
        Some(c) => c.derived.clone(),
        None => env.remembering(|| made(prog, e, x.written.clone(), env)),
    }
}

/// Whether `e` is made of nothing but what is written in it: a literal, or
/// a list, tuple or record of them, one negated, or a tagged value of them,
/// `bevel(2px)`. It is explained the same in any scope, so once a reading.
pub(super) fn constant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Num(..) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Hex(_) => true,
        ExprKind::Str { holes, .. } => holes.is_empty(),
        ExprKind::List(xs) | ExprKind::Tuple(xs) => xs.iter().all(constant),
        ExprKind::Record(fs) => fs.iter().all(|(_, x)| constant(x)),
        ExprKind::Unary(_, x) => constant(x),
        ExprKind::Call(f, args) => !FUNCTIONS.contains(&f.as_str()) && args.iter().all(constant),
        _ => false,
    }
}

/// How `e`, `written` and evaluated in `env`, was made, explained now.
pub(super) fn made(prog: &Program, e: &Expr, written: Arc<str>, env: &Env<'_>) -> Arc<Derived> {
    let m = env.instance.module;
    let made = eval(e, env);
    let value: Arc<str> = match &made {
        Ok(v) => prog.described(v),
        Err(d) => Arc::from(format!("will not read: {}", d.message)),
    };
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
            Some(Value::Material(id)) if env.explained(n).is_none() => {
                let (definition, insert) = definition(prog, id);
                node(How::Material { at: site(prog, m, e.span), names: env.materials_named(), insert }, vec![definition])
            }
            // A binding nothing explained has no parts: one bound where the
            // pass was not explaining.
            Some(_) => node(How::Name, env.explained(n).into_iter().collect()),
            // Whether it is turned on, as the elements and instances around
            // it said, where one did: made of what they were given.
            None if n == "enabled" => match env.enabled_explained() {
                Some(how) => node(How::Name, vec![how]),
                None => node(How::Input, Vec::new()),
            },
            // A word, which a place reads as one of those it takes.
            None if matches!(&made, Ok(Value::Name(w)) if **w == **n) => node(
                How::Word {
                    at: site(prog, m, e.span),
                    bound: every_word().iter().filter(|w| env.binds(w)).map(|w| Arc::from(*w)).collect(),
                },
                Vec::new(),
            ),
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
            let element = element_named(&container, name);
            let alternatives = alternatives(&container);
            let mut others: Vec<Arc<Derived>> = alternatives.iter().filter_map(|c| element_named(c, name)).collect();
            // The fields a read does not read are made all the same, and an
            // edit that makes one refuse refuses the record: each is made
            // for nothing in particular, which keeps it what it was written
            // as. They make nothing of the value, so are no part of it. A
            // definitions module's are not: one that refuses is left out
            // alone.
            let unread: Vec<Arc<Derived>> = alternatives
                .iter()
                .filter_map(|c| match &c.how {
                    How::Record(keys) => Some(keys.iter().zip(&c.parts).filter(|(k, _)| ***k != **name).map(|(_, p)| p.clone())),
                    _ => None,
                })
                .flatten()
                .collect();
            if !unread.is_empty() {
                others.push(Arc::new(Derived {
                    written: container.written.clone(),
                    value: container.value.clone(),
                    bare: false,
                    how: How::Made,
                    parts: unread,
                    untaken: Vec::new(),
                }));
            }
            chosen(&node, &container, element, Vec::new(), others)
        }
        // An element of a model slot, or a slot by a computed name: the
        // model's, chosen by the index written here.
        ExprKind::Index(base, i) if reads_model(base, env) => {
            let element = node(How::Input, Vec::new());
            chosen(&node, &element, Some(element.clone()), vec![sub(i)], Vec::new())
        }
        ExprKind::Index(base, i) => {
            let index = sub(i);
            let container = sub(base);
            let n = eval(i, env).ok().and_then(|v| crate::env::element_number(&v).ok());
            let element = n.and_then(|n| element_at(&container, n));
            let others = alternatives(&container)
                .iter()
                .filter(|c| matches!(c.how, How::List | How::Tuple))
                .flat_map(|c| c.parts.iter().cloned())
                .collect();
            chosen(&node, &container, element, vec![index], others)
        }
        ExprKind::List(xs) => node(How::List, xs.iter().map(sub).collect()),
        ExprKind::Tuple(xs) => node(How::Tuple, xs.iter().map(sub).collect()),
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
        ExprKind::Call(f, args) => node(How::Call(Arc::from(f.as_str()), site(prog, m, e.span)), args.iter().map(sub).collect()),
    }
}

/// How the material `id` was defined: a record of the fields its entry in a
/// `materials` block writes, each explained in the scope load evaluated it
/// in, which binds nothing; and where a field it does not write goes.
fn definition(prog: &Program, id: MaterialId) -> (Arc<Derived>, Insertion) {
    let &(_, mi, entry) =
        prog.material_defs.iter().find(|(m, ..)| *m == id).expect("every material is made by a definition");
    let (name, props, span, record) = &prog.modules[mi].ast.materials[entry];
    let empty = Model::new();
    let mut env = Env::new(Inputs::at(&empty, 0.0));
    env.instance = Rc::new(Instance { module: mi, ..Instance::default() });
    let derived = Arc::new(Derived {
        written: site(prog, mi, *span).text,
        value: Arc::from(name.as_str()),
        bare: false,
        how: How::Record(props.iter().map(|p| Arc::from(p.name.as_str())).collect()),
        parts: props.iter().map(|p| explain(prog, &p.value, &env)).collect(),
        untaken: Vec::new(),
    });
    (derived, insertion(prog, mi, props, *record))
}

/// Where a field goes that the material whose fields are `props`, its
/// record written at `record` in module `mi`, does not write: a line of its
/// own below the last field where that ends its line, at that line's
/// indent; after it on its line where something follows it there; and in
/// place of the record where it has none.
fn insertion(prog: &Program, mi: usize, props: &[Prop], record: Span) -> Insertion {
    let src = prog.modules[mi].src.as_str();
    let at = |start: usize, end: usize| site(prog, mi, Span { start, end });
    let Some(last) = props.last() else {
        return Insertion { at: at(record.start, record.end), before: "{ ".into(), after: " }".into() };
    };
    let end = last.value.span.end;
    let line_end = src[end..].find('\n').map_or(src.len(), |i| end + i);
    let rest = src[end..line_end].trim();
    if rest.is_empty() || rest.starts_with("//") {
        let line = &src[src[..last.value.span.start].rfind('\n').map_or(0, |i| i + 1)..];
        let indent = &line[..line.len() - line.trim_start().len()];
        return Insertion { at: at(line_end, line_end), before: format!("\n{indent}").into(), after: "".into() };
    }
    Insertion { at: at(end, end), before: ", ".into(), after: "".into() }
}

/// Whether `base` indexed is a model slot read by a computed name, or an
/// element of one, which is the model's, and only the index a literal's.
fn reads_model(base: &Expr, env: &Env<'_>) -> bool {
    let model = |e: &Expr| matches!(&e.kind, ExprKind::Name(r) if r == "model") && env.get("model").is_none();
    model(base) || matches!(&base.kind, ExprKind::Field(root, _) if model(root))
}

/// One element of `container`: made from `element`, where the container
/// was traced element by element, or else from the whole of it; and from
/// whatever chose it, `by`, and whatever decided which container it was.
///
/// What the read could choose instead, `others` less the one it chose, is
/// what it did not take: an edit that changes the index, or which
/// container an `if` makes, reads one of those, so the place a read is made
/// for holds each of them too.
fn chosen(
    node: &impl Fn(How, Vec<Arc<Derived>>) -> Arc<Derived>,
    container: &Arc<Derived>,
    element: Option<Arc<Derived>>,
    by: Vec<Arc<Derived>>,
    others: Vec<Arc<Derived>>,
) -> Arc<Derived> {
    let untaken = others.into_iter().filter(|o| !element.as_ref().is_some_and(|e| Arc::ptr_eq(e, o))).collect();
    let mut parts = vec![element.unwrap_or_else(|| container.clone())];
    parts.extend(by);
    parts.extend(deciders(container));
    let made = node(How::Chosen, parts);
    Arc::new(Derived { untaken, ..(*made).clone() })
}

/// Every container written out that `d` could have made: itself, if it is
/// one; what a name is bound to; both arms of an `if`, the one taken and
/// the one not; and of an element chosen out of another container, each
/// it could have chosen.
fn alternatives(d: &Arc<Derived>) -> Vec<Arc<Derived>> {
    match &d.how {
        How::List | How::Tuple | How::Record(_) | How::Defs(_) => vec![d.clone()],
        How::Name => d.parts.first().map(alternatives).unwrap_or_default(),
        How::Decided => d.parts.get(1).into_iter().chain(&d.untaken).flat_map(alternatives).collect(),
        How::Chosen => d.parts.first().into_iter().chain(&d.untaken).flat_map(alternatives).collect(),
        _ => Vec::new(),
    }
}

/// What decided which container `d` made, and its shape, and not what it
/// holds.
fn deciders(d: &Arc<Derived>) -> Vec<Arc<Derived>> {
    match &d.how {
        How::List | How::Tuple | How::Record(_) | How::Defs(_) | How::Literal(_) | How::Word { .. } | How::Material { .. } | How::Input => Vec::new(),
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
        How::Op(_) | How::Call(..) | How::Made => vec![d.clone()],
    }
}

/// The derivation of element `n` of the list `d` made, where it was traced.
pub(super) fn element_at(d: &Arc<Derived>, n: usize) -> Option<Arc<Derived>> {
    match &d.how {
        How::List | How::Tuple => d.parts.get(n).cloned(),
        How::Name | How::Chosen => element_at(d.parts.first()?, n),
        How::Decided => element_at(d.parts.get(1)?, n),
        _ => None,
    }
}

/// The derivation of the field `name` of the record `d` made, where it was
/// traced.
fn element_named(d: &Arc<Derived>, name: &str) -> Option<Arc<Derived>> {
    match &d.how {
        How::Record(keys) | How::Defs(keys) => keys.iter().position(|k| &**k == name).and_then(|i| d.parts.get(i).cloned()),
        How::Name | How::Chosen => element_named(d.parts.first()?, name),
        How::Decided => element_named(d.parts.get(1)?, name),
        _ => None,
    }
}

/// How element `n` of a list made as `list` says was made: as traced, or
/// from the whole list.
///
/// What a loop's binding could have been bound to instead, the elements of
/// each list an `if` could have made that it did not, is what it did not
/// take, as of an index read: an edit of what decided which list it is
/// binds one of those, so each use of the binding holds them too. The
/// others of the list it walks are bound in turn, and are their own.
pub(super) fn element(list: &Arc<Derived>, n: usize, value: &crate::value::Value) -> Arc<Derived> {
    let traced = element_at(list, n);
    let untaken: Vec<Arc<Derived>> = alternatives(list)
        .iter()
        .filter(|c| matches!(c.how, How::List | How::Tuple))
        .filter(|c| !traced.as_ref().is_some_and(|e| c.parts.iter().any(|p| Arc::ptr_eq(p, e))))
        .flat_map(|c| c.parts.iter().cloned())
        .collect();
    let (made, deciders) = match traced {
        Some(e) if untaken.is_empty() => return e,
        Some(e) => (e, deciders(list)),
        None => (list.clone(), deciders(list)),
    };
    Arc::new(Derived {
        written: Arc::from(format!("{}[{n}]", list.written)),
        value: Arc::from(described(value)),
        bare: value.is_bare(),
        how: How::Chosen,
        parts: std::iter::once(made).chain(deciders).collect(),
        untaken,
    })
}

/// How element `i` of a counted loop, `value`, was made: the count's
/// `start`, plus its place.
pub(super) fn counted(name: &str, start: &Arc<Derived>, i: usize, value: &Value) -> Arc<Derived> {
    Arc::new(Derived {
        written: Arc::from(name),
        value: Arc::from(described(value)),
        bare: value.is_bare(),
        how: How::Op(Arc::from("+")),
        parts: vec![start.clone(), place(name, i)],
        untaken: Vec::new(),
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
