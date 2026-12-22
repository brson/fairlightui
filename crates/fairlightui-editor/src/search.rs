//! Finding a text in a rope.

use std::ops::Range;

use fairlightui_buffer::Rope;
use rmx::regex::{Regex, RegexBuilder};

/// What is looked for: a text, as it is written, of one line; in any case
/// unless it has a capital letter in it, as editors' "smart case" does.
#[derive(Clone, Debug)]
pub struct Query {
    text: String,
    re: Regex,
    /// The most bytes a match can be, less one: what of a chunk is kept to
    /// find a match that goes on into the next. A char matched in another
    /// case is one char, of no more than four bytes.
    keep: usize,
}

impl Query {
    /// A query for `text`, or `None` for nothing; anything after a line
    /// break is not of it.
    pub fn new(text: &str) -> Option<Query> {
        let text = text.split(['\n', '\r']).next().unwrap_or_default();
        if text.is_empty() {
            return None;
        }
        let re = RegexBuilder::new(&rmx::regex::escape(text))
            .case_insensitive(!text.chars().any(char::is_uppercase))
            .build()
            .expect("an escaped text is a regex");
        Some(Query { text: text.to_string(), keep: 4 * text.chars().count() - 1, re })
    }

    /// The text looked for.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Every match in `text` that starts in `within`, in order and apart.
    pub fn matches(&self, text: &Rope, within: Range<usize>) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        self.each(text, within, |m| {
            out.push(m);
            true
        });
        out
    }

    /// The first match that starts at `from` or after it, or the first in
    /// the text if there is none: the next, going round.
    pub fn next(&self, text: &Rope, from: usize) -> Option<Range<usize>> {
        let mut found = None;
        self.each(text, from..text.len(), |m| {
            found = Some(m);
            false
        });
        found.or_else(|| self.matches(text, 0..from).into_iter().next())
    }

    /// The last match that starts before `before`, or the last in the text
    /// if there is none: the one before, going round.
    pub fn previous(&self, text: &Rope, before: usize) -> Option<Range<usize>> {
        let ahead = self.matches(text, 0..before).pop();
        ahead.or_else(|| self.matches(text, before..text.len()).pop())
    }

    /// Hand each match that starts in `within` to `f`, in order, until it
    /// says to stop.
    ///
    /// The rope is read a chunk at a time, each searched with as much of
    /// what came before as a match not yet handed on could start in, so a
    /// match across chunks is found; each is handed on once the text after
    /// it could not make it longer.
    fn each(&self, text: &Rope, within: Range<usize>, mut f: impl FnMut(Range<usize>) -> bool) {
        let mut end = (within.end + self.keep).min(text.len());
        while !text.is_char_boundary(end) {
            end += 1;
        }
        let mut window = String::new();
        // Where `window` starts in the text, and the first offset a match
        // may start at: past the last one handed on.
        let (mut base, mut next) = (within.start, within.start);
        let mut chunks = text.chunks_in(within.start..end).peekable();
        while let Some(chunk) = chunks.next() {
            window.push_str(chunk);
            let last = chunks.peek().is_none();
            // A match that ends in the last `keep` bytes might go on into
            // the next chunk, so it waits for it.
            let settled = if last { window.len() } else { window.len().saturating_sub(self.keep) };
            let from = next.saturating_sub(base);
            for m in self.re.find_iter(&window[from..]) {
                let range = base + from + m.start()..base + from + m.end();
                if range.start >= within.end {
                    return;
                }
                if from + m.end() > settled {
                    break;
                }
                next = range.end;
                if !f(range) {
                    return;
                }
            }
            // Kept for the next window: from where a match not handed on
            // could start, at a char's start.
            let mut cut = next.saturating_sub(base).max(settled.saturating_sub(self.keep));
            while !window.is_char_boundary(cut) {
                cut -= 1;
            }
            base += cut;
            window.drain(..cut);
        }
    }
}

#[cfg(test)]
mod tests;
