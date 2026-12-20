//! Text as a sum tree of small chunks.

use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use fairlightui_sumtree::{Bias, Cursor, Dimension, Item, SeekTarget, SumTree, Summary as _};
use rmx::unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

use crate::summary::{Bytes, Chars, Point, TextSummary, Utf16, count_chars};

/// The most bytes a chunk holds.
#[cfg(not(any(test, fuzzing, rope_small)))]
const CHUNK_MAX: usize = 256;
#[cfg(any(test, fuzzing, rope_small))]
const CHUNK_MAX: usize = 24;

/// The fewest bytes a chunk holds, unless it is the rope's only one.
///
/// [`chunked`] cuts text as evenly as it can into pieces of at most
/// `CHUNK_MAX - 4` and then moves each cut back by up to four bytes, to a
/// char boundary and off the middle of a `\r\n`. With two or more pieces
/// each is then over half of `CHUNK_MAX - 4`, less four: at least this.
const CHUNK_MIN: usize = (CHUNK_MAX - 12) / 2;

/// Up to `CHUNK_MAX` bytes of the text, never ending in the middle of a
/// char or between a `\r` and its `\n`.
///
/// Never changed once made: an edit makes new chunks for the run of them
/// it touches. So an `Arc`, and a leaf copied because a snapshot shares it
/// copies only pointers.
#[derive(Clone)]
struct Chunk(Arc<str>);

impl Item for Chunk {
    type Summary = TextSummary;

    fn summary(&self) -> TextSummary {
        TextSummary::of(&self.0)
    }
}

/// `text` cut into chunks; see [`CHUNK_MIN`] for how.
fn chunked(text: &str) -> Vec<Chunk> {
    let len = text.len();
    let k = len.div_ceil(CHUNK_MAX - 4);
    let bytes = text.as_bytes();
    let mut chunks = Vec::with_capacity(k);
    let mut from = 0;
    for i in 1..=k {
        let mut to = len;
        if i < k {
            to = (len as u128 * i as u128 / k as u128) as usize;
            while !text.is_char_boundary(to) {
                to -= 1;
            }
            if bytes[to - 1] == b'\r' && bytes[to] == b'\n' {
                to -= 1;
            }
        }
        chunks.push(Chunk(text[from..to].into()));
        from = to;
    }
    chunks
}

/// Text, as a persistent B-tree of chunks.
///
/// Positions are byte offsets, as `str`'s are, and must be on char
/// boundaries: a method given one that is not panics, as slicing a `str`
/// does. Cloning is O(1), and the clone is a snapshot.
#[derive(Clone, Default)]
pub struct Rope {
    tree: SumTree<Chunk>,
}

impl Rope {
    pub fn new() -> Self {
        Rope::default()
    }

    /// The length in bytes.
    pub fn len(&self) -> usize {
        self.summary().bytes
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// What the whole text adds up to.
    pub fn summary(&self) -> &TextSummary {
        self.tree.summary()
    }

    /// The point at the end of the text.
    pub fn max_point(&self) -> Point {
        self.summary().lines
    }

    /// Lines, counting the one after the last `\n`, empty or not.
    pub fn line_count(&self) -> usize {
        self.summary().lines.row + 1
    }

    /// The chunk that holds `target`, by `bias`, as where it starts in
    /// dimension `D` and its text. `None` past the end, and in an empty
    /// rope.
    fn chunk_at<D, G>(&self, target: &G, bias: Bias) -> Option<(D, &str)>
    where
        D: Dimension<TextSummary>,
        G: SeekTarget<TextSummary, D>,
    {
        let mut c = self.tree.cursor::<D>();
        c.seek(target, bias);
        Some((c.start().clone(), &c.item()?.0))
    }

    /// Replace the text in `range` with `text`.
    ///
    /// The chunks the range touches are made again, with the one before it
    /// when it starts at a chunk's start, so that the bytes on both sides
    /// of every boundary that is kept are bytes that were there before: a
    /// `\r` and a `\n` that were in different chunks cannot be brought
    /// together at one. If what is made would be too small for a chunk, a
    /// neighbour is made again with it.
    pub fn replace(&mut self, range: Range<usize>, text: &str) {
        let Range { start, end } = range;
        let len = self.len();
        assert!(start <= end && end <= len, "{start}..{end} is not a range of a rope of {len} bytes");
        let (mut lo, mut hi) = (0, len);
        if len > 0 {
            // The chunk that holds the byte before `start`, or the first.
            let mut c = self.tree.cursor::<Bytes>();
            c.seek(&Bytes(start), Bias::Left);
            lo = c.start().0;
            let first = &c.item().expect("start is in the text").0;
            assert!(first.is_char_boundary(start - lo), "{start} is not on a char boundary");
            // The chunk that holds the byte at `end`, if any: usually the
            // same one, or the next.
            if end - start > 4 * CHUNK_MAX {
                c.seek(&Bytes(end), Bias::Right);
            } else {
                while c.item().is_some() && c.end().0 <= end {
                    c.next();
                }
            }
            if let Some(last) = c.item() {
                assert!(last.0.is_char_boundary(end - c.start().0), "{end} is not on a char boundary");
                hi = c.end().0;
            }
            if start == end && text.is_empty() {
                return;
            }
            if hi - lo - (end - start) + text.len() < CHUNK_MIN {
                if hi < len {
                    c.next();
                    hi = c.end().0;
                } else if lo > 0 {
                    c.seek(&Bytes(lo), Bias::Left);
                    lo = c.start().0;
                }
            }
        }
        let mut joined = String::with_capacity(hi - lo - (end - start) + text.len());
        self.chunks_in(lo..start).for_each(|piece| joined.push_str(piece));
        joined.push_str(text);
        self.chunks_in(end..hi).for_each(|piece| joined.push_str(piece));
        self.tree.splice(&Bytes(lo), &Bytes(hi), Bias::Right, chunked(&joined));
    }

    pub fn insert(&mut self, at: usize, text: &str) {
        self.replace(at..at, text);
    }

    pub fn delete(&mut self, range: Range<usize>) {
        self.replace(range, "");
    }

    /// The text in `range`, as a rope of its own sharing every chunk it
    /// does not cut.
    pub fn slice(&self, range: Range<usize>) -> Rope {
        let mut r = self.clone();
        r.delete(range.end..self.len());
        r.delete(0..range.start);
        r
    }

    /// The text in pieces, in order.
    pub fn chunks(&self) -> Chunks<'_> {
        self.chunks_in(0..self.len())
    }

    /// The text in `range` in pieces, in order.
    pub fn chunks_in(&self, range: Range<usize>) -> Chunks<'_> {
        let mut cursor = self.tree.cursor::<Bytes>();
        cursor.seek(&Bytes(range.start), Bias::Right);
        Chunks { cursor, range }
    }

    /// The text in `range` in pieces, from the end.
    pub fn reversed_chunks_in(&self, range: Range<usize>) -> ReversedChunks<'_> {
        let mut cursor = self.tree.cursor::<Bytes>();
        cursor.seek(&Bytes(range.end), Bias::Left);
        ReversedChunks { cursor, range }
    }

    pub fn chars(&self) -> impl Iterator<Item = char> + '_ {
        self.chunks().flat_map(str::chars)
    }

    pub fn byte(&self, offset: usize) -> u8 {
        let (Bytes(start), chunk) = self.chunk_at(&Bytes(offset), Bias::Right).expect("a byte offset within the rope");
        chunk.as_bytes()[offset - start]
    }

    /// Whether `offset` is in the text, or at its end, and not inside a char.
    pub fn is_char_boundary(&self, offset: usize) -> bool {
        match self.chunk_at(&Bytes(offset), Bias::Left) {
            Some((Bytes(start), chunk)) => chunk.is_char_boundary(offset - start),
            None => offset == 0,
        }
    }

    /// What the text before `offset` adds up to.
    pub fn summary_to(&self, offset: usize) -> TextSummary {
        assert!(offset <= self.len(), "{offset} is past a rope of {} bytes", self.len());
        let Some((mut start, chunk)) = self.chunk_at::<TextSummary, _>(&Bytes(offset), Bias::Left) else {
            return TextSummary::default();
        };
        start.add(&TextSummary::of(&chunk[..offset - start.bytes]));
        start
    }

    /// What the text in `range` adds up to, in O(log n) however long it is.
    pub fn summary_in(&self, range: Range<usize>) -> TextSummary {
        let Range { start, end } = range;
        assert!(start <= end && end <= self.len(), "{start}..{end} is not a range of a rope of {} bytes", self.len());
        if start == end {
            return TextSummary::default();
        }
        let (Bytes(a_start), a) = self.chunk_at(&Bytes(start), Bias::Right).expect("start is before the end");
        let a_end = a_start + a.len();
        if end <= a_end {
            return TextSummary::of(&a[start - a_start..end - a_start]);
        }
        let mut s = TextSummary::of(&a[start - a_start..]);
        let (Bytes(b_start), b) = self.chunk_at(&Bytes(end), Bias::Left).expect("end is in the text");
        s.add(&self.tree.summary_between(&Bytes(a_end), &Bytes(b_start), Bias::Right));
        s.add(&TextSummary::of(&b[..end - b_start]));
        s
    }

    pub fn offset_to_point(&self, offset: usize) -> Point {
        let (lines, before) = self.chunk_prefix::<Point>(offset);
        let row = before.bytes().filter(|&b| b == b'\n').count();
        let column = before.len() - before.rfind('\n').map_or(0, |i| i + 1);
        lines.plus(Point::new(row, column))
    }

    pub fn offset_to_char(&self, offset: usize) -> usize {
        let (Chars(chars), before) = self.chunk_prefix::<Chars>(offset);
        chars + count_chars(before.as_bytes())
    }

    pub fn offset_to_utf16(&self, offset: usize) -> usize {
        let (Utf16(units), before) = self.chunk_prefix::<Utf16>(offset);
        units + count_chars(before.as_bytes()) + before.bytes().filter(|&b| b >= 0xf0).count()
    }

    /// Where the chunk that holds the byte before `offset` starts, in `D`,
    /// and its text up to `offset`.
    fn chunk_prefix<D: Dimension<TextSummary>>(&self, offset: usize) -> (D, &str) {
        assert!(offset <= self.len(), "{offset} is past a rope of {} bytes", self.len());
        match self.chunk_at::<(Bytes, D), _>(&Bytes(offset), Bias::Left) {
            Some(((Bytes(start), d), chunk)) => (d, &chunk[..offset - start]),
            None => (D::default(), ""),
        }
    }

    /// The byte offset of `point`, which must be in the text: on a line it
    /// has, no further along it than its `\n`, and on a char boundary.
    pub fn point_to_offset(&self, point: Point) -> usize {
        let max = self.max_point();
        assert!(point <= max, "{point:?} is past the end of the text, {max:?}");
        let Some(((lines, Bytes(start)), chunk)) = self.chunk_at::<(Point, Bytes), _>(&point, Bias::Left) else {
            return 0;
        };
        // The landing chunk ends at or after the point and starts before
        // it, so the point is on the chunk's first line or a later one.
        let mut at = 0;
        let mut column = lines.column;
        if point.row > lines.row {
            let newline = chunk
                .match_indices('\n')
                .nth(point.row - lines.row - 1)
                .map(|(i, _)| i)
                .expect("the chunk reaches the point's row");
            at = newline + 1;
            column = 0;
        }
        let offset = at + (point.column - column);
        let on_line = chunk.get(at..offset).is_some_and(|s| !s.contains('\n'));
        assert!(on_line, "{point:?} is past the end of its line, or inside a char");
        start + offset
    }

    pub fn char_to_offset(&self, chars: usize) -> usize {
        let Some(((Chars(before), Bytes(start)), chunk)) = self.chunk_at(&Chars(chars), Bias::Left) else {
            assert_eq!(chars, 0, "{chars} chars is past the end of an empty rope");
            return 0;
        };
        start + walk(chunk, before, chars, |_| 1)
    }

    /// The byte offset of `units` UTF-16 code units in, which must not be
    /// between the two halves of a surrogate pair.
    pub fn utf16_to_offset(&self, units: usize) -> usize {
        let Some(((Utf16(before), Bytes(start)), chunk)) = self.chunk_at(&Utf16(units), Bias::Left) else {
            assert_eq!(units, 0, "{units} UTF-16 units is past the end of an empty rope");
            return 0;
        };
        start + walk(chunk, before, units, char::len_utf16)
    }

    /// The bytes of line `row`, without the `\n` that ends it or a `\r`
    /// before that.
    pub fn line_range(&self, row: usize) -> Range<usize> {
        let start = self.point_to_offset(Point::new(row, 0));
        if row == self.max_point().row {
            return start..self.len();
        }
        let mut end = self.point_to_offset(Point::new(row + 1, 0)) - 1;
        if end > start && self.byte(end - 1) == b'\r' {
            end -= 1;
        }
        start..end
    }

    /// The grapheme boundary after `offset`, or `None` at the end.
    pub fn next_grapheme_boundary(&self, offset: usize) -> Option<usize> {
        let len = self.len();
        let mut g = GraphemeCursor::new(offset, len, true);
        let (Bytes(mut start), mut chunk) = self.chunk_at(&Bytes(offset), Bias::Right)?;
        loop {
            match g.next_boundary(chunk, start) {
                Ok(b) => return b,
                Err(GraphemeIncomplete::NextChunk) => {
                    (Bytes(start), chunk) = self
                        .chunk_at(&Bytes(start + chunk.len()), Bias::Right)
                        .expect("the cursor asks for a chunk only before the end");
                }
                Err(GraphemeIncomplete::PreContext(n)) => self.provide_context(&mut g, n),
                Err(e) => unreachable!("{e:?} from a cursor given every chunk it asked for"),
            }
        }
    }

    /// The grapheme boundary before `offset`, or `None` at the start.
    pub fn prev_grapheme_boundary(&self, offset: usize) -> Option<usize> {
        if offset == 0 {
            return None;
        }
        let mut g = GraphemeCursor::new(offset, self.len(), true);
        let (Bytes(mut start), mut chunk) = self.chunk_at(&Bytes(offset), Bias::Left).expect("offset is in the text");
        loop {
            match g.prev_boundary(chunk, start) {
                Ok(b) => return b,
                Err(GraphemeIncomplete::PrevChunk) => {
                    (Bytes(start), chunk) = self
                        .chunk_at(&Bytes(start), Bias::Left)
                        .expect("the cursor asks for a chunk only after the start");
                }
                Err(GraphemeIncomplete::PreContext(n)) => self.provide_context(&mut g, n),
                Err(e) => unreachable!("{e:?} from a cursor given every chunk it asked for"),
            }
        }
    }

    pub fn is_grapheme_boundary(&self, offset: usize) -> bool {
        if offset == 0 || offset == self.len() {
            return true;
        }
        let mut g = GraphemeCursor::new(offset, self.len(), true);
        let (Bytes(start), chunk) = self.chunk_at(&Bytes(offset), Bias::Right).expect("offset is in the text");
        loop {
            match g.is_boundary(chunk, start) {
                Ok(b) => return b,
                Err(GraphemeIncomplete::PreContext(n)) => self.provide_context(&mut g, n),
                Err(e) => unreachable!("{e:?} from a cursor given every chunk it asked for"),
            }
        }
    }

    /// Give `g` the text of the chunk that ends at or holds byte `n - 1`, up
    /// to `n`.
    fn provide_context(&self, g: &mut GraphemeCursor, n: usize) {
        let (Bytes(start), chunk) = self.chunk_at(&Bytes(n), Bias::Left).expect("context is before the cursor");
        g.provide_context(&chunk[..n - start], start);
    }

    /// Whether the tree and its chunks keep their invariants: the tree's
    /// own, and every chunk nonempty, at most `CHUNK_MAX`, at least
    /// `CHUNK_MIN` unless it is the only one, and not ending between a
    /// `\r` and a `\n`. For tests.
    pub fn check(&self) -> Result<(), String> {
        self.tree.check()?;
        let chunks: Vec<&str> = self.tree.iter().map(|c| &*c.0).collect();
        for (i, chunk) in chunks.iter().enumerate() {
            let n = chunk.len();
            if n == 0 || n > CHUNK_MAX || (n < CHUNK_MIN && chunks.len() > 1) {
                return Err(format!("chunk {i} of {} holds {n} bytes, outside {CHUNK_MIN}..={CHUNK_MAX}", chunks.len()));
            }
            if chunk.ends_with('\r') && chunks.get(i + 1).is_some_and(|next| next.starts_with('\n')) {
                return Err(format!("chunk {i} ends between a \\r and its \\n"));
            }
        }
        Ok(())
    }
}

/// The byte in `chunk` at which a count by `units` per char, `count` at
/// its start, reaches `target`. Panics if it is passed inside a char.
fn walk(chunk: &str, mut count: usize, target: usize, units: impl Fn(char) -> usize) -> usize {
    for (i, c) in chunk.char_indices() {
        if count == target {
            return i;
        }
        count += units(c);
        assert!(count <= target, "{target} is inside a char");
    }
    assert_eq!(count, target, "{target} is past the end of the text");
    chunk.len()
}

/// Pieces of a rope's text, in order; see [`Rope::chunks_in`].
pub struct Chunks<'a> {
    cursor: Cursor<'a, Chunk, Bytes>,
    range: Range<usize>,
}

impl<'a> Iterator for Chunks<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.range.start >= self.range.end {
            return None;
        }
        let chunk = &self.cursor.item()?.0;
        let Bytes(start) = *self.cursor.start();
        let piece = &chunk[self.range.start - start..self.range.end.min(start + chunk.len()) - start];
        self.range.start = start + chunk.len();
        self.cursor.next();
        Some(piece)
    }
}

/// Pieces of a rope's text, from the end; see
/// [`Rope::reversed_chunks_in`].
pub struct ReversedChunks<'a> {
    cursor: Cursor<'a, Chunk, Bytes>,
    range: Range<usize>,
}

impl<'a> Iterator for ReversedChunks<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        if self.range.start >= self.range.end {
            return None;
        }
        let chunk = &self.cursor.item().expect("a chunk holds every byte before the range's end").0;
        let Bytes(start) = *self.cursor.start();
        let piece = &chunk[self.range.start.max(start) - start..self.range.end - start];
        self.range.end = start;
        self.cursor.prev();
        Some(piece)
    }
}

impl From<&str> for Rope {
    fn from(text: &str) -> Self {
        Rope { tree: SumTree::from_items(chunked(text)) }
    }
}

impl From<String> for Rope {
    fn from(text: String) -> Self {
        Rope::from(text.as_str())
    }
}

impl fmt::Display for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.chunks().try_for_each(|c| f.write_str(c))
    }
}

impl fmt::Debug for Rope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Rope({:?})", self.to_string())
    }
}

impl PartialEq<str> for Rope {
    fn eq(&self, other: &str) -> bool {
        let mut rest = other.as_bytes();
        self.len() == other.len()
            && self.chunks().all(|c| {
                let (head, tail) = rest.split_at(c.len());
                rest = tail;
                head == c.as_bytes()
            })
    }
}

impl PartialEq<&str> for Rope {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl PartialEq for Rope {
    fn eq(&self, other: &Rope) -> bool {
        self.len() == other.len() && self.chunks().flat_map(str::bytes).eq(other.chunks().flat_map(str::bytes))
    }
}

impl Eq for Rope {}

#[cfg(test)]
mod tests;
