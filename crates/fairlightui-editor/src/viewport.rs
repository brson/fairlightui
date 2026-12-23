//! Where a view of a buffer is scrolled to.

use std::ops::Range;

use fairlightui_buffer::{Anchor, Point, Snapshot};

/// Where a view of a buffer is scrolled to, and how tall it is.
///
/// The place scrolled to is the line at the top of the view, as an anchor
/// at its start, and how far into that line the view's top edge is, in
/// pixels: not a total in pixels, so an edit above the view leaves what is
/// in it where it was. Every line is `line` pixels tall until the display
/// map wraps and folds them.
///
/// Every question is asked of the snapshot of the buffer the view shows,
/// which the viewport does not keep. A place past the end of the text,
/// after the text under the view was deleted, is read as the end.
#[derive(Clone, Debug)]
pub struct Viewport {
    /// At the start of the line at the top, before it, so text typed at
    /// the start of that line is in view.
    top: Anchor,
    /// How far into the top line the view's top edge is, in `0..line`.
    into: f64,
    line: f64,
    height: f64,
}

impl Viewport {
    /// A view at the top of the text, its lines `line` tall, `height` tall.
    pub fn new(line: f32, height: f32) -> Viewport {
        assert!(line > 0.0, "lines have height");
        Viewport { top: Anchor::START, into: 0.0, line: f64::from(line), height: f64::from(height.max(0.0)) }
    }

    pub fn line(&self) -> f32 {
        self.line as f32
    }

    pub fn height(&self) -> f32 {
        self.height as f32
    }

    /// Make every line `line` tall, as a larger font does, keeping the same
    /// line at the top and as far into it, as a share of it.
    pub fn set_line(&mut self, s: &Snapshot, line: f32) {
        assert!(line > 0.0, "lines have height");
        let line = f64::from(line);
        self.into = self.into / self.line * line;
        self.line = line;
        self.scroll_to(s, self.y(s));
    }

    /// Make the view `height` tall, keeping its top where it is if it can.
    pub fn set_height(&mut self, s: &Snapshot, height: f32) {
        self.height = f64::from(height.max(0.0));
        self.scroll_to(s, self.y(s));
    }

    /// How tall the whole text is.
    pub fn extent(&self, s: &Snapshot) -> f64 {
        s.text().line_count() as f64 * self.line
    }

    /// The furthest the view scrolls: the last line at the bottom.
    pub fn max_y(&self, s: &Snapshot) -> f64 {
        (self.extent(s) - self.height).max(0.0)
    }

    /// Where the view's top edge is, from the top of the text.
    pub fn y(&self, s: &Snapshot) -> f64 {
        let row = s.text().offset_to_point(s.offset_of(&self.top)).row;
        (row as f64 * self.line + self.into).min(self.max_y(s))
    }

    /// Put the view's top edge `y` from the top of the text, or as near as
    /// it goes.
    pub fn scroll_to(&mut self, s: &Snapshot, y: f64) {
        let y = y.clamp(0.0, self.max_y(s));
        let last = s.text().line_count() - 1;
        let row = ((y / self.line).floor() as usize).min(last);
        self.into = (y - row as f64 * self.line).clamp(0.0, self.line);
        self.top = s.anchor_before(s.text().point_to_offset(Point { row, column: 0 }));
    }

    pub fn scroll_by(&mut self, s: &Snapshot, dy: f64) {
        self.scroll_to(s, self.y(s) + dy);
    }

    /// Scroll as little as brings line `row` wholly into view, or as much
    /// of it as fits, its top first.
    pub fn reveal(&mut self, s: &Snapshot, row: usize) {
        let (top, y) = (row as f64 * self.line, self.y(s));
        if top + self.line > y + self.height {
            self.scroll_to(s, top + self.line - self.height);
        }
        if top < self.y(s) {
            self.scroll_to(s, top);
        }
    }

    /// The lines any of which is in view.
    pub fn rows(&self, s: &Snapshot) -> Range<usize> {
        let y = self.y(s);
        let first = (y / self.line).floor() as usize;
        let end = ((y + self.height) / self.line).ceil() as usize;
        first.min(s.text().line_count())..end.min(s.text().line_count())
    }

    /// Where the first of [`rows`](Self::rows) starts, from the view's top
    /// edge: zero or above it.
    pub fn first_top(&self, s: &Snapshot) -> f32 {
        let y = self.y(s);
        ((y / self.line).floor() * self.line - y) as f32
    }

    /// How far down the text the view is, 0 at the top and 1 at the
    /// bottom, for a scrollbar: 0 when it all fits.
    pub fn fraction(&self, s: &Snapshot) -> f32 {
        let max = self.max_y(s);
        if max == 0.0 { 0.0 } else { (self.y(s) / max) as f32 }
    }

    pub fn set_fraction(&mut self, s: &Snapshot, fraction: f32) {
        self.scroll_to(s, f64::from(fraction.clamp(0.0, 1.0)) * self.max_y(s));
    }

    /// How much of the text is in view, 1 when it all fits: a scrollbar's
    /// thumb's share of its track.
    pub fn shown(&self, s: &Snapshot) -> f32 {
        (self.height / self.extent(s)).min(1.0) as f32
    }
}

#[cfg(test)]
mod tests;
