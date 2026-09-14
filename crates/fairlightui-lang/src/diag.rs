//! Diagnostics that point at a character in the file the author just typed.
//!
//! This is the whole reason for a bespoke grammar rather than KDL or RON: an
//! error in an expression names the property and underlines it, instead of
//! giving an offset into a re-parsed string.

use std::fmt::Write as _;

/// A half-open byte range in the source.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }

    /// The span covering both, for an expression built from sub-expressions.
    pub fn to(self, other: Span) -> Span {
        Span { start: self.start.min(other.start), end: self.end.max(other.end) }
    }
}

/// How much a diagnostic costs the author.
///
/// An error stops the frame; a warning is repaired and drawn over, so the
/// document keeps rendering while the author decides what to do about it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Level {
    #[default]
    Error,
    Warning,
}

impl Level {
    fn word(self) -> &'static str {
        match self {
            Level::Error => "error",
            Level::Warning => "warning",
        }
    }
}

/// One problem, with the source location that caused it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diag {
    pub span: Span,
    pub level: Level,
    pub message: String,
    /// Trailing `= note:` lines. Used for "available: ..." and "did you mean".
    pub notes: Vec<String>,
}

impl Diag {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Diag { span, level: Level::Error, message: message.into(), notes: Vec::new() }
    }

    /// A problem the evaluator repaired and carried on from.
    pub fn warning(span: Span, message: impl Into<String>) -> Self {
        Diag { level: Level::Warning, ..Diag::new(span, message) }
    }

    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Suggest the closest of `options`, if one is close enough to be a typo
    /// rather than a different word.
    pub fn did_you_mean(self, got: &str, options: impl IntoIterator<Item = String>) -> Self {
        match closest(got, options) {
            Some(s) => self.note(format!("did you mean `{s}`?")),
            None => self,
        }
    }

    /// Render with the offending line and a caret run under the span.
    pub fn render(&self, path: &str, src: &str) -> String {
        let (line_no, col, line_start) = locate(src, self.span.start);
        let line = src[line_start..].lines().next().unwrap_or("");
        let gutter = line_no.to_string().len();
        let pad = " ".repeat(gutter);

        let mut out = String::new();
        let _ = writeln!(out, "{path}:{line_no}:{col}: {}: {}", self.level.word(), self.message);
        let _ = writeln!(out, "{pad} |");
        let _ = writeln!(out, "{line_no} | {line}");
        // Clamp to the line: a span reaching past a newline (an unterminated
        // string) would otherwise draw carets across the whole rest of the file.
        let width = (self.span.end.min(line_start + line.len()))
            .saturating_sub(self.span.start)
            .max(1);
        let _ = writeln!(out, "{pad} | {}{}", " ".repeat(col - 1), "^".repeat(width));
        for note in &self.notes {
            let _ = writeln!(out, "{pad} = note: {note}");
        }
        out
    }
}

/// Diagnostics that were repaired rather than raised.
///
/// A document re-evaluates from source on every frame, so the same warning
/// arrives sixty times a second. Each distinct one is rendered once, handed to
/// the host once, and then remembered so it stays quiet — the same rule the
/// reload loop already applies to errors, moved to where the warning is made.
#[derive(Default)]
pub struct Warnings {
    seen: Vec<(Span, String)>,
    pending: Vec<String>,
}

impl Warnings {
    /// Record one, unless this exact complaint at this exact span was already
    /// recorded.
    pub fn push(&mut self, d: &Diag, path: &str, src: &str) {
        let key = (d.span, d.message.clone());
        if self.seen.contains(&key) {
            return;
        }
        self.seen.push(key);
        self.pending.push(d.render(path, src));
    }

    /// The rendered warnings not yet handed over, leaving none behind.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending)
    }
}

/// 1-based line and column, plus the byte offset the line starts at.
fn locate(src: &str, offset: usize) -> (usize, usize, usize) {
    let offset = offset.min(src.len());
    let mut line_no = 1;
    let mut line_start = 0;
    for (i, b) in src.bytes().enumerate().take(offset) {
        if b == b'\n' {
            line_no += 1;
            line_start = i + 1;
        }
    }
    (line_no, src[line_start..offset].chars().count() + 1, line_start)
}

/// The nearest option within an edit distance that reads as a typo.
fn closest(got: &str, options: impl IntoIterator<Item = String>) -> Option<String> {
    // A third of the word, so `attak` finds `attack` and `gain` does not find
    // `tab`. Suggesting a word the author did not mean is worse than silence.
    let budget = (got.chars().count() / 3).max(1);
    options
        .into_iter()
        .map(|o| {
            let d = distance(got, &o);
            (d, o)
        })
        // "did you mean `radius`?" under "no property `radius`" is what a
        // list that holds the word itself produces, and it reads as a taunt.
        .filter(|(d, _)| *d > 0)
        .filter(|(d, _)| *d <= budget)
        .min_by_key(|(d, o)| (*d, o.clone()))
        .map(|(_, o)| o)
}

/// Levenshtein, over chars, two rows at a time.
fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.chars().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cost = usize::from(ca != *cb);
            cur[j + 1] = (prev[j] + cost).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagnostic_underlines_the_offending_run() {
        let src = "scene 100 x 100 {\n    stack albedo:#ff8a65\n}\n";
        let at = src.find("#ff8a65").unwrap();
        let d = Diag::new(Span::new(at, at + 7), "albedo is brighter than any real material");
        let out = d.render("a.fui", src);
        assert!(out.starts_with("a.fui:2:18: error: albedo is brighter"), "{out}");
        assert!(out.contains("^^^^^^^"), "{out}");
        // The caret line has to sit under the text it names, which is the one
        // thing that makes this worth building rather than printing an offset.
        let lines: Vec<&str> = out.lines().collect();
        let text = lines[2].find("#ff8a65").unwrap();
        let caret = lines[3].find('^').unwrap();
        assert_eq!(text, caret, "{out}");
    }

    #[test]
    fn notes_follow_the_caret() {
        let d = Diag::new(Span::new(0, 1), "no").note("first").note("second");
        let out = d.render("a.fui", "x\n");
        assert!(out.contains("= note: first"), "{out}");
        assert!(out.contains("= note: second"), "{out}");
    }

    #[test]
    fn a_near_miss_is_suggested_and_a_different_word_is_not() {
        let slots = || ["attack", "release", "knee"].map(String::from).into_iter();
        let d = Diag::new(Span::default(), "x").did_you_mean("attak", slots());
        assert!(d.notes.iter().any(|n| n.contains("attack")), "{:?}", d.notes);
        // `gain` is not a typo of anything here, and guessing would be worse
        // than saying nothing.
        let d = Diag::new(Span::default(), "x").did_you_mean("gain", slots());
        assert!(d.notes.is_empty(), "{:?}", d.notes);
    }

    #[test]
    fn a_warning_says_warning() {
        let d = Diag::warning(Span::new(0, 1), "that is very dark");
        assert!(d.render("a.fui", "x\n").starts_with("a.fui:1:1: warning: that is very dark"));
    }

    #[test]
    fn the_same_warning_twice_is_handed_over_once() {
        // A frame re-evaluates the whole document, so without this the console
        // fills at sixty lines a second.
        let mut w = Warnings::default();
        let d = Diag::warning(Span::new(0, 1), "too dark");
        w.push(&d, "a.fui", "x\n");
        w.push(&d, "a.fui", "x\n");
        assert_eq!(w.take().len(), 1);
        // And once taken, it does not come back on the next frame either.
        w.push(&d, "a.fui", "x\n");
        assert!(w.take().is_empty());
    }

    #[test]
    fn the_same_complaint_at_two_places_is_two_warnings() {
        let mut w = Warnings::default();
        w.push(&Diag::warning(Span::new(0, 1), "too dark"), "a.fui", "xy\n");
        w.push(&Diag::warning(Span::new(1, 2), "too dark"), "a.fui", "xy\n");
        assert_eq!(w.take().len(), 2);
    }

    #[test]
    fn a_span_running_past_the_line_does_not_bleed() {
        let src = "a\nbb\nccc\n";
        let d = Diag::new(Span::new(2, 100), "unterminated");
        let out = d.render("a.fui", src);
        assert!(out.contains("^^"), "{out}");
        assert!(!out.contains("^^^"), "{out}");
    }
}
