//! Recursive descent, hand written, no parser dependency.
//!
//! The one genuinely awkward corner is telling a property apart from the next
//! element: `row gap:4 { column ... }` and `text "A" text "B"` are both a name
//! followed by a name. See [`Parser::props_and_body`].

use crate::ast::*;
use crate::diag::{Diag, Span};
use crate::lex::{Tok, Token, lex};

pub fn parse(src: &str) -> Result<Document, Diag> {
    let tokens = lex(src)?;
    Parser { t: tokens, i: 0 }.document()
}

struct Parser {
    t: Vec<Token>,
    i: usize,
}

/// Words that begin an item, so they can never be read as a property.
const ITEM_KEYWORDS: &[&str] = &["if", "for", "let", "else"];

/// Properties that may be written bare, meaning `: true`.
///
/// A closed list, and it has to be one. Inside an element's property run, a
/// bare identifier is otherwise ambiguous with the start of a sibling: in
/// `stack profile:dome text m`, the `text` is a sibling, and in `row clip
/// gap:4` the `clip` is a flag. Nothing distinguishes them but knowing which
/// names are flags -- the alternative is making newlines significant, which is
/// worse. Adding a flag property means adding it here.
const FLAGS: &[&str] = &["clip", "square", "wrap", "top_down", "normalize", "inset"];

impl Parser {
    // -- token helpers ----------------------------------------------------

    fn peek(&self) -> &Tok {
        &self.t[self.i].tok
    }

    fn peek_at(&self, n: usize) -> &Tok {
        &self.t[(self.i + n).min(self.t.len() - 1)].tok
    }

    fn span(&self) -> Span {
        self.t[self.i].span
    }

    fn bump(&mut self) -> Token {
        let t = self.t[self.i].clone();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        }
        t
    }

    fn at_sym(&self, s: &str) -> bool {
        matches!(self.peek(), Tok::Sym(x) if *x == s)
    }

    fn eat_sym(&mut self, s: &str) -> bool {
        if self.at_sym(s) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn expect_sym(&mut self, s: &str) -> Result<Span, Diag> {
        if self.at_sym(s) {
            Ok(self.bump().span)
        } else {
            Err(self.err(format!("expected `{s}`")))
        }
    }

    /// The comma between two expressions, which is not optional.
    ///
    /// Wherever two expressions abut -- a list's elements, a call's arguments
    /// -- the comma is the only thing separating them. Without it the second
    /// is read as a continuation of the first, and `[0.02 -0.05]` is one
    /// element holding a subtraction that looks exactly like the two samples
    /// it is not. Nothing downstream can tell the difference, which is what
    /// makes it worth a syntax error rather than a convenience.
    ///
    /// A trailing comma before `close` is fine, so a table can be edited a
    /// line at a time.
    fn separator(&mut self, close: &str, what: &str) -> Result<(), Diag> {
        if self.eat_sym(",") || self.at_sym(close) {
            return Ok(());
        }
        Err(self.err("expected `,`").note(format!(
            "a comma separates one {what} from the next: without it \
             `0.02 -0.05` is a subtraction rather than two numbers"
        )))
    }

    fn at_word(&self, w: &str) -> bool {
        matches!(self.peek(), Tok::Ident(x) if x == w)
    }

    fn eat_word(&mut self, w: &str) -> bool {
        if self.at_word(w) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn ident(&mut self) -> Result<(String, Span), Diag> {
        match self.peek().clone() {
            Tok::Ident(s) => {
                let sp = self.bump().span;
                Ok((s, sp))
            }
            _ => Err(self.err("expected a name")),
        }
    }

    fn err(&self, msg: impl Into<String>) -> Diag {
        let found = match self.peek() {
            Tok::Eof => "the end of the file".to_string(),
            Tok::Ident(s) => format!("`{s}`"),
            Tok::Sym(s) => format!("`{s}`"),
            Tok::Str(_) => "a string".to_string(),
            Tok::Num(..) => "a number".to_string(),
            Tok::Hex(_) => "a colour".to_string(),
        };
        Diag::new(self.span(), format!("{}, found {found}", msg.into()))
    }

    // -- top level --------------------------------------------------------

    fn document(&mut self) -> Result<Document, Diag> {
        let mut doc = Document {
            lighting: Vec::new(),
            materials: Vec::new(),
            palette: Vec::new(),
            model: Vec::new(),
            lets: Vec::new(),
            scene: None,
        };

        loop {
            match self.peek().clone() {
                Tok::Eof => break,
                Tok::Ident(w) => match w.as_str() {
                    "lighting" => {
                        self.bump();
                        doc.lighting = self.prop_block()?;
                    }
                    "materials" => {
                        self.bump();
                        doc.materials = self.materials_block()?;
                    }
                    "palette" => {
                        self.bump();
                        doc.palette = self.palette_block()?;
                    }
                    "model" => {
                        self.bump();
                        doc.model = self.model_block()?;
                    }
                    "let" => {
                        self.bump();
                        let (name, _) = self.ident()?;
                        self.expect_sym("=")?;
                        doc.lets.push((name, self.expr()?));
                    }
                    "scene" => {
                        let span = self.span();
                        self.bump();
                        if doc.scene.is_some() {
                            return Err(Diag::new(span, "a document has one `scene`"));
                        }
                        let width = self.expr()?;
                        if !self.eat_word("x") {
                            return Err(self.err("expected `x` between the scene's dimensions"));
                        }
                        let height = self.expr()?;
                        let (props, body) = self.props_and_body()?;
                        doc.scene = Some(Scene { width, height, props, body, span });
                    }
                    other => {
                        return Err(Diag::new(
                            self.span(),
                            format!("`{other}` is not a top-level block"),
                        )
                        .note("available: lighting materials palette model let scene")
                        .did_you_mean(
                            other,
                            ["lighting", "materials", "palette", "model", "let", "scene"]
                                .map(String::from),
                        ));
                    }
                },
                _ => return Err(self.err("expected a top-level block")),
            }
        }
        Ok(doc)
    }

    /// `{ name: expr ... }`, which is `lighting` and one material's body.
    fn prop_block(&mut self) -> Result<Vec<Prop>, Diag> {
        self.expect_sym("{")?;
        let mut out = Vec::new();
        while !self.at_sym("}") {
            if matches!(self.peek(), Tok::Eof) {
                return Err(self.err("expected `}`"));
            }
            out.push(self.prop()?);
        }
        self.expect_sym("}")?;
        Ok(out)
    }

    fn materials_block(&mut self) -> Result<Vec<(String, Vec<Prop>, Span)>, Diag> {
        self.expect_sym("{")?;
        let mut out = Vec::new();
        while !self.at_sym("}") {
            if matches!(self.peek(), Tok::Eof) {
                return Err(self.err("expected `}`"));
            }
            let (name, span) = self.ident()?;
            out.push((name, self.prop_block()?, span));
        }
        self.expect_sym("}")?;
        Ok(out)
    }

    fn palette_block(&mut self) -> Result<Vec<(String, PaletteKind, Expr)>, Diag> {
        self.expect_sym("{")?;
        let mut out = Vec::new();
        while !self.at_sym("}") {
            if matches!(self.peek(), Tok::Eof) {
                return Err(self.err("expected `}`"));
            }
            let (name, _) = self.ident()?;
            self.expect_sym(":")?;
            // The kind is declared, because reflectance and emission is the
            // distinction the toolkit is built on and a bare hex hides it.
            let span = self.span();
            let kw = match self.peek().clone() {
                Tok::Ident(s) => {
                    self.bump();
                    s
                }
                // Reached by `warning: #ff8a65`, which is the mistake this
                // block exists to refuse, so it must not fall out as a generic
                // "expected a name".
                _ => String::new(),
            };
            let kind = match kw.as_str() {
                "albedo" => PaletteKind::Albedo,
                "emission" => PaletteKind::Emission,
                other => {
                    let named = if other.is_empty() {
                        "a palette entry is `albedo` or `emission` before its colour".to_string()
                    } else {
                        format!("a palette entry is `albedo` or `emission`, not `{other}`")
                    };
                    return Err(Diag::new(span, named)
                    .note(
                        "the kind is declared because reflectance and emission are \
                         different things, and a bare colour hides which one this is",
                    ));
                }
            };
            out.push((name, kind, self.expr()?));
        }
        self.expect_sym("}")?;
        Ok(out)
    }

    fn model_block(&mut self) -> Result<Vec<(String, Expr, Span)>, Diag> {
        self.expect_sym("{")?;
        let mut out = Vec::new();
        while !self.at_sym("}") {
            if matches!(self.peek(), Tok::Eof) {
                return Err(self.err("expected `}`"));
            }
            let (name, span) = self.ident()?;
            self.expect_sym(":")?;
            out.push((name, self.expr()?, span));
        }
        self.expect_sym("}")?;
        Ok(out)
    }

    // -- items ------------------------------------------------------------

    fn block(&mut self) -> Result<Vec<Item>, Diag> {
        self.expect_sym("{")?;
        let mut out = Vec::new();
        while !self.at_sym("}") {
            if matches!(self.peek(), Tok::Eof) {
                return Err(self.err("expected `}`"));
            }
            out.push(self.item()?);
        }
        self.expect_sym("}")?;
        Ok(out)
    }

    fn item(&mut self) -> Result<Item, Diag> {
        if self.at_word("let") {
            self.bump();
            let (name, _) = self.ident()?;
            self.expect_sym("=")?;
            return Ok(Item::Let(name, self.expr()?));
        }
        if self.at_word("if") {
            return self.if_item();
        }
        if self.at_word("for") {
            let span = self.span();
            self.bump();
            let (index, binding) = if self.eat_sym("(") {
                let (i, _) = self.ident()?;
                self.expect_sym(",")?;
                let (x, _) = self.ident()?;
                self.expect_sym(")")?;
                (Some(i), x)
            } else {
                (None, self.ident()?.0)
            };
            if !self.eat_word("in") {
                return Err(self.err("expected `in`"));
            }
            let seq = self.expr()?;
            let body = self.block()?;
            return Ok(Item::For { index, binding, seq, body, span });
        }

        let (name, span) = self.ident()?;
        // At most one positional argument, and it comes before every property.
        // Both halves of that rule are load-bearing. Without the count,
        // `text "A" text "B"` reads the second element as an argument to the
        // first; without the ordering, `stack profile:dome` followed by a
        // sibling `text` reads the sibling as the stack's argument.
        let mut args = Vec::new();
        if self.starts_positional() {
            args.push(self.expr()?);
        }
        let (props, body) = self.props_and_body()?;
        Ok(Item::Element(Element { name, args, props, body, span }))
    }

    fn if_item(&mut self) -> Result<Item, Diag> {
        self.bump();
        let cond = self.expr()?;
        let then = self.block()?;
        let otherwise = if self.eat_word("else") {
            if self.at_word("if") {
                vec![self.if_item()?]
            } else {
                self.block()?
            }
        } else {
            Vec::new()
        };
        Ok(Item::If { cond, then, otherwise })
    }

    /// Whether the current token begins a positional argument.
    ///
    /// An identifier qualifies -- `text m` inside a `for` is the case -- but
    /// only when it is neither a property name nor a flag, which is the same
    /// test [`Parser::props_and_body`] uses to decide where the properties
    /// stop.
    fn starts_positional(&self) -> bool {
        match self.peek() {
            Tok::Str(_) | Tok::Hex(_) | Tok::Num(..) => true,
            Tok::Ident(w) => {
                !matches!(self.peek_at(1), Tok::Sym(":"))
                    && !FLAGS.contains(&w.as_str())
                    && !ITEM_KEYWORDS.contains(&w.as_str())
                    && w != "true"
                    && w != "false"
            }
            _ => false,
        }
    }

    /// Properties, then an optional `{ ... }` body.
    ///
    /// The ambiguity this resolves: after `row gap:4`, a following identifier
    /// could be another property used as a flag (`clip`) or the start of a
    /// sibling element. It is a flag only when what follows it cannot continue
    /// an element -- so `clip {` is a flag before a body, `clip albedo:#111`
    /// is a flag, and a name that begins a line of its own inside a block is
    /// only reached through `item`, never here.
    fn props_and_body(&mut self) -> Result<(Vec<Prop>, Vec<Item>), Diag> {
        let mut props = Vec::new();
        loop {
            match self.peek() {
                Tok::Ident(w) if !ITEM_KEYWORDS.contains(&w.as_str()) => {
                    // `name:` is unambiguously a property, and a bare name is
                    // one only if it is a known flag. See FLAGS for why that
                    // list has to be closed.
                    if matches!(self.peek_at(1), Tok::Sym(":")) || FLAGS.contains(&w.as_str()) {
                        props.push(self.prop()?);
                        continue;
                    }
                    break;
                }
                _ => break,
            }
        }
        let body = if self.at_sym("{") { self.block()? } else { Vec::new() };
        Ok((props, body))
    }

    fn prop(&mut self) -> Result<Prop, Diag> {
        let (name, name_span) = self.ident()?;
        if self.eat_sym(":") {
            let value = self.expr()?;
            Ok(Prop { name, value, name_span })
        } else {
            // A property with no value is `true`, so `clip`, `square` and
            // `normalize` read as flags.
            Ok(Prop { name, value: Expr::new(ExprKind::Bool(true), name_span), name_span })
        }
    }

    // -- expressions ------------------------------------------------------

    pub fn expr(&mut self) -> Result<Expr, Diag> {
        self.range()
    }

    fn range(&mut self) -> Result<Expr, Diag> {
        let lo = self.or()?;
        if self.at_sym("..") {
            self.bump();
            let hi = self.or()?;
            let span = lo.span.to(hi.span);
            return Ok(Expr::new(ExprKind::Range(Box::new(lo), Box::new(hi)), span));
        }
        Ok(lo)
    }

    fn or(&mut self) -> Result<Expr, Diag> {
        self.binary(0)
    }

    /// Precedence climbing. Lowest binds loosest.
    fn binary(&mut self, level: usize) -> Result<Expr, Diag> {
        const LEVELS: &[&[&str]] = &[
            &["||"],
            &["&&"],
            &["==", "!=", "<", "<=", ">", ">="],
            &["+", "-"],
            &["*", "/"],
        ];
        if level >= LEVELS.len() {
            return self.unary();
        }
        let mut lhs = self.binary(level + 1)?;
        while let Tok::Sym(op) = *self.peek() {
            if !LEVELS[level].contains(&op) {
                break;
            }
            self.bump();
            let rhs = self.binary(level + 1)?;
            let span = lhs.span.to(rhs.span);
            lhs = Expr::new(ExprKind::Binary(op, Box::new(lhs), Box::new(rhs)), span);
        }
        Ok(lhs)
    }

    fn unary(&mut self) -> Result<Expr, Diag> {
        let span = self.span();
        if self.at_sym("-") {
            self.bump();
            let e = self.unary()?;
            let span = span.to(e.span);
            return Ok(Expr::new(ExprKind::Unary("-", Box::new(e)), span));
        }
        if self.at_word("not") {
            self.bump();
            let e = self.unary()?;
            let span = span.to(e.span);
            return Ok(Expr::new(ExprKind::Unary("not", Box::new(e)), span));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<Expr, Diag> {
        let mut e = self.primary()?;
        loop {
            if self.at_sym(".") {
                self.bump();
                let (name, sp) = self.ident()?;
                let span = e.span.to(sp);
                e = Expr::new(ExprKind::Field(Box::new(e), name), span);
                continue;
            }
            if self.at_sym("[") {
                self.bump();
                let idx = self.expr()?;
                let sp = self.expect_sym("]")?;
                let span = e.span.to(sp);
                e = Expr::new(ExprKind::Index(Box::new(e), Box::new(idx)), span);
                continue;
            }
            break;
        }
        Ok(e)
    }

    fn primary(&mut self) -> Result<Expr, Diag> {
        let span = self.span();
        match self.peek().clone() {
            Tok::Num(v, u) => {
                self.bump();
                Ok(Expr::new(ExprKind::Num(v, u), span))
            }
            Tok::Hex(v) => {
                self.bump();
                Ok(Expr::new(ExprKind::Hex(v), span))
            }
            Tok::Str(s) => {
                self.bump();
                self.interpolate(&s, span)
            }
            Tok::Sym("(") => {
                self.bump();
                let first = self.expr()?;
                // `(a, b)` is a list, which is how `size:(40, 40)` and
                // `padding:(8, 4)` are written.
                if self.at_sym(",") {
                    let mut items = vec![first];
                    while self.eat_sym(",") {
                        items.push(self.expr()?);
                    }
                    let end = self.expect_sym(")")?;
                    return Ok(Expr::new(ExprKind::List(items), span.to(end)));
                }
                self.expect_sym(")")?;
                Ok(first)
            }
            Tok::Sym("[") => {
                self.bump();
                let mut items = Vec::new();
                while !self.at_sym("]") {
                    if matches!(self.peek(), Tok::Eof) {
                        return Err(self.err("expected `]`"));
                    }
                    // Parentheses are erased by the time an expression comes
                    // back, so whether this element had any is a question
                    // about the token it started on.
                    let parenthesised = self.at_sym("(");
                    let item = self.expr()?;
                    // A required comma catches `[1 2 3]`, but not the case
                    // that made it required: a `-` glues two elements into one
                    // subtraction and the list simply comes out shorter, with
                    // nothing downstream able to tell. So a bare sum is not an
                    // element -- parenthesise it and the ambiguity is gone.
                    if let ExprKind::Binary(op @ ("+" | "-"), ..) = item.kind
                        && !parenthesised
                    {
                        return Err(Diag::new(
                            item.span,
                            format!("a list element that is a `{op}` must be parenthesised"),
                        )
                        .note(
                            "`[0.02 -0.05]` is one element and a subtraction; write \
                             `[0.02, -0.05]` for two numbers or `[(0.02 - 0.05)]` for \
                             the difference",
                        ));
                    }
                    items.push(item);
                    self.separator("]", "list element")?;
                }
                let end = self.expect_sym("]")?;
                Ok(Expr::new(ExprKind::List(items), span.to(end)))
            }
            Tok::Sym("{") => {
                self.bump();
                let mut fields = Vec::new();
                while !self.at_sym("}") {
                    if matches!(self.peek(), Tok::Eof) {
                        return Err(self.err("expected `}`"));
                    }
                    let (name, _) = self.ident()?;
                    self.expect_sym(":")?;
                    fields.push((name, self.expr()?));
                    self.eat_sym(",");
                }
                let end = self.expect_sym("}")?;
                Ok(Expr::new(ExprKind::Record(fields), span.to(end)))
            }
            Tok::Ident(w) => {
                if w == "true" || w == "false" {
                    self.bump();
                    return Ok(Expr::new(ExprKind::Bool(w == "true"), span));
                }
                if w == "if" {
                    self.bump();
                    let cond = self.expr()?;
                    self.expect_sym("{")?;
                    let a = self.expr()?;
                    self.expect_sym("}")?;
                    if !self.eat_word("else") {
                        return Err(self
                            .err("expected `else`")
                            .note("an `if` in a value position must produce a value either way"));
                    }
                    self.expect_sym("{")?;
                    let b = self.expr()?;
                    let end = self.expect_sym("}")?;
                    return Ok(Expr::new(
                        ExprKind::Cond(Box::new(cond), Box::new(a), Box::new(b)),
                        span.to(end),
                    ));
                }
                self.bump();
                if self.at_sym("(") {
                    self.bump();
                    let mut args = Vec::new();
                    while !self.at_sym(")") {
                        if matches!(self.peek(), Tok::Eof) {
                            return Err(self.err("expected `)`"));
                        }
                        args.push(self.expr()?);
                        self.separator(")", "argument")?;
                    }
                    let end = self.expect_sym(")")?;
                    return Ok(Expr::new(ExprKind::Call(w, args), span.to(end)));
                }
                Ok(Expr::new(ExprKind::Name(w), span))
            }
            _ => Err(self.err("expected a value")),
        }
    }

    /// Split `"{db} dB"` into literal parts and the expressions between them.
    ///
    /// Reparsed from the string's *contents*, so a span inside a hole points
    /// into the string token rather than at the whole literal. Good enough:
    /// the hole is short and the token is named.
    fn interpolate(&mut self, s: &str, span: Span) -> Result<Expr, Diag> {
        if !s.contains('{') {
            return Ok(Expr::new(
                ExprKind::Str { parts: vec![s.to_string()], holes: Vec::new() },
                span,
            ));
        }
        let mut parts = vec![String::new()];
        let mut holes = Vec::new();
        let mut rest = s;
        while let Some(open) = rest.find('{') {
            parts.last_mut().expect("one part").push_str(&rest[..open]);
            let after = &rest[open + 1..];
            let close = after.find('}').ok_or_else(|| {
                Diag::new(span, "an interpolation is opened with `{` and never closed")
            })?;
            let inner = &after[..close];
            let mut sub = Parser { t: lex(inner).map_err(|e| Diag::new(span, e.message))?, i: 0 };
            let mut e = sub.expr().map_err(|e| Diag::new(span, e.message))?;
            e.span = span;
            holes.push(e);
            parts.push(String::new());
            rest = &after[close + 1..];
        }
        parts.last_mut().expect("one part").push_str(rest);
        Ok(Expr::new(ExprKind::Str { parts, holes }, span))
    }
}

/// Parse a bare expression, for tests and for `--set`-style overrides.
pub fn parse_expr(src: &str) -> Result<Expr, Diag> {
    let mut p = Parser { t: lex(src)?, i: 0 };
    let e = p.expr()?;
    match p.peek() {
        Tok::Eof => Ok(e),
        _ => Err(p.err("expected the end of the expression")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(src: &str) -> Document {
        parse(src).unwrap_or_else(|e| panic!("{}", e.render("t.fui", src)))
    }

    #[test]
    fn the_smallest_complete_document_parses() {
        // §2 of the language doc, verbatim.
        let d = doc(r#"
model { gain: 0.5 }

scene 200 x 200 albedo:theme.bg {
    column pin:0 justify:center align:center {
        knob id:gain bind:model.gain label:"GAIN"
             accent:theme.accent_input size:100px range:-36db .. 36db
    }
}
"#);
        assert_eq!(d.model.len(), 1);
        let scene = d.scene.expect("a scene");
        assert_eq!(scene.props.len(), 1);
        let Item::Element(col) = &scene.body[0] else { panic!() };
        assert_eq!(col.name, "column");
        assert_eq!(col.props.len(), 3);
        let Item::Element(knob) = &col.body[0] else { panic!() };
        assert_eq!(knob.name, "knob");
        assert_eq!(knob.props.len(), 6);
    }

    #[test]
    fn siblings_are_not_read_as_arguments() {
        // The parser's one real ambiguity. `text "A" text "B"` has to be two
        // elements, not one element with a name for an argument.
        let d = doc(r#"scene 10 x 10 { text "A" text "B" }"#);
        let body = &d.scene.unwrap().body;
        assert_eq!(body.len(), 2);
        for (i, want) in ["A", "B"].iter().enumerate() {
            let Item::Element(e) = &body[i] else { panic!() };
            assert_eq!(e.name, "text");
            let ExprKind::Str { parts, .. } = &e.args[0].kind else { panic!() };
            assert_eq!(parts[0], *want);
        }
    }

    #[test]
    fn a_flag_property_is_true_and_a_body_still_follows() {
        let d = doc("scene 10 x 10 { row clip gap:4 { } }");
        let Item::Element(row) = &d.scene.unwrap().body[0] else { panic!() };
        assert_eq!(row.props.len(), 2);
        assert!(matches!(row.props[0].value.kind, ExprKind::Bool(true)));
    }

    #[test]
    fn for_and_if_and_let() {
        let d = doc(r#"
scene 10 x 10 {
    let n = 3
    for (i, p) in params { text p.label }
    if model.tab == 0 { text "a" } else if model.tab == 1 { text "b" } else { text "c" }
}
"#);
        let body = d.scene.unwrap().body;
        assert!(matches!(body[0], Item::Let(..)));
        let Item::For { index, binding, .. } = &body[1] else { panic!() };
        assert_eq!(index.as_deref(), Some("i"));
        assert_eq!(binding, "p");
        let Item::If { otherwise, .. } = &body[2] else { panic!() };
        assert!(matches!(otherwise[0], Item::If { .. }), "else-if should nest");
    }

    #[test]
    fn precedence_and_ranges() {
        let e = parse_expr("1 + 2 * 3").unwrap();
        let ExprKind::Binary("+", _, rhs) = &e.kind else { panic!("{:?}", e.kind) };
        assert!(matches!(rhs.kind, ExprKind::Binary("*", ..)));

        let e = parse_expr("0.01 .. 200").unwrap();
        assert!(matches!(e.kind, ExprKind::Range(..)));
        // A range binds looser than arithmetic, so this is one range.
        let e = parse_expr("1 + 1 .. 8 * 2").unwrap();
        let ExprKind::Range(lo, hi) = &e.kind else { panic!("{:?}", e.kind) };
        assert!(matches!(lo.kind, ExprKind::Binary("+", ..)));
        assert!(matches!(hi.kind, ExprKind::Binary("*", ..)));
    }

    #[test]
    fn a_conditional_expression_is_a_value() {
        // Without this a lit button has to duplicate its whole body: it varies
        // brush, text colour and surface all on `active`.
        let e = parse_expr("if active { theme.accent } else { theme.bg }").unwrap();
        assert!(matches!(e.kind, ExprKind::Cond(..)));
    }

    #[test]
    fn interpolation_splits_into_parts_and_holes() {
        let e = parse_expr(r#""{db} dB and {x}""#).unwrap();
        let ExprKind::Str { parts, holes } = &e.kind else { panic!() };
        assert_eq!(parts, &["", " dB and ", ""]);
        assert_eq!(holes.len(), 2);
        assert_eq!(parts.len(), holes.len() + 1);
    }

    #[test]
    fn lists_records_and_tuples() {
        assert!(matches!(parse_expr("[1, 2, 3]").unwrap().kind, ExprKind::List(_)));
        // A trailing comma is fine, so a table can be edited a line at a time.
        assert!(matches!(parse_expr("[1, 2, 3,]").unwrap().kind, ExprKind::List(_)));
        assert!(matches!(parse_expr("(40, 40)").unwrap().kind, ExprKind::List(_)));
        // A parenthesised single expression is not a list.
        assert!(matches!(parse_expr("(1 + 2)").unwrap().kind, ExprKind::Binary(..)));
        // A record's fields are separated by their own names, so the comma
        // between them stays optional.
        let ExprKind::Record(f) = parse_expr(r#"{ label: "ATK" unit: "ms" }"#).unwrap().kind else {
            panic!()
        };
        assert_eq!(f.len(), 2);
    }

    #[test]
    fn a_list_element_needs_the_comma_after_it() {
        let d = parse_expr("[1 2 3]").unwrap_err();
        assert!(d.message.contains("expected `,`"), "{}", d.message);
        assert!(d.notes.iter().any(|n| n.contains("subtraction")), "{:?}", d.notes);
    }

    #[test]
    fn a_sum_is_not_a_list_element() {
        // The case the comma exists for, and the one a comma alone cannot
        // catch: `-` glues two elements into one subtraction, the list comes
        // out shorter, and nothing downstream can tell. A waveform written
        // this way came out as noise.
        let d = parse_expr("[0.02 -0.05]").unwrap_err();
        assert!(d.message.contains("must be parenthesised"), "{}", d.message);
        assert!(d.notes.iter().any(|n| n.contains("[0.02, -0.05]")), "{:?}", d.notes);

        let two = parse_expr("[0.02, -0.05]").unwrap();
        let ExprKind::List(xs) = two.kind else { panic!() };
        assert_eq!(xs.len(), 2);
        // And the difference is still expressible, said out loud.
        let one = parse_expr("[(0.02 - 0.05)]").unwrap();
        let ExprKind::List(xs) = one.kind else { panic!() };
        assert_eq!(xs.len(), 1);
    }

    #[test]
    fn a_call_argument_needs_one_too() {
        assert!(parse_expr("clamp(x 0 1)").is_err());
        assert!(parse_expr("clamp(x, 0, 1)").is_ok());
        // One argument needs no separator, which is every tagged value.
        assert!(parse_expr("bevel(2px)").is_ok());
    }

    #[test]
    fn the_four_top_level_blocks() {
        let d = doc(r#"
lighting { key_azimuth: -25deg normalize }
materials { machined { roughness: 0.35 metallic: 1.0 } }
palette { chassis: albedo #343434  warning: emission #ff8a65 }
model { input: 0.5 bypass: false }
"#);
        assert_eq!(d.lighting.len(), 2);
        assert!(matches!(d.lighting[1].value.kind, ExprKind::Bool(true)), "`normalize` is a flag");
        assert_eq!(d.materials.len(), 1);
        assert_eq!(d.palette.len(), 2);
        assert_eq!(d.palette[0].1, PaletteKind::Albedo);
        assert_eq!(d.palette[1].1, PaletteKind::Emission);
        assert_eq!(d.model.len(), 2);
    }

    #[test]
    fn a_palette_entry_must_declare_which_kind_of_colour_it_is() {
        let e = parse("palette { warning: #ff8a65 }").unwrap_err();
        assert!(e.message.contains("`albedo` or `emission`"), "{}", e.message);
    }

    #[test]
    fn an_unknown_top_level_block_suggests_a_real_one() {
        let e = parse("lightning { }").unwrap_err();
        assert!(e.notes.iter().any(|n| n.contains("lighting")), "{:?}", e.notes);
    }

    #[test]
    fn errors_point_at_the_token() {
        let src = "scene 10 x 10 { row gap: }";
        let e = parse(src).unwrap_err();
        assert_eq!(&src[e.span.start..e.span.end], "}");
    }
}
