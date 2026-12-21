//! A view of a buffer: the lines in view, a gutter and a scrollbar.

use std::ops::Range;
use std::sync::Arc;

use fairlightui_buffer::{Buffer, Rope};
use fairlightui_core::node::Paint;
use fairlightui_core::prelude::*;
use fairlightui_core::ui::Clipboard;

use crate::colour::{Colourer, Colours};
use crate::editor::{Command, Editor};
use crate::keymap;
use crate::viewport::Viewport;

/// How many lines a wheel notch scrolls.
const NOTCH_LINES: f32 = 3.0;

/// A caret's width.
const CARET: f32 = 2.0;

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
    pub selection: Finish,
    pub caret: Finish,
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
            selection: Color::hex(0x3a4a6a).into(),
            caret: Color::hex(0xe8e8f0).into(),
        }
    }
}

/// A buffer edited, shown from where it is scrolled to, of which only the
/// lines in view are drawn.
///
/// The host tells it how big it is drawn, [`resize`](Self::resize), and
/// gives it the intents on its controls, [`apply`](Self::apply): the text,
/// which takes the keys and the wheel, and the scrollbar beside it.
pub struct View {
    editor: Editor,
    viewport: Viewport,
    look: Look,
    size: Size,
    id: Id,
    colours: Option<Colours>,
    colourer: Option<Colourer>,
}

impl View {
    /// A view of `buffer` at its top, its controls' ids made from `id`.
    pub fn new(buffer: Buffer, look: Look, id: Id) -> View {
        let viewport = Viewport::new(look.line, 0.0);
        View {
            editor: Editor::new(buffer, look.tab),
            viewport,
            look,
            size: Size::ZERO,
            id,
            colours: None,
            colourer: None,
        }
    }

    /// Colour the text by `colourer`, asking it again whenever the text
    /// changes. Until its colours come back to
    /// [`set_colours`](Self::set_colours), the text is drawn in the last it
    /// had, moved through the edits since.
    pub fn colour_by(&mut self, mut colourer: Colourer) {
        colourer.ask(self.editor.buffer());
        self.colourer = Some(colourer);
    }

    /// Draw the text in `colours`, unless those it has are of a later
    /// version of it.
    pub fn set_colours(&mut self, colours: Colours) {
        if self.colours.as_ref().is_none_or(|c| c.version() < colours.version()) {
            self.colours = Some(colours);
        }
    }

    pub fn buffer(&self) -> &Buffer {
        self.editor.buffer()
    }

    pub fn editor(&self) -> &Editor {
        &self.editor
    }

    pub fn viewport(&self) -> &Viewport {
        &self.viewport
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    /// Replace `range` with `text`, for an edit made elsewhere; see
    /// [`Editor::edit_elsewhere`].
    pub fn edit_elsewhere(&mut self, range: Range<usize>, text: &str) {
        self.editor.edit_elsewhere(range, text);
        if let Some(c) = &mut self.colourer {
            c.ask(self.editor.buffer());
        }
    }

    /// Draw it `size`, gutter and scrollbar included.
    pub fn resize(&mut self, size: Size) {
        self.size = size;
        self.viewport.set_height(self.editor.buffer(), size.h);
    }

    pub fn scroll_by(&mut self, dy: f64) {
        self.viewport.scroll_by(self.editor.buffer(), dy);
    }

    /// The text's id, which takes the keys and the wheel.
    pub fn text_id(&self) -> Id {
        self.id.indexed(0)
    }

    pub fn bar_id(&self) -> Id {
        self.id.indexed(1)
    }

    /// Hear `action` if it is on one of this view's controls, and say
    /// whether it was: cut, copy and paste reach `clipboard`.
    pub fn apply(&mut self, action: &Action, clipboard: &mut dyn Clipboard) -> bool {
        let heard = self.hear(action, clipboard);
        if let Some(c) = &mut self.colourer {
            c.ask(self.editor.buffer());
        }
        heard
    }

    fn hear(&mut self, action: &Action, clipboard: &mut dyn Clipboard) -> bool {
        let text = self.text_id();
        match action {
            &Action::SetValue { id, normalized } if id == text || id == self.bar_id() => {
                self.viewport.set_fraction(self.editor.buffer(), 1.0 - normalized);
            }
            Action::Key { id, press } if *id == text => {
                let Some(command) = keymap::command(*press) else { return true };
                self.editor.run(command, clipboard);
                self.reveal();
            }
            // Control characters typed are keys' business: Enter's, Tab's.
            Action::Type { id, text: typed } if *id == text => {
                let typed: String = typed.as_str().chars().filter(|c| !c.is_control()).collect();
                if !typed.is_empty() {
                    self.editor.run(Command::Insert(typed), clipboard);
                    self.reveal();
                }
            }
            &Action::Caret { id, at, extend, clicks } if id == text => {
                let s = self.editor.buffer();
                let y = self.viewport.y(s) + f64::from(at.y);
                let row = (y / f64::from(self.look.line)).floor().max(0.0) as usize;
                let column = (at.x / self.look.advance).round().max(0.0) as usize;
                let offset = self.editor.offset_at(row, column);
                match clicks {
                    2 => self.editor.select_word(offset),
                    n if n >= 3 => self.editor.select_line(row.min(s.text().line_count() - 1)),
                    _ => self.editor.click(offset, extend),
                }
                self.reveal();
            }
            _ => return false,
        }
        true
    }

    /// Scroll the last caret into view.
    fn reveal(&mut self) {
        let s = self.editor.buffer();
        let head = self.editor.spans().last().expect("a selection").head;
        self.viewport.reveal(s, s.text().offset_to_point(head).row);
    }

    /// How wide the gutter's numbers are: the last line's, and an advance
    /// before it. Two more advances part it from the text.
    fn gutter(&self) -> f32 {
        let digits = self.editor.buffer().text().line_count().ilog10() as f32 + 1.0;
        (digits + 1.0) * self.look.advance
    }

    /// The view, filling its parent: the gutter, the text and the
    /// scrollbar, in a row.
    pub fn build(&self, b: &mut Builder) {
        let (s, v, look) = (&**self.editor.buffer(), &self.viewport, &self.look);
        let rows = v.rows(s);
        let (selections, carets) = self.marks(rows.clone(), v.first_top(s));
        let top = v.first_top(s);
        let gutter = self.gutter();
        let gap = 2.0 * look.advance;
        let columns = ((self.size.w - gutter - gap - BAR) / look.advance).ceil().max(0.0) as usize;

        let numbers: Arc<[Str]> = rows.clone().map(|r| Str::from((r + 1).to_string())).collect();
        let colours = match (&self.colours, rows.is_empty()) {
            (Some(c), false) => c.within(s, s.text().line_range(rows.start).start..s.text().line_range(rows.end - 1).end),
            _ => Vec::new(),
        };
        let (lines, tints): (Vec<Str>, Vec<Arc<[Tint]>>) = rows
            .clone()
            .map(|r| {
                let (line, tints) = shown(s.text(), r, look.tab, columns, &colours);
                (Str::from(line), tints.into())
            })
            .unzip();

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
                paint: lines_paint(numbers, Arc::from([]), look, TextAlign::Right, top, look.numbers),
                ..Default::default()
            });
            // The selections behind the text, and the carets in front.
            let text = Node::new(Style::stack().grow(1.0).clip()).id(self.text_id()).semantics(
                Semantics::new(Role::ScrollArea)
                    .label("TEXT")
                    .value(value, display.clone())
                    .actions(Actions::SET_VALUE | Actions::KEYS)
                    .control(Control { travel: Travel::None, wheel, stroke: false }),
            );
            b.child(text, |b| {
                for r in selections {
                    b.leaf(Node::fill(Style::stack().at(r.x, r.y).size(r.w, r.h), look.selection));
                }
                b.leaf(Node {
                    style: Style::inset_fill(0.0),
                    paint: lines_paint(lines.into(), tints.into(), look, TextAlign::Left, top, look.text),
                    ..Default::default()
                });
                for r in carets {
                    b.leaf(Node::fill(Style::stack().at(r.x, r.y).size(r.w, r.h), look.caret));
                }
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

impl View {
    /// The selections' rectangles on `rows`, the first of which is at
    /// `top`, and the carets', within the text's box.
    fn marks(&self, rows: std::ops::Range<usize>, top: f32) -> (Vec<Rect>, Vec<Rect>) {
        let text = self.editor.buffer().text();
        let (line, advance) = (self.look.line, self.look.advance);
        let (mut selections, mut carets) = (Vec::new(), Vec::new());
        if rows.is_empty() {
            return (selections, carets);
        }
        let shown = text.line_range(rows.start).start..text.line_range(rows.end - 1).end;
        // Only those that reach the lines in view.
        let spans: Vec<_> =
            self.editor.spans().into_iter().filter(|s| s.range().end >= shown.start && s.range().start <= shown.end).collect();
        for (i, row) in rows.enumerate() {
            let y = top + i as f32 * line;
            let l = text.line_range(row);
            for span in &spans {
                let r = span.range();
                if !span.is_empty() && r.start <= l.end && r.end > l.start {
                    let from = if r.start > l.start { self.editor.column_of(r.start) } else { 0 };
                    // A selection that goes on past the line takes its break.
                    let to = if r.end <= l.end { self.editor.column_of(r.end) } else { self.editor.column_of(l.end) + 1 };
                    selections.push(Rect::new(from as f32 * advance, y, (to - from) as f32 * advance, line));
                }
                if (l.start..=l.end).contains(&span.head) {
                    let x = self.editor.column_of(span.head) as f32 * advance - CARET / 2.0;
                    carets.push(Rect::new(x.max(0.0), y, CARET, line));
                }
            }
        }
        (selections, carets)
    }
}

fn lines_paint(
    lines: Arc<[Str]>,
    tints: Arc<[Arc<[Tint]>]>,
    look: &Look,
    align: TextAlign,
    top: f32,
    finish: Finish,
) -> Paint {
    Paint::Lines { lines, tints, font: look.font.clone(), align, height: look.line, top, finish }
}

/// Line `row` as it is drawn, and its tints: tabs to the next multiple of
/// `tab` columns, and no more than `columns` of it, so a line of megabytes
/// costs what fits. `colours` are by the text's offsets, in order.
fn shown(text: &Rope, row: usize, tab: usize, columns: usize, colours: &[(Range<usize>, Color)]) -> (String, Vec<Tint>) {
    let (mut out, mut tints) = (String::new(), Vec::<Tint>::new());
    let mut column = 0;
    let line = text.line_range(row);
    let mut at = line.start;
    let mut k = colours.partition_point(|(r, _)| r.end <= at);
    'chunks: for chunk in text.chunks_in(line) {
        for c in chunk.chars() {
            if column >= columns {
                break 'chunks;
            }
            let start = out.len() as u32;
            if c == '\t' {
                let to = (column / tab + 1) * tab;
                out.extend(std::iter::repeat_n(' ', to - column));
                column = to;
            } else {
                out.push(c);
                column += 1;
            }
            while colours.get(k).is_some_and(|(r, _)| r.end <= at) {
                k += 1;
            }
            if let Some((r, color)) = colours.get(k)
                && r.start <= at
            {
                let end = out.len() as u32;
                match tints.last_mut() {
                    Some(t) if t.end == start && t.color == *color => t.end = end,
                    _ => tints.push(Tint { start, end, color: *color }),
                }
            }
            at += c.len_utf8();
        }
    }
    (out, tints)
}

#[cfg(test)]
mod tests;
