//! Diagnostics that point at a character in the file the author just typed.
//!
//! This is the whole reason for a bespoke grammar rather than KDL or RON: an
//! error in an expression names the property and underlines it, instead of
//! giving an offset into a re-parsed string.
//!
//! # What is here and what is `bcts`
//!
//! The *drawing* is `bct::render`, and the shape handed to it is
//! `bct::diagnostic::Diagnostic`: labelled spans, a primary and any number of
//! secondaries, notes and helps kept apart. `did_you_mean` is
//! `bct::suggest::closest`. None of that is worth a second implementation, and
//! a defect in it is worth fixing where both languages get the fix.
//!
//! What is here is [`Diag`], which is the same shape *without a database*.
//! Every complaint in this crate is raised somewhere deep in a property reader
//! that has a span and a string and no salsa handle -- about a hundred and
//! fifty such places -- and threading one through them all to build a
//! `Diagnostic` at the point of failure would be the tail wagging the dog.
//! So a `Diag` is built from spans, and [`Diag::render`] is the one place that
//! needs a database, which it makes and drops.
//!
//! An editor integration reads a `Diag` and not the text below it: the spans
//! and the messages are the interface, and the rendering is for a person
//! looking at a terminal.
//!
//! # Give a label something to say
//!
//! `Diag::new` files a label with no message, which ariadne draws as a caret
//! run with a connector running out to nothing. Fine, but [`Diag::about`] is
//! two words better every time, and the diagnostics that carry them read like
//! rustc's rather than like an assertion failure.

use bcts as bct;

use std::path::Path;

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

    /// The same complaint, at a level that does not cost the frame.
    ///
    /// For a pass that reports what it found and repairs nothing: the labels,
    /// the notes and the helps are the point, and only the severity changes.
    pub fn lowered(mut self) -> Self {
        self.level = Level::Warning;
        self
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

    /// Draw it, with the source it points into.
    ///
    /// `bct::render`, which is ariadne: the frame, the underlines and the
    /// connectors are all its work. The database exists for the length of
    /// this call, which is what lets everything above hold a plain `Diag`.
    ///
    /// Plain text, no colour, because what asks for a string is a test, a
    /// log, or the window that will eventually draw this itself. A terminal
    /// that wants colour takes the `Diagnostic` and renders it directly.
    pub fn render(&self, path: &str, src: &str) -> String {
        let db = bct::Database::default();
        let source = bct::input::Source::new(&db, src.to_string());
        let text = bct::source_map::basic_source_map(&db, source).text(&db);

        let mut b = match self.level {
            Level::Error => bct::diagnostic::DiagnosticBuilder::error(&db, &self.message),
            Level::Warning => bct::diagnostic::DiagnosticBuilder::warning(&db, &self.message),
        };
        for label in &self.labels {
            // Clamp to the source: a span reaching past the end (an
            // unterminated string that ran to EOF) is not a range ariadne can
            // quote.
            let span = label.span.start.min(src.len())..label.span.end.min(src.len());
            let ts = bct::text::TextSpan::new(text, span);
            b = match label.mark {
                Mark::Primary => b.primary_label(ts, &label.message),
                Mark::Secondary => b.secondary_label(ts, &label.message),
            };
        }
        for note in &self.notes {
            b = b.note(note);
        }
        for help in &self.helps {
            b = b.help(help);
        }

        let mut r = bct::render::Renderer::new();
        r.to_string(&db, &b.build(), Path::new(path), Path::new(""))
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
    seen: Vec<(String, Span, String)>,
    pending: Vec<String>,
}

impl Warnings {
    /// Record one, unless this exact complaint at this exact span was already
    /// recorded.
    pub fn push(&mut self, d: &Diag, path: &str, src: &str) {
        let key = (path.to_string(), d.span(), d.message.clone());
        if self.seen.contains(&key) {
            return;
        }
        self.seen.push(key);
        self.pending.push(d.render(path, src));
    }

    /// Where the record stands, to go back to with [`Warnings::rollback`].
    pub fn mark(&self) -> (usize, usize) {
        (self.seen.len(), self.pending.len())
    }

    /// Forget everything recorded since `mark`, as if that work never ran.
    pub fn rollback(&mut self, (seen, pending): (usize, usize)) {
        self.seen.truncate(seen);
        self.pending.truncate(pending);
    }

    /// The rendered warnings not yet handed over, leaving none behind.
    pub fn take(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What a `Diag` *is* is this crate's business and is asserted here. What
    // it looks like drawn is `bct::render`'s, and is asserted there -- a test
    // that pins the frame would be testing ariadne through two layers.

    #[test]
    fn a_diagnostic_carries_the_run_it_complains_about() {
        let src = "scene {\n    stack { finish = { albedo = #ff8a65 } }\n}\n";
        let at = src.find("#ff8a65").unwrap();
        let d = Diag::new(Span::new(at, at + 7), "albedo is brighter than any real material");

        assert_eq!(d.level, Level::Error);
        assert_eq!(d.span(), Span::new(at, at + 7));
        assert_eq!(d.labels.len(), 1);
        assert_eq!(d.labels[0].mark, Mark::Primary);
    }

    #[test]
    fn a_second_span_is_secondary_and_the_first_stays_primary() {
        // The case a single span could not state: a length here, an angle
        // there, and neither of them alone says what went wrong.
        let d = Diag::warning(Span::new(23, 27), "`w` is a length, and this adds an angle")
            .about("an angle")
            .and(Span::new(16, 20), "a length");

        assert_eq!(d.labels.len(), 2);
        assert_eq!(d.labels[0].mark, Mark::Primary);
        assert_eq!(d.labels[0].message, "an angle");
        assert_eq!(d.labels[1].mark, Mark::Secondary);
        assert_eq!(d.labels[1].message, "a length");
        // The location a reader is sent to is the primary's.
        assert_eq!(d.span(), Span::new(23, 27));
    }

    #[test]
    fn a_suggestion_is_a_help_and_a_fact_is_a_note() {
        // rustc's split, and `bct::diagnostic`'s: a note says what else is
        // true, a help says what to do about it.
        let d = Diag::new(Span::new(0, 1), "no").note("this is why").help("try that");
        assert_eq!(d.notes, ["this is why"]);
        assert_eq!(d.helps, ["try that"]);
    }

    #[test]
    fn a_near_miss_is_suggested_and_a_different_word_is_not() {
        const SLOTS: &[&str] = &["attack", "release", "knee"];
        let d = Diag::new(Span::default(), "x").did_you_mean("attak", SLOTS.iter().copied());
        assert_eq!(d.helps, ["did you mean `attack`?"]);
        // `gain` is not a typo of anything here, and guessing would be worse
        // than saying nothing.
        let d = Diag::new(Span::default(), "x").did_you_mean("gain", SLOTS.iter().copied());
        assert!(d.helps.is_empty(), "{:?}", d.helps);
    }

    #[test]
    fn a_warning_says_so() {
        assert_eq!(Diag::warning(Span::new(0, 1), "that is very dark").level, Level::Warning);
    }

    #[test]
    fn rendering_quotes_the_line_and_says_the_message() {
        // A smoke test, not a format test: that the span, the source and the
        // path reach the renderer at all.
        let src = "scene {\n    radius = 15\n}\n";
        let at = src.find("15").unwrap();
        let out = Diag::new(Span::new(at, at + 2), "`radius` is a length")
            .about("no unit")
            .help("write the unit: `radius = 15px`")
            .render("knob.fui", src);

        assert!(out.contains("knob.fui"), "{out}");
        assert!(out.contains("`radius` is a length"), "{out}");
        assert!(out.contains("radius = 15"), "{out}");
        assert!(out.contains("no unit"), "{out}");
        assert!(out.contains("write the unit"), "{out}");
        // Plain text: a string is read by a test, a log, or a window.
        assert!(!out.contains('\u{1b}'), "{out}");
    }

    #[test]
    fn a_span_running_past_the_end_still_renders() {
        // An unterminated string spans to EOF, which is not a range the
        // renderer can quote unless it is clamped first.
        let out = Diag::new(Span::new(2, 10_000), "unterminated").render("a.fui", "a\nbb\nccc\n");
        assert!(out.contains("unterminated"), "{out}");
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
}
