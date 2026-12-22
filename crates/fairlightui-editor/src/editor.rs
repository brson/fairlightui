//! Editing a buffer with many selections.

use std::collections::HashMap;
use std::ops::Range;

use fairlightui_buffer::{Anchor, Buffer, Point, Rope, Snapshot, TransactionId};
use fairlightui_core::ui::Clipboard;

/// Where a caret goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    /// A grapheme left or right.
    Left,
    Right,
    /// To the start of the word before, or the end of the word after,
    /// past any spaces between.
    WordLeft,
    WordRight,
    /// A line up or down, to the column it was in when it began moving up
    /// and down.
    Up,
    Down,
    /// To the line's first char that is not a space, or its start from
    /// there; and to its end.
    LineStart,
    LineEnd,
    /// To the start or the end of the text.
    Start,
    End,
}

/// What an editor can be asked to do: what a key is bound to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    /// Move every caret, taking its selection with it when `extend`, or
    /// leaving it behind.
    Move { motion: Motion, extend: bool },
    /// Type text over every selection.
    Insert(String),
    /// A line break, and the spaces the line began with.
    Newline,
    /// Delete every selection, or where there is none the grapheme or the
    /// word before the caret.
    Backspace { word: bool },
    /// The same after the caret.
    Delete { word: bool },
    SelectAll,
    /// A caret more, a line below the last or above the first.
    AddCaret { below: bool },
    /// One caret, the first, with nothing selected.
    Collapse,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
}

/// A selection: where it was begun, its tail, and where its caret is, its
/// head, which is the end that moves.
#[derive(Clone, Debug)]
pub struct Selection {
    tail: Anchor,
    head: Anchor,
    /// The column a caret moving up and down keeps going back to.
    goal: Option<usize>,
}

/// A selection resolved to offsets, as commands work on them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Span {
    pub tail: usize,
    pub head: usize,
    goal: Option<usize>,
}

impl Span {
    pub fn new(tail: usize, head: usize) -> Span {
        Span { tail, head, goal: None }
    }

    pub fn caret(at: usize) -> Span {
        Span::new(at, at)
    }

    pub fn range(&self) -> Range<usize> {
        self.tail.min(self.head)..self.tail.max(self.head)
    }

    pub fn is_empty(&self) -> bool {
        self.tail == self.head
    }
}

/// Which run of edits an edit continues, so that a run of typing, or of
/// deleting, is undone as one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Run {
    Typing,
    Deleting,
}

/// A buffer being edited with any number of selections, which never
/// overlap and are kept in order.
pub struct Editor {
    buffer: Buffer,
    selections: Vec<Selection>,
    /// The run of edits whose transaction is open, and the selections from
    /// before it.
    run: Option<(Run, Vec<Selection>)>,
    /// The selections before and after each transaction, put back by its
    /// undo and redo.
    around: HashMap<TransactionId, (Vec<Selection>, Vec<Selection>)>,
    /// How many columns a tab goes to the next multiple of.
    tab: usize,
    /// How many steps of undo have begun.
    steps: u64,
}

impl Editor {
    /// `buffer`, with a caret at its start.
    pub fn new(buffer: Buffer, tab: usize) -> Editor {
        let mut e = Editor { buffer, selections: Vec::new(), run: None, around: HashMap::new(), tab, steps: 0 };
        e.set_spans(vec![Span::caret(0)]);
        e
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    /// How many steps of undo have begun, each a run of typing or of
    /// deleting, or one edit: what an editor keeping a history elsewhere
    /// counts its own steps by.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Replace `range` with `text`, for an edit made elsewhere: as a step
    /// of its own, leaving the selections where their text goes.
    pub fn edit_elsewhere(&mut self, range: Range<usize>, text: &str) {
        self.end_run();
        let before = self.selections.clone();
        self.buffer.start_transaction();
        self.buffer.edit(range, text);
        // Selections the edit brought together are one.
        let spans = self.spans();
        self.set_spans(spans);
        if let Some(id) = self.buffer.end_transaction() {
            self.around.insert(id, (before, self.selections.clone()));
        }
        self.steps += 1;
    }

    /// The selections as offsets, in order.
    pub fn spans(&self) -> Vec<Span> {
        let s = &*self.buffer;
        self.selections
            .iter()
            .map(|sel| Span { tail: s.offset_of(&sel.tail), head: s.offset_of(&sel.head), goal: sel.goal })
            .collect()
    }

    /// Put the selections at `spans`, sorted, and merged where they
    /// overlap or carets meet.
    pub fn set_spans(&mut self, spans: Vec<Span>) {
        let s = &*self.buffer;
        self.selections = merge(spans)
            .into_iter()
            .map(|span| Selection { tail: s.anchor_after(span.tail), head: s.anchor_after(span.head), goal: span.goal })
            .collect();
    }

    /// Select each of `ranges`, which are in order and apart, its caret at
    /// its end: matches found, the first of which is shown.
    pub fn select(&mut self, ranges: &[Range<usize>]) {
        assert!(!ranges.is_empty(), "something to select");
        self.end_run();
        self.set_spans(ranges.iter().map(|r| Span::new(r.start, r.end)).collect());
    }

    /// Put one caret at `at`, or extend the last selection to it.
    pub fn click(&mut self, at: usize, extend: bool) {
        self.end_run();
        let tail = if extend { self.spans().last().map_or(at, |s| s.tail) } else { at };
        self.set_spans(vec![Span::new(tail, at)]);
    }

    /// Select the word at `at`, or the run of spaces or punctuation there:
    /// the run the char after it is in, or at a line's end the char
    /// before.
    pub fn select_word(&mut self, at: usize) {
        self.end_run();
        let text = self.buffer.text();
        let breaks = |c: &char| *c == '\n' || *c == '\r';
        let after = text.chunks_in(at..text.len()).flat_map(str::chars).next().filter(|c| !breaks(c));
        let before = text.reversed_chunks_in(0..at).flat_map(|c| c.chars().rev()).next().filter(|c| !breaks(c));
        let Some(k) = after.or(before).map(class) else {
            self.set_spans(vec![Span::caret(at)]);
            return;
        };
        let same = |c: &char| !breaks(c) && class(*c) == k;
        let left: usize = text.reversed_chunks_in(0..at).flat_map(|c| c.chars().rev()).take_while(same).map(char::len_utf8).sum();
        let right: usize = text.chunks_in(at..text.len()).flat_map(str::chars).take_while(same).map(char::len_utf8).sum();
        let (start, end) = (grapheme_at_or_before(text, at - left), at + right);
        let end = if text.is_grapheme_boundary(end) { end } else { text.next_grapheme_boundary(end).expect("inside a grapheme") };
        self.set_spans(vec![Span::new(start, end)]);
    }

    /// Select line `row`, and the line break after it.
    pub fn select_line(&mut self, row: usize) {
        self.end_run();
        let text = self.buffer.text();
        let start = text.line_range(row).start;
        let end = if row + 1 < text.line_count() { text.line_range(row + 1).start } else { text.len() };
        self.set_spans(vec![Span::new(start, end)]);
    }

    /// The grapheme boundary on line `row` nearest before `column`, which
    /// may be past the line's end, tabs expanded.
    pub fn offset_at(&self, row: usize, column: usize) -> usize {
        let text = self.buffer.text();
        self.at_column(text, row.min(text.line_count() - 1), column)
    }

    /// The column `at` is drawn in, tabs expanded, a char a column.
    pub fn column_of(&self, at: usize) -> usize {
        self.column(self.buffer.text(), at)
    }

    /// Do `command`, reaching the clipboard for cut, copy and paste.
    pub fn run(&mut self, command: Command, clipboard: &mut dyn Clipboard) {
        match command {
            Command::Move { motion, extend } => {
                self.end_run();
                let s = self.buffer.snapshot();
                let spans = self.spans().into_iter().map(|span| self.moved(&s, span, motion, extend)).collect();
                self.set_spans(spans);
            }
            Command::Insert(text) => self.insert(&text, Run::Typing),
            Command::Newline => {
                let s = self.buffer.snapshot();
                let texts = self
                    .spans()
                    .iter()
                    .map(|span| {
                        let start = s.text().point_to_offset(Point { row: s.text().offset_to_point(span.range().start).row, column: 0 });
                        let indent: String = s.text().chunks_in(start..span.range().start).flat_map(str::chars).take_while(|c| *c == ' ' || *c == '\t').collect();
                        format!("\n{indent}")
                    })
                    .collect();
                self.replace(self.spans(), texts, None);
            }
            Command::Backspace { word } => self.delete(word, false),
            Command::Delete { word } => self.delete(word, true),
            Command::SelectAll => {
                self.end_run();
                self.set_spans(vec![Span { tail: 0, head: self.buffer.len(), goal: None }]);
            }
            Command::AddCaret { below } => {
                self.end_run();
                let s = self.buffer.snapshot();
                let mut spans = self.spans();
                let from = if below { *spans.last().expect("a selection") } else { spans[0] };
                let moved = self.moved(&s, Span::caret(from.head), if below { Motion::Down } else { Motion::Up }, false);
                spans.push(moved);
                self.set_spans(spans);
            }
            Command::Collapse => {
                self.end_run();
                let first = self.spans()[0];
                self.set_spans(vec![Span::caret(first.head)]);
            }
            Command::Undo => {
                self.end_run();
                if let Some(id) = self.buffer.undo() {
                    self.selections = self.around[&id].0.clone();
                }
            }
            Command::Redo => {
                self.end_run();
                if let Some(id) = self.buffer.redo() {
                    self.selections = self.around[&id].1.clone();
                }
            }
            Command::Copy => {
                if let Some(text) = self.selected() {
                    clipboard.set(&text);
                }
            }
            Command::Cut => {
                if let Some(text) = self.selected() {
                    clipboard.set(&text);
                    self.replace(self.spans(), vec![String::new(); self.selections.len()], None);
                }
            }
            Command::Paste => {
                if let Some(text) = clipboard.get() {
                    // As many lines as selections go one to each.
                    let lines: Vec<&str> = text.split('\n').collect();
                    if lines.len() == self.selections.len() && lines.len() > 1 {
                        self.replace(self.spans(), lines.into_iter().map(str::to_string).collect(), None);
                    } else {
                        self.replace(self.spans(), vec![text; self.selections.len()], None);
                    }
                }
            }
        }
    }

    /// What is selected, each selection a line, or `None` if nothing is.
    fn selected(&self) -> Option<String> {
        let spans = self.spans();
        if spans.iter().all(Span::is_empty) {
            return None;
        }
        let text = self.buffer.text();
        let parts: Vec<String> = spans.iter().map(|s| text.chunks_in(s.range()).collect()).collect();
        Some(parts.join("\n"))
    }

    fn insert(&mut self, text: &str, run: Run) {
        self.replace(self.spans(), vec![text.to_string(); self.selections.len()], Some(run));
    }

    fn delete(&mut self, word: bool, forward: bool) {
        let s = self.buffer.snapshot();
        let motion = match (word, forward) {
            (false, false) => Motion::Left,
            (true, false) => Motion::WordLeft,
            (false, true) => Motion::Right,
            (true, true) => Motion::WordRight,
        };
        let spans = merge(
            self.spans().into_iter().map(|span| if span.is_empty() { self.moved(&s, span, motion, true) } else { span }).collect(),
        );
        let texts = vec![String::new(); spans.len()];
        self.replace(spans, texts, Some(Run::Deleting));
    }

    /// Replace each of `spans`, which are in order and apart, with its
    /// text, leaving a caret after each: as one transaction, or as part of
    /// the open one when it continues `run`. Undo puts back the selections
    /// as they were, which need not be `spans`.
    fn replace(&mut self, spans: Vec<Span>, texts: Vec<String>, run: Option<Run>) {
        assert_eq!(texts.len(), spans.len(), "a text for each selection");
        if spans.iter().zip(&texts).all(|(s, t)| s.is_empty() && t.is_empty()) {
            return;
        }
        if self.run.as_ref().map(|(r, _)| Some(*r)) != Some(run) {
            self.end_run();
        }
        if self.run.is_none() {
            self.steps += 1;
            self.buffer.start_transaction();
            self.run = Some((run.unwrap_or(Run::Typing), self.selections.clone()));
        }
        // From the last, so each range is where it was.
        for (span, text) in spans.iter().zip(&texts).rev() {
            self.buffer.edit(span.range(), text);
        }
        let mut shift = 0isize;
        let carets = spans
            .iter()
            .zip(&texts)
            .map(|(span, text)| {
                let r = span.range();
                let at = (r.start as isize + shift) as usize + text.len();
                shift += text.len() as isize - r.len() as isize;
                Span::caret(at)
            })
            .collect();
        self.set_spans(carets);
        if run.is_none() {
            self.end_run();
        }
    }

    /// Close the open run of edits, if there is one, as a transaction.
    fn end_run(&mut self) {
        if let Some((_, before)) = self.run.take()
            && let Some(id) = self.buffer.end_transaction()
        {
            self.around.insert(id, (before, self.selections.clone()));
        }
    }

    /// Where `span` goes by `motion`.
    fn moved(&self, s: &Snapshot, span: Span, motion: Motion, extend: bool) -> Span {
        let text = s.text();
        let at = span.head;
        // Unextended, a selection collapses to the end it moves towards
        // rather than moving.
        if !extend && !span.is_empty() {
            match motion {
                Motion::Left => return Span::caret(span.range().start),
                Motion::Right => return Span::caret(span.range().end),
                _ => {}
            }
        }
        let mut goal = None;
        let to = match motion {
            Motion::Left => text.prev_grapheme_boundary(at).unwrap_or(0),
            Motion::Right => text.next_grapheme_boundary(at).unwrap_or(at),
            Motion::WordLeft => word_left(text, at),
            Motion::WordRight => word_right(text, at),
            Motion::Up | Motion::Down => {
                let p = text.offset_to_point(at);
                let column = span.goal.unwrap_or_else(|| self.column(text, at));
                goal = Some(column);
                match motion {
                    Motion::Up if p.row == 0 => 0,
                    Motion::Down if p.row + 1 == text.line_count() => text.len(),
                    Motion::Up => self.at_column(text, p.row - 1, column),
                    _ => self.at_column(text, p.row + 1, column),
                }
            }
            Motion::LineStart => {
                let line = text.line_range(text.offset_to_point(at).row);
                let indent = text.chunks_in(line.clone()).flat_map(str::chars).take_while(|c| *c == ' ' || *c == '\t').count();
                let first = line.start + indent;
                if at == first { line.start } else { first }
            }
            Motion::LineEnd => text.line_range(text.offset_to_point(at).row).end,
            Motion::Start => 0,
            Motion::End => text.len(),
        };
        Span { tail: if extend { span.tail } else { to }, head: to, goal }
    }

    /// The column `at` is drawn in, tabs expanded, a char a column.
    fn column(&self, text: &Rope, at: usize) -> usize {
        let start = text.line_range(text.offset_to_point(at).row).start;
        let mut column = 0;
        for c in text.chunks_in(start..at).flat_map(str::chars) {
            column = if c == '\t' { (column / self.tab + 1) * self.tab } else { column + 1 };
        }
        column
    }

    /// The last grapheme boundary on line `row` at or before `column`.
    fn at_column(&self, text: &Rope, row: usize, column: usize) -> usize {
        let line = text.line_range(row);
        let (mut at, mut c) = (line.start, 0);
        for ch in text.chunks_in(line.clone()).flat_map(str::chars) {
            c = if ch == '\t' { (c / self.tab + 1) * self.tab } else { c + 1 };
            if c > column {
                break;
            }
            at += ch.len_utf8();
        }
        while !text.is_grapheme_boundary(at) {
            at = text.prev_grapheme_boundary(at).expect("not at the start, inside a grapheme");
        }
        at
    }
}

/// `spans` sorted, and merged where they overlap or carets meet.
fn merge(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|s| (s.range().start, s.range().end));
    let mut merged: Vec<Span> = Vec::with_capacity(spans.len());
    for span in spans {
        match merged.last_mut() {
            Some(last) if span.range().start < last.range().end || span.range() == last.range() => {
                let r = last.range().start..last.range().end.max(span.range().end);
                *last = if last.head >= last.tail { Span::new(r.start, r.end) } else { Span::new(r.end, r.start) };
            }
            _ => merged.push(span),
        }
    }
    merged
}

/// What a char is, for telling where a word ends.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Punctuation,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() || c == '_' {
        Class::Word
    } else {
        Class::Punctuation
    }
}

/// The start of the run of one class before `at`, past spaces.
fn word_left(text: &Rope, at: usize) -> usize {
    let mut chars = text.reversed_chunks_in(0..at).flat_map(|c| c.chars().rev()).peekable();
    let mut to = at;
    while let Some(&c) = chars.peek()
        && class(c) == Class::Space
    {
        to -= c.len_utf8();
        chars.next();
    }
    let Some(&first) = chars.peek() else { return to };
    while let Some(&c) = chars.peek()
        && class(c) == class(first)
    {
        to -= c.len_utf8();
        chars.next();
    }
    grapheme_at_or_before(text, to)
}

/// The end of the run of one class after `at`, past spaces.
fn word_right(text: &Rope, at: usize) -> usize {
    let mut chars = text.chunks_in(at..text.len()).flat_map(str::chars).peekable();
    let mut to = at;
    while let Some(&c) = chars.peek()
        && class(c) == Class::Space
    {
        to += c.len_utf8();
        chars.next();
    }
    let Some(&first) = chars.peek() else { return to };
    while let Some(&c) = chars.peek()
        && class(c) == class(first)
    {
        to += c.len_utf8();
        chars.next();
    }
    if text.is_grapheme_boundary(to) { to } else { text.next_grapheme_boundary(to).expect("inside a grapheme, so before the end") }
}

fn grapheme_at_or_before(text: &Rope, at: usize) -> usize {
    if text.is_grapheme_boundary(at) { at } else { text.prev_grapheme_boundary(at).expect("inside a grapheme, so after the start") }
}

#[cfg(test)]
mod tests;
