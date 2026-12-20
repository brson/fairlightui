//! A view of a buffer: the lines in view, a gutter and a scrollbar.

use std::sync::Arc;

use fairlightui_buffer::{Buffer, Rope};
use fairlightui_core::node::Paint;
use fairlightui_core::prelude::*;

use crate::viewport::Viewport;

/// How many lines a wheel notch scrolls.
const NOTCH_LINES: f32 = 3.0;

/// The scrollbar's width, and its thumb's shortest.
const BAR: f32 = 8.0;
const THUMB_MIN: f32 = 16.0;

/// How a view looks: its font, measured, and its finishes.
#[derive(Clone, Debug)]
pub struct Look {
    pub font: Font,
    /// A line's height, in pixels.
    pub line: f32,
    /// A char's advance, in pixels: the face is monospace.
    pub advance: f32,
    /// How many columns a tab goes to the next multiple of.
    pub tab: usize,
    pub ground: Finish,
    pub text: Finish,
    pub numbers: Finish,
    pub thumb: Finish,
}

impl Look {
    /// `font`'s line height and advance as `metrics` measures them, with
    /// the finishes of a dark scheme.
    pub fn new(font: Font, metrics: &mut dyn TextMeasure) -> Look {
        const PROBE: &str = "0000000000";
        let size = metrics.measure(&TextSpec::new(PROBE, font.clone()), Available::MaxContent);
        Look {
            font,
            line: size.h.ceil(),
            advance: size.w / PROBE.len() as f32,
            tab: 4,
            ground: Color::hex(0x24242a).into(),
            text: Color::hex(0xc8c8d0).into(),
            numbers: Color::hex(0x6c6c78).into(),
            thumb: Color::hex(0x4a4a56).into(),
        }
    }
}

/// A buffer shown from where it is scrolled to, of which only the lines in
/// view are drawn.
///
/// The host tells it how big it is drawn, [`resize`](Self::resize), and
/// gives it the intents on its controls, [`apply`](Self::apply): the text,
/// which takes the wheel, and the scrollbar beside it.
pub struct View {
    buffer: Buffer,
    viewport: Viewport,
    look: Look,
    size: Size,
    id: Id,
}

impl View {
    /// A view of `buffer` at its top, its controls' ids made from `id`.
    pub fn new(buffer: Buffer, look: Look, id: Id) -> View {
        let viewport = Viewport::new(look.line, 0.0);
        View { buffer, viewport, look, size: Size::ZERO, id }
    }

    pub fn buffer(&self) -> &Buffer {
        &self.buffer
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    /// Draw it `size`, gutter and scrollbar included.
    pub fn resize(&mut self, size: Size) {
        self.size = size;
        self.viewport.set_height(&self.buffer, size.h);
    }

    pub fn scroll_by(&mut self, dy: f64) {
        self.viewport.scroll_by(&self.buffer, dy);
    }

    /// The text's id, which takes the wheel.
    pub fn text_id(&self) -> Id {
        self.id.indexed(0)
    }

    pub fn bar_id(&self) -> Id {
        self.id.indexed(1)
    }

    /// Hear `action` if it is on one of this view's controls, and say
    /// whether it was.
    pub fn apply(&mut self, action: &Action) -> bool {
        match *action {
            Action::SetValue { id, normalized } if id == self.text_id() || id == self.bar_id() => {
                self.viewport.set_fraction(&self.buffer, 1.0 - normalized);
                true
            }
            _ => false,
        }
    }

    /// How wide the gutter's numbers are: the last line's, and an advance
    /// before it. Two more advances part it from the text.
    fn gutter(&self) -> f32 {
        let digits = self.buffer.text().line_count().ilog10() as f32 + 1.0;
        (digits + 1.0) * self.look.advance
    }

    /// The view, filling its parent: the gutter, the text and the
    /// scrollbar, in a row.
    pub fn build(&self, b: &mut Builder) {
        let (s, v, look) = (&*self.buffer, &self.viewport, &self.look);
        let rows = v.rows(s);
        let top = v.first_top(s);
        let gutter = self.gutter();
        let gap = 2.0 * look.advance;
        let columns = ((self.size.w - gutter - gap - BAR) / look.advance).ceil().max(0.0) as usize;

        let numbers: Arc<[Str]> = rows.clone().map(|r| Str::from((r + 1).to_string())).collect();
        let lines: Arc<[Str]> = rows.map(|r| Str::from(shown(s.text(), r, look.tab, columns))).collect();

        // The scrollbar's value is 1 at the top, as a drag up and the
        // wheel turned up move it, so both push the text the way they go.
        let value = 1.0 - v.fraction(s);
        let max = v.max_y(s) as f32;
        let wheel = if max == 0.0 { 0.0 } else { (NOTCH_LINES * look.line / max).min(1.0) };
        let thumb = (v.shown(s) * self.size.h).max(THUMB_MIN).min(self.size.h);
        let travel = self.size.h - thumb;
        let display = format!("line {}", v.rows(s).start + 1);

        b.child(Node::fill(Style::row().fill(), look.ground), |b| {
            b.leaf(Node {
                style: Style::stack().w(gutter).margin(Edges { right: gap, ..Edges::default() }),
                paint: lines_paint(numbers, look, TextAlign::Right, top, look.numbers),
                ..Default::default()
            });
            b.leaf(Node {
                style: Style::stack().grow(1.0),
                paint: lines_paint(lines, look, TextAlign::Left, top, look.text),
                semantics: Semantics::new(Role::ScrollArea)
                    .label("TEXT")
                    .value(value, display.clone())
                    .actions(Actions::SET_VALUE)
                    .control(Control { travel: Travel::None, wheel, stroke: false }),
                id: Some(self.text_id()),
                ..Default::default()
            });
            b.child(
                Node::new(Style::stack().w(BAR)).id(self.bar_id()).semantics(
                    Semantics::new(Role::Slider)
                        .label("SCROLL")
                        .value(value, display)
                        .actions(Actions::SET_VALUE)
                        .control(Control {
                            travel: Travel::Vertical(Extent::Px(travel.max(1.0))),
                            wheel,
                            stroke: false,
                        }),
                ),
                |b| {
                    if max > 0.0 {
                        let y = (1.0 - value) * travel;
                        b.leaf(Node::rounded(Style::stack().at(1.0, y).size(BAR - 2.0, thumb), look.thumb, 3.0));
                    }
                },
            );
        });
    }
}

fn lines_paint(lines: Arc<[Str]>, look: &Look, align: TextAlign, top: f32, finish: Finish) -> Paint {
    Paint::Lines { lines, font: look.font.clone(), align, height: look.line, top, finish }
}

/// Line `row` as it is drawn: tabs to the next multiple of `tab` columns,
/// and no more than `columns` of it, so a line of megabytes costs what fits.
fn shown(text: &Rope, row: usize, tab: usize, columns: usize) -> String {
    let mut out = String::new();
    let mut column = 0;
    'chunks: for chunk in text.chunks_in(text.line_range(row)) {
        for c in chunk.chars() {
            if column >= columns {
                break 'chunks;
            }
            if c == '\t' {
                let to = (column / tab + 1) * tab;
                out.extend(std::iter::repeat_n(' ', to - column));
                column = to;
            } else {
                out.push(c);
                column += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
