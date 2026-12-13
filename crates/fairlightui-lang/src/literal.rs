//! Literals as a tool that rewrites one in place reads and writes them.
//!
//! An editor that changes a literal changes its text, and the document is
//! read again from that text, so what the editor writes must read back as
//! the literal it meant: the same kind, the same unit, the same value.
//! [`Literal::read`] reads a literal with the language's own parser, and
//! [`Literal::write`] writes one so that `read` gives it back exactly, which
//! the tests hold of every kind.

use crate::ast::ExprKind;
use crate::parse::parse_expr;
use crate::unit::Unit;

/// A literal, of each kind the language writes one in.
#[derive(Clone, PartialEq, Debug)]
pub enum Literal {
    /// Digits with no point, no exponent and no unit.
    Int(i64),
    /// A number with a point, an exponent or a unit.
    Num(f32, Unit),
    /// `#rrggbb`.
    Colour(u32),
    Bool(bool),
    /// A string with no holes.
    Str(String),
}

impl Literal {
    /// The literal `text` is.
    ///
    /// Panics when it is not one: a site an explanation calls a literal is.
    pub fn read(text: &str) -> Literal {
        let e = parse_expr(text).unwrap_or_else(|d| panic!("`{text}` is not a literal: {}", d.message));
        match e.kind {
            ExprKind::Int(n) => Literal::Int(n),
            ExprKind::Num(v, u) => Literal::Num(v, u),
            ExprKind::Hex(h) => Literal::Colour(h),
            ExprKind::Bool(b) => Literal::Bool(b),
            ExprKind::Str { parts, holes } if holes.is_empty() => Literal::Str(parts[0].to_string()),
            other => panic!("`{text}` is not a literal: {other:?}"),
        }
    }

    /// The literal written as `like` was, where the language lets it be
    /// written more than one way: a colour in its case.
    ///
    /// A number is written as briefly as reads back as it, and a number
    /// with no unit keeps a point, so it does not read back as a whole one.
    pub fn write(&self, like: &str) -> String {
        match self {
            Literal::Int(n) => n.to_string(),
            Literal::Num(v, u) => {
                assert!(v.is_finite(), "{v} cannot be written");
                // `-0` reads back as nothing, which is what it is.
                let v = if *v == 0.0 { 0.0 } else { *v };
                // An `f32` is shown as the fewest digits that read back as
                // it, and never with an exponent.
                let digits = v.to_string();
                let point = if *u == Unit::None && !digits.contains('.') { ".0" } else { "" };
                format!("{digits}{point}{}", u.as_str())
            }
            Literal::Colour(h) => {
                assert!(*h <= 0xff_ffff, "#{h:x} is more than six digits");
                let text = format!("#{h:06x}");
                if like.chars().any(|c| c.is_ascii_uppercase()) { text.to_uppercase() } else { text }
            }
            Literal::Bool(b) => b.to_string(),
            Literal::Str(s) => {
                let mut out = String::from('"');
                for c in s.chars() {
                    match c {
                        '"' | '\\' | '{' | '}' => {
                            out.push('\\');
                            out.push(c);
                        }
                        '\n' => out.push_str("\\n"),
                        '\t' => out.push_str("\\t"),
                        c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
                out
            }
        }
    }

    /// How many digits `text`, a number, was written with after its point.
    pub fn decimals(text: &str) -> usize {
        let text = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
        match text.split_once('.') {
            Some((_, f)) => f.chars().take_while(char::is_ascii_digit).count(),
            None => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use rmx::prelude::*;
    use rmx::rand_pcg::Pcg64;

    use super::*;

    /// Writing then reading gives back the literal.
    #[track_caller]
    fn trip(l: Literal, like: &str) {
        let text = l.write(like);
        assert_eq!(Literal::read(&text), l, "written `{text}`");
    }

    #[test]
    fn every_literal_reads_back_as_written() {
        let mut rng = Pcg64::seed_from_u64(7);
        let units = [Unit::None, Unit::Px, Unit::Pct, Unit::Db, Unit::Deg, Unit::Ms];
        for _ in 0..5_000 {
            let n: i64 = match rng.random_range(0..3) {
                0 => rng.random_range(-10..10),
                1 => rng.random_range(-1_000_000..1_000_000),
                _ => rng.random(),
            };
            trip(Literal::Int(n), "0");
            // A value of every size an `f32` has, and the round ones a
            // slider stops at.
            let v: f32 = match rng.random_range(0..4) {
                0 => f32::from_bits(rng.random::<u32>() & 0x7f7f_ffff).copysign(if rng.random() { 1.0 } else { -1.0 }),
                1 => rng.random_range(-2.0..2.0),
                2 => (rng.random_range(-2000.0f32..2000.0) * 1000.0).round() / 1000.0,
                _ => rng.random_range(-4i32..4) as f32,
            };
            if v.is_finite() {
                trip(Literal::Num(v, units[rng.random_range(0..units.len())]), "0.0");
            }
            let h = rng.random_range(0..=0xff_ffff);
            trip(Literal::Colour(h), "#abcdef");
            trip(Literal::Colour(h), "#ABCDEF");
        }
        trip(Literal::Int(i64::MIN), "0");
        trip(Literal::Int(i64::MAX), "0");
        trip(Literal::Num(f32::MAX, Unit::None), "0.0");
        trip(Literal::Num(f32::MIN_POSITIVE, Unit::Px), "0px");
        trip(Literal::Num(-f32::MAX, Unit::Deg), "0deg");
        trip(Literal::Bool(true), "false");
        trip(Literal::Bool(false), "true");
    }

    #[test]
    fn every_string_reads_back_as_written() {
        let mut rng = Pcg64::seed_from_u64(11);
        let alphabet: Vec<char> = "ab \"\\{}\n\t\u{0}\u{7}\u{301}é漢$-#".chars().collect();
        for _ in 0..5_000 {
            let n = rng.random_range(0..12);
            let s: String = (0..n).map(|_| alphabet[rng.random_range(0..alphabet.len())]).collect();
            trip(Literal::Str(s), "\"\"");
        }
    }

    #[test]
    fn a_number_with_no_unit_keeps_its_point() {
        assert_eq!(Literal::Num(0.0, Unit::None).write("0.5"), "0.0");
        assert_eq!(Literal::Num(1.0, Unit::None).write("0.5"), "1.0");
        assert_eq!(Literal::Num(-0.0, Unit::None).write("0.5"), "0.0");
        assert_eq!(Literal::Num(2.0, Unit::Px).write("1px"), "2px");
        assert_eq!(Literal::Num(0.613, Unit::None).write("0.5"), "0.613");
        assert_eq!(Literal::Int(1).write("1"), "1");
    }

    #[test]
    fn a_colour_keeps_its_case() {
        assert_eq!(Literal::Colour(0xabcdef).write("#123456"), "#abcdef");
        assert_eq!(Literal::Colour(0xabcdef).write("#12345A"), "#ABCDEF");
    }

    #[test]
    fn each_literal_is_read_as_the_language_reads_it() {
        assert_eq!(Literal::read("1"), Literal::Int(1));
        assert_eq!(Literal::read("1.0"), Literal::Num(1.0, Unit::None));
        assert_eq!(Literal::read("-2"), Literal::Int(-2));
        assert_eq!(Literal::read("1e3"), Literal::Num(1000.0, Unit::None));
        assert_eq!(Literal::read("20px"), Literal::Num(20.0, Unit::Px));
        assert_eq!(Literal::read("#A0b0C0"), Literal::Colour(0xa0b0c0));
        assert_eq!(Literal::read(r#""a\{""#), Literal::Str("a{".into()));
    }

    #[test]
    fn decimals_are_counted_as_written() {
        assert_eq!(Literal::decimals("0.8869"), 4);
        assert_eq!(Literal::decimals("0.50"), 2);
        assert_eq!(Literal::decimals("20px"), 0);
        assert_eq!(Literal::decimals("1.25deg"), 2);
        assert_eq!(Literal::decimals("2"), 0);
    }
}
