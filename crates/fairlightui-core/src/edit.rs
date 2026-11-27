//! Editing a line of text: a caret, a selection, and undo.
//!
//! A plain value, tested without a window. The router keeps one for the
//! field that has the keyboard, and what it holds is what the field draws
//! while it is focused; the application's copy is written through intents.
//!
//! Positions are byte offsets into the text, always on a grapheme cluster's
//! boundary, so a caret never splits an emoji or a letter from its accent.
//! A selection is the span between the caret and the anchor, which is where
//! it was begun; they are equal when nothing is selected.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

/// Every place a caret can go in `text`, in order: each grapheme cluster's
/// start, and the end.
pub fn boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.grapheme_indices(true).map(|(i, _)| i).chain([text.len()])
}

/// A line of text being edited.
#[derive(Clone, Debug, PartialEq)]
pub struct TextEdit {
    text: String,
    caret: usize,
    anchor: usize,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// What the last change was, so a run of typing is one undo.
    last: Change,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    text: String,
    caret: usize,
    anchor: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Change {
    None,
    Typing,
    Deleting,
}

impl TextEdit {
    /// `text`, with the caret at its end and nothing selected.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let end = text.len();
        TextEdit { text, caret: end, anchor: end, undo: Vec::new(), redo: Vec::new(), last: Change::None }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn caret(&self) -> usize {
        self.caret
    }

    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// The selected span, which is empty at the caret when nothing is.
    pub fn selection(&self) -> Range<usize> {
        self.caret.min(self.anchor)..self.caret.max(self.anchor)
    }

    pub fn selected(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Put the caret at `at`, the nearest boundary at or before it, and
    /// carry the selection with it when `extend`, or drop it.
    pub fn set_caret(&mut self, at: usize, extend: bool) {
        let at = self.boundary_at(at.min(self.text.len()));
        self.place(at, extend);
    }

    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
        self.last = Change::None;
    }

    /// Select the word at `at`, or the run of spaces or punctuation there.
    pub fn select_word(&mut self, at: usize) {
        let at = at.min(self.text.len());
        let (start, end) = self
            .text
            .split_word_bound_indices()
            .map(|(i, w)| (i, i + w.len()))
            .find(|&(i, e)| at >= i && at < e)
            .unwrap_or((self.text.len(), self.text.len()));
        self.anchor = start;
        self.caret = end;
        self.last = Change::None;
    }

    /// Type `s`, over the selection if there is one.
    pub fn insert(&mut self, s: &str) {
        if s.is_empty() && self.caret == self.anchor {
            return;
        }
        self.remember(Change::Typing);
        let r = self.selection();
        self.text.replace_range(r.clone(), s);
        self.caret = r.start + s.len();
        self.anchor = self.caret;
    }

    /// Delete the selection, or else the character or the word before the
    /// caret.
    pub fn backspace(&mut self, word: bool) {
        let to = if word { self.word_before(self.caret) } else { self.before(self.caret) };
        self.delete_to(to);
    }

    /// Delete the selection, or else the character or the word after the
    /// caret.
    pub fn delete(&mut self, word: bool) {
        let to = if word { self.word_after(self.caret) } else { self.after(self.caret) };
        self.delete_to(to);
    }

    /// Move a character or a word left. Without `extend`, a selection
    /// collapses to its start rather than moving.
    pub fn left(&mut self, word: bool, extend: bool) {
        if !extend && self.caret != self.anchor {
            let start = self.selection().start;
            return self.place(start, false);
        }
        let to = if word { self.word_before(self.caret) } else { self.before(self.caret) };
        self.place(to, extend);
    }

    /// Move a character or a word right; see [`left`](Self::left).
    pub fn right(&mut self, word: bool, extend: bool) {
        if !extend && self.caret != self.anchor {
            let end = self.selection().end;
            return self.place(end, false);
        }
        let to = if word { self.word_after(self.caret) } else { self.after(self.caret) };
        self.place(to, extend);
    }

    pub fn home(&mut self, extend: bool) {
        self.place(0, extend);
    }

    pub fn end(&mut self, extend: bool) {
        self.place(self.text.len(), extend);
    }

    /// Take the selection out, and say what it was.
    pub fn cut(&mut self) -> Option<String> {
        if self.caret == self.anchor {
            return None;
        }
        let taken = self.selected().to_string();
        self.remember(Change::None);
        let r = self.selection();
        self.text.replace_range(r.clone(), "");
        self.caret = r.start;
        self.anchor = r.start;
        Some(taken)
    }

    /// Back to before the last change, and say whether there was one.
    pub fn undo(&mut self) -> bool {
        let Some(s) = self.undo.pop() else { return false };
        self.redo.push(self.snapshot());
        self.restore(s);
        true
    }

    /// Forward again past what [`undo`](Self::undo) took back.
    pub fn redo(&mut self) -> bool {
        let Some(s) = self.redo.pop() else { return false };
        self.undo.push(self.snapshot());
        self.restore(s);
        true
    }

    fn delete_to(&mut self, to: usize) {
        let r = if self.caret != self.anchor { self.selection() } else { self.caret.min(to)..self.caret.max(to) };
        if r.is_empty() {
            return;
        }
        self.remember(Change::Deleting);
        self.text.replace_range(r.clone(), "");
        self.caret = r.start;
        self.anchor = r.start;
    }

    fn place(&mut self, at: usize, extend: bool) {
        self.caret = at;
        if !extend {
            self.anchor = at;
        }
        self.last = Change::None;
    }

    /// Keep what is about to change for undo, unless it continues a run of
    /// the same kind of change.
    fn remember(&mut self, change: Change) {
        if change == Change::None || change != self.last {
            self.undo.push(self.snapshot());
        }
        self.redo.clear();
        self.last = change;
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { text: self.text.clone(), caret: self.caret, anchor: self.anchor }
    }

    fn restore(&mut self, s: Snapshot) {
        self.text = s.text;
        self.caret = s.caret;
        self.anchor = s.anchor;
        self.last = Change::None;
    }

    /// The last grapheme boundary at or before `at`.
    fn boundary_at(&self, at: usize) -> usize {
        // The end is a boundary that no grapheme starts at.
        if at >= self.text.len() {
            return self.text.len();
        }
        self.text.grapheme_indices(true).map(|(i, _)| i).take_while(|&i| i <= at).last().unwrap_or(0)
    }

    fn before(&self, at: usize) -> usize {
        self.text[..at].grapheme_indices(true).next_back().map_or(0, |(i, _)| i)
    }

    fn after(&self, at: usize) -> usize {
        self.text[at..].graphemes(true).next().map_or(at, |g| at + g.len())
    }

    /// The start of the word before `at`, past any spaces between.
    fn word_before(&self, at: usize) -> usize {
        let words: Vec<(usize, &str)> = self.text[..at].split_word_bound_indices().collect();
        let mut i = words.len();
        while i > 0 && !is_word(words[i - 1].1) {
            i -= 1;
        }
        if i > 0 {
            i -= 1;
        }
        words.get(i).map_or(0, |(start, _)| *start)
    }

    /// The end of the word after `at`, past any spaces before it.
    fn word_after(&self, at: usize) -> usize {
        let mut words = self.text[at..].split_word_bound_indices().peekable();
        while words.peek().is_some_and(|(_, w)| !is_word(w)) {
            words.next();
        }
        words.next().map_or(self.text.len(), |(i, w)| at + i + w.len())
    }
}

/// Whether a span from the word splitter is a word, rather than spaces or
/// punctuation.
fn is_word(s: &str) -> bool {
    s.chars().any(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typing_goes_in_at_the_caret() {
        let mut e = TextEdit::new("held");
        e.set_caret(2, false);
        e.insert("XY");
        assert_eq!((e.text(), e.caret()), ("heXYld", 4));
    }

    #[test]
    fn typing_replaces_the_selection() {
        let mut e = TextEdit::new("one two");
        e.set_caret(0, false);
        e.set_caret(3, true);
        assert_eq!(e.selected(), "one");
        e.insert("1");
        assert_eq!((e.text(), e.caret(), e.anchor()), ("1 two", 1, 1));
    }

    #[test]
    fn a_character_is_a_grapheme_not_a_byte_or_a_char() {
        // An e and a combining acute, then a flag of two regional indicators.
        let mut e = TextEdit::new("ae\u{301}\u{1f1eb}\u{1f1f7}");
        e.backspace(false);
        assert_eq!(e.text(), "ae\u{301}", "the whole flag");
        e.left(false, false);
        assert_eq!(e.caret(), 1, "past the e and its accent together");
        e.set_caret(2, false);
        assert_eq!(e.caret(), 1, "a caret inside a cluster goes to its start");
        e.delete(false);
        assert_eq!(e.text(), "a");
    }

    #[test]
    fn a_word_at_a_time() {
        let mut e = TextEdit::new("one two  three");
        e.left(true, false);
        assert_eq!(e.caret(), 9, "to the start of three");
        e.left(true, false);
        assert_eq!(e.caret(), 4, "over the spaces to the start of two");
        e.right(true, false);
        assert_eq!(e.caret(), 7, "to the end of two");
        e.backspace(true);
        assert_eq!(e.text(), "one   three");
        e.home(false);
        e.delete(true);
        assert_eq!(e.text(), "   three");
    }

    #[test]
    fn moving_without_shift_collapses_a_selection_to_its_side() {
        let mut e = TextEdit::new("abcdef");
        e.set_caret(1, false);
        e.set_caret(4, true);
        e.left(false, false);
        assert_eq!((e.caret(), e.anchor()), (1, 1));
        e.set_caret(4, true);
        e.right(false, false);
        assert_eq!((e.caret(), e.anchor()), (4, 4));
        e.home(true);
        assert_eq!(e.selection(), 0..4);
    }

    #[test]
    fn a_word_is_selected_where_it_is_clicked() {
        let mut e = TextEdit::new("one two three");
        e.select_word(5);
        assert_eq!(e.selected(), "two");
        e.select_all();
        assert_eq!(e.selected(), "one two three");
    }

    #[test]
    fn a_run_of_typing_is_one_undo_and_a_move_ends_it() {
        let mut e = TextEdit::new("");
        e.insert("a");
        e.insert("b");
        e.home(false);
        e.insert("c");
        assert_eq!(e.text(), "cab");
        assert!(e.undo());
        assert_eq!(e.text(), "ab");
        assert!(e.undo());
        assert_eq!(e.text(), "");
        assert!(!e.undo());
        assert!(e.redo());
        assert_eq!(e.text(), "ab");
        e.insert("x");
        assert!(!e.redo(), "a change forgets what was undone");
    }

    #[test]
    fn cutting_takes_the_selection() {
        let mut e = TextEdit::new("one two");
        assert_eq!(e.cut(), None);
        e.select_word(0);
        assert_eq!(e.cut().as_deref(), Some("one"));
        assert_eq!((e.text(), e.caret()), (" two", 0));
        assert!(e.undo());
        assert_eq!(e.text(), "one two");
    }
}
