//! Source text to [`ast::Document`](crate::ast::Document), over bcts.
//!
//! # The shape
//!
//! A document is a sequence of **members**, and a brace holds members. Four
//! kinds, told apart by what follows the first token:
//!
//! ```text
//! name = value     a property
//! name { … }       a child element
//! name             a flag
//! let / for / if   a binding, a repeat, a branch
//! ```
//!
//! Members are separated by a newline, a `;` or a `,` — the same three at
//! every level, inside every kind of brace. Every member starts with a name:
//! there is no positional member, so a `text`'s string is `content = "…"` like
//! any other property.
//!
//! # What bcts does and what is done here
//!
//! `bcts` lexes, matches braces and splits a line on its commas. It has no
//! opinion above that, so everything from a member's shape upward is here,
//! and the expression grammar — which is why this language is not KDL — is
//! unchanged from the hand-written parser it replaces. Lines are split here
//! too, by `lines`: bcts's `split::Lines` passes over a `;` with nothing
//! before it, which this language refuses.
//!
//! The brace matching recovers: an unclosed `{` still yields its subtree, a
//! stray `}` is dropped, and both are reported. Nothing above uses that yet:
//! a document that does not parse is refused whole. But the tree it hands
//! over is the one a half-typed document has.

use bcts as bct;
use bct::bracer::{self, Cursor, TreeToken};
use bct::input::Source;
use bct::lexer::{self, Sigil, TokenKind};
use bct::parser_util::{eat_number, TokenStream, TokenStreamExt};
use bct::split;
use salsa::Database as Db;

use crate::ast::{Blocks, Document, Element, Expr, ExprKind, Flow, Item, Over, Prop, Scene, Scheme, TypeExpr, TypeKind};
use crate::diag::{Diag, Span};
use crate::unit::Unit;

/// Parse a whole document.
pub fn parse(src: &str) -> Result<Document, Diag> {
    let db = bct::Database::default();
    let source = Source::new(&db, src.to_string());
    let lex = lexer::lex(&db, source);
    let brace = bracer::bracer(&db, lex);

    // A brace the author has not closed yet is the common case while typing,
    // and the tree is still usable -- but nothing above this reads a partial
    // document, so for now it is the error it has always been.
    if let Some((range, sigil)) = brace.errors(&db).first() {
        // The range is of tokens, and its first is the bracket at fault: the
        // open never closed, or the close with nothing open.
        let at = lex.tokens(&db)[range.start].span();
        return Err(unbalanced(Span::new(at.start, at.end), *sigil));
    }

    let members = members_of(&db, source, brace.iter(&db))?;
    document(members)
}

/// Parse one expression, which is what a test wants and what a string's
/// `{hole}` is parsed as.
pub fn parse_expr(src: &str) -> Result<Expr, Diag> {
    let db = bct::Database::default();
    let source = Source::new(&db, src.to_string());
    let brace = bracer::bracer(&db, lexer::lex(&db, source));
    let span = Span::new(0, src.len());
    let mut s = Stream::new(&db, brace.iter(&db), source, span);
    let e = expr(&mut s)?;
    s.expect_end("an expression")?;
    Ok(e)
}

/// Parse one type, as a component's `props` block writes one.
pub fn parse_type(src: &str) -> Result<TypeExpr, Diag> {
    let db = bct::Database::default();
    let source = Source::new(&db, src.to_string());
    let brace = bracer::bracer(&db, lexer::lex(&db, source));
    let span = Span::new(0, src.len());
    let mut s = Stream::new(&db, brace.iter(&db), source, span);
    let t = type_expr(&mut s)?;
    s.expect_end("a type")?;
    Ok(t)
}

fn unbalanced(span: Span, sigil: Sigil) -> Diag {
    match sigil {
        Sigil::BraceOpen | Sigil::ParenOpen | Sigil::BracketOpen => {
            Diag::new(span, format!("this `{}` is never closed", sigil.as_str()))
        }
        _ => Diag::new(span, format!("a `{}` with nothing open", sigil.as_str())),
    }
}

// ---------------------------------------------------------------------------
// Members
// ---------------------------------------------------------------------------

/// One line of a brace, already told apart by its shape.
enum Member {
    Prop(Prop),
    Element(Element),
    /// `theme light { … }`: a block with a word between its name and its
    /// brace, which only the top level has, and only for a scheme.
    Qualified(String, Span, Element),
    Let(String, Expr),
    If { cond: Expr, then: Vec<Member>, otherwise: Vec<Member>, span: Span },
    For { index: Option<String>, binding: String, seq: Over, key: Option<Expr>, body: Vec<Member>, span: Span },
    Use(crate::ast::Use),
    /// `component name { … }` or `defs name { … }`, holding what a file
    /// holds.
    Local(crate::ast::LocalKind, String, Span, Vec<Member>),
    Children(Span),
    /// `open(int)`: an event, which only an `events` block declares.
    Event(crate::ast::EventDecl),
    /// `events { … }`, which only the top level has.
    Events(Vec<crate::ast::EventDecl>, Span),
}

/// Split a brace's tokens into members.
///
/// Lines first, then commas inside each line, so `gap = 8px; radius = 4px` and
/// `gap = 8px, radius = 4px` and the two on separate lines are the same three
/// members. A `;` or `,` with nothing before it separated nothing and is an
/// error with a span; a blank line separated nothing and is nobody's mistake.
fn members_of<'db>(db: &'db dyn Db, source: Source, toks: Cursor<'db>) -> Result<Vec<Member>, Diag> {
    let mut out = Vec::new();
    for line in lines(toks).map_err(|d| d.note("a separator goes between two members"))? {
        for group in split::split_commas(line, 1) {
            if group.tokens.is_empty() {
                continue;
            }
            out.push(member(db, source, group.tokens)?);
        }
    }
    Ok(out)
}

/// The lines of a level, which a newline or a `;` ends.
///
/// `split::Lines` without its leniency: a `;` with nothing before it on its
/// line separated nothing, and is refused. A blank line separated nothing
/// either, and is nobody's mistake.
fn lines<'db>(toks: Cursor<'db>) -> Result<Vec<Cursor<'db>>, Diag> {
    let mut out = Vec::new();
    let mut rest = toks;
    let mut start = rest.position();
    let mut push = |line: Cursor<'db>| if !line.is_empty() {
        out.push(line);
    };
    while let Some((index, broke)) = rest.next_index_after_break() {
        if let Some(at) = broke.filter(|&at| at > start) {
            push(rest.between(start, at));
            start = at;
        }
        if split::is_semicolon(&rest, index) {
            let line = rest.between(start, index);
            if line.is_empty() {
                let at = rest.raw(index).span();
                return Err(Diag::new(Span::new(at.start, at.end), "nothing before this `;`"));
            }
            push(line);
            start = rest.position();
        }
    }
    push(rest.between(start, rest.end()));
    Ok(out)
}

fn member<'db>(db: &'db dyn Db, source: Source, toks: Cursor<'db>) -> Result<Member, Diag> {
    let span = span_of(toks);
    let mut s = Stream::new(db, toks, source, span);

    let Some((name, name_span)) = s.name() else {
        return Err(Diag::new(s.here(), "every member starts with a name")
            .note("a property is `name = value`, an element is `name { … }`, a flag is a name"));
    };

    match name.as_str() {
        // An `else` begins no member. It continues the one the `if` began, so
        // it follows the closing brace on the same line -- a newline, a `;` or
        // a `,` before it ends the `if` and starts something new, and what
        // started was read as an element called `else` whose body was dropped.
        "else" => {
            return Err(Diag::new(name_span, "an `else` continues the `if` above it")
                .about("nothing opens here")
                .note("it follows the `}` on the same line: `} else {`"));
        }
        "let" => {
            let (binding, _) = s.name().ok_or_else(|| Diag::new(s.here(), "`let` needs a name"))?;
            s.want(Sigil::Equals, "`let` is `let name = value`")?;
            let value = expr(&mut s)?;
            s.expect_end("a `let`")?;
            return Ok(Member::Let(binding, value));
        }
        "for" => return for_member(&mut s, span),
        "use" => return use_member(&mut s, span),
        "component" | "defs" if s.peek_word().is_some() => {
            let kind = if name == "defs" { crate::ast::LocalKind::Defs } else { crate::ast::LocalKind::Component };
            let bad = || Diag::new(span, format!("`{name}` is `{name} name {{ … }}`, holding what a file holds"));
            let (word, _) = s.word().expect("peeked a word");
            let inner = s.branch(Sigil::BraceOpen).ok_or_else(bad)?;
            let body = members_of(db, source, inner)?;
            s.expect_end(&format!("`{name} {word} {{ … }}`"))?;
            return Ok(Member::Local(kind, word, span, body));
        }
        "children" if s.at_end() => return Ok(Member::Children(name_span)),
        // `in fresh = 0`: a word after `in` is a slot being marked, where
        // `in = 0` would be a property called `in`.
        "in" | "out" if s.peek_word().is_some() => {
            let flow = if name == "in" { Flow::In } else { Flow::Out };
            let bad = || Diag::new(span, format!("`{name}` marks a model slot: `{name} slot = value`"));
            let (slot, slot_span) = s.name().ok_or_else(bad)?;
            let ty = if s.eat(Sigil::Colon) { Some(type_expr(&mut s)?) } else { None };
            s.want(Sigil::Equals, &format!("`{name} {slot}` is followed by its initial value: `{name} {slot} = …`"))?;
            let value = expr(&mut s)?;
            s.expect_end(&format!("`{name} {slot} = …`"))?;
            return Ok(Member::Prop(Prop { name: slot, value, name_span: slot_span, flow: Some((flow, name_span)), ty }));
        }
        "if" => return if_member(&mut s, span),
        _ => {}
    }

    // `open(int)`: an event, declared with the types of what it carries.
    if let Some(inner) = s.glued_branch(Sigil::ParenOpen) {
        let mut args = Vec::new();
        for line in lines(inner)? {
            for group in split::split_commas(line, 1) {
                if group.tokens.is_empty() {
                    continue;
                }
                let mut sub = Stream::new(db, group.tokens, source, span_of(group.tokens));
                args.push(type_expr(&mut sub)?);
                sub.expect_end("an event's argument's type")?;
            }
        }
        s.expect_end(&format!("`{name}(…)`"))?;
        return Ok(Member::Event(crate::ast::EventDecl { name, args, span: name_span }));
    }

    // `name: type = value`, which a model slot or a prop may say.
    let ty = if s.eat(Sigil::Colon) {
        let ty = type_expr(&mut s)?;
        if !s.at(Sigil::Equals) {
            return Err(Diag::new(s.here(), format!("`{name}: …` is followed by its value: `{name}: type = value`")));
        }
        Some(ty)
    } else {
        None
    };

    // `name = value`
    if s.eat(Sigil::Equals) {
        let value = expr(&mut s)?;
        // A record or a child block may follow on the same line, but nothing
        // else: `gap = 8px radius = 4px` is two members run together.
        s.expect_end(&format!("`{name} = …`")).map_err(|d| {
            d.note("a newline, a `;` or a `,` separates one member from the next")
        })?;
        return Ok(Member::Prop(Prop { name, value, name_span, flow: None, ty }));
    }

    // `name word { … }`
    if s.peek_word().is_some() && matches!(s.peek_next(), Some(TreeToken::Branch { sigil: Sigil::BraceOpen, .. })) {
        let (word, word_span) = s.word().expect("peeked a word");
        let inner = s.branch(Sigil::BraceOpen).expect("peeked a brace");
        let body = members_of(db, source, inner)?;
        s.expect_end(&format!("`{name} {word} {{ … }}`"))?;
        return Ok(Member::Qualified(word, word_span, element(name, span, body)?));
    }

    // `name { … }`
    if let Some(inner) = s.branch(Sigil::BraceOpen) {
        let body = members_of(db, source, inner)?;
        s.expect_end(&format!("`{name} {{ … }}`"))?;
        if name == "events" {
            let mut decls = Vec::new();
            for m in body {
                match m {
                    Member::Event(d) => decls.push(d),
                    _ => return Err(Diag::new(span, "an `events` block declares events, each a name and what it carries")
                        .note("`events { undo(); open(int) }`")),
                }
            }
            return Ok(Member::Events(decls, span));
        }
        return Ok(Member::Element(element(name, span, body)?));
    }

    // `name`
    if s.at_end() {
        let value = Expr::new(ExprKind::Bool(true), name_span);
        return Ok(Member::Prop(Prop { name, value, name_span, flow: None, ty: None }));
    }

    Err(Diag::new(s.here(), format!("`{name}` is not a property, an element or a flag"))
        .note("a property is `name = value`, an element is `name { … }`, a flag is a name alone"))
}

/// A type: one or more alternatives, `T | U`.
fn type_expr(s: &mut Stream<'_>) -> Result<TypeExpr, Diag> {
    let mut all = vec![type_atom(s)?];
    while s.eat(Sigil::Pipe) {
        all.push(type_atom(s)?);
    }
    Ok(match all.len() {
        1 => all.pop().expect("one"),
        _ => {
            let span = all[0].span.to(all[all.len() - 1].span);
            TypeExpr { kind: TypeKind::Either(all), span }
        }
    })
}

/// `number(lo..hi)`, from the parentheses after the number's type: where
/// a number of it is usefully moved, each end a number with no unit or with
/// the type's.
fn spanned<'a>(s: &Stream<'a>, of: TypeExpr, inner: Cursor<'a>) -> Result<TypeExpr, Diag> {
    let span = span_of(inner);
    let bad = || {
        Diag::new(span, "a number's span is two numbers, the lower first: `number(0..2)`, `px(0..48)`")
    };
    let mut sub = Stream::new(s.db, inner, s.source, span);
    let end = |e: Expr| -> Option<f32> {
        match e.kind {
            ExprKind::Int(n) => Some(n as f32),
            ExprKind::Num(v, _) => Some(v),
            ExprKind::Unary("-", x) => match x.kind {
                ExprKind::Int(n) => Some(-(n as f32)),
                ExprKind::Num(v, _) => Some(-v),
                _ => None,
            },
            _ => None,
        }
    };
    let lo = end(binary(&mut sub, 0)?).ok_or_else(bad)?;
    if !sub.eat(Sigil::DotDot) {
        return Err(bad());
    }
    let hi = end(binary(&mut sub, 0)?).ok_or_else(bad)?;
    sub.expect_end("a number's span")?;
    if lo >= hi {
        return Err(bad());
    }
    let whole = of.span.to(span);
    Ok(TypeExpr { kind: TypeKind::Spanned(Box::new(of), lo, hi), span: whole })
}

/// One alternative of a type: a name, a variable, a tagged value's
/// `name(T, …)`, a string, `[T]`, `(T, U, …)` or `{ name: T, … }`.
fn type_atom(s: &mut Stream<'_>) -> Result<TypeExpr, Diag> {
    let span = s.here();
    let groups = |inner| -> Result<Vec<Cursor<'_>>, Diag> {
        Ok(lines(inner)?
            .into_iter()
            .flat_map(|line| split::split_commas(line, 1))
            .map(|g| g.tokens)
            .filter(|t| !t.is_empty())
            .collect())
    };
    if let Some((name, span)) = s.name() {
        if name.starts_with(|c: char| c.is_ascii_uppercase()) {
            return Ok(TypeExpr { kind: TypeKind::Var(name), span });
        }
        if name == "sp" {
            return Err(Diag::new(span, "`sp` is not a type")
                .note("a number in `sp` is a length in pixels, `7sp` being `7px * text_scale`")
                .help("declare it `px`, which `7sp` is"));
        }
        if let Some(inner) = s.glued_branch(Sigil::ParenOpen) {
            if name == "number" || name == "int" || crate::unit::Unit::from_suffix(&name).is_some() {
                let of = TypeExpr { kind: TypeKind::Name(name), span };
                return spanned(s, of, inner);
            }
            let mut args = Vec::new();
            for toks in groups(inner)? {
                let aspan = span_of(toks);
                let mut sub = Stream::new(s.db, toks, s.source, aspan);
                args.push(type_expr(&mut sub)?);
                sub.expect_end("an argument's type")?;
            }
            return Ok(TypeExpr { kind: TypeKind::Call(name, args), span });
        }
        return Ok(TypeExpr { kind: TypeKind::Name(name), span });
    }
    if let Some((raw, span)) = s.string() {
        return match string(&raw, span)?.kind {
            ExprKind::Str { parts, holes } if holes.is_empty() => Ok(TypeExpr { kind: TypeKind::Lit(parts.concat()), span }),
            _ => Err(Diag::new(span, "a string in a type is one text, with nothing interpolated")),
        };
    }
    if let Some(inner) = s.branch(Sigil::BracketOpen) {
        let mut one = groups(inner)?;
        if one.len() != 1 {
            return Err(Diag::new(span, "a list type is `[T]`, the type of every element"));
        }
        let toks = one.pop().expect("one");
        let mut sub = Stream::new(s.db, toks, s.source, span);
        let each = type_expr(&mut sub)?;
        sub.expect_end("a list's element type")?;
        return Ok(TypeExpr { kind: TypeKind::List(Box::new(each)), span });
    }
    if let Some(inner) = s.branch(Sigil::ParenOpen) {
        let mut each = Vec::new();
        for toks in groups(inner)? {
            let mut sub = Stream::new(s.db, toks, s.source, span_of(toks));
            each.push(type_expr(&mut sub)?);
            sub.expect_end("a tuple's element type")?;
        }
        if each.len() < 2 {
            return Err(Diag::new(span, "a tuple type is `(T, U, …)`, two types or more"));
        }
        return Ok(TypeExpr { kind: TypeKind::Tuple(each), span });
    }
    if let Some(inner) = s.branch(Sigil::BraceOpen) {
        let mut fields = Vec::new();
        for toks in groups(inner)? {
            let fspan = span_of(toks);
            let mut sub = Stream::new(s.db, toks, s.source, fspan);
            let bad = || Diag::new(fspan, "a record type's fields are `name: type`");
            let (name, nspan) = sub.name().ok_or_else(bad)?;
            if !sub.eat(Sigil::Colon) {
                return Err(bad());
            }
            if fields.iter().any(|(k, _): &(String, TypeExpr)| *k == name) {
                return Err(twice(&name, nspan));
            }
            fields.push((name, type_expr(&mut sub)?));
            sub.expect_end("a field's type")?;
        }
        return Ok(TypeExpr { kind: TypeKind::Record(fields), span });
    }
    Err(Diag::new(span, "a type is a name, a string, `[T]`, `(T, U)`, `{ name: T }` or `name(T)`")
        .note("`str`, `bool`, `colour`, `finish`, `range`, `number`, `int`, `word`, a unit such as `px`, a word such as `center`, or a variable such as `T`"))
}

fn for_member(s: &mut Stream<'_>, span: Span) -> Result<Member, Diag> {
    let bad = || {
        Diag::new(span, "`for` is `for x in xs { … }`, or `for (i, x) in xs { … }`")
            .note("`for x in xs key x.id { … }` names each repetition by its key rather than its place")
    };
    // `for (i, x) in …` binds an index as well.
    let (index, binding) = match s.branch(Sigil::ParenOpen) {
        Some(inner) => {
            let parts = split::split_commas(inner, 1);
            if parts.len() != 2 {
                return Err(bad());
            }
            let mut names = parts.into_iter().map(|g| {
                let sp = span_of(g.tokens);
                let mut sub = Stream::new(s.db, g.tokens, s.source, sp);
                sub.name().map(|(n, _)| n)
            });
            let i = names.next().flatten().ok_or_else(bad)?;
            let x = names.next().flatten().ok_or_else(bad)?;
            (Some(i), x)
        }
        None => (None, s.name().ok_or_else(bad)?.0),
    };
    if !s.eat_word("in") {
        return Err(bad());
    }
    // `..` is a loop's own: it counts here and nowhere else.
    let first = binary(s, 0)?;
    let seq = match s.eat(Sigil::DotDot) {
        true => Over::Count(first, binary(s, 0)?),
        false => Over::Each(first),
    };
    let key = match s.eat_word("key") {
        true => Some(expr(s)?),
        false => None,
    };
    let inner = s.branch(Sigil::BraceOpen).ok_or_else(bad)?;
    let body = members_of(s.db, s.source, inner)?;
    s.expect_end("a `for`")?;
    Ok(Member::For { index, binding, seq, key, body, span })
}

fn use_member(s: &mut Stream<'_>, span: Span) -> Result<Member, Diag> {
    let bad = || {
        Diag::new(span, "`use` is `use library/module as name` or `use \"path.fui\" as name`")
            .note("a library module is named from the library, as `uilib/knob`; a file is relative to this one")
            .note("the name is the element it is used as")
    };
    let target = match s.name() {
        Some((library, library_span)) => {
            let mut module = Vec::new();
            let mut module_span: Option<Span> = None;
            while s.eat(Sigil::SlashForward) {
                let (part, at) = s.name().ok_or_else(bad)?;
                module.push(part);
                module_span = Some(module_span.map_or(at, |m| Span::new(m.start, at.end)));
            }
            let Some(module_span) = module_span else {
                return Err(Diag::new(library_span, format!("`{library}` is a library, and the module in it is missing"))
                    .note(format!("as `use {library}/knob as lib_knob`")));
            };
            crate::ast::UseTarget::Library { library, library_span, module: module.join("/"), module_span }
        }
        None => {
            let path = expr(s).map_err(|_| bad())?;
            let ExprKind::Str { parts, holes } = path.kind else { return Err(bad()) };
            if !holes.is_empty() {
                return Err(Diag::new(path.span, "a `use` path is written out, with nothing spliced in"));
            }
            crate::ast::UseTarget::File(parts.concat())
        }
    };
    if !s.eat_word("as") {
        return Err(bad());
    }
    let (alias, _) = s.name().ok_or_else(bad)?;
    s.expect_end("a `use`")?;
    Ok(Member::Use(crate::ast::Use { target, alias, span }))
}

fn if_member(s: &mut Stream<'_>, span: Span) -> Result<Member, Diag> {
    let bad = || Diag::new(span, "`if` is `if condition { … }`, with an optional `else`");
    let cond = expr(s)?;
    let then = members_of(s.db, s.source, s.branch(Sigil::BraceOpen).ok_or_else(bad)?)?;
    let mut otherwise = Vec::new();
    if s.eat_word("else") {
        // `else if` is an `else` holding one `if`, which is how the tree says
        // a chain without a shape of its own.
        if s.at_word("if") {
            let span = s.here();
            s.name();
            otherwise.push(if_member(s, span)?);
        } else {
            otherwise = members_of(s.db, s.source, s.branch(Sigil::BraceOpen).ok_or_else(bad)?)?;
        }
    }
    s.expect_end("an `if`")?;
    Ok(Member::If { cond, then, otherwise, span })
}

/// An element's members, sorted into properties and children.
fn element(name: String, span: Span, body: Vec<Member>) -> Result<Element, Diag> {
    let mut props = Vec::new();
    let mut items = Vec::new();
    for m in body {
        match m {
            Member::Prop(Prop { flow: Some((flow, at)), .. }) if name != "model" => {
                let word = if flow == Flow::In { "in" } else { "out" };
                return Err(Diag::new(at, format!("`{word}` marks a component's model slot, and this is in `{name}`"))
                    .note("it is written inside `model { … }`: `in fresh = 0`, `out solved = false`"));
            }
            Member::Prop(Prop { ty: Some(ty), .. }) if name != "model" && name != "props" => {
                return Err(Diag::new(ty.span, format!("a type is written on a model slot or a prop, and this is in `{name}`")));
            }
            Member::Prop(p) => props.push(p),
            other => items.push(item(other)?),
        }
    }
    Ok(Element { name, props, body: items, span })
}

fn item(m: Member) -> Result<Item, Diag> {
    Ok(match m {
        Member::Element(e) => Item::Element(e),
        Member::Let(n, e) => Item::Let(n, e),
        Member::If { cond, then, otherwise, .. } => Item::If {
            cond,
            then: items(then)?,
            otherwise: items(otherwise)?,
        },
        Member::For { index, binding, seq, key, body, span } => Item::For {
            index,
            binding,
            seq,
            key,
            body: items(body)?,
            span,
        },
        Member::Children(span) => Item::Children(span),
        Member::Qualified(word, span, e) => {
            return Err(Diag::new(span, format!("`{} {word}` is a block for a scheme, and goes at the top level", e.name))
                .note("an element is `name { … }`, with nothing between the name and the brace"));
        }
        Member::Prop(p) => {
            return Err(Diag::new(p.name_span, format!("`{}` is a property here", p.name)));
        }
        Member::Use(u) => {
            return Err(Diag::new(u.span, "a `use` goes at the top level").note(TOP));
        }
        Member::Local(kind, _, span, _) => {
            return Err(Diag::new(span, format!("a `{}` goes at the top level", kind.word())).note(TOP));
        }
        Member::Events(_, span) => {
            return Err(Diag::new(span, "an `events` block goes at the top level").note(TOP));
        }
        Member::Event(d) => {
            return Err(Diag::new(d.span, format!("`{}(…)` declares an event, which goes in `events {{ … }}`", d.name))
                .note("a control says one: `says = undo()`"));
        }
    })
}

fn items(members: Vec<Member>) -> Result<Vec<Item>, Diag> {
    members.into_iter().map(item).collect()
}

// ---------------------------------------------------------------------------
// The four top-level blocks, and the scene
// ---------------------------------------------------------------------------

fn document(members: Vec<Member>) -> Result<Document, Diag> {
    const BLOCKS: &str = TOP;
    let mut doc = Document {
        shared: Blocks::default(),
        schemes: Default::default(),
        materials: Vec::new(),
        model: Vec::new(),
        props: Vec::new(),
        events: Vec::new(),
        uses: Vec::new(),
        locals: Vec::new(),
        lets: Vec::new(),
        scene: None,
    };

    for m in members {
        match m {
            Member::Let(name, value) => doc.lets.push((name, value)),
            Member::Use(u) => doc.uses.push(u),
            // Appended, as every block is; one declared twice is the
            // checker's to say.
            Member::Events(decls, _) => doc.events.extend(decls),
            Member::Event(d) => {
                return Err(Diag::new(d.span, format!("`{}(…)` declares an event, which goes in `events {{ … }}`", d.name))
                    .note(BLOCKS));
            }
            Member::Local(kind, name, span, body) => {
                let inner = document(body)?;
                doc.locals.push(crate::ast::Local { kind, name, doc: inner, span });
            }
            Member::Children(span) => {
                return Err(Diag::new(span, "`children` goes inside the scene").note(BLOCKS));
            }
            Member::Qualified(word, span, e) => {
                let Some(scheme) = Scheme::from_name(&word) else {
                    return Err(Diag::new(span, format!("`{word}` is not a scheme"))
                        .did_you_mean(&word, Scheme::ALL.map(Scheme::name))
                        .note(format!("`{} light {{ … }}` is a block for the light scheme, and `{} dark {{ … }}` the dark", e.name, e.name)));
                };
                if !SCHEMED.contains(&e.name.as_str()) {
                    return Err(Diag::new(e.span, format!("`{}` is the same in every scheme", e.name))
                        .note("only `lighting`, `palette` and `theme` may be given for one scheme"));
                }
                schemed(&mut doc.schemes[scheme.index()], e)?;
            }
            Member::Element(e) if SCHEMED.contains(&e.name.as_str()) => schemed(&mut doc.shared, e)?,
            Member::Element(e) => match e.name.as_str() {
                // Appended, not assigned: a second block of any kind adds to
                // the first, and a name written twice takes the last. `model`,
                // `materials` and `palette` already did, and a `lighting` that
                // replaced instead threw away every field of the block above
                // it without a word.
                "model" => {
                    for p in block_props(e)? {
                        not_enabled(&p, "model slot")?;
                        let flow = p.flow.map(|(f, _)| f).unwrap_or(Flow::Both);
                        let ty = typed(&p)?;
                        doc.model.push((p.name, p.value, p.name_span, flow, ty));
                    }
                }
                "props" => {
                    for p in block_props(e)? {
                        not_enabled(&p, "prop")?;
                        let ty = typed(&p)?;
                        doc.props.push((p.name, p.value, p.name_span, ty));
                    }
                }
                "materials" => {
                    // Each entry is `name = { … }`: a named value, written the
                    // way a palette entry is, because that is what it is.
                    for p in block_props(e)? {
                        let (span, record) = (p.name_span, p.value.span);
                        let ExprKind::Record(fields) = p.value.kind else {
                            return Err(Diag::new(
                                p.value.span,
                                format!("`{}` is a material, which is a record", p.name),
                            )
                            .note("`machined = { roughness = 0.35, metallic = 1.0 }`"));
                        };
                        let props = fields
                            .into_iter()
                            .map(|(name, value)| Prop { name, value, name_span: span, flow: None, ty: None })
                            .collect();
                        doc.materials.push((p.name, props, span, record));
                    }
                }
                "scene" => {
                    if doc.scene.is_some() {
                        return Err(Diag::new(e.span, "a document has one `scene`"));
                    }
                    doc.scene = Some(Scene { props: e.props, body: e.body, span: e.span });
                }
                other => {
                    return Err(Diag::new(e.span, format!("`{other}` is not a top-level block"))
                        .did_you_mean(
                            other,
                            ["lighting", "materials", "palette", "theme", "model", "props", "events", "scene"],
                        )
                        .note(BLOCKS));
                }
            },
            Member::Prop(p) => {
                return Err(Diag::new(
                    p.name_span,
                    format!("`{}` is at the top level, where only a block goes", p.name),
                )
                .note(BLOCKS));
            }
            Member::If { span, .. } | Member::For { span, .. } => {
                return Err(Diag::new(span, "a `for` or an `if` goes inside the scene")
                    .note(BLOCKS));
            }
        }
    }
    Ok(doc)
}

/// The blocks that may be given for one scheme.
const SCHEMED: [&str; 3] = ["lighting", "palette", "theme"];

/// One of `SCHEMED`, added to the blocks it belongs in.
///
/// Appended, not assigned: a second block of any kind adds to the first, and
/// a name written twice takes the last.
fn schemed(blocks: &mut Blocks, e: Element) -> Result<(), Diag> {
    let name = e.name.clone();
    let props = block_props(e)?;
    match name.as_str() {
        "lighting" => blocks.lighting.extend(props),
        "theme" => blocks.theme.extend(props),
        "palette" => blocks.palette.extend(props.into_iter().map(|p| (p.name, p.value))),
        other => unreachable!("`{other}` is not in `SCHEMED`"),
    }
    Ok(())
}

/// What may appear at the top level, for a complaint's `available:`.
const TOP: &str = "available: use component defs lighting materials palette theme model props events let scene";

/// A block whose members are all properties: `lighting`, `model`, `props`,
/// `palette`, `materials`.
/// The type a model slot or a prop says, which each must: a default is not
/// a declaration, since `gain = 0` and `tab = 0` are the same text and mean
/// a level and an index.
fn typed(p: &Prop) -> Result<TypeExpr, Diag> {
    p.ty.clone().ok_or_else(|| crate::check::untyped(&p.name, p.name_span, &p.value))
}

fn block_props(e: Element) -> Result<Vec<Prop>, Diag> {
    if let Some(item) = e.body.first() {
        let span = match item {
            Item::Element(c) => c.span,
            Item::For { .. } | Item::If { .. } | Item::Let(..) | Item::Children(_) => e.span,
        };
        return Err(Diag::new(span, format!("`{}` holds named values, not elements", e.name))
            .note(format!("each one is `name = value`, as in `{} {{ x = 1 }}`", e.name)));
    }
    Ok(e.props)
}

// ---------------------------------------------------------------------------
// Expressions
// ---------------------------------------------------------------------------

fn expr(s: &mut Stream<'_>) -> Result<Expr, Diag> {
    let e = binary(s, 0)?;
    if s.at(Sigil::DotDot) {
        return Err(Diag::new(s.here(), "`..` counts in a `for`, as `for i in 0 .. n`")
            .note("a range as a value is a record, `{ lo = 0, hi = 1 }`"));
    }
    Ok(e)
}

/// Precedence climbing. Lowest binds loosest.
fn binary(s: &mut Stream<'_>, level: usize) -> Result<Expr, Diag> {
    const LEVELS: &[&[Op]] = &[
        &[Op::Word("or")],
        &[Op::Word("and")],
        &[
            Op::Sigil(Sigil::EqualsEquals, "=="),
            Op::Sigil(Sigil::ExclamationEquals, "!="),
            Op::Sigil(Sigil::Less, "<"),
            Op::Sigil(Sigil::LessEquals, "<="),
            Op::Sigil(Sigil::Greater, ">"),
            Op::Sigil(Sigil::GreaterEquals, ">="),
        ],
        &[Op::Sigil(Sigil::Plus, "+"), Op::Sigil(Sigil::Minus, "-")],
        &[Op::Sigil(Sigil::Star, "*"), Op::Sigil(Sigil::SlashForward, "/")],
    ];
    if level >= LEVELS.len() {
        return unary(s);
    }
    let start = s.here();
    let mut lhs = binary(s, level + 1)?;
    while let Some(op) = LEVELS[level].iter().find(|op| s.at_op(**op)) {
        let op = *op;
        s.take_op(op);
        let rhs = binary(s, level + 1)?;
        let span = s.since(start);
        lhs = Expr::new(ExprKind::Binary(op.text(), Box::new(lhs), Box::new(rhs)), span);
    }
    Ok(lhs)
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Sigil(Sigil, &'static str),
    Word(&'static str),
}

impl Op {
    fn text(self) -> &'static str {
        match self {
            Op::Sigil(_, t) => t,
            Op::Word(t) => t,
        }
    }
}

fn unary(s: &mut Stream<'_>) -> Result<Expr, Diag> {
    let start = s.here();
    if s.at_word("not") {
        s.name();
        let e = unary(s)?;
        return Ok(Expr::new(ExprKind::Unary("not", Box::new(e)), s.since(start)));
    }
    // A `-` that is not part of a number literal negates what follows.
    if s.at(Sigil::Minus) && !s.at_number() {
        s.eat(Sigil::Minus);
        let e = unary(s)?;
        return Ok(Expr::new(ExprKind::Unary("-", Box::new(e)), s.since(start)));
    }
    postfix(s)
}

fn postfix(s: &mut Stream<'_>) -> Result<Expr, Diag> {
    let start = s.here();
    let mut e = primary(s)?;
    loop {
        // `a.b`, but not the `.` of a number the lexer already took.
        if s.at(Sigil::Dot) {
            s.eat(Sigil::Dot);
            let (name, _) = s
                .name()
                .ok_or_else(|| Diag::new(s.here(), "a `.` is followed by a field name"))?;
            e = Expr::new(ExprKind::Field(Box::new(e), name), s.since(start));
            continue;
        }
        if let Some(inner) = s.glued_branch(Sigil::BracketOpen) {
            let span = span_of(inner);
            let mut sub = Stream::new(s.db, inner, s.source, span);
            let idx = expr(&mut sub)?;
            sub.expect_end("an index")?;
            e = Expr::new(ExprKind::Index(Box::new(e), Box::new(idx)), s.since(start));
            continue;
        }
        break;
    }
    Ok(e)
}

fn primary(s: &mut Stream<'_>) -> Result<Expr, Diag> {
    let span = s.here();

    // `#rrggbb`, which is a `#` written against its digits.
    if s.at(Sigil::Hash) {
        let glued = s.glued_right();
        s.eat(Sigil::Hash);
        let Some((word, wspan)) = s.word() else {
            return Err(Diag::new(span, "a `#` starts a colour, as `#3f3f3f`"));
        };
        if !glued {
            return Err(Diag::new(span.to(wspan), "a colour is written `#3f3f3f`, with no space"));
        }
        let hex = u32::from_str_radix(&word, 16)
            .map_err(|_| Diag::new(span.to(wspan), format!("`#{word}` is not a colour")))?;
        if word.len() != 6 {
            return Err(Diag::new(span.to(wspan), "a colour is six hex digits, as `#3f3f3f`"));
        }
        return Ok(Expr::new(ExprKind::Hex(hex), span.to(wspan)));
    }

    // A number, with the unit it was written with.
    if s.at_number()
        && let Some(n) = s.number()?
    {
        return Ok(n);
    }

    // A string, with its `{…}` holes parsed as expressions.
    if let Some((raw, span)) = s.string() {
        return string(&raw, span);
    }

    // `( … )`, `[ … ]`, `{ … }`.
    // Each group's span is its token's, which covers both of its brackets
    // whether or not anything is between them.
    if let Some(inner) = s.branch(Sigil::ParenOpen) {
        let parts = split::split_commas(inner, 1);
        let mut out = Vec::new();
        for g in parts {
            if g.tokens.is_empty() {
                continue;
            }
            let gspan = span_of(g.tokens);
            let mut sub = Stream::new(s.db, g.tokens, s.source, gspan);
            out.push(expr(&mut sub)?);
            sub.expect_end("a value")?;
        }
        // A one-element parenthesis is a grouping; more is a tuple, as many
        // as are written, each in its place.
        return Ok(match out.len() {
            1 => out.pop().expect("checked by the caller"),
            _ => Expr::new(ExprKind::Tuple(out), span),
        });
    }
    if let Some(inner) = s.branch(Sigil::BracketOpen) {
        let mut out = Vec::new();
        for g in values_of(s.db, s.source, inner)? {
            out.push(g);
        }
        return Ok(Expr::new(ExprKind::List(out), span));
    }
    if let Some(inner) = s.branch(Sigil::BraceOpen) {
        let mut fields = Vec::new();
        for m in members_of(s.db, s.source, inner)? {
            match m {
                Member::Prop(Prop { ty: Some(ty), .. }) => {
                    return Err(Diag::new(ty.span, "a type is written on a model slot or a prop, and this is a record's field"));
                }
                Member::Prop(p) if fields.iter().any(|(k, _)| *k == p.name) => return Err(twice(&p.name, p.name_span)),
                Member::Prop(p) => fields.push((p.name, p.value)),
                Member::Element(e) | Member::Qualified(_, _, e) => {
                    return Err(Diag::new(e.span, format!("`{}` is a field here", e.name))
                        .note("a record's members are `name = value`"));
                }
                Member::Let(_, v) => {
                    return Err(Diag::new(v.span, "a record holds named values"));
                }
                Member::If { span, .. }
                | Member::For { span, .. }
                | Member::Children(span)
                | Member::Local(_, _, span, _)
                | Member::Events(_, span)
                | Member::Event(crate::ast::EventDecl { span, .. })
                | Member::Use(crate::ast::Use { span, .. }) => {
                    return Err(Diag::new(span, "a record holds named values"));
                }
            }
        }
        return Ok(Expr::new(ExprKind::Record(fields), span));
    }

    // `if c { a } else { b }` in a value position.
    if s.at_word("if") {
        s.name();
        let cond = expr(s)?;
        let then = s
            .branch(Sigil::BraceOpen)
            .ok_or_else(|| Diag::new(span, "`if` in a value takes `{ … }`"))?;
        let then = one_value(s.db, s.source, then)?;
        if !s.eat_word("else") {
            return Err(Diag::new(span, "`if` in a value needs an `else`")
                .note("a value has to be something whichever way the test goes"));
        }
        let other = s
            .branch(Sigil::BraceOpen)
            .ok_or_else(|| Diag::new(span, "`else` in a value takes `{ … }`"))?;
        let other_span = span_of(other);
        let other = one_value(s.db, s.source, other)?;
        let whole = span.to(other_span);
        return Ok(Expr::new(
            ExprKind::Cond(Box::new(cond), Box::new(then), Box::new(other)),
            whole,
        ));
    }

    // A name, a call, or a bare word the receiving property interprets.
    if let Some((name, nspan)) = s.name() {
        let group = s.here();
        if let Some(inner) = s.glued_branch(Sigil::ParenOpen) {
            let args = values_of(s.db, s.source, inner)?;
            return Ok(Expr::new(ExprKind::Call(name.into(), args), nspan.to(group)));
        }
        return Ok(match name.as_str() {
            "true" => Expr::new(ExprKind::Bool(true), nspan),
            "false" => Expr::new(ExprKind::Bool(false), nspan),
            _ => Expr::new(ExprKind::Name(name.into()), nspan),
        });
    }

    Err(Diag::new(span, "expected a value"))
}

/// A record, or a record type, naming a field twice: which one a field read
/// meant is nobody's guess, and the record is no value of its own type.
fn twice(name: &str, span: Span) -> Diag {
    Diag::new(span, format!("`{name}` is named twice in this record")).about("a second field of this name")
}

/// The comma- or line-separated values inside a bracket or a call.
fn values_of<'db>(db: &'db dyn Db, source: Source, toks: Cursor<'db>) -> Result<Vec<Expr>, Diag> {
    let mut out = Vec::new();
    for line in lines(toks)? {
        for g in split::split_commas(line, 1) {
            if g.tokens.is_empty() {
                continue;
            }
            let span = span_of(g.tokens);
            let mut sub = Stream::new(db, g.tokens, source, span);
            out.push(expr(&mut sub)?);
            sub.expect_end("a value")?;
        }
    }
    Ok(out)
}

fn one_value<'db>(db: &'db dyn Db, source: Source, toks: Cursor<'db>) -> Result<Expr, Diag> {
    let span = span_of(toks);
    let mut vs = values_of(db, source, toks)?;
    match vs.len() {
        1 => Ok(vs.pop().expect("checked by the caller")),
        _ => Err(Diag::new(span, "this holds one value")),
    }
}

/// A string literal, with `{expr}` holes parsed as expressions.
///
/// The hole's text is parsed on its own, which is why its spans are its own:
/// bcts scans a string out as one token, so what is inside it was never lexed.
fn string(raw: &str, span: Span) -> Result<Expr, Diag> {
    let body = raw.strip_prefix('"').unwrap_or(raw);
    let body = body.strip_suffix('"').unwrap_or(body);

    // Where `body` starts in the file, so a hole's spans can be put back
    // where the author wrote them. `parse_expr` reads the hole on its own and
    // measures from zero, and a diagnostic about `{model.pge}` pointing at
    // byte 8 of the file is worse than one with no span at all.
    let open = span.start + (raw.len() - body.len()).min(1);

    let mut parts = vec![String::new()];
    let mut holes = Vec::new();
    let mut at = open;
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        at += c.len_utf8();
        match c {
            '\\' => match chars.next() {
                // A character by its code point, `\u{301}`, for the ones that
                // cannot be read when they are written: combining marks,
                // joiners, variation selectors.
                Some('u') => {
                    at += 1;
                    let start = at - 2;
                    if chars.next() != Some('{') {
                        return Err(Diag::new(Span::new(start, at), "`\\u` is followed by a code point in braces: `\\u{301}`"));
                    }
                    at += 1;
                    let mut hex = String::new();
                    loop {
                        match chars.next() {
                            Some('}') => break,
                            Some(c) => {
                                at += c.len_utf8();
                                hex.push(c);
                            }
                            None => return Err(Diag::new(Span::new(start, at), "`\\u{` is not closed")),
                        }
                    }
                    at += 1;
                    let here = Span::new(start, at);
                    let c = u32::from_str_radix(&hex, 16)
                        .ok()
                        .filter(|_| (1..=6).contains(&hex.len()))
                        .and_then(char::from_u32)
                        .ok_or_else(|| Diag::new(here, format!("`{hex}` is not a code point")).note("one to six hex digits, naming a character: `\\u{1F600}`"))?;
                    parts.last_mut().expect("checked by the caller").push(c);
                }
                Some(escaped) => {
                    at += escaped.len_utf8();
                    parts.last_mut().expect("checked by the caller").push(match escaped {
                        'n' => '\n',
                        't' => '\t',
                        other => other,
                    });
                }
                None => return Err(Diag::new(span, "a string ends with a `\\`")),
            },
            '{' => {
                let start = at;
                let mut depth = 1usize;
                let mut inner = String::new();
                for c in chars.by_ref() {
                    at += c.len_utf8();
                    match c {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                            if depth == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    inner.push(c);
                }
                // A hole runs to the string's end without its `}`, or a
                // string was written in it, whose `"` ended this one: the
                // tokenizer has ended the string before anything here sees it.
                if depth != 0 {
                    return Err(Diag::new(span, "an interpolation is not closed")
                        .about("the string ends inside `{…}`")
                        .note("a `\"` ends a string even inside `{…}`, so no string can be written in an interpolation")
                        .help("close it with `}`; for text in it, bind the text with `let`, `let shown = if on { \"on\" } else { \"off\" }`, and write `{shown}`, or join strings with `+`"));
                }
                let mut hole = parse_expr(&inner)
                    .map_err(|d| Diag::new(Span::new(start, at), d.message))?;
                shift(&mut hole, start);
                holes.push(hole);
                parts.push(String::new());
            }
            _ => parts.last_mut().expect("checked by the caller").push(c),
        }
    }
    let parts = parts.into_iter().map(std::sync::Arc::from).collect();
    Ok(Expr::new(ExprKind::Str { parts, holes }, span))
}

/// Move every span in an expression `by` bytes, once it is known where the
/// text it was parsed from sits in the file.
fn shift(e: &mut Expr, by: usize) {
    e.span = Span::new(e.span.start + by, e.span.end + by);
    match &mut e.kind {
        ExprKind::Num(..) | ExprKind::Int(_) | ExprKind::Bool(_) | ExprKind::Hex(_) | ExprKind::Name(_) => {}
        ExprKind::Str { holes, .. } => holes.iter_mut().for_each(|h| shift(h, by)),
        ExprKind::Field(b, _) => shift(b, by),
        ExprKind::Index(a, b) | ExprKind::Binary(_, a, b) => {
            shift(a, by);
            shift(b, by);
        }
        ExprKind::Call(_, xs) | ExprKind::List(xs) | ExprKind::Tuple(xs) => xs.iter_mut().for_each(|x| shift(x, by)),
        ExprKind::Record(fs) => fs.iter_mut().for_each(|(_, v)| shift(v, by)),
        ExprKind::Unary(_, x) => shift(x, by),
        ExprKind::Cond(c, a, b) => {
            shift(c, by);
            shift(a, by);
            shift(b, by);
        }
    }
}

// ---------------------------------------------------------------------------
// The token stream
// ---------------------------------------------------------------------------

/// A parser over one group of tokens, which is one member or one value.
///
/// Six methods are `bct::parser_util::TokenStream`'s; the rest are this
/// language's, and they are the only place a `TreeToken` is looked at.
struct Stream<'db> {
    db: &'db dyn Db,
    source: Source,
    toks: Vec<TreeToken<'db>>,
    pos: usize,
    span: Span,
}

impl<'db> TokenStream<'db> for Stream<'db> {
    fn db(&self) -> &'db dyn Db {
        self.db
    }
    fn peek(&self) -> Option<&TreeToken<'db>> {
        self.toks.get(self.pos)
    }
    fn peek_next(&self) -> Option<&TreeToken<'db>> {
        self.toks.get(self.pos + 1)
    }
    fn next(&mut self) -> Option<TreeToken<'db>> {
        let t = self.toks.get(self.pos).cloned();
        if t.is_some() {
            self.pos += 1;
        }
        t
    }
    fn prev_end(&self) -> Option<usize> {
        self.pos.checked_sub(1).and_then(|i| self.toks.get(i)).map(|t| t.span().end)
    }
    fn origin(&self) -> usize {
        self.span.start
    }
    fn source_text(&self) -> Source {
        self.source
    }
    fn text(&self) -> &'db str {
        self.source.as_str(self.db)
    }
}

impl<'db> Stream<'db> {
    fn new(db: &'db dyn Db, toks: Cursor<'db>, source: Source, span: Span) -> Self {
        Stream { db, source, toks: toks.collect(), pos: 0, span }
    }

    /// From `start` to the end of the last token taken: what an expression
    /// begun at `start` covers, a group's brackets included, which the
    /// expression inside a group does not.
    fn since(&self, start: Span) -> Span {
        Span::new(start.start, self.prev_end().expect("an expression took a token"))
    }

    /// Where a complaint about the next token points.
    fn here(&self) -> Span {
        match self.peek() {
            Some(t) => {
                let r = t.span();
                Span::new(r.start, r.end)
            }
            None => self.span,
        }
    }

    fn at_end(&self) -> bool {
        self.peek().is_none()
    }

    fn expect_end(&self, what: &str) -> Result<(), Diag> {
        match self.at_end() {
            true => Ok(()),
            false => Err(Diag::new(self.here(), format!("{what} ends here"))),
        }
    }

    fn at(&self, sigil: Sigil) -> bool {
        self.peek_sigil(sigil)
    }

    fn eat(&mut self, sigil: Sigil) -> bool {
        self.eat_sigil(sigil)
    }

    fn want(&mut self, sigil: Sigil, message: &str) -> Result<(), Diag> {
        match self.eat(sigil) {
            true => Ok(()),
            false => Err(Diag::new(self.here(), message.to_string())),
        }
    }

    fn at_word(&self, word: &str) -> bool {
        self.peek_word() == Some(word)
    }

    /// A word, whatever it is. Numbers are words to the lexer, so this refuses
    /// anything that starts with a digit.
    fn word(&mut self) -> Option<(String, Span)> {
        let text = self.peek_word()?.to_string();
        let span = self.here();
        self.next();
        Some((text, span))
    }

    fn name(&mut self) -> Option<(String, Span)> {
        let w = self.peek_word()?;
        if w.starts_with(|c: char| c.is_ascii_digit()) {
            return None;
        }
        self.word()
    }

    fn string(&mut self) -> Option<(String, Span)> {
        let t = self.peek()?;
        let TreeToken::Token(tok) = t else { return None };
        if tok.kind != TokenKind::String {
            return None;
        }
        let text = tok.text(self.text()).to_string();
        let span = self.here();
        self.next();
        Some((text, span))
    }

    /// The contents of a branch opened by `sigil`, consumed.
    fn branch(&mut self, sigil: Sigil) -> Option<Cursor<'db>> {
        self.eat_branch(sigil)
    }

    /// The same, but only when it was written against what came before:
    /// `f(x)` is a call and `f (x)` is two values.
    fn glued_branch(&mut self, sigil: Sigil) -> Option<Cursor<'db>> {
        if !self.peek_sigil(sigil) || !self.glued_left() {
            return None;
        }
        self.branch(sigil)
    }

    fn at_number(&self) -> bool {
        let starts = |t: Option<&TreeToken<'db>>| {
            matches!(t, Some(TreeToken::Token(tok))
                if tok.kind == TokenKind::Word
                    && tok.text(self.text()).starts_with(|c: char| c.is_ascii_digit()))
        };
        starts(self.peek()) || (self.at(Sigil::Minus) && starts(self.peek_next()))
    }

    /// One numeric literal, with the unit written onto its digits.
    fn number(&mut self) -> Result<Option<Expr>, Diag> {
        let start = self.here();
        let Some(n) = eat_number(self) else { return Ok(None) };
        let span = Span::new(n.span.start, n.span.end);
        if let Some(e) = &n.error {
            let _ = e;
            return Err(Diag::new(span, "this is not a number").note(
                "a decimal point goes against its digits, as `1.5`, and a unit \
                 against them too, as `1.5px`",
            ));
        }
        let unit = match &n.suffix {
            None => Unit::None,
            Some(s) => Unit::from_suffix(s).ok_or_else(|| {
                let d = Diag::new(span, format!("`{s}` is not a unit")).note(format!("available: {}", Unit::suffixes()));
                // Each quantity has one unit, and these are the two others
                // a reader is likely to reach for.
                match s.as_str() {
                    "rad" => d.help("an angle is in degrees: `1rad` is `57.2958deg`"),
                    "s" => d.help("a time is in milliseconds: `1s` is `1000ms`"),
                    _ => d,
                }
            })?,
        };
        let mut text = String::new();
        if n.negative {
            text.push('-');
        }
        text.push_str(&n.digits);
        if !n.float && unit == Unit::None {
            let value: i64 = text
                .parse()
                .map_err(|_| Diag::new(span, format!("`{text}` is past the largest whole number, {}", i64::MAX)))?;
            return Ok(Some(Expr::new(ExprKind::Int(value), span)));
        }
        if let Some(f) = &n.fraction {
            text.push('.');
            text.push_str(f);
        }
        if let Some(e) = &n.exponent_tail {
            text.push_str(e);
        }
        let value: f32 = text
            .parse()
            .map_err(|_| Diag::new(span, format!("`{text}` is not a number")))?;
        let _ = start;
        if unit == Unit::Sp {
            return Ok(Some(text_scaled(value, span)));
        }
        Ok(Some(Expr::new(ExprKind::Num(value, unit), span)))
    }

    fn at_op(&self, op: Op) -> bool {
        match op {
            Op::Sigil(s, _) => self.at(s),
            Op::Word(w) => self.at_word(w),
        }
    }

    fn take_op(&mut self, op: Op) {
        match op {
            Op::Sigil(s, _) => {
                self.eat(s);
            }
            Op::Word(_) => {
                self.name();
            }
        }
    }
}

/// The span a group of tokens covers.
fn span_of(toks: Cursor<'_>) -> Span {
    match (toks.first(), toks.last()) {
        (Some(a), Some(b)) => Span::new(a.span().start, b.span().end),
        _ => Span::default(),
    }
}

/// Refuse a prop or a model slot called `enabled`, which is what turns an
/// instance off: one called so would take `enabled = false` from a caller
/// as itself, and the caller could not tell that nothing was turned off.
fn not_enabled(p: &Prop, what: &str) -> Result<(), Diag> {
    match p.name == "enabled" {
        true => Err(Diag::new(p.name_span, format!("no {what} is called `enabled`, which turns an instance off"))
            .note("an instance given `enabled = false` turns off everything in it, so a component reads `enabled` and has none of its own")
            .help("call it something else, `lit` or `armed`")),
        false => Ok(()),
    }
}


/// `value` written in `sp`, as what it means: `value` pixels times
/// `text_scale`, each part spanning the whole of what was written, so the
/// literal is the number and its unit together and the scale an input read
/// where it is written. [`crate::literal::Literal::read`] knows it by that.
fn text_scaled(value: f32, span: Span) -> Expr {
    let px = Expr::new(ExprKind::Num(value, Unit::Px), span);
    let scale = Expr::new(ExprKind::Name(crate::ast::Word::from("text_scale".to_string())), span);
    Expr::new(ExprKind::Binary("*", Box::new(px), Box::new(scale)), span)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape a document parses to, as a readable line.
    ///
    /// Enough to tell a property from an element from a flag, and to see what
    /// an expression associated to, without asserting on a `Debug` that would
    /// change every time a field moves.
    fn sketch(src: &str) -> String {
        match parse(src) {
            Err(d) => format!("error: {}", d.message),
            Ok(doc) => {
                let mut out = Vec::new();
                for (name, e) in &doc.lets {
                    out.push(format!("let {name} = {}", show(e)));
                }
                if let Some(s) = &doc.scene {
                    out.push(format!("scene{{{}}}", items(&s.body)));
                }
                out.join(" ")
            }
        }
    }

    fn items(body: &[Item]) -> String {
        body.iter()
            .map(|i| match i {
                Item::Element(e) => {
                    let ps: Vec<String> =
                        e.props.iter().map(|p| format!("{}={}", p.name, show(&p.value))).collect();
                    format!("{}({}){{{}}}", e.name, ps.join(","), items(&e.body))
                }
                Item::Let(n, e) => format!("let {n}={}", show(e)),
                Item::If { then, otherwise, .. } => {
                    format!("if[{}][{}]", items(then), items(otherwise))
                }
                Item::For { binding, key: None, body, .. } => format!("for {binding}[{}]", items(body)),
                Item::For { binding, key: Some(_), body, .. } => format!("for {binding} key[{}]", items(body)),
                Item::Children(_) => "children".to_string(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn show(e: &Expr) -> String {
        match &e.kind {
            ExprKind::Num(v, u) => format!("{v}{}", u.as_str()),
            ExprKind::Int(n) => n.to_string(),
            ExprKind::Bool(b) => b.to_string(),
            ExprKind::Hex(h) => format!("#{h:06x}"),
            ExprKind::Name(n) => n.to_string(),
            ExprKind::Str { parts, holes } => {
                let mut s = format!("\"{}", parts[0]);
                for (h, p) in holes.iter().zip(&parts[1..]) {
                    s.push_str(&format!("{{{}}}{p}", show(h)));
                }
                format!("{s}\"")
            }
            ExprKind::Field(b, n) => format!("{}.{n}", show(b)),
            ExprKind::Index(b, i) => format!("{}[{}]", show(b), show(i)),
            ExprKind::Call(n, xs) => {
                format!("{n}({})", xs.iter().map(show).collect::<Vec<_>>().join(","))
            }
            ExprKind::List(xs) => {
                format!("[{}]", xs.iter().map(show).collect::<Vec<_>>().join(","))
            }
            ExprKind::Tuple(xs) => {
                format!("({})", xs.iter().map(show).collect::<Vec<_>>().join(","))
            }
            ExprKind::Record(fs) => format!(
                "{{{}}}",
                fs.iter().map(|(k, v)| format!("{k}={}", show(v))).collect::<Vec<_>>().join(",")
            ),
            ExprKind::Unary(op, x) => format!("({op} {})", show(x)),
            ExprKind::Binary(op, a, b) => format!("({} {op} {})", show(a), show(b)),
            ExprKind::Cond(c, a, b) => format!("(if {} {} {})", show(c), show(a), show(b)),
        }
    }

    fn expr(src: &str) -> String {
        match parse_expr(src) {
            Ok(e) => show(&e),
            Err(d) => format!("error: {}", d.message),
        }
    }

    // -- members -----------------------------------------------------------

    #[test]
    fn the_four_kinds_of_member() {
        assert_eq!(
            sketch("scene { size = (1px, 1px)\n  stack { w = 2px; clip; row { } } }"),
            "scene{stack(w=2px,clip=true){row(){}}}"
        );
    }

    #[test]
    fn a_separator_is_a_newline_a_semicolon_or_a_comma() {
        let one = "scene { size = (1px, 1px); stack { w = 1px; h = 2px } }";
        for src in [
            one,
            "scene { size = (1px, 1px), stack { w = 1px, h = 2px } }",
            "scene {\n size = (1px, 1px)\n stack {\n w = 1px\n h = 2px\n } }",
            // Trailing separators end nothing and are nobody's mistake.
            "scene { size = (1px, 1px); stack { w = 1px; h = 2px; } }",
        ] {
            assert_eq!(sketch(src), sketch(one), "{src}");
        }
        // Two members with nothing between them is the error this syntax
        // exists to make possible.
        assert!(sketch("scene { size = (1px, 1px); stack { w = 1px h = 2px } }")
            .starts_with("error: `w = …` ends here"));
        // And a separator with nothing before it separated nothing.
        assert!(sketch("scene { ; size = (1px, 1px) }").contains("nothing before this"));
    }

    #[test]
    fn an_unknown_unit_lists_every_unit() {
        let d = parse_expr("3em").unwrap_err();
        assert_eq!(d.message, "`em` is not a unit");
        assert_eq!(d.notes, ["available: px pct db deg ms sp"]);
    }

    #[test]
    fn an_else_follows_the_brace_on_the_same_line() {
        let same = "model { p: number = 0 }\nscene { size = (1px,1px)\n  \
                    if model.p == 0 { stack { } } else { row { } } }";
        assert_eq!(sketch(same), "scene{if[stack(){}][row(){}]}");

        // On its own line it began a member of its own, and was read as an
        // element called `else` whose body was silently dropped.
        for bad in [
            "model { p: number = 0 }\nscene { size = (1px,1px)\n  \
             if model.p == 0 { stack { } }\n  else { row { } } }",
            "model { p: number = 0 }\nscene { size = (1px,1px)\n  \
             if model.p == 0 { stack { } }; else { row { } } }",
        ] {
            assert!(sketch(bad).contains("an `else` continues the `if` above it"), "{bad}");
        }
    }

    // -- expressions -------------------------------------------------------

    #[test]
    fn precedence_and_associativity() {
        assert_eq!(expr("1 - 2 - 3"), "((1 - 2) - 3)");
        assert_eq!(expr("2 * 3 + 4"), "((2 * 3) + 4)");
        assert_eq!(expr("2 + 3 * 4"), "(2 + (3 * 4))");
        assert_eq!(expr("a or b and c"), "(a or (b and c))");
        assert_eq!(expr("a == b or c"), "((a == b) or c)");
        assert_eq!(expr("a < b"), "(a < b)");
        assert_eq!(expr("a > b"), "(a > b)");
        assert_eq!(expr("a <= b"), "(a <= b)");
        assert_eq!(expr("not a and b"), "((not a) and b)");
        assert_eq!(expr("(1 + 2) * 3"), "((1 + 2) * 3)");
    }

    #[test]
    fn a_minus_is_a_sign_or_an_operator_by_what_precedes_it() {
        assert_eq!(expr("-36db"), "-36db");
        assert_eq!(expr("3 - 2"), "(3 - 2)");
        assert_eq!(expr("3 -2"), "(3 - 2)");
        assert_eq!(expr("-a"), "(- a)");
        assert!(expr("0 .. 8").contains("`..` counts in a `for`"));
    }

    #[test]
    fn a_number_wears_its_unit_and_nothing_else() {
        assert_eq!(expr("15px"), "15px");
        assert_eq!(expr("85.9437deg"), "85.9437deg");
        assert_eq!(expr("15"), "15");
        // A space is not adjacency, so this is two things and not a length.
        assert!(expr("1 px").starts_with("error:"));
        assert!(expr("1em").starts_with("error:"));
    }

    #[test]
    fn a_colour_is_six_digits_against_the_hash() {
        assert_eq!(expr("#3f3f3f"), "#3f3f3f");
        for bad in ["# 3f3f3f", "#3f3f3", "#ffffff0", "#gggggg"] {
            assert!(expr(bad).starts_with("error:"), "{bad} was accepted");
        }
    }

    #[test]
    fn a_list_is_brackets_and_a_tuple_a_parenthesis_holding_more_than_one() {
        assert_eq!(expr("[1, 2, 3]"), "[1,2,3]");
        assert_eq!(expr("(1, 2)"), "(1,2)");
        // One thing in parentheses is a grouping, not a list of one.
        assert_eq!(expr("(1)"), "1");
        assert_eq!(expr("[1]"), "[1]");
        assert_eq!(expr("[]"), "[]");
        assert_eq!(expr("{ a = 1, b = 2 }"), "{a=1,b=2}");
    }

    // -- strings -----------------------------------------------------------

    #[test]
    fn a_hole_is_an_expression_and_keeps_its_place_in_the_file() {
        let src = "scene { size = (1px,1px)\n  text { content = \"x {model.pge} y\" } }";
        let doc = parse(src).expect("it parses");
        let Item::Element(t) = &doc.scene.as_ref().unwrap().body[0] else { panic!() };
        let ExprKind::Str { parts, holes } = &t.props[0].value.kind else { panic!() };
        assert_eq!(parts.iter().map(|p| &**p).collect::<Vec<_>>(), ["x ", " y"]);
        assert_eq!(holes.len(), 1);

        // The hole is parsed on its own and measures from zero; without being
        // put back, every diagnostic about it pointed at the top of the file.
        let at = holes[0].span;
        assert_eq!(&src[at.start..at.end], "model.pge", "the span is not where it was written");
    }

    #[test]
    fn an_escape_inside_a_string_is_one_character() {
        let src = "scene { size = (1px,1px)\n  text { content = \"a\\nb\\\"c\" } }";
        let doc = parse(src).expect("it parses");
        let Item::Element(t) = &doc.scene.as_ref().unwrap().body[0] else { panic!() };
        let ExprKind::Str { parts, .. } = &t.props[0].value.kind else { panic!() };
        assert_eq!(&*parts[0], "a\nb\"c");
    }

    #[test]
    fn a_character_may_be_named_by_its_code_point() {
        let src = "scene { size = (1px,1px)\n  text { content = \"q\\u{302}\\u{1F1EF}\\u{1f1f5}!\" } }";
        let doc = parse(src).expect("it parses");
        let Item::Element(t) = &doc.scene.as_ref().unwrap().body[0] else { panic!() };
        let ExprKind::Str { parts, .. } = &t.props[0].value.kind else { panic!() };
        assert_eq!(&*parts[0], "q\u{302}\u{1F1EF}\u{1F1F5}!");
    }

    #[test]
    fn a_code_point_that_names_no_character_says_so() {
        for (bad, says) in [("\\u{D800}", "not a code point"), ("\\u{}", "not a code point"), ("\\u301", "in braces"), ("\\u{301", "not closed")] {
            let src = format!("scene {{ size = (1px,1px)\n  text {{ content = \"{bad}\" }} }}");
            let out = sketch(&src);
            assert!(out.contains(says), "{bad}: {out}");
        }
    }

    #[test]
    fn an_unclosed_hole_and_an_unclosed_brace_each_say_so() {
        assert!(sketch("scene { size = (1px,1px)\n  text { content = \"a {b\" } }")
            .contains("not closed"));
        assert!(sketch("scene { size = (1px,1px)").contains("never closed"));
        assert!(sketch("scene { size = (1px,1px) } }").contains("nothing open"));
    }

    #[test]
    fn an_unbalanced_bracket_is_pointed_at() {
        let src = "scene { size = (1px,1px)\n  stack { }";
        let d = parse(src).expect_err("never closed");
        assert_eq!(d.span(), Span::new(6, 7), "{}", d.message);
        let src = "scene { size = (1px,1px) }\n}";
        let d = parse(src).expect_err("nothing open");
        assert_eq!(&src[d.span().start..d.span().end], "}");
        assert_eq!(d.span().start, src.len() - 1);
    }

    #[test]
    fn a_semicolon_alone_on_its_line_separates_nothing() {
        assert!(sketch("scene { size = (1px, 1px)\n;\n stack { } }").contains("nothing before this `;`"));
        assert!(sketch("scene { size = (1px, 1px);; stack { } }").contains("nothing before this `;`"));
        // One that ends a line is not stray, whatever follows it.
        assert_eq!(sketch("scene { size = (1px, 1px);\n stack { } }"), "scene{stack(){}}");
    }

    // -- the blocks --------------------------------------------------------

    #[test]
    fn a_for_binds_one_name_or_an_index_and_a_name() {
        assert_eq!(
            sketch("scene { size = (1px,1px)\n  for x in [1] { stack { } } }"),
            "scene{for x[stack(){}]}"
        );
        assert_eq!(
            sketch("scene { size = (1px,1px)\n  for (i, x) in [1] { stack { } } }"),
            "scene{for x[stack(){}]}"
        );
        assert!(sketch("scene { size = (1px,1px)\n  for (i) in [1] { } }").contains("`for` is"));
    }

    #[test]
    fn a_top_level_name_that_is_not_a_block_says_so() {
        let d = parse("lightng { }\nscene { size = (1px,1px) }").expect_err("not a block");
        assert!(d.message.contains("`lightng` is not a top-level block"), "{}", d.message);
        assert!(d.helps.iter().any(|h| h.contains("lighting")), "{:?}", d.helps);
    }

    /// A document with no `scene` parses; it is `Document::open` that will not
    /// take it, since the scene is the only block that has to be there.
    #[test]
    fn a_document_with_no_scene_still_parses() {
        let doc = parse("model { x: number = 1 }").expect("it parses");
        assert!(doc.scene.is_none());
        assert_eq!(doc.model.len(), 1);
    }
}
