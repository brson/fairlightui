//! What a run of text adds up to, and the dimensions a rope is sought by.

use std::cmp::Ordering;

use fairlightui_sumtree::{Dimension, SeekTarget, Summary};

/// A place in text as a line and a byte within it.
///
/// Lines are counted by `\n`. A `\r` before one belongs to its line, as any
/// other byte does; see [`crate::Rope::line_range`] for the line without it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    pub row: usize,
    /// Bytes from the start of the line.
    pub column: usize,
}

impl Point {
    pub fn new(row: usize, column: usize) -> Self {
        Point { row, column }
    }

    /// Where `other` ends, if it starts here.
    pub fn plus(self, other: Point) -> Point {
        if other.row == 0 {
            Point { row: self.row, column: self.column + other.column }
        } else {
            Point { row: self.row + other.row, column: other.column }
        }
    }
}

/// What a run of text adds up to.
///
/// Counted in every unit a caller may hold a position in, so that any can be
/// turned into any other in O(log n): bytes (the rope's own), chars, UTF-16
/// code units (which language servers count in), and lines.
///
/// The line lengths are in chars, a stand-in for columns on screen that is
/// right for most code; `\r` counts, so a line ending `\r\n` is one longer
/// than it looks.
///
/// Made only by [`TextSummary::of`] and by adding, which is why the fields
/// are not public. `add` is associative, with the default as its identity,
/// only on summaries some text has: with no `\n` the first line and the
/// last are the same line, so must be the same length, and neither may be
/// longer than the longest. `formal/Fairlight/Proofs/Text.lean` proves the
/// laws on those summaries, that every summary of text is one, and that
/// summaries made by hand otherwise break them; see `botdocs/formal.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TextSummary {
    pub(crate) bytes: usize,
    pub(crate) chars: usize,
    pub(crate) utf16: usize,
    /// The `\n`s in the text, and the bytes after the last of them.
    pub(crate) lines: Point,
    /// Chars before the first `\n`, or in all of it if it has none.
    pub(crate) first_line_chars: usize,
    /// Chars after the last `\n`, or in all of it if it has none.
    pub(crate) last_line_chars: usize,
    /// The most chars between two `\n`s, or between either end of the text
    /// and the nearest: the longest line this text holds all or part of.
    pub(crate) longest_line_chars: usize,
}

impl TextSummary {
    pub fn of(text: &str) -> Self {
        if text.is_ascii() {
            return TextSummary::of_ascii(text.as_bytes());
        }
        // By bytes rather than chars, a line at a time: a char is a byte
        // that does not continue another, and one of four bytes is two
        // UTF-16 units. Each count is a loop the compiler vectorizes.
        let mut lines = text.split('\n');
        let first = lines.next().expect("split yields at least one piece");
        let first_line_chars = count_chars(first.as_bytes());
        let mut s = TextSummary {
            bytes: text.len(),
            chars: first_line_chars,
            utf16: 0,
            lines: Point::new(0, first.len()),
            first_line_chars,
            last_line_chars: first_line_chars,
            longest_line_chars: first_line_chars,
        };
        for line in lines {
            let chars = count_chars(line.as_bytes());
            s.chars += 1 + chars;
            s.lines = Point::new(s.lines.row + 1, line.len());
            s.last_line_chars = chars;
            s.longest_line_chars = s.longest_line_chars.max(chars);
        }
        s.utf16 = s.chars + text.bytes().filter(|&b| b >= 0xf0).count();
        s
    }

    /// [`TextSummary::of`] text all of whose chars are one byte, which is
    /// most code: every count is of bytes, and lines are found in one pass.
    fn of_ascii(bytes: &[u8]) -> Self {
        let (mut rows, mut line_start, mut first, mut longest) = (0, 0, None, 0);
        for (i, &b) in bytes.iter().enumerate() {
            if b == b'\n' {
                let line = i - line_start;
                first.get_or_insert(line);
                longest = longest.max(line);
                rows += 1;
                line_start = i + 1;
            }
        }
        let last = bytes.len() - line_start;
        TextSummary {
            bytes: bytes.len(),
            chars: bytes.len(),
            utf16: bytes.len(),
            lines: Point::new(rows, last),
            first_line_chars: first.unwrap_or(last),
            last_line_chars: last,
            longest_line_chars: longest.max(last),
        }
    }
}

/// The chars in `bytes`, which are whole UTF-8.
pub(crate) fn count_chars(bytes: &[u8]) -> usize {
    bytes.iter().filter(|&&b| (b as i8) >= -0x40).count()
}

impl TextSummary {
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn chars(&self) -> usize {
        self.chars
    }

    pub fn utf16(&self) -> usize {
        self.utf16
    }

    /// The `\n`s in the text, and the bytes after the last of them.
    pub fn lines(&self) -> Point {
        self.lines
    }

    /// Chars before the first `\n`, or in all of it if it has none.
    pub fn first_line_chars(&self) -> usize {
        self.first_line_chars
    }

    /// Chars after the last `\n`, or in all of it if it has none.
    pub fn last_line_chars(&self) -> usize {
        self.last_line_chars
    }

    /// The most chars between two `\n`s, or between either end of the text
    /// and the nearest: the longest line this text holds all or part of.
    pub fn longest_line_chars(&self) -> usize {
        self.longest_line_chars
    }
}

impl Summary for TextSummary {
    fn add(&mut self, other: &Self) {
        // The line this text ends in and the one `other` starts in are one.
        let joined = self.last_line_chars + other.first_line_chars;
        self.longest_line_chars = self.longest_line_chars.max(other.longest_line_chars).max(joined);
        if self.lines.row == 0 {
            self.first_line_chars = joined;
        }
        self.last_line_chars = if other.lines.row == 0 { joined } else { other.last_line_chars };
        self.bytes += other.bytes;
        self.chars += other.chars;
        self.utf16 += other.utf16;
        self.lines = self.lines.plus(other.lines);
    }
}

/// A place in a rope by bytes from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bytes(pub usize);

/// A place in a rope by chars from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Chars(pub usize);

/// A place in a rope by UTF-16 code units from its start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Utf16(pub usize);

impl Dimension<TextSummary> for Bytes {
    fn add_summary(&mut self, s: &TextSummary) {
        self.0 += s.bytes;
    }
}

impl Dimension<TextSummary> for Chars {
    fn add_summary(&mut self, s: &TextSummary) {
        self.0 += s.chars;
    }
}

impl Dimension<TextSummary> for Utf16 {
    fn add_summary(&mut self, s: &TextSummary) {
        self.0 += s.utf16;
    }
}

impl Dimension<TextSummary> for Point {
    fn add_summary(&mut self, s: &TextSummary) {
        *self = self.plus(s.lines);
    }
}

/// A cursor that keeps everything about where it is.
impl Dimension<TextSummary> for TextSummary {
    fn add_summary(&mut self, s: &TextSummary) {
        self.add(s);
    }
}

impl SeekTarget<TextSummary, TextSummary> for Bytes {
    fn cmp_to(&self, s: &TextSummary) -> Ordering {
        self.0.cmp(&s.bytes)
    }
}

impl SeekTarget<TextSummary, TextSummary> for Chars {
    fn cmp_to(&self, s: &TextSummary) -> Ordering {
        self.0.cmp(&s.chars)
    }
}

impl SeekTarget<TextSummary, TextSummary> for Utf16 {
    fn cmp_to(&self, s: &TextSummary) -> Ordering {
        self.0.cmp(&s.utf16)
    }
}

impl SeekTarget<TextSummary, TextSummary> for Point {
    fn cmp_to(&self, s: &TextSummary) -> Ordering {
        self.cmp(&s.lines)
    }
}
