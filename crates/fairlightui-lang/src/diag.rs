//! Diagnostics that point at a character in the file the author just typed.
//!
//! This is the whole reason for a bespoke grammar rather than KDL or RON: an
//! error in an expression names the property and underlines it, instead of
//! giving an offset into a re-parsed string.
//!
//! # Why this is not `bct::diagnostic`
//!
//! It very nearly is, and the shape below is that one's: labelled spans, a
//! primary and any number of secondaries, notes and helps kept apart. The
//! Levenshtein behind `did_you_mean` *is* `bct::suggest`, which is where it
//! now lives.
//!
//! What stays here is the rendering, and the reason is one line of it. This
//! prints `file:line:col: error: message`, which is rustc's shape and which
//! every editor's compile mode knows how to jump to; `bct::render` puts the
//! location inside a box, `,-[file:line:col]`, which reads better for a
//! compiler printing to a terminal and which nothing jumps to. The loop this
//! serves is save-and-look with the viewer's stderr in a compilation buffer,
//! so the editor wins.

use bcts as bct;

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

/// Where a label sits in the story the diagnostic tells.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mark {
    /// The thing complained about.
    #[default]
    Primary,
    /// Something pointed back at to explain the primary.
    Secondary,
}

/// One underlined run, and what to say about it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Label {
    pub span: Span,
    pub mark: Mark,
    /// Empty where the run needs no words of its own, which is the ordinary
    /// case: the message above the frame has already said it.
    pub message: String,
}

/// One problem, with the source locations that caused it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Diag {
    pub level: Level,
    pub message: String,
    /// At least one, the first of which is primary and is what the location
    /// on the first line names.
    pub labels: Vec<Label>,
    /// Trailing `= note:` lines: what else is true.
    pub notes: Vec<String>,
    /// Trailing `= help:` lines: what to do about it.
    pub helps: Vec<String>,
}

impl Diag {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Diag {
            level: Level::Error,
            message: message.into(),
            labels: vec![Label { span, mark: Mark::Primary, message: String::new() }],
            notes: Vec::new(),
            helps: Vec::new(),
        }
    }

    /// A problem the evaluator repaired and carried on from.
    pub fn warning(span: Span, message: impl Into<String>) -> Self {
        Diag { level: Level::Warning, ..Diag::new(span, message) }
    }

    /// The primary span, which is what most of the language reads off a
    /// diagnostic and what its location names.
    pub fn span(&self) -> Span {
        self.labels.first().map(|l| l.span).unwrap_or_default()
    }

    /// Say something about the run already underlined.
    pub fn about(mut self, message: impl Into<String>) -> Self {
        if let Some(l) = self.labels.first_mut() {
            l.message = message.into();
        }
        self
    }

    /// Point back at a second run, and say why.
    ///
    /// What a unit mismatch wants: `10px` is a length *here* and `5deg` is an
    /// angle *there*, and neither span alone says what went wrong.
    pub fn and(mut self, span: Span, message: impl Into<String>) -> Self {
        self.labels.push(Label {
            span,
            mark: Mark::Secondary,
            message: message.into(),
        });
        self
    }

    /// What else is true.
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// What would fix it.
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.helps.push(help.into());
        self
    }

    /// Suggest the closest of `options`, if one is close enough to be a typo
    /// rather than a different word.
    ///
    /// The distance and the budget are `bct::suggest`'s, so this language and
    /// datalove's agree about what counts as nearly right.
    pub fn did_you_mean<'a>(self, got: &str, options: impl IntoIterator<Item = &'a str>) -> Self {
        match bct::suggest::closest(got, options) {
            Some(near) => self.help(format!("did you mean `{near}`?")),
            None => self,
        }
    }

    /// Render with the offending lines and a caret run under each span.
    ///
    /// The first line is `path:line:col: level: message`, which is what an
    /// editor jumps to. Every label gets a row of its own rather than being
    /// packed onto one, which costs a line and saves a layout engine.
    pub fn render(&self, path: &str, src: &str) -> String {
        let primary = self.span();
        let (line_no, col, _) = locate(src, primary.start);
        let widest = self
            .labels
            .iter()
            .map(|l| locate(src, l.span.start).0.to_string().len())
            .max()
            .unwrap_or(1);
        let pad = " ".repeat(widest);

        let mut out = String::new();
        let _ = writeln!(out, "{path}:{line_no}:{col}: {}: {}", self.level.word(), self.message);
        let _ = writeln!(out, "{pad} |");

        let mut last_line = None;
        for label in &self.labels {
            let (line_no, col, line_start) = locate(src, label.span.start);
            let line = src[line_start..].lines().next().unwrap_or("");
            // The source line is quoted once however many labels sit on it.
            if last_line != Some(line_no) {
                let _ = writeln!(out, "{line_no:>widest$} | {line}");
                last_line = Some(line_no);
            }
            // Clamp to the line: a span reaching past a newline (an
            // unterminated string) would otherwise draw carets across the
            // whole rest of the file.
            let width = (label.span.end.min(line_start + line.len()))
                .saturating_sub(label.span.start)
                .max(1);
            let caret = match label.mark {
                Mark::Primary => "^",
                Mark::Secondary => "-",
            };
            let _ = write!(out, "{pad} | {}{}", " ".repeat(col - 1), caret.repeat(width));
            match label.message.is_empty() {
                true => out.push('\n'),
                false => {
                    let _ = writeln!(out, " {}", label.message);
                }
            }
        }

        for note in &self.notes {
            let _ = writeln!(out, "{pad} = note: {note}");
        }
        for help in &self.helps {
            let _ = writeln!(out, "{pad} = help: {help}");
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
        let key = (d.span(), d.message.clone());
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
        const SLOTS: &[&str] = &["attack", "release", "knee"];
        let d = Diag::new(Span::default(), "x").did_you_mean("attak", SLOTS.iter().copied());
        assert!(d.helps.iter().any(|h| h.contains("attack")), "{:?}", d.helps);
        // `gain` is not a typo of anything here, and guessing would be worse
        // than saying nothing.
        let d = Diag::new(Span::default(), "x").did_you_mean("gain", SLOTS.iter().copied());
        assert!(d.helps.is_empty(), "{:?}", d.helps);
    }

    #[test]
    fn a_suggestion_is_a_help_and_a_fact_is_a_note() {
        // rustc's split, and `bct::diagnostic`'s: a note says what else is
        // true, a help says what to do about it.
        let d = Diag::new(Span::new(0, 1), "no").note("this is why").help("try that");
        let out = d.render("a.fui", "x\n");
        assert!(out.contains("= note: this is why"), "{out}");
        assert!(out.contains("= help: try that"), "{out}");
        assert!(out.find("note:") < out.find("help:"), "{out}");
    }

    #[test]
    fn a_second_span_is_underlined_and_says_why() {
        // The case `Diag` could not state: a length here, an angle there, and
        // neither span alone says what went wrong.
        let src = "stack {\n    w = 10px + 5deg\n}\n";
        let angle = src.find("5deg").unwrap();
        let length = src.find("10px").unwrap();
        let d = Diag::warning(Span::new(angle, angle + 4), "`w` is a length, and this adds an angle")
            .about("an angle")
            .and(Span::new(length, length + 4), "a length");
        let out = d.render("panel.fui", src);

        // The location is the primary's, which is what an editor jumps to.
        assert!(out.starts_with("panel.fui:2:16: warning: "), "{out}");
        // Both runs are drawn, and told apart.
        assert!(out.contains("^^^^ an angle"), "{out}");
        assert!(out.contains("---- a length"), "{out}");
        // The line is quoted once, however many labels sit on it.
        assert_eq!(out.matches("w = 10px + 5deg").count(), 1, "{out}");
    }

    #[test]
    fn two_labels_on_two_lines_quote_both() {
        let src = "a = 1\nb = 2\n";
        let d = Diag::new(Span::new(0, 1), "these disagree")
            .about("here")
            .and(Span::new(6, 7), "and here");
        let out = d.render("t.fui", src);
        assert!(out.contains("1 | a = 1"), "{out}");
        assert!(out.contains("2 | b = 2"), "{out}");
    }

    #[test]
    fn the_gutter_is_wide_enough_for_the_widest_line_number() {
        let src = "x\n".repeat(12);
        let d = Diag::new(Span::new(0, 1), "first")
            .and(Span::new(22, 23), "twelfth");
        let out = d.render("t.fui", &src);
        // A one-digit and a two-digit line number line up under one gutter.
        assert!(out.contains("\n 1 | x"), "{out}");
        assert!(out.contains("\n12 | x"), "{out}");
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
