//! Classifying a document's text for syntax highlighting.
//!
//! The text is lexed by bcts, as [`crate::parse`] lexes it, so a comment or a
//! string is where the parser thinks it is. Words are then classified by their
//! neighbours, as `fairlightui-mode.el` does with regexps: a name against a
//! brace is an element, a name against an `=` is a property, and so on. Nothing
//! is resolved, so a document that does not parse still highlights.
//!
//! An element is known by its brace, so a component highlights as a built-in
//! one does, and the functions and units are the language's own tables,
//! [`FUNCTIONS`] and [`Unit::from_suffix`], so a new one is highlighted
//! without anything here changing.

use std::ops::Range;

use bcts as bct;
use bct::input::Source;
use bct::lexer::{self, Sigil, Token, TokenKind};

use crate::env::FUNCTIONS;
use crate::unit::Unit;

/// What a run of text is, for choosing its colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Comment,
    /// A string literal, outside its holes.
    String,
    /// A `{expr}` hole in a string, braces included.
    Interpolation,
    Number,
    /// The suffix of a number, `px` in `8px`.
    Unit,
    /// `#rrggbb`.
    Color,
    /// `true` and `false`.
    Constant,
    /// The words of the grammar, and the top-level blocks.
    Keyword,
    /// An element, built in or a component, at its brace.
    Element,
    /// A property or record field before its `=` or its type's `:`, and a
    /// flag.
    Property,
    /// A call to one of the built-in functions.
    Function,
    /// `theme` and `model` as the roots of a path, and the names in scope
    /// everywhere.
    Builtin,
}

impl Class {
    /// A short, stable name, for a CSS class.
    pub fn name(self) -> &'static str {
        match self {
            Class::Comment => "comment",
            Class::String => "string",
            Class::Interpolation => "interp",
            Class::Number => "number",
            Class::Unit => "unit",
            Class::Color => "color",
            Class::Constant => "constant",
            Class::Keyword => "keyword",
            Class::Element => "element",
            Class::Property => "property",
            Class::Function => "function",
            Class::Builtin => "builtin",
        }
    }
}

/// A classified run of the text, by byte range.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Highlight {
    pub span: Range<usize>,
    pub class: Class,
}

/// The top-level blocks, each a name before a brace.
const BLOCKS: &[&str] = &["lighting", "materials", "palette", "theme", "model", "props", "events", "scene"];

/// Words that are grammar wherever they appear.
const KEYWORDS: &[&str] = &["if", "else", "for", "in", "and", "or", "not", "let", "use", "as", "children", "component", "defs", "self"];

/// Names in scope everywhere: the time, the window, the text scale, and the
/// state of the control around them.
const AMBIENT: &[&str] = &["t", "window", "text_scale", "pressed", "hovered", "enabled"];

/// Classify `src`.
///
/// The runs are in order and do not overlap. Text in none of them, which is
/// whitespace, punctuation and names that are only names, is plain.
pub fn highlight(src: &str) -> Vec<Highlight> {
    let db = bct::Database::default();
    let source = Source::new(&db, src.to_string());
    let toks: Vec<&Token> = lexer::lex(&db, source).tokens(&db).iter().collect();

    let text = |t: &Token| &src[t.span()];
    let sigil = |i: usize| match toks.get(i).map(|t| t.kind) {
        Some(TokenKind::Sigil(s)) => Some(s),
        _ => None,
    };
    // Whether no line ends between two adjacent tokens.
    let same_line = |_a: usize, b: usize| !toks[b].newline_before;
    let touching = |a: usize, b: usize| toks[a].span().end == toks[b].span().start;

    // The lexer makes no tokens of comments, so they are found in the gaps
    // it skipped, which hold nothing else but whitespace.
    let mut out = Vec::new();
    let mut gap_start = 0;
    for tok in &toks {
        comments(src, gap_start..tok.span().start, &mut out);
        gap_start = tok.span().end;
    }
    comments(src, gap_start..src.len(), &mut out);

    let mut i = 0;
    while i < toks.len() {
        let tok = toks[i];
        let word = text(tok);
        let next = sigil(i + 1);
        let push = |out: &mut Vec<Highlight>, span: Range<usize>, class| out.push(Highlight { span, class });

        match tok.kind {
            TokenKind::String => string(word, tok.span().start, &mut out),
            TokenKind::Sigil(Sigil::Hash) => {
                if let Some(hex) = toks.get(i + 1).filter(|_| touching(i, i + 1))
                    && text(hex).len() == 6
                    && text(hex).bytes().all(|b| b.is_ascii_hexdigit())
                {
                    push(&mut out, tok.span().start..hex.span().end, Class::Color);
                    i += 1;
                }
            }
            TokenKind::Word if word.starts_with(|c: char| c.is_ascii_digit()) => {
                // `1.5ms` is three tokens; the fraction carries the unit.
                let mut end = i;
                if sigil(i + 1) == Some(Sigil::Dot)
                    && toks.get(i + 2).is_some_and(|t| text(t).starts_with(|c: char| c.is_ascii_digit()))
                    && touching(i, i + 1)
                    && touching(i + 1, i + 2)
                {
                    end = i + 2;
                }
                number(src, toks[i].span().start..toks[end].span().end, &mut out);
                i = end;
            }
            TokenKind::Word => {
                let prev = i.checked_sub(1).and_then(&sigil);
                let after_dot = prev == Some(Sigil::Dot);
                let class = if after_dot {
                    None
                } else if next == Some(Sigil::BraceOpen) {
                    Some(if BLOCKS.contains(&word) { Class::Keyword } else { Class::Element })
                } else if word == "theme"
                    && toks.get(i + 1).is_some_and(|t| t.kind == TokenKind::Word)
                    && sigil(i + 2) == Some(Sigil::BraceOpen)
                {
                    // `theme light { … }`, a scheme.
                    Some(Class::Keyword)
                } else if (word == "in" || word == "out")
                    && toks.get(i + 1).is_some_and(|t| t.kind == TokenKind::Word)
                    && matches!(sigil(i + 2), Some(Sigil::Equals | Sigil::Colon))
                {
                    // `in fresh: int = 0`, a model slot's direction.
                    Some(Class::Keyword)
                } else if matches!(prev, Some(Sigil::Colon | Sigil::Pipe)) {
                    // A type, `fresh: int` or `start | center`: the only
                    // places those two are written.
                    None
                } else if KEYWORDS.contains(&word) || (word == "key" && for_before(&toks, i, &text, &same_line)) {
                    Some(Class::Keyword)
                } else if word == "true" || word == "false" {
                    Some(Class::Constant)
                } else if matches!(next, Some(Sigil::Equals | Sigil::Colon)) {
                    Some(Class::Property)
                } else if next == Some(Sigil::ParenOpen) && FUNCTIONS.contains(&word) {
                    Some(Class::Function)
                } else if ((word == "theme" || word == "model") && matches!(next, Some(Sigil::Dot | Sigil::BracketOpen)))
                    || AMBIENT.contains(&word)
                {
                    Some(Class::Builtin)
                } else if is_flag(&toks, i, &sigil, &same_line) {
                    Some(Class::Property)
                } else {
                    None
                };
                if let Some(class) = class {
                    push(&mut out, tok.span(), class);
                }
            }
            _ => {}
        }
        i += 1;
    }

    out.sort_by_key(|h| h.span.start);
    out
}

/// Whether the word at `i` follows a `for` on its line, as `key` does.
fn for_before<'a>(
    toks: &[&Token],
    i: usize,
    text: &impl Fn(&Token) -> &'a str,
    same_line: &impl Fn(usize, usize) -> bool,
) -> bool {
    let mut j = i;
    while j > 0 && same_line(j - 1, j) {
        j -= 1;
        if text(toks[j]) == "for" {
            return true;
        }
    }
    false
}

/// Whether the word at `i` is a whole member on its own, inside a brace.
///
/// There is no list of flags: a bare name is `= true` wherever a member may
/// go, so a flag is known by its position.
fn is_flag(
    toks: &[&Token],
    i: usize,
    sigil: &impl Fn(usize) -> Option<Sigil>,
    same_line: &impl Fn(usize, usize) -> bool,
) -> bool {
    let opens = i > 0
        && (!same_line(i - 1, i)
            || matches!(sigil(i - 1), Some(Sigil::BraceOpen | Sigil::Semicolon | Sigil::Comma)));
    let closes = i + 1 == toks.len()
        || !same_line(i, i + 1)
        || matches!(sigil(i + 1), Some(Sigil::BraceClose | Sigil::Semicolon | Sigil::Comma));
    opens && closes && enclosing_is_brace(toks, i)
}

/// Whether the innermost bracket around the token at `i` is a brace.
fn enclosing_is_brace(toks: &[&Token], i: usize) -> bool {
    let mut depth = 0usize;
    for tok in toks[..i].iter().rev() {
        let TokenKind::Sigil(s) = tok.kind else { continue };
        match s {
            Sigil::BraceClose | Sigil::ParenClose | Sigil::BracketClose => depth += 1,
            Sigil::BraceOpen | Sigil::ParenOpen | Sigil::BracketOpen if depth > 0 => depth -= 1,
            Sigil::BraceOpen => return true,
            Sigil::ParenOpen | Sigil::BracketOpen => return false,
            _ => {}
        }
    }
    false
}

/// The comments in `gap`, text the lexer skipped.
///
/// A gap holds only whitespace and comments: an unclosed block comment is an
/// error token, so one here is closed before the gap ends.
fn comments(src: &str, gap: Range<usize>, out: &mut Vec<Highlight>) {
    let mut at = gap.start;
    while at < gap.end {
        let rest = &src[at..gap.end];
        let c = rest.chars().next().expect("the gap is not empty");
        let len = if c.is_whitespace() {
            at += c.len_utf8();
            continue;
        } else if rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else if rest.starts_with("/*") {
            block_comment(rest)
        } else {
            unreachable!("the lexer skipped `{c}`, which is neither whitespace nor a comment");
        };
        out.push(Highlight { span: at..at + len, class: Class::Comment });
        at += len;
    }
}

/// The length of the block comment `text` begins with, which nests.
fn block_comment(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut at = 0;
    while at + 1 < bytes.len() {
        match (bytes[at], bytes[at + 1]) {
            (b'/', b'*') => {
                depth += 1;
                at += 2;
            }
            (b'*', b'/') => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return at;
                }
            }
            _ => at += 1,
        }
    }
    unreachable!("an unclosed block comment is an error token, not a gap");
}

/// A number, and the unit it carries.
fn number(src: &str, span: Range<usize>, out: &mut Vec<Highlight>) {
    let lit = &src[span.clone()];
    let digits = lit.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '_')).unwrap_or(lit.len());
    if digits < lit.len() && Unit::from_suffix(&lit[digits..]).is_some() {
        out.push(Highlight { span: span.start..span.start + digits, class: Class::Number });
        out.push(Highlight { span: span.start + digits..span.end, class: Class::Unit });
    } else {
        out.push(Highlight { span, class: Class::Number });
    }
}

/// A string literal starting at `at`, split around its `{expr}` holes.
fn string(raw: &str, at: usize, out: &mut Vec<Highlight>) {
    let bytes = raw.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            // An escape, `\u{301}` among them, so its brace is not a hole.
            b'\\' => {
                i += 2;
                if bytes.get(i - 1) == Some(&b'u') && bytes.get(i) == Some(&b'{') {
                    while i < bytes.len() && bytes[i] != b'}' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'{' => {
                let Some(len) = raw[i..].find('}') else { break };
                if start < i {
                    out.push(Highlight { span: at + start..at + i, class: Class::String });
                }
                out.push(Highlight { span: at + i..at + i + len + 1, class: Class::Interpolation });
                i += len + 1;
                start = i;
            }
            _ => i += 1,
        }
    }
    if start < bytes.len() {
        out.push(Highlight { span: at + start..at + bytes.len(), class: Class::String });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each classified run as `class:text`, in order.
    fn runs(src: &str) -> Vec<String> {
        highlight(src).iter().map(|h| format!("{}:{}", h.class.name(), &src[h.span.clone()])).collect()
    }

    #[test]
    fn members() {
        let src = "scene {\n  size = (300px, 1.5ms)\n  clip\n  row { gap = 8px; finish = #a0b1c2 }\n}";
        assert_eq!(runs(src), [
            "keyword:scene",
            "property:size", "number:300", "unit:px", "number:1.5", "unit:ms",
            "property:clip",
            "element:row", "property:gap", "number:8", "unit:px", "property:finish", "color:#a0b1c2",
        ]);
    }

    #[test]
    fn expressions() {
        let src = "text { content = \"at {model.n} \\u{301}\"; size = lerp(1, 2, t) }";
        assert_eq!(runs(src), [
            "element:text", "property:content", "string:\"at ", "interp:{model.n}", "string: \\u{301}\"",
            "property:size", "function:lerp", "number:1", "number:2", "builtin:t",
        ]);
    }

    /// A declaration's name is the property, and its type is left plain,
    /// whatever its words are.
    #[test]
    fn declarations() {
        let src = "props { align: start | center = center; n: int = 2 }";
        assert_eq!(runs(src), ["keyword:props", "property:align", "property:n", "number:2"]);
    }

    #[test]
    fn grammar() {
        let src = "// A note.\nuse \"b.fui\" as lib\nmodel { in fresh: number = 0 }\nfor (i, x) in xs key x.id { lib { on = not theme.dark } }";
        assert_eq!(runs(src), [
            "comment:// A note.",
            "keyword:use", "string:\"b.fui\"", "keyword:as",
            "keyword:model", "keyword:in", "property:fresh", "number:0",
            "keyword:for", "keyword:in", "keyword:key",
            "element:lib", "property:on", "keyword:not", "builtin:theme",
        ]);
    }

    /// Comments are found between tokens, block ones nesting, and hide what
    /// is in them.
    #[test]
    fn comments() {
        let src = "/* a /* b */ c */ scene { // x = 1\n  clip /* y */ }\n// end";
        assert_eq!(runs(src), [
            "comment:/* a /* b */ c */", "keyword:scene", "comment:// x = 1",
            "property:clip", "comment:/* y */", "comment:// end",
        ]);
    }

    /// A value alone in a list is not a flag.
    #[test]
    fn not_flags() {
        let src = "let xs = [\n  a\n]";
        assert_eq!(runs(src), ["keyword:let", "property:xs"]);
    }

    /// Every swatch in the repository highlights without overlapping runs.
    #[test]
    fn swatches() {
        let mut dirs = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../swatches")];
        let mut files = Vec::new();
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() { dirs.push(path) } else { files.push(path) }
            }
        }
        for path in files {
            let src = std::fs::read_to_string(path).unwrap();
            let hs = highlight(&src);
            assert!(!hs.is_empty());
            for pair in hs.windows(2) {
                assert!(pair[0].span.end <= pair[1].span.start, "{pair:?}");
            }
        }
    }
}
