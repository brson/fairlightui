//! Scopes, the model, and expression evaluation.

use std::sync::Arc;

use fairlightui_core::paint_kind::{Albedo, Emission};
use fairlightui_core::text::Str;
use fairlightui_widgets::theme;

use crate::ast::{Expr, ExprKind};
use crate::diag::{Diag, Span};
use crate::lex::Unit;
use crate::value::{Value, format_num};

/// The state a document owns, or the state an application binds it against.
///
/// A flat map of slot name to value. The document is the single writer through
/// `bind:`, and nothing else in a document writes anything.
#[derive(Clone, Debug, Default)]
pub struct Model {
    slots: Vec<(String, Value)>,
}

impl Model {
    pub fn new() -> Self {
        Model::default()
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.slots.iter().find(|(k, _)| k == name).map(|(_, v)| v)
    }

    pub fn set(&mut self, name: &str, v: Value) {
        match self.slots.iter_mut().find(|(k, _)| k == name) {
            Some(slot) => slot.1 = v,
            None => self.slots.push((name.to_string(), v)),
        }
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().map(|(k, _)| k.as_str())
    }

    pub fn is_empty(&self) -> bool {
        self.slots.is_empty()
    }
}

/// Lexical scope: document-level bindings plus whatever a `for` or `let` has
/// pushed. A `Vec` because these are a handful of names deep and a map would
/// cost more than it saves.
pub struct Env<'a> {
    pub model: &'a Model,
    pub t: f32,
    locals: Vec<(String, Value)>,
}

impl<'a> Env<'a> {
    pub fn new(model: &'a Model, t: f32) -> Self {
        Env { model, t, locals: Vec::new() }
    }

    pub fn push(&mut self, name: &str, v: Value) {
        self.locals.push((name.to_string(), v));
    }

    pub fn mark(&self) -> usize {
        self.locals.len()
    }

    /// Drop everything bound since `mark`, which is how a block scope ends.
    pub fn truncate(&mut self, mark: usize) {
        self.locals.truncate(mark);
    }

    fn lookup(&self, name: &str) -> Option<Value> {
        // Innermost first, so a `for` binding shadows a document `let`.
        self.locals.iter().rev().find(|(k, _)| k == name).map(|(_, v)| v.clone())
    }

    pub fn local_names(&self) -> Vec<String> {
        self.locals.iter().map(|(k, _)| k.clone()).collect()
    }
}

/// Resolve `theme.<name>` against the widget palette.
///
/// The theme is a namespace rather than a record because its entries are Rust
/// constants of two different kinds, and which kind a name is matters.
fn theme_entry(name: &str) -> Option<Value> {
    let albedo = |a: Albedo| Some(Value::Albedo(a));
    let emission = |e: Emission| Some(Value::Emission(e));
    match name {
        "bg_backdrop" => albedo(theme::BG_BACKDROP),
        "bg_inset" => albedo(theme::BG_INSET),
        "bg" => albedo(theme::BG),
        "bg_panel" => albedo(theme::BG_PANEL),
        "knob_surface" => albedo(theme::KNOB_SURFACE),
        "text_label" => albedo(theme::TEXT_LABEL),
        "text_on_lit" => albedo(theme::TEXT_ON_LIT),
        "accent_input" => emission(theme::ACCENT_INPUT),
        "accent_gr" => emission(theme::ACCENT_GR),
        "accent_output" => emission(theme::ACCENT_OUTPUT),
        _ => None,
    }
}

pub const THEME_NAMES: &[&str] = &[
    "bg_backdrop",
    "bg_inset",
    "bg",
    "bg_panel",
    "knob_surface",
    "text_label",
    "text_on_lit",
    "accent_input",
    "accent_gr",
    "accent_output",
];

/// The closed set of functions a document may call.
pub const FUNCTIONS: &[&str] =
    &["lerp", "clamp", "min", "max", "abs", "floor", "round", "sin", "cos", "sqrt", "format"];

pub fn eval(e: &Expr, env: &Env<'_>) -> Result<Value, Diag> {
    match &e.kind {
        ExprKind::Num(v, u) => Ok(Value::Num(*v, *u)),
        ExprKind::Bool(b) => Ok(Value::Bool(*b)),
        ExprKind::Hex(v) => Ok(Value::Hex(*v)),

        ExprKind::Str { parts, holes } => {
            let mut s = String::from(&parts[0]);
            for (hole, part) in holes.iter().zip(&parts[1..]) {
                s.push_str(&eval(hole, env)?.display());
                s.push_str(part);
            }
            Ok(Value::Str(Str::from(s)))
        }

        ExprKind::Name(n) => {
            if let Some(v) = env.lookup(n) {
                return Ok(v);
            }
            if n == "t" {
                return Ok(Value::num(env.t));
            }
            // Anything else is a bare name whose meaning the receiving property
            // decides: `dome`, `own`, `center`, `matte-plastic`. Undefined
            // variables therefore cannot be caught here -- they surface where
            // the name fails to mean anything, which is the property.
            Ok(Value::Name(Arc::from(n.as_str())))
        }

        ExprKind::Field(base, name) => {
            // `theme.x` and `model.x` are namespaces rather than values, so
            // they are resolved before the base is evaluated.
            if let ExprKind::Name(root) = &base.kind {
                if root == "theme" && env.lookup("theme").is_none() {
                    return theme_entry(name).ok_or_else(|| {
                        Diag::new(e.span, format!("the theme has no `{name}`")).did_you_mean(
                            name,
                            THEME_NAMES.iter().map(|s| s.to_string()),
                        )
                    });
                }
                if root == "model" && env.lookup("model").is_none() {
                    return env.model.get(name).cloned().ok_or_else(|| {
                        Diag::new(e.span, format!("no model slot named `{name}`"))
                            .did_you_mean(name, env.model.names().map(str::to_string))
                    });
                }
            }
            let b = eval(base, env)?;
            b.field(name).ok_or_else(|| {
                let mut d = Diag::new(e.span, format!("no field `{name}` on {}", b.kind()));
                if let Value::Record(fs) = &b {
                    d = d.did_you_mean(name, fs.iter().map(|(k, _)| k.clone()));
                }
                d
            })
        }

        ExprKind::Index(base, idx) => {
            let i = eval(idx, env)?;
            // `model[p.slot]` indexes the model by a computed name, which is
            // what lets a table of parameters drive a loop of sliders.
            if let ExprKind::Name(root) = &base.kind
                && root == "model"
                && env.lookup("model").is_none()
            {
                let Value::Str(name) = &i else {
                    return Err(Diag::new(idx.span, "a model slot is named by a string"));
                };
                return env.model.get(name.as_str()).cloned().ok_or_else(|| {
                    Diag::new(idx.span, format!("no model slot named `{name}`"))
                        .did_you_mean(name.as_str(), env.model.names().map(str::to_string))
                });
            }
            let b = eval(base, env)?;
            let n = i
                .as_num()
                .ok_or_else(|| Diag::new(idx.span, format!("expected an index, found {}", i.kind())))?;
            // Subscripting a bare name is an id rather than a lookup: a name
            // has no elements, and `cfg[i]` is how a repeated control is
            // addressed. See §3.5.
            if let Value::Name(text) = &b {
                return Ok(Value::Indexed(text.clone(), n.max(0.0) as usize));
            }
            b.index(n as usize).ok_or_else(|| {
                Diag::new(e.span, format!("index {} is past the end of {}", format_num(n), b.kind()))
            })
        }

        ExprKind::List(xs) => {
            let vs: Result<Vec<Value>, Diag> = xs.iter().map(|x| eval(x, env)).collect();
            Ok(Value::List(Arc::from(vs?)))
        }

        ExprKind::Record(fs) => {
            let mut out = Vec::with_capacity(fs.len());
            for (k, v) in fs {
                out.push((k.clone(), eval(v, env)?));
            }
            Ok(Value::Record(Arc::from(out)))
        }

        ExprKind::Range(lo, hi) => {
            let a = number(lo, env)?;
            let b = number(hi, env)?;
            Ok(Value::Range(a, b))
        }

        ExprKind::Unary(op, x) => {
            let v = eval(x, env)?;
            match (*op, &v) {
                ("-", Value::Num(n, u)) => Ok(Value::Num(-n, *u)),
                ("not", Value::Bool(b)) => Ok(Value::Bool(!b)),
                _ => Err(Diag::new(e.span, format!("cannot apply `{op}` to {}", v.kind()))),
            }
        }

        ExprKind::Binary(op, l, r) => binary(op, l, r, e.span, env),

        ExprKind::Cond(c, a, b) => {
            let c = eval(c, env)?;
            let taken = c
                .as_bool()
                .ok_or_else(|| Diag::new(e.span, format!("a condition is true or false, not {}", c.kind())))?;
            eval(if taken { a } else { b }, env)
        }

        ExprKind::Call(name, args) => call(name, args, e.span, env),
    }
}

fn number(e: &Expr, env: &Env<'_>) -> Result<f32, Diag> {
    let v = eval(e, env)?;
    v.as_num().ok_or_else(|| Diag::new(e.span, format!("expected a number, found {}", v.kind())))
}

fn binary(op: &str, l: &Expr, r: &Expr, span: Span, env: &Env<'_>) -> Result<Value, Diag> {
    // Short-circuit before evaluating the right side.
    if op == "&&" || op == "||" {
        let a = eval(l, env)?;
        let a = a
            .as_bool()
            .ok_or_else(|| Diag::new(l.span, format!("expected true or false, found {}", a.kind())))?;
        if (op == "&&" && !a) || (op == "||" && a) {
            return Ok(Value::Bool(a));
        }
        let b = eval(r, env)?;
        return b
            .as_bool()
            .map(Value::Bool)
            .ok_or_else(|| Diag::new(r.span, format!("expected true or false, found {}", b.kind())));
    }

    let a = eval(l, env)?;
    let b = eval(r, env)?;

    if op == "==" {
        return Ok(Value::Bool(a.equals(&b)));
    }
    if op == "!=" {
        return Ok(Value::Bool(!a.equals(&b)));
    }

    // Scaling an emitter's drive: `theme.accent_input * 0.35` is the same lamp
    // turned down, which is `Emission::scaled`.
    if let (Value::Emission(e), Some(k)) = (&a, b.as_num())
        && op == "*"
    {
        return Ok(Value::Emission(e.scaled(k)));
    }
    if let (Some(k), Value::Emission(e)) = (a.as_num(), &b)
        && op == "*"
    {
        return Ok(Value::Emission(e.scaled(k)));
    }
    // Concatenation, so a label can be built without an interpolation.
    if op == "+"
        && let (Value::Str(x), Value::Str(y)) = (&a, &b)
    {
        return Ok(Value::Str(Str::from(format!("{x}{y}"))));
    }

    let (x, y) = match (a.as_num(), b.as_num()) {
        (Some(x), Some(y)) => (x, y),
        _ => {
            return Err(Diag::new(
                span,
                format!("cannot apply `{op}` to {} and {}", a.kind(), b.kind()),
            ));
        }
    };
    // A unit survives arithmetic if either side carried one, so
    // `size * 1.28` stays pixels and `(i + 1) / 4` stays a bare number.
    let unit = match (&a, &b) {
        (Value::Num(_, u), _) if *u != Unit::None => *u,
        (_, Value::Num(_, u)) if *u != Unit::None => *u,
        _ => Unit::None,
    };
    Ok(match op {
        "+" => Value::Num(x + y, unit),
        "-" => Value::Num(x - y, unit),
        "*" => Value::Num(x * y, unit),
        "/" => Value::Num(x / y, unit),
        "<" => Value::Bool(x < y),
        "<=" => Value::Bool(x <= y),
        ">" => Value::Bool(x > y),
        ">=" => Value::Bool(x >= y),
        _ => return Err(Diag::new(span, format!("`{op}` is not an operator"))),
    })
}

fn call(name: &str, args: &[Expr], span: Span, env: &Env<'_>) -> Result<Value, Diag> {
    // `format` takes a string first and is variadic, so it is handled before
    // the arity table.
    if name == "format" {
        let mut out = String::new();
        for a in args {
            out.push_str(&eval(a, env)?.display());
        }
        return Ok(Value::Str(Str::from(out)));
    }

    if !FUNCTIONS.contains(&name) {
        // Not a function: a call in a value position that names no function is
        // a tagged value, which is how `bevel(2px)` and `vertical(200px)` are
        // written. The receiving property decides whether it means anything.
        let vs: Result<Vec<Value>, Diag> = args.iter().map(|a| eval(a, env)).collect();
        return Ok(Value::Call(Arc::from(name), Arc::from(vs?)));
    }

    let n: Vec<f32> = args.iter().map(|a| number(a, env)).collect::<Result<_, _>>()?;
    let want = |k: usize| -> Result<(), Diag> {
        if n.len() == k {
            Ok(())
        } else {
            Err(Diag::new(span, format!("`{name}` takes {k} arguments, given {}", n.len())))
        }
    };
    Ok(Value::num(match name {
        "lerp" => {
            want(3)?;
            n[0] + (n[1] - n[0]) * n[2]
        }
        "clamp" => {
            want(3)?;
            n[0].clamp(n[1].min(n[2]), n[2].max(n[1]))
        }
        "min" => {
            want(2)?;
            n[0].min(n[1])
        }
        "max" => {
            want(2)?;
            n[0].max(n[1])
        }
        "abs" => {
            want(1)?;
            n[0].abs()
        }
        "floor" => {
            want(1)?;
            n[0].floor()
        }
        "round" => {
            want(1)?;
            n[0].round()
        }
        "sin" => {
            want(1)?;
            n[0].sin()
        }
        "cos" => {
            want(1)?;
            n[0].cos()
        }
        "sqrt" => {
            want(1)?;
            n[0].sqrt()
        }
        _ => unreachable!("checked against FUNCTIONS"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::parse_expr;

    fn ev(src: &str) -> Value {
        let e = parse_expr(src).unwrap();
        let m = Model::default();
        let env = Env::new(&m, 0.0);
        eval(&e, &env).unwrap_or_else(|d| panic!("{}", d.render("t", src)))
    }

    fn err(src: &str) -> Diag {
        let e = parse_expr(src).unwrap();
        let m = Model::default();
        let env = Env::new(&m, 0.0);
        eval(&e, &env).unwrap_err()
    }

    #[test]
    fn arithmetic_keeps_a_unit_if_either_side_had_one() {
        // `size * 1.28` has to stay pixels; `(i + 1) / 4` has to stay a plain
        // number, since it is a multiplier on an emitter's drive.
        assert!(matches!(ev("100px * 1.28"), Value::Num(v, Unit::Px) if (v - 128.0).abs() < 1e-4));
        assert!(matches!(ev("(1 + 1) / 4"), Value::Num(v, Unit::None) if v == 0.5));
    }

    #[test]
    fn the_theme_resolves_to_the_right_kind_of_colour() {
        // The distinction the whole toolkit is built on, so a document must
        // not flatten it.
        assert!(matches!(ev("theme.bg_panel"), Value::Albedo(_)));
        assert!(matches!(ev("theme.accent_input"), Value::Emission(_)));
    }

    #[test]
    fn scaling_an_emitter_turns_the_same_lamp_down() {
        let Value::Emission(full) = ev("theme.accent_input") else { panic!() };
        let Value::Emission(dim) = ev("theme.accent_input * 0.35") else { panic!() };
        assert!((dim.strength - full.strength * 0.35).abs() < 1e-5);
        // The hue is the lamp's, unchanged.
        assert_eq!(dim.chroma, full.chroma);
    }

    #[test]
    fn a_bare_name_survives_for_the_property_to_interpret() {
        assert!(matches!(ev("dome"), Value::Name(n) if &*n == "dome"));
        assert!(matches!(ev("bevel(2px)"), Value::Call(n, _) if &*n == "bevel"));
    }

    #[test]
    fn interpolation_reads_as_a_legend_would() {
        let Value::Str(s) = ev(r#""{5.0} ms and {0.5}""#) else { panic!() };
        assert_eq!(s.as_str(), "5 ms and 0.5");
    }

    #[test]
    fn an_unknown_theme_name_suggests_a_real_one() {
        let d = err("theme.bg_pannel");
        assert!(d.notes.iter().any(|n| n.contains("bg_panel")), "{:?}", d.notes);
    }

    #[test]
    fn a_missing_model_slot_names_the_slot_and_points_at_it() {
        let mut m = Model::default();
        m.set("attack", Value::num(0.1));
        let src = "model.attak";
        let e = parse_expr(src).unwrap();
        let env = Env::new(&m, 0.0);
        let d = eval(&e, &env).unwrap_err();
        assert!(d.message.contains("no model slot named `attak`"), "{}", d.message);
        assert!(d.notes.iter().any(|n| n.contains("attack")), "{:?}", d.notes);
    }

    #[test]
    fn the_clock_is_in_scope_everywhere() {
        let m = Model::default();
        let env = Env::new(&m, 2.0);
        let e = parse_expr("t * 3").unwrap();
        assert_eq!(eval(&e, &env).unwrap().as_num(), Some(6.0));
    }

    #[test]
    fn conditionals_choose_without_evaluating_the_other_side() {
        // The other arm would fail if it were evaluated, which is the point.
        assert_eq!(ev("if true { 1 } else { nope.field }").as_num(), Some(1.0));
        assert!(matches!(ev("false && nope.field"), Value::Bool(false)));
    }

    #[test]
    fn a_shadowed_binding_wins() {
        let m = Model::default();
        let mut env = Env::new(&m, 0.0);
        env.push("x", Value::num(1.0));
        env.push("x", Value::num(2.0));
        let e = parse_expr("x").unwrap();
        assert_eq!(eval(&e, &env).unwrap().as_num(), Some(2.0));
        let mark = env.mark();
        env.push("x", Value::num(3.0));
        env.truncate(mark);
        assert_eq!(eval(&e, &env).unwrap().as_num(), Some(2.0));
    }
}
