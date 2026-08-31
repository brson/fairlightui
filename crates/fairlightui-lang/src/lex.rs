//! Tokens, each carrying its span.

use crate::diag::{Diag, Span};

/// A dimension's unit. A bare number carries [`Unit::None`] and means logical
/// pixels wherever a length is wanted, which is §3.2's rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    None,
    Px,
    Pct,
    Db,
    Deg,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Tok {
    Num(f32, Unit),
    Str(String),
    /// A `#rrggbb` literal. What it *means* is decided by the property that
    /// takes it, which is why it is not a colour yet.
    Hex(u32),
    Ident(String),
    /// Punctuation and operators, interned as a static so matching is cheap.
    Sym(&'static str),
    Eof,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
}

/// Multi-character symbols, longest first so `..` beats `.` and `<=` beats `<`.
const SYMBOLS: &[&str] = &[
    "..", "==", "!=", "<=", ">=", "&&", "||", "{", "}", "[", "]", "(", ")", ":", ",", ".", "+",
    "-", "*", "/", "<", ">", "=",
];

pub fn lex(src: &str) -> Result<Vec<Token>, Diag> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();

    while i < b.len() {
        // Whitespace and comments.
        if b[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"//") {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b[i..].starts_with(b"/*") {
            let start = i;
            i += 2;
            loop {
                if i + 1 >= b.len() {
                    return Err(Diag::new(Span::new(start, b.len()), "unterminated block comment"));
                }
                if b[i] == b'*' && b[i + 1] == b'/' {
                    i += 2;
                    break;
                }
                i += 1;
            }
            continue;
        }

        let start = i;

        // Numbers. A leading `-` is handled by the parser as a unary operator,
        // not here, so `a-1` lexes as three tokens rather than two.
        if b[i].is_ascii_digit() || (b[i] == b'.' && i + 1 < b.len() && b[i + 1].is_ascii_digit()) {
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            // A `.` only continues the number if a digit follows, so `0..8` is
            // a range and not a malformed float.
            if i + 1 < b.len() && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                i += 1;
                while i < b.len() && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            let text = &src[start..i];
            let value: f32 = text
                .parse()
                .map_err(|_| Diag::new(Span::new(start, i), format!("`{text}` is not a number")))?;

            let unit_start = i;
            while i < b.len() && b[i].is_ascii_alphabetic() {
                i += 1;
            }
            let unit = match &src[unit_start..i] {
                "" => Unit::None,
                "px" => Unit::Px,
                "db" => Unit::Db,
                "deg" => Unit::Deg,
                other => {
                    return Err(Diag::new(
                        Span::new(unit_start, i),
                        format!("`{other}` is not a unit"),
                    )
                    .note("units are px, %, db and deg"));
                }
            };
            let unit = if unit == Unit::None && i < b.len() && b[i] == b'%' {
                i += 1;
                Unit::Pct
            } else {
                unit
            };
            out.push(Token { tok: Tok::Num(value, unit), span: Span::new(start, i) });
            continue;
        }

        // Identifiers. `-` is allowed inside one so `matte-plastic` is a name,
        // which is how material names are written throughout the theme.
        if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            while i < b.len()
                && (b[i].is_ascii_alphanumeric()
                    || b[i] == b'_'
                    // Only when a letter follows, so `a-1` still subtracts.
                    || (b[i] == b'-' && i + 1 < b.len() && b[i + 1].is_ascii_alphabetic()))
            {
                i += 1;
            }
            out.push(Token {
                tok: Tok::Ident(src[start..i].to_string()),
                span: Span::new(start, i),
            });
            continue;
        }

        if b[i] == b'#' {
            i += 1;
            let digits = i;
            while i < b.len() && b[i].is_ascii_hexdigit() {
                i += 1;
            }
            if i - digits != 6 {
                return Err(Diag::new(Span::new(start, i), "a colour is `#` and six hex digits"));
            }
            let v = u32::from_str_radix(&src[digits..i], 16).expect("six hex digits");
            out.push(Token { tok: Tok::Hex(v), span: Span::new(start, i) });
            continue;
        }

        if b[i] == b'"' {
            i += 1;
            let mut s = String::new();
            loop {
                if i >= b.len() || b[i] == b'\n' {
                    return Err(Diag::new(Span::new(start, i), "unterminated string"));
                }
                match b[i] {
                    b'"' => {
                        i += 1;
                        break;
                    }
                    b'\\' if i + 1 < b.len() => {
                        s.push(match b[i + 1] {
                            b'n' => '\n',
                            b't' => '\t',
                            c => c as char,
                        });
                        i += 2;
                    }
                    _ => {
                        let ch = src[i..].chars().next().expect("in bounds");
                        s.push(ch);
                        i += ch.len_utf8();
                    }
                }
            }
            out.push(Token { tok: Tok::Str(s), span: Span::new(start, i) });
            continue;
        }

        match SYMBOLS.iter().find(|s| src[i..].starts_with(**s)) {
            Some(sym) => {
                i += sym.len();
                out.push(Token { tok: Tok::Sym(sym), span: Span::new(start, i) });
            }
            None => {
                let ch = src[i..].chars().next().expect("in bounds");
                return Err(Diag::new(
                    Span::new(start, start + ch.len_utf8()),
                    format!("`{ch}` means nothing here"),
                ));
            }
        }
    }

    out.push(Token { tok: Tok::Eof, span: Span::new(src.len(), src.len()) });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toks(src: &str) -> Vec<Tok> {
        lex(src).unwrap().into_iter().map(|t| t.tok).collect()
    }

    #[test]
    fn dimensions_carry_their_unit() {
        assert_eq!(
            toks("4 0.85 200px 50% -36db 55deg"),
            vec![
                Tok::Num(4.0, Unit::None),
                Tok::Num(0.85, Unit::None),
                Tok::Num(200.0, Unit::Px),
                Tok::Num(50.0, Unit::Pct),
                Tok::Sym("-"),
                Tok::Num(36.0, Unit::Db),
                Tok::Num(55.0, Unit::Deg),
                Tok::Eof,
            ]
        );
    }

    #[test]
    fn a_range_of_integers_is_not_a_malformed_float() {
        // `0..8` has to be three tokens. Consuming the first `.` into the
        // number is the obvious lexer bug here and it makes `for i in 0 .. 8`
        // fail in a way that points at the wrong thing.
        assert_eq!(
            toks("0..8"),
            vec![Tok::Num(0.0, Unit::None), Tok::Sym(".."), Tok::Num(8.0, Unit::None), Tok::Eof]
        );
    }

    #[test]
    fn a_hyphen_joins_a_name_but_still_subtracts() {
        assert_eq!(toks("matte-plastic"), vec![Tok::Ident("matte-plastic".into()), Tok::Eof]);
        assert_eq!(
            toks("a-1"),
            vec![Tok::Ident("a".into()), Tok::Sym("-"), Tok::Num(1.0, Unit::None), Tok::Eof]
        );
    }

    #[test]
    fn comments_and_strings() {
        assert_eq!(toks("// gone\n\"kept\" /* gone */ 1"), vec![
            Tok::Str("kept".into()),
            Tok::Num(1.0, Unit::None),
            Tok::Eof
        ]);
    }

    #[test]
    fn a_colour_is_six_digits_and_says_so_otherwise() {
        assert_eq!(toks("#4fc3f7"), vec![Tok::Hex(0x4fc3f7), Tok::Eof]);
        let e = lex("#fff").unwrap_err();
        assert!(e.message.contains("six hex digits"), "{}", e.message);
    }

    #[test]
    fn spans_point_at_the_token() {
        let src = "stack albedo:#3f3f3f";
        let t = lex(src).unwrap();
        let hex = t.iter().find(|t| matches!(t.tok, Tok::Hex(_))).unwrap();
        assert_eq!(&src[hex.span.start..hex.span.end], "#3f3f3f");
    }

    #[test]
    fn an_unknown_unit_is_reported_rather_than_swallowed() {
        let e = lex("12em").unwrap_err();
        assert!(e.message.contains("`em` is not a unit"), "{}", e.message);
    }
}
