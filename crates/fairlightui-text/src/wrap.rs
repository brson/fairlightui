//! Breaking text into lines.
//!
//! Where a line *may* end is Unicode's question, answered by the Line Breaking
//! Algorithm (UAX #14) through `unicode-linebreak`: after a space or a hyphen,
//! never before closing punctuation or after a no-break space, and always at a
//! newline. Where a line *does* end is a fitting question, answered greedily,
//! as browsers do: each line takes as much as fits.
//!
//! A paragraph is shaped once, and the pen positions of that shaping say how
//! wide every candidate line is. Each line chosen is then shaped again on its
//! own, because a line is not just a slice of its paragraph: kerning and
//! contextual forms across the break no longer apply, and the line has a
//! beginning and an end of its own. Whitespace at the end of a line hangs past
//! the edge, taking no width, so a line ending in a space still aligns flush.
//!
//! A word wider than the whole line is broken between two characters rather
//! than allowed to overflow, since a UI box cannot scroll to show it.

use std::ops::Range;

use fairlightui_core::text::{Available, Overflow, TextSpec};
use unicode_linebreak::{BreakOpportunity, linebreaks};

use crate::{PlacedGlyph, ShapedRun, Shaper};

/// One line of laid-out text.
#[derive(Clone, Debug)]
pub struct Line {
    /// Positioned as in a [`ShapedRun`], from the line's own start.
    pub glyphs: Vec<PlacedGlyph>,
    /// How wide the line's ink is, not counting the whitespace hanging at its
    /// end.
    pub width: f32,
    /// The bytes of the text this line holds, including the whitespace that
    /// hangs at its end but not the newline that ended its paragraph.
    pub range: Range<usize>,
}

/// Text set in one or more lines.
#[derive(Clone, Debug)]
pub struct ShapedText {
    /// Never empty: empty text is one empty line.
    pub lines: Vec<Line>,
    /// The widest line.
    pub width: f32,
    /// Baseline to baseline.
    pub line_height: f32,
    /// From the top of the block down to the first line's baseline.
    pub baseline: f32,
    pub font_size: f32,
    pub weight: u16,
}

impl ShapedText {
    pub fn height(&self) -> f32 {
        self.lines.len() as f32 * self.line_height
    }

    fn of_run(run: ShapedRun, range: Range<usize>) -> Self {
        ShapedText {
            width: run.width,
            line_height: run.height,
            baseline: run.baseline,
            font_size: run.font_size,
            weight: run.weight,
            lines: vec![Line {
                glyphs: run.glyphs,
                width: run.width,
                range,
            }],
        }
    }
}

/// Characters that end a paragraph. Each makes a mandatory break, and none of
/// them is drawn.
fn is_newline(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// A paragraph, shaped once, as a ruler for candidate lines.
struct Ruler<'a> {
    text: &'a str,
    run: ShapedRun,
    tracking: f32,
    /// Every place the text may break, as byte offsets, ending with its end.
    breaks: Vec<usize>,
}

impl<'a> Ruler<'a> {
    fn new(shaper: &Shaper, spec: &TextSpec, text: &'a str) -> Self {
        let run = shaper.shape(&TextSpec {
            text: text.to_string().into(),
            ..spec.clone()
        });
        let mut breaks: Vec<usize> = linebreaks(text)
            .filter(|&(at, kind)| at > 0 && (kind == BreakOpportunity::Allowed || at == text.len()))
            .map(|(at, _)| at)
            .collect();
        if breaks.last() != Some(&text.len()) {
            breaks.push(text.len());
        }
        Ruler {
            text,
            run,
            tracking: spec.font.letter_spacing,
            breaks,
        }
    }

    /// Where the pen is at byte `at`: before the first glyph drawn from it or
    /// after it.
    fn pen_at(&self, at: usize) -> f32 {
        self.run
            .glyphs
            .iter()
            .find(|g| g.cluster as usize >= at)
            .map_or(self.run.width, |g| g.pen)
    }

    /// How wide `start..end` is, with its trailing whitespace hanging.
    fn width(&self, start: usize, end: usize) -> f32 {
        let end = self.ink_end(start, end);
        if end <= start {
            return 0.0;
        }
        let right = if end >= self.text.len() {
            self.run.width
        } else {
            // The tracking before the next cluster belongs to the gap, not to
            // this span.
            self.pen_at(end) - self.tracking
        };
        right - self.pen_at(start)
    }

    fn ink_end(&self, start: usize, end: usize) -> usize {
        start + self.text[start..end].trim_end().len()
    }

    /// The widest span that may not be broken: a paragraph's min-content.
    fn widest_word(&self) -> f32 {
        let mut start = 0;
        let mut widest = 0.0f32;
        for &b in &self.breaks {
            widest = widest.max(self.width(start, b));
            start = b;
        }
        widest
    }

    /// The last cluster boundary in `start..end` that keeps `start..` within
    /// `limit`, or the first one if none does: a line always takes at least
    /// one cluster, or it would never advance.
    fn emergency_cut(&self, start: usize, end: usize, limit: f32) -> usize {
        let mut bounds: Vec<usize> = self
            .run
            .glyphs
            .iter()
            .map(|g| g.cluster as usize)
            .filter(|&c| c > start && c < end)
            .collect();
        bounds.sort_unstable();
        bounds.dedup();
        bounds
            .iter()
            .rev()
            .copied()
            .find(|&c| self.width(start, c) <= limit)
            .or(bounds.first().copied())
            .unwrap_or(end)
    }

    /// The greedy fit: each line is as long as `limit` allows.
    fn fit(&self, limit: f32) -> Vec<Range<usize>> {
        // A hair over, so a line measured at exactly its own width fits it
        // whatever rounding the float sums took on the way. A box whose
        // padding is wider than it offers less than nothing, and is offered
        // nothing: under a negative limit even a hanging space, which costs
        // no width, would not fit, and the line would never advance.
        let limit = limit.max(0.0) + 1e-3;
        let mut lines = Vec::new();
        let mut start = 0;
        let mut fitted: Option<usize> = None;
        let mut k = 0;
        while k < self.breaks.len() {
            let b = self.breaks[k];
            if self.width(start, b) <= limit {
                fitted = Some(b);
                k += 1;
                continue;
            }
            let cut = match fitted {
                Some(f) if f > start => f,
                // Nothing fitted since the last break: one word is wider than
                // the line by itself.
                _ => self.emergency_cut(start, self.ink_end(start, b), limit),
            };
            lines.push(start..cut);
            start = cut;
            fitted = None;
            // `b` is tried again against the new line.
        }
        if start < self.text.len() || lines.is_empty() {
            lines.push(start..self.text.len());
        }
        lines
    }
}

impl Shaper {
    /// Lay `spec` out against the width `available`.
    ///
    /// Text that does not wrap is one line whatever it is offered. Text that
    /// does is broken where Unicode allows, at most [`TextSpec::max_lines`]
    /// lines of it are kept, and with [`Overflow::Elide`] the last of those
    /// ends in an ellipsis if anything was cut.
    pub fn lay_out(&self, spec: &TextSpec, available: Available) -> ShapedText {
        let text = spec.text.as_str();
        if !spec.wrap {
            return ShapedText::of_run(self.shape(spec), 0..text.len());
        }

        // Paragraphs, by newline. Each keeps its newline in its range but not
        // in what is shaped.
        let mut paragraphs: Vec<(usize, &str)> = Vec::new();
        let mut start = 0;
        for (i, c) in text.char_indices() {
            if is_newline(c) {
                // CR LF is one break.
                if c == '\n' && text[..i].ends_with('\r') {
                    start = i + 1;
                    continue;
                }
                paragraphs.push((start, &text[start..i]));
                start = i + c.len_utf8();
            }
        }
        paragraphs.push((start, &text[start..]));
        let rulers: Vec<(usize, Ruler<'_>)> = paragraphs
            .into_iter()
            .map(|(at, p)| (at, Ruler::new(self, spec, p)))
            .collect();

        let limit = match available {
            Available::MaxContent => f32::INFINITY,
            Available::Definite(w) => w,
            Available::MinContent => rulers
                .iter()
                .map(|(_, r)| r.widest_word())
                .fold(0.0, f32::max),
        };

        let mut ranges: Vec<Range<usize>> = Vec::new();
        for (at, ruler) in &rulers {
            ranges.extend(
                ruler
                    .fit(limit)
                    .into_iter()
                    .map(|r| at + r.start..at + r.end),
            );
        }

        let max = spec.max_lines.map_or(usize::MAX, |m| m.max(1) as usize);
        let cut = ranges.len() > max;
        ranges.truncate(max);

        let line_of = |range: Range<usize>| {
            let ink = text[range.clone()].trim_end_matches(|c: char| c.is_whitespace());
            let run = self.shape(&TextSpec {
                text: ink.to_string().into(),
                ..spec.clone()
            });
            Line {
                glyphs: run.glyphs,
                width: run.width,
                range,
            }
        };
        let last = ranges.len() - 1;
        let mut lines: Vec<Line> = Vec::with_capacity(ranges.len());
        for (k, range) in ranges.into_iter().enumerate() {
            if k == last && cut && spec.overflow == Overflow::Elide {
                lines.push(self.elided_tail(spec, text, range, limit));
            } else {
                lines.push(line_of(range));
            }
        }

        let first = self.shape(&TextSpec {
            text: "".into(),
            ..spec.clone()
        });
        ShapedText {
            width: lines.iter().map(|l| l.width).fold(0.0, f32::max),
            line_height: first.height,
            baseline: first.baseline,
            font_size: first.font_size,
            weight: first.weight,
            lines,
        }
    }

    /// The last line kept under a line limit, ending in an ellipsis.
    ///
    /// Everything from the line's start to the end of the text is offered, its
    /// newlines read as spaces, with the ellipsis already on: if that fits, the
    /// line shows as much as there is and then the ellipsis, and if it does not,
    /// [`Shaper::shape_elided`] cuts it back and puts the ellipsis on again.
    fn elided_tail(&self, spec: &TextSpec, text: &str, range: Range<usize>, limit: f32) -> Line {
        let rest: String = text[range.start..]
            .trim_end()
            .chars()
            .map(|c| if is_newline(c) { ' ' } else { c })
            .collect();
        let spec = TextSpec {
            text: format!("{rest}\u{2026}").into(),
            ..spec.clone()
        };
        let run = self.shape_elided(&spec, limit);
        Line {
            width: run.width,
            glyphs: run.glyphs,
            range: range.start..text.len(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::Font as SpecFont;

    fn spec(text: &'static str) -> TextSpec {
        TextSpec {
            wrap: true,
            ..TextSpec::new(text, SpecFont::new(10.0))
        }
    }

    fn lines(spec: &TextSpec, available: Available) -> Vec<String> {
        let t = crate::bundled::shaper().lay_out(spec, available);
        t.lines
            .iter()
            .map(|l| spec.text.as_str()[l.range.clone()].to_string())
            .collect()
    }

    fn width_of(text: &'static str) -> f32 {
        crate::bundled::shaper()
            .shape(&TextSpec::new(text, SpecFont::new(10.0)))
            .width
    }

    #[test]
    fn unwrapped_text_is_one_line_at_any_width() {
        let s = TextSpec::new("one two three", SpecFont::new(10.0));
        assert_eq!(lines(&s, Available::Definite(5.0)), ["one two three"]);
    }

    #[test]
    fn max_content_is_a_line_per_paragraph() {
        assert_eq!(
            lines(&spec("one two three"), Available::MaxContent),
            ["one two three"]
        );
        assert_eq!(
            lines(&spec("one\ntwo three"), Available::MaxContent),
            ["one", "two three"]
        );
    }

    #[test]
    fn a_line_takes_as_many_words_as_fit() {
        // Room for either pair, not for three words.
        let w = width_of("one two").max(width_of("three four")) + 1.0;
        assert!(w < width_of("one two three"));
        assert_eq!(
            lines(&spec("one two three four"), Available::Definite(w)),
            ["one two ", "three four"]
        );
    }

    #[test]
    fn trailing_space_hangs_and_costs_no_width() {
        // "one two" fits exactly; the space after it must not push "two" down.
        let w = width_of("one two");
        let t = crate::bundled::shaper().lay_out(&spec("one two three"), Available::Definite(w));
        assert_eq!(t.lines.len(), 2);
        assert!(
            (t.lines[0].width - w).abs() < 0.01,
            "{} vs {w}",
            t.lines[0].width
        );
    }

    #[test]
    fn a_line_narrower_than_a_letter_still_ends() {
        // Narrower than any letter, down to a negative width, a box whose
        // padding is wider than it: every word is cut to a cluster a line,
        // and the last cut reaches the end of the text.
        for w in [-6.0, 0.0, 1.0, width_of("l") + 0.5] {
            assert_eq!(
                lines(&spec("low cut"), Available::Definite(w)).concat(),
                "low cut",
                "at {w}"
            );
        }
    }

    #[test]
    fn min_content_is_the_widest_word() {
        let t = crate::bundled::shaper().lay_out(&spec("a bb wwwwww cc"), Available::MinContent);
        assert!(
            (t.width - width_of("wwwwww")).abs() < 0.01,
            "{} vs {}",
            t.width,
            width_of("wwwwww")
        );
        assert!(t.lines.len() >= 3);
    }

    #[test]
    fn a_hyphen_is_a_place_to_break() {
        let w = width_of("well-").max(width_of("known")) + 0.5;
        assert_eq!(
            lines(&spec("well-known"), Available::Definite(w)),
            ["well-", "known"]
        );
    }

    #[test]
    fn a_no_break_space_holds_its_neighbours_together() {
        // Room for "10 dB", not for "go 10 dB": without the no-break space it
        // would end a line after "go 10".
        let w = width_of("10\u{A0}dB") + 1.0;
        assert!(w < width_of("go 10\u{A0}dB"));
        let ls = lines(&spec("go 10\u{A0}dB now"), Available::Definite(w));
        assert!(ls.contains(&"10\u{A0}dB ".to_string()), "{ls:?}");
    }

    #[test]
    fn a_word_wider_than_the_line_breaks_inside_itself() {
        let w = width_of("abcd") + 0.5;
        let ls = lines(&spec("abcdefghij"), Available::Definite(w));
        assert!(ls.len() >= 3, "{ls:?}");
        assert_eq!(ls.concat(), "abcdefghij", "nothing is lost or repeated");
        let t = crate::bundled::shaper().lay_out(&spec("abcdefghij"), Available::Definite(w));
        assert!(t.lines.iter().all(|l| l.width <= w + 0.01));
    }

    #[test]
    fn every_newline_breaks_and_none_is_drawn() {
        let s = spec("a\nb\r\nc\u{2028}d");
        assert_eq!(lines(&s, Available::MaxContent).len(), 4);
        let t = crate::bundled::shaper().lay_out(&s, Available::MaxContent);
        assert!(
            t.lines.iter().all(|l| l.glyphs.len() == 1),
            "a newline left a glyph"
        );
    }

    #[test]
    fn an_empty_paragraph_is_an_empty_line() {
        assert_eq!(
            lines(&spec("a\n\nb"), Available::MaxContent),
            ["a", "", "b"]
        );
    }

    #[test]
    fn narrower_is_taller() {
        let s = spec("the quick brown fox jumps over the lazy dog");
        let shaper = crate::bundled::shaper();
        let mut last = 0.0;
        for w in [400.0, 120.0, 80.0, 40.0] {
            let h = shaper.lay_out(&s, Available::Definite(w)).height();
            assert!(h >= last, "{w}: {h} < {last}");
            last = h;
        }
    }

    #[test]
    fn a_line_limit_keeps_that_many_and_marks_the_cut() {
        let w = width_of("one two") + 1.0;
        let s = TextSpec {
            max_lines: Some(2),
            overflow: Overflow::Elide,
            ..spec("one two three four five six")
        };
        let t = crate::bundled::shaper().lay_out(&s, Available::Definite(w));
        assert_eq!(t.lines.len(), 2);
        let ellipsis = crate::bundled::sans().glyph_for('\u{2026}').unwrap();
        assert_eq!(t.lines[1].glyphs.last().unwrap().glyph, ellipsis);
        assert!(t.lines[1].width <= w + 0.01);
        // Clipped instead, the cut is silent.
        let clipped = crate::bundled::shaper().lay_out(
            &TextSpec {
                overflow: Overflow::Clip,
                ..s.clone()
            },
            Available::Definite(w),
        );
        assert_eq!(clipped.lines.len(), 2);
        assert_ne!(clipped.lines[1].glyphs.last().unwrap().glyph, ellipsis);
    }

    #[test]
    fn a_limit_the_text_does_not_reach_adds_no_ellipsis() {
        let s = TextSpec {
            max_lines: Some(5),
            overflow: Overflow::Elide,
            ..spec("one two")
        };
        let t = crate::bundled::shaper().lay_out(&s, Available::Definite(400.0));
        let ellipsis = crate::bundled::sans().glyph_for('\u{2026}').unwrap();
        assert!(t.lines[0].glyphs.iter().all(|g| g.glyph != ellipsis));
    }

    #[test]
    fn a_limit_that_cuts_at_a_newline_still_marks_it() {
        // Line one fits whole, so it would end flush with no sign that a
        // second paragraph was dropped.
        let s = TextSpec {
            max_lines: Some(1),
            overflow: Overflow::Elide,
            ..spec("short\nmore")
        };
        let t = crate::bundled::shaper().lay_out(&s, Available::Definite(400.0));
        let ellipsis = crate::bundled::sans().glyph_for('\u{2026}').unwrap();
        assert_eq!(t.lines.len(), 1);
        assert_eq!(t.lines[0].glyphs.last().unwrap().glyph, ellipsis);
    }

    #[test]
    fn tracking_is_counted_in_the_fit() {
        let plain = spec("aa bb cc dd");
        let tracked = TextSpec {
            font: SpecFont::new(10.0).tracking(4.0),
            ..plain.clone()
        };
        let w = width_of("aa bb") + 1.0;
        let shaper = crate::bundled::shaper();
        let a = shaper.lay_out(&plain, Available::Definite(w)).lines.len();
        let b = shaper.lay_out(&tracked, Available::Definite(w)).lines.len();
        assert!(b > a, "{a} {b}");
        assert!(
            shaper
                .lay_out(&tracked, Available::Definite(w))
                .lines
                .iter()
                .all(|l| l.width <= w + 0.01)
        );
    }
}
