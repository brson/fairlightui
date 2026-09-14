//! Source text to [`ast::Document`], over bcts.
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
//! `bcts` lexes, matches braces and splits a brace's contents into lines. It
//! has no opinion above that, so everything from a member's shape upward is
//! here, and the expression grammar — which is why this language is not KDL —
//! is unchanged from the hand-written parser it replaces.
//!
//! The brace matching recovers: an unclosed `{` still yields its subtree, a
//! stray `}` is dropped, and both are reported. Nothing above uses that yet —
//! see §6 of `botdocs/proposal-datalove-syntax.md` — but the tree it hands
//! over is the one a half-typed document has.

use bcts as bct;
use bct::bracer::{self, TreeToken};
use bct::input::Source;
use bct::lexer::{self, Sigil, TokenKind};
use bct::parser_util::{eat_number, TokenStream, TokenStreamExt};
use bct::text::Text;
use bct::{source_map, split};
use salsa::Database as Db;

use crate::ast::{Document, Element, Expr, ExprKind, Item, Prop, Scene};
use crate::diag::{Diag, Span};
use crate::unit::Unit;

/// Parse a whole document.
pub fn parse(src: &str) -> Result<Document, Diag> {
    let db = bct::Database::default();
    let source = Source::new(&db, src.to_string());
    let chunk = source_map::basic_source_map(&db, source);
    let lex = lexer::lex_chunk(&db, chunk);
    let brace = bracer::bracer(&db, lex);

    // A brace the author has not closed yet is the common case while typing,
    // and the tree is still usable -- but nothing above this reads a partial
    // document, so for now it is the error it has always been.
    if let Some((range, sigil)) = brace.errors(&db).first() {
        let span = Span::new(range.start, range.end.min(src.len()));
        return Err(unbalanced(span, *sigil));
    }

    let text = chunk.text(&db);
    let members = members_of(&db, text, brace.iter(&db).collect())?;
    document(&db, text, members)
}

/// Parse one expression, which is what a test wants and what a string's
/// `{hole}` is parsed as.
pub fn parse_expr(src: &str) -> Result<Expr, Diag> {
    let db = bct::Database::default();
    let source = Source::new(&db, src.to_string());
    let chunk = source_map::basic_source_map(&db, source);
    let lex = lexer::lex_chunk(&db, chunk);
    let brace = bracer::bracer(&db, lex);
    let text = chunk.text(&db);
    let toks = no_space(brace.iter(&db));
    let span = Span::new(0, src.len());
    let mut s = Stream::new(&db, toks, text, span);
    let e = expr(&mut s)?;
    s.expect_end("an expression")?;
    Ok(e)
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
    Let(String, Expr),
    If { cond: Expr, then: Vec<Member>, otherwise: Vec<Member>, span: Span },
    For { index: Option<String>, binding: String, seq: Expr, body: Vec<Member>, span: Span },
}

/// Split a brace's tokens into members.
///
/// Lines first, then commas inside each line, so `gap = 8px; radius = 4px` and
/// `gap = 8px, radius = 4px` and the two on separate lines are the same three
/// members. A `;` or `,` with nothing before it separated nothing and is an
/// error with a span; a blank line separated nothing and is nobody's mistake.
fn members_of(db: &dyn Db, text: Text<'_>, toks: Vec<TreeToken<'_>>) -> Result<Vec<Member>, Diag> {
    let groups = split::split_lines(db, toks);
    if let Some(stray) = split::stray_delimiters(&groups).first() {
        let span = Span::new(stray.span.start, stray.span.end);
        return Err(Diag::new(span, format!("nothing before this `{}`", stray.as_string()))
            .note("a separator goes between two members"));
    }
    let mut out = Vec::new();
    for line in split::nonempty_groups(groups) {
        for group in split::split_commas(line, 1) {
            if group.tokens.is_empty() {
                continue;
            }
            out.push(member(db, text, group.tokens)?);
        }
    }
    Ok(out)
}

fn member(db: &dyn Db, text: Text<'_>, toks: Vec<TreeToken<'_>>) -> Result<Member, Diag> {
    let span = span_of(&toks);
    let mut s = Stream::new(db, toks, text, span);

    let Some((name, name_span)) = s.name() else {
        return Err(Diag::new(s.here(), "every member starts with a name")
            .note("a property is `name = value`, an element is `name { … }`, a flag is a name"));
    };

    match name.as_str() {
        "let" => {
            let (binding, _) = s.name().ok_or_else(|| Diag::new(s.here(), "`let` needs a name"))?;
            s.want(Sigil::Equals, "`let` is `let name = value`")?;
            let value = expr(&mut s)?;
            s.expect_end("a `let`")?;
            return Ok(Member::Let(binding, value));
        }
        "for" => return for_member(&mut s, span),
        "if" => return if_member(&mut s, span),
        _ => {}
    }

    // `name = value`
    if s.eat(Sigil::Equals) {
        let value = expr(&mut s)?;
        // A record or a child block may follow on the same line, but nothing
        // else: `gap = 8px radius = 4px` is two members run together.
        s.expect_end(&format!("`{name} = …`")).map_err(|d| {
            d.note("a newline, a `;` or a `,` separates one member from the next")
        })?;
        return Ok(Member::Prop(Prop { name, value, name_span }));
    }

    // `name { … }`
    if let Some(inner) = s.branch(Sigil::BraceOpen) {
        let body = members_of(db, text, inner)?;
        s.expect_end(&format!("`{name} {{ … }}`"))?;
        return Ok(Member::Element(element(name, span, body)?));
    }

    // `name`
    if s.at_end() {
        let value = Expr::new(ExprKind::Bool(true), name_span);
        return Ok(Member::Prop(Prop { name, value, name_span }));
    }

    Err(Diag::new(s.here(), format!("`{name}` is not a property, an element or a flag"))
        .note("a property is `name = value`, an element is `name { … }`, a flag is a name alone"))
}

fn for_member(s: &mut Stream<'_>, span: Span) -> Result<Member, Diag> {
    let bad = || Diag::new(span, "`for` is `for x in xs { … }`, or `for (i, x) in xs { … }`");
    // `for (i, x) in …` binds an index as well.
    let (index, binding) = match s.branch(Sigil::ParenOpen) {
        Some(inner) => {
            let parts = split::split_commas(inner, 1);
            if parts.len() != 2 {
                return Err(bad());
            }
            let mut names = parts.into_iter().map(|g| {
                let sp = span_of(&g.tokens);
                let mut sub = Stream::new(s.db, g.tokens, s.text, sp);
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
    let seq = expr(s)?;
    let inner = s.branch(Sigil::BraceOpen).ok_or_else(bad)?;
    let body = members_of(s.db, s.text, inner)?;
    s.expect_end("a `for`")?;
    Ok(Member::For { index, binding, seq, body, span })
}

fn if_member(s: &mut Stream<'_>, span: Span) -> Result<Member, Diag> {
    let bad = || Diag::new(span, "`if` is `if condition { … }`, with an optional `else`");
    let cond = expr(s)?;
    let then = members_of(s.db, s.text, s.branch(Sigil::BraceOpen).ok_or_else(bad)?)?;
    let mut otherwise = Vec::new();
    if s.eat_word("else") {
        // `else if` is an `else` holding one `if`, which is how the tree says
        // a chain without a shape of its own.
        if s.at_word("if") {
            let span = s.here();
            s.name();
            otherwise.push(if_member(s, span)?);
        } else {
            otherwise = members_of(s.db, s.text, s.branch(Sigil::BraceOpen).ok_or_else(bad)?)?;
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
        Member::For { index, binding, seq, body, span } => Item::For {
            index,
            binding,
            seq,
            body: items(body)?,
            span,
        },
        Member::Prop(p) => {
            return Err(Diag::new(p.name_span, format!("`{}` is a property here", p.name)));
        }
    })
}

fn items(members: Vec<Member>) -> Result<Vec<Item>, Diag> {
    members.into_iter().map(item).collect()
}

// ---------------------------------------------------------------------------
// The four top-level blocks, and the scene
// ---------------------------------------------------------------------------

fn document(db: &dyn Db, text: Text<'_>, members: Vec<Member>) -> Result<Document, Diag> {
    const BLOCKS: &str = "available: lighting materials palette model let scene";
    let mut doc = Document {
        lighting: Vec::new(),
        materials: Vec::new(),
        palette: Vec::new(),
        model: Vec::new(),
        lets: Vec::new(),
        scene: None,
    };
    let _ = (db, text);

    for m in members {
        match m {
            Member::Let(name, value) => doc.lets.push((name, value)),
            Member::Element(e) => match e.name.as_str() {
                "lighting" => doc.lighting = block_props(e)?,
                "model" => {
                    for p in block_props(e)? {
                        doc.model.push((p.name, p.value, p.name_span));
                    }
                }
                "palette" => {
                    for p in block_props(e)? {
                        doc.palette.push((p.name, p.value));
                    }
                }
                "materials" => {
                    // Each entry is `name = { … }`: a named value, written the
                    // way a palette entry is, because that is what it is.
                    for p in block_props(e)? {
                        let span = p.name_span;
                        let ExprKind::Record(fields) = p.value.kind else {
                            return Err(Diag::new(
                                p.value.span,
                                format!("`{}` is a material, which is a record", p.name),
                            )
                            .note("`machined = { roughness = 0.35, metallic = 1.0 }`"));
                        };
                        let props = fields
                            .into_iter()
                            .map(|(name, value)| Prop { name, value, name_span: span })
                            .collect();
                        doc.materials.push((p.name, props, span));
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
                            ["lighting", "materials", "palette", "model", "scene"]
                                .map(String::from),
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

/// A block whose members are all properties: `lighting`, `model`, `palette`,
/// `materials`.
fn block_props(e: Element) -> Result<Vec<Prop>, Diag> {
    if let Some(item) = e.body.first() {
        let span = match item {
            Item::Element(c) => c.span,
            Item::For { .. } | Item::If { .. } | Item::Let(..) => e.span,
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
    range(s)
}

/// `a .. b`, loosest of all, so a range can be written without parentheses.
fn range(s: &mut Stream<'_>) -> Result<Expr, Diag> {
    let lo = binary(s, 0)?;
    if s.eat(Sigil::DotDot) {
        let hi = binary(s, 0)?;
        let span = lo.span.to(hi.span);
        return Ok(Expr::new(ExprKind::Range(Box::new(lo), Box::new(hi)), span));
    }
    Ok(lo)
}

/// Precedence climbing. Lowest binds loosest.
///
/// `<` and `>` are `.<` and `.>`: bcts reads a bare `<` as a bracket, and
/// datalove writes them with the dot for the same reason.
fn binary(s: &mut Stream<'_>, level: usize) -> Result<Expr, Diag> {
    const LEVELS: &[&[Op]] = &[
        &[Op::Word("or")],
        &[Op::Word("and")],
        &[
            Op::Sigil(Sigil::EqualsEquals, "=="),
            Op::Sigil(Sigil::ExclamationEquals, "!="),
            Op::Sigil(Sigil::DotLess, "<"),
            Op::Sigil(Sigil::LessEquals, "<="),
            Op::Sigil(Sigil::DotGreater, ">"),
            Op::Sigil(Sigil::GreaterEquals, ">="),
        ],
        &[Op::Sigil(Sigil::Plus, "+"), Op::Sigil(Sigil::Minus, "-")],
        &[Op::Sigil(Sigil::Star, "*"), Op::Sigil(Sigil::SlashForward, "/")],
    ];
    if level >= LEVELS.len() {
        return unary(s);
    }
    let mut lhs = binary(s, level + 1)?;
    while let Some(op) = LEVELS[level].iter().find(|op| s.at_op(**op)) {
        let op = *op;
        s.take_op(op);
        let rhs = binary(s, level + 1)?;
        let span = lhs.span.to(rhs.span);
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
        let span = start.to(e.span);
        return Ok(Expr::new(ExprKind::Unary("not", Box::new(e)), span));
    }
    // A `-` that is not part of a number literal negates what follows.
    if s.at(Sigil::Minus) && !s.at_number() {
        s.eat(Sigil::Minus);
        let e = unary(s)?;
        let span = start.to(e.span);
        return Ok(Expr::new(ExprKind::Unary("-", Box::new(e)), span));
    }
    postfix(s)
}

fn postfix(s: &mut Stream<'_>) -> Result<Expr, Diag> {
    let mut e = primary(s)?;
    loop {
        // `a.b`, but not the `.` of a number the lexer already took.
        if s.at(Sigil::Dot) {
            s.eat(Sigil::Dot);
            let (name, span) = s
                .name()
                .ok_or_else(|| Diag::new(s.here(), "a `.` is followed by a field name"))?;
            let whole = e.span.to(span);
            e = Expr::new(ExprKind::Field(Box::new(e), name), whole);
            continue;
        }
        if let Some(inner) = s.glued_branch(Sigil::BracketOpen) {
            let inner = no_space(inner);
            let span = span_of(&inner);
            let mut sub = Stream::new(s.db, inner, s.text, span);
            let idx = expr(&mut sub)?;
            sub.expect_end("an index")?;
            let whole = e.span.to(span);
            e = Expr::new(ExprKind::Index(Box::new(e), Box::new(idx)), whole);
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
    if let Some(inner) = s.branch(Sigil::ParenOpen) {
        let ispan = span_of(&inner);
        let parts = split::split_commas(inner, 1);
        let mut out = Vec::new();
        for g in parts {
            if g.tokens.is_empty() {
                continue;
            }
            let gspan = span_of(&g.tokens);
            let mut sub = Stream::new(s.db, g.tokens, s.text, gspan);
            out.push(expr(&mut sub)?);
            sub.expect_end("a value")?;
        }
        // A one-element parenthesis is a grouping; more is a tuple, which this
        // language spells as a list because nothing distinguishes them.
        return Ok(match out.len() {
            1 => out.pop().expect("checked by the caller"),
            _ => Expr::new(ExprKind::List(out), span.to(ispan)),
        });
    }
    if let Some(inner) = s.branch(Sigil::BracketOpen) {
        let ispan = span_of(&inner);
        let mut out = Vec::new();
        for g in values_of(s.db, s.text, inner)? {
            out.push(g);
        }
        return Ok(Expr::new(ExprKind::List(out), span.to(ispan)));
    }
    if let Some(inner) = s.branch(Sigil::BraceOpen) {
        let ispan = span_of(&inner);
        let mut fields = Vec::new();
        for m in members_of(s.db, s.text, inner)? {
            match m {
                Member::Prop(p) => fields.push((p.name, p.value)),
                Member::Element(e) => {
                    return Err(Diag::new(e.span, format!("`{}` is a field here", e.name))
                        .note("a record's members are `name = value`"));
                }
                Member::Let(_, v) => {
                    return Err(Diag::new(v.span, "a record holds named values"));
                }
                Member::If { span, .. } | Member::For { span, .. } => {
                    return Err(Diag::new(span, "a record holds named values"));
                }
            }
        }
        return Ok(Expr::new(ExprKind::Record(fields), span.to(ispan)));
    }

    // `if c { a } else { b }` in a value position.
    if s.at_word("if") {
        s.name();
        let cond = expr(s)?;
        let then = s
            .branch(Sigil::BraceOpen)
            .ok_or_else(|| Diag::new(span, "`if` in a value takes `{ … }`"))?;
        let then = one_value(s.db, s.text, then)?;
        if !s.eat_word("else") {
            return Err(Diag::new(span, "`if` in a value needs an `else`")
                .note("a value has to be something whichever way the test goes"));
        }
        let other = s
            .branch(Sigil::BraceOpen)
            .ok_or_else(|| Diag::new(span, "`else` in a value takes `{ … }`"))?;
        let other_span = span_of(&other);
        let other = one_value(s.db, s.text, other)?;
        let whole = span.to(other_span);
        return Ok(Expr::new(
            ExprKind::Cond(Box::new(cond), Box::new(then), Box::new(other)),
            whole,
        ));
    }

    // A name, a call, or a bare word the receiving property interprets.
    if let Some((name, nspan)) = s.name() {
        if let Some(inner) = s.glued_branch(Sigil::ParenOpen) {
            let ispan = span_of(&inner);
            let args = values_of(s.db, s.text, inner)?;
            return Ok(Expr::new(ExprKind::Call(name, args), nspan.to(ispan)));
        }
        return Ok(match name.as_str() {
            "true" => Expr::new(ExprKind::Bool(true), nspan),
            "false" => Expr::new(ExprKind::Bool(false), nspan),
            _ => Expr::new(ExprKind::Name(name), nspan),
        });
    }

    Err(Diag::new(span, "expected a value"))
}

/// The comma- or line-separated values inside a bracket or a call.
fn values_of(db: &dyn Db, text: Text<'_>, toks: Vec<TreeToken<'_>>) -> Result<Vec<Expr>, Diag> {
    let mut out = Vec::new();
    for line in split::nonempty_groups(split::split_lines(db, toks)) {
        for g in split::split_commas(line, 1) {
            if g.tokens.is_empty() {
                continue;
            }
            let span = span_of(&g.tokens);
            let mut sub = Stream::new(db, g.tokens, text, span);
            out.push(expr(&mut sub)?);
            sub.expect_end("a value")?;
        }
    }
    Ok(out)
}

fn one_value(db: &dyn Db, text: Text<'_>, toks: Vec<TreeToken<'_>>) -> Result<Expr, Diag> {
    let span = span_of(&toks);
    let mut vs = values_of(db, text, toks)?;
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

    let mut parts = vec![String::new()];
    let mut holes = Vec::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => parts.last_mut().expect("checked by the caller").push('\n'),
                Some('t') => parts.last_mut().expect("checked by the caller").push('\t'),
                Some(other) => parts.last_mut().expect("checked by the caller").push(other),
                None => return Err(Diag::new(span, "a string ends with a `\\`")),
            },
            '{' => {
                let mut depth = 1usize;
                let mut inner = String::new();
                for c in chars.by_ref() {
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
                if depth != 0 {
                    return Err(Diag::new(span, "an interpolation is not closed"));
                }
                holes.push(parse_expr(&inner).map_err(|d| Diag::new(span, d.message))?);
                parts.push(String::new());
            }
            _ => parts.last_mut().expect("checked by the caller").push(c),
        }
    }
    Ok(Expr::new(ExprKind::Str { parts, holes }, span))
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
    text: Text<'db>,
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
    fn source_text(&self) -> Text<'db> {
        self.text
    }
}

impl<'db> Stream<'db> {
    fn new(db: &'db dyn Db, toks: Vec<TreeToken<'db>>, text: Text<'db>, span: Span) -> Self {
        Stream { db, text, toks, pos: 0, span }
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
        let text = tok.text.as_str(self.db).to_string();
        let span = self.here();
        self.next();
        Some((text, span))
    }

    /// The contents of a branch opened by `sigil`, consumed.
    ///
    /// Whitespace is kept: `split_lines` reads the newline inside it, and a
    /// brace's contents may be members. A caller that parses the contents as
    /// one expression takes it out with `no_space`.
    fn branch(&mut self, sigil: Sigil) -> Option<Vec<TreeToken<'db>>> {
        self.eat_branch(sigil).map(|it| it.collect())
    }

    /// The same, but only when it was written against what came before:
    /// `f(x)` is a call and `f (x)` is two values.
    fn glued_branch(&mut self, sigil: Sigil) -> Option<Vec<TreeToken<'db>>> {
        if !self.peek_sigil(sigil) || !self.glued_left() {
            return None;
        }
        self.branch(sigil)
    }

    fn at_number(&self) -> bool {
        let starts = |t: Option<&TreeToken<'db>>| {
            matches!(t, Some(TreeToken::Token(tok))
                if tok.kind == TokenKind::Word
                    && tok.text.as_str(self.db).starts_with(|c: char| c.is_ascii_digit()))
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
                Diag::new(span, format!("`{s}` is not a unit"))
                    .note("available: px pct db deg rad")
            })?,
        };
        let mut text = String::new();
        if n.negative {
            text.push('-');
        }
        text.push_str(&n.digits);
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

/// Tokens with the whitespace taken out.
///
/// `split_lines` does this for the members it hands back, so only the places
/// that read a branch's contents directly have to: whitespace never means
/// anything to this grammar, and a parser that has to skip it forgets to.
fn no_space<'db>(toks: impl IntoIterator<Item = TreeToken<'db>>) -> Vec<TreeToken<'db>> {
    toks.into_iter().filter_map(|t| t.without_space()).collect()
}

/// The span a group of tokens covers.
fn span_of(toks: &[TreeToken<'_>]) -> Span {
    match (toks.first(), toks.last()) {
        (Some(a), Some(b)) => Span::new(a.span().start, b.span().end),
        _ => Span::default(),
    }
}
