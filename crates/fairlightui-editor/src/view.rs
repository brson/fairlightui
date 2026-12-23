//! A view of a buffer: the lines in view, a gutter and a scrollbar.

use std::ops::Range;
use std::sync::Arc;

use fairlightui_buffer::{Buffer, Rope};
use fairlightui_core::interact::KeyName;
use fairlightui_core::node::Paint;
use fairlightui_core::prelude::*;
use fairlightui_core::ui::Clipboard;

use crate::colour::{Colourer, Colours};
use crate::editor::{Command, Editor};
use crate::keymap::{self, Find};
use crate::search::Query;
use crate::viewport::Viewport;

/// How many lines a wheel notch scrolls.
const NOTCH_LINES: f32 = 3.0;

/// How many columns a notch scrolls sideways.
const NOTCH_COLUMNS: f32 = 6.0;

/// The most columns kept in view beside a caret scrolled to, when there
/// is room for them.
const REVEAL_MARGIN: f32 = 4.0;

/// How many advances part the gutter from the text.
const GAP_ADVANCES: f32 = 2.0;

/// A caret's width.
const CARET: f32 = 2.0;

/// The scrollbar's width, and its thumb's shortest.
const BAR: f32 = 8.0;
const THUMB_MIN: f32 = 16.0;

/// What the find bar says before the query, and the space about its line.
const FIND: &str = "find: ";
const FIND_PAD: f32 = 4.0;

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
    /// Behind every match of a search in view, and the find bar.
    pub found: Finish,
    pub find_bar: Finish,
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
            found: Color::hex(0x4a4430).into(),
            find_bar: Color::hex(0x2e2e36).into(),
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
    /// How far the text is scrolled sideways, in columns: the first drawn,
    /// and how much of it is cut off.
    left: f32,
    look: Look,
    size: Size,
    id: Id,
    colours: Option<Colours>,
    colourer: Option<Colourer>,
    /// The find bar, while it is open.
    finding: Option<Finding>,
    /// What was last looked for, which Ctrl+G goes on looking for with the
    /// bar closed.
    query: Option<Query>,
    found: Found,
}

/// The find bar, open: what is typed into it, and where the search began,
/// which typing into it looks on from.
struct Finding {
    typed: String,
    from: usize,
}

/// Every match of the query in one version of the text.
#[derive(Default)]
struct Found {
    version: u64,
    text: String,
    matches: Vec<Range<usize>>,
}

impl View {
    /// A view of `buffer` at its top, its controls' ids made from `id`.
    pub fn new(buffer: Buffer, look: Look, id: Id) -> View {
        let viewport = Viewport::new(look.line, 0.0);
        View {
            editor: Editor::new(buffer, look.tab),
            viewport,
            left: 0.0,
            look,
            size: Size::ZERO,
            id,
            colours: None,
            colourer: None,
            finding: None,
            query: None,
            found: Found::default(),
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
        self.find_all();
    }

    /// Draw it in `look` from now on, as from a larger font: the line at
    /// the top stays at the top.
    pub fn set_look(&mut self, look: Look) {
        self.viewport.set_line(self.editor.buffer(), look.line);
        self.look = look;
        self.resize(self.size);
    }

    /// Draw it `size`, gutter, scrollbar and find bar included.
    pub fn resize(&mut self, size: Size) {
        self.size = size;
        self.viewport.set_height(self.editor.buffer(), self.text_h());
    }

    /// How tall the find bar is drawn, while it is open.
    fn find_h(&self) -> f32 {
        if self.finding.is_some() { self.look.line + 2.0 * FIND_PAD } else { 0.0 }
    }

    /// How tall the text is drawn: all of the view but the find bar.
    fn text_h(&self) -> f32 {
        (self.size.h - self.find_h()).max(0.0)
    }

    /// What is typed into the find bar, while it is open.
    pub fn finding(&self) -> Option<&str> {
        self.finding.as_ref().map(|f| f.typed.as_str())
    }

    /// Every match of what was last looked for, in order, as of when the
    /// find bar was last open.
    pub fn matches(&self) -> &[Range<usize>] {
        &self.found.matches
    }

    pub fn scroll_by(&mut self, dy: f64) {
        self.viewport.scroll_by(self.editor.buffer(), dy);
    }

    /// How far the text is scrolled sideways, in columns.
    pub fn left(&self) -> f32 {
        self.left
    }

    /// How wide the text is drawn: the view less the gutter, the gap after
    /// it and the scrollbar.
    fn text_w(&self) -> f32 {
        (self.size.w - self.gutter() - GAP_ADVANCES * self.look.advance - BAR).max(0.0)
    }

    /// How many whole columns are in view.
    fn columns(&self) -> f32 {
        (self.text_w() / self.look.advance).floor()
    }

    /// Scroll sideways by `notches`, positive to the left, no further right
    /// than shows the longest line's end, unless it is already further.
    fn scroll_sideways(&mut self, notches: f32) {
        let longest = self.editor.buffer().text().summary().longest_line_chars() as f32;
        let max = (longest + 1.0 - self.columns()).max(0.0);
        let to = (self.left - notches * NOTCH_COLUMNS).max(0.0);
        self.left = if to > self.left { to.min(max.max(self.left)) } else { to };
    }

    /// The text's id, which takes the keys and the wheel: the whole view's,
    /// so a press on the find bar keeps the keys.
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
        self.find_all();
        heard
    }

    fn hear(&mut self, action: &Action, clipboard: &mut dyn Clipboard) -> bool {
        let text = self.text_id();
        match action {
            Action::Key { id, press } if *id == text && let Some(find) = keymap::find(*press, self.finding.is_some()) => {
                self.find(find, clipboard);
            }
            // Typed while the find bar is open, it is looked for.
            Action::Type { id, text: typed } if *id == text && self.finding.is_some() => {
                let typed: String = typed.as_str().chars().filter(|c| !c.is_control()).collect();
                self.finding.as_mut().expect("open").typed.push_str(&typed);
                self.look_again();
            }
            // A key that types, as a host says it before what it types,
            // waits for that.
            Action::Key { id, press } if *id == text && self.finding.is_some() && matches!(press.key, KeyName::Char(_)) && !press.mods.ctrl => {}
            Action::Caret { id, at, .. } if *id == text && self.finding.is_some() && at.y >= self.text_h() => {}
            // Any other key, or a click in the text, closes it and is the
            // text's.
            Action::Key { id, .. } | Action::Caret { id, .. } if *id == text && self.finding.is_some() => {
                self.close_find();
                return self.hear(action, clipboard);
            }
            &Action::Sideways { id, notches } if id == text => self.scroll_sideways(notches),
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
                let x = at.x - self.gutter() - GAP_ADVANCES * self.look.advance;
                let column = (x / self.look.advance + self.left).round().max(0.0) as usize;
                let offset = self.editor.offset_at(row, column);
                match clicks {
                    2 => self.editor.select_word(offset),
                    n if n >= 3 => self.editor.select_line(row.min(s.text().line_count() - 1)),
                    _ => self.editor.click(offset, extend),
                }
                // Where it landed is in view, unless a drag went past an
                // edge.
                self.reveal_by(0.0);
            }
            _ => return false,
        }
        true
    }

    /// Do what a key asks of a search.
    fn find(&mut self, find: Find, clipboard: &mut dyn Clipboard) {
        let text = self.editor.buffer().text();
        let spans = self.editor.spans();
        match find {
            Find::Open => {
                // What is selected, if it is some of one line, is looked
                // for; otherwise what was last.
                let first = spans[0].range();
                let selected: String = text.chunks_in(first.clone()).collect();
                let typed = match spans.len() == 1 && !selected.is_empty() && !selected.contains('\n') {
                    true => selected,
                    false => self.query.as_ref().map(|q| q.text().to_string()).unwrap_or_default(),
                };
                self.finding = Some(Finding { typed, from: first.start });
                self.resize(self.size);
                self.look_again();
            }
            Find::Next | Find::Previous => {
                let Some(q) = &self.query else { return };
                let found = match find {
                    Find::Next => q.next(text, spans[0].range().end),
                    _ => q.previous(text, spans[0].range().start),
                };
                if let Some(r) = found {
                    self.editor.select(&[r]);
                    self.reveal();
                }
            }
            Find::All => {
                self.find_all();
                if !self.found.matches.is_empty() {
                    let all = self.found.matches.clone();
                    self.editor.select(&all);
                    self.reveal();
                }
                self.close_find();
            }
            Find::Close => self.close_find(),
            Find::Erase { all } => {
                let typed = &mut self.finding.as_mut().expect("open").typed;
                match all {
                    true => typed.clear(),
                    false => {
                        typed.pop();
                    }
                }
                self.look_again();
            }
            Find::Paste => {
                if let Some(pasted) = clipboard.get() {
                    let line = pasted.split(['\n', '\r']).next().unwrap_or_default().to_string();
                    self.finding.as_mut().expect("open").typed.push_str(&line);
                    self.look_again();
                }
            }
        }
    }

    /// Look for what is typed into the find bar from where the search
    /// began: the first match there or after it is selected, and where
    /// there is none the selection stays as it is.
    fn look_again(&mut self) {
        let finding = self.finding.as_ref().expect("open");
        self.query = Query::new(&finding.typed);
        let from = finding.from.min(self.editor.buffer().len());
        if let Some(r) = self.query.as_ref().and_then(|q| q.next(self.editor.buffer().text(), from)) {
            self.editor.select(&[r]);
            self.reveal();
        }
    }

    fn close_find(&mut self) {
        self.finding = None;
        self.resize(self.size);
    }

    /// Find every match of the query while the find bar is open, if the
    /// text or the query changed since they were last found: with it
    /// closed, typing does not search the text a key.
    fn find_all(&mut self) {
        if self.finding.is_none() {
            return;
        }
        let s = self.editor.buffer();
        let query = self.query.as_ref().map_or("", |q| q.text());
        if self.found.version == s.version() && self.found.text == query {
            return;
        }
        self.found = Found {
            version: s.version(),
            text: query.to_string(),
            matches: self.query.as_ref().map(|q| q.matches(s.text(), 0..s.len())).unwrap_or_default(),
        };
    }

    /// What the find bar says of the matches: which of them is selected,
    /// and how many there are.
    fn found_said(&self) -> String {
        let all = &self.found.matches;
        let first = self.editor.spans()[0].range();
        match all.binary_search_by_key(&first.start, |r| r.start) {
            _ if self.query.is_none() => String::new(),
            _ if all.is_empty() => "no matches".into(),
            Ok(i) if all[i] == first => format!("{} of {}", i + 1, all.len()),
            _ if all.len() == 1 => "1 match".into(),
            _ => format!("{} matches", all.len()),
        }
    }

    /// Scroll the last caret into view, with a few columns beside it.
    fn reveal(&mut self) {
        self.reveal_by(REVEAL_MARGIN);
    }

    /// Scroll the last caret into view, with as many as `margin` columns
    /// beside it.
    fn reveal_by(&mut self, margin: f32) {
        let s = self.editor.buffer();
        let head = self.editor.spans().last().expect("a selection").head;
        self.viewport.reveal(s, s.text().offset_to_point(head).row);
        let column = self.editor.column_of(head) as f32;
        let shown = self.columns();
        let margin = margin.min((shown / 4.0).floor());
        if column < self.left + margin {
            self.left = (column - margin).max(0.0);
        } else if column > self.left + shown - margin - 1.0 {
            self.left = column - shown + margin + 1.0;
        }
    }

    /// How wide the gutter's numbers are: the last line's, and an advance
    /// before it. Two more advances part it from the text.
    fn gutter(&self) -> f32 {
        let digits = self.editor.buffer().text().line_count().ilog10() as f32 + 1.0;
        (digits + 1.0) * self.look.advance
    }

    /// The view, filling its parent: the gutter, the text and the
    /// scrollbar, in a row, and below them the find bar while it is open.
    pub fn build(&self, b: &mut Builder) {
        let s = &**self.editor.buffer();
        let v = &self.viewport;
        let max = v.max_y(s) as f32;
        let wheel = if max == 0.0 { 0.0 } else { (NOTCH_LINES * self.look.line / max).min(1.0) };
        let view = Node::fill(Style::column().fill(), self.look.ground).id(self.text_id()).semantics(
            Semantics::new(Role::ScrollArea)
                .label("TEXT")
                .value(1.0 - v.fraction(s), format!("line {}", v.rows(s).start + 1))
                .actions(Actions::SET_VALUE | Actions::KEYS)
                .control(Control { travel: Travel::None, wheel, stroke: false }),
        );
        b.child(view, |b| {
            self.text_row(b);
            if let Some(f) = &self.finding {
                self.find_bar(b, f);
            }
        });
    }

    /// The gutter, the text and the scrollbar, in a row as wide as the
    /// view and as tall as the text is drawn.
    fn text_row(&self, b: &mut Builder) {
        let (s, v, look) = (&**self.editor.buffer(), &self.viewport, &self.look);
        let rows = v.rows(s);
        let (selections, carets) = self.marks(rows.clone(), v.first_top(s));
        let found = self.found_marks(rows.clone(), v.first_top(s));
        let text_h = self.text_h();
        let top = v.first_top(s);
        let gutter = self.gutter();
        let gap = GAP_ADVANCES * look.advance;
        let text_w = self.text_w();
        // Whole columns are drawn from the first any of which is in view,
        // and moved left by how much of it is cut off.
        let first = self.left.floor();
        let cut = (self.left - first) * look.advance;
        let columns = (text_w / look.advance + 1.0).ceil() as usize;

        let numbers: Arc<[Str]> = rows.clone().map(|r| Str::from((r + 1).to_string())).collect();
        let colours = match (&self.colours, rows.is_empty()) {
            (Some(c), false) => c.within(s, s.text().line_range(rows.start).start..s.text().line_range(rows.end - 1).end),
            _ => Vec::new(),
        };
        let (lines, tints): (Vec<Str>, Vec<Arc<[Tint]>>) = rows
            .clone()
            .map(|r| {
                let (line, tints) = shown(s.text(), r, look.tab, first as usize..first as usize + columns, &colours);
                (Str::from(line), tints.into())
            })
            .unzip();

        // The scrollbar's value is 1 at the top, as a drag up and the
        // wheel turned up move it, so both push the text the way they go.
        let value = 1.0 - v.fraction(s);
        let max = v.max_y(s) as f32;
        let wheel = if max == 0.0 { 0.0 } else { (NOTCH_LINES * look.line / max).min(1.0) };
        let thumb = (v.shown(s) * text_h).max(THUMB_MIN).min(text_h);
        let travel = text_h - thumb;
        let display = format!("line {}", v.rows(s).start + 1);

        b.child(Node::new(Style::row().w(self.size.w).h(text_h)), |b| {
            b.leaf(Node {
                style: Style::stack().w(gutter).margin(Edges { right: gap, ..Edges::default() }),
                paint: lines_paint(numbers, Arc::from([]), look, TextAlign::Right, top, look.numbers),
                ..Default::default()
            });
            // The selections behind the text, and the carets in front.
            b.child(Node::new(Style::stack().grow(1.0).clip()), |b| {
                for r in found {
                    b.leaf(Node::fill(Style::stack().at(r.x, r.y).size(r.w, r.h), look.found));
                }
                for r in selections {
                    b.leaf(Node::fill(Style::stack().at(r.x, r.y).size(r.w, r.h), look.selection));
                }
                b.leaf(Node {
                    style: Style::stack().at(-cut, 0.0).size(text_w + look.advance, text_h),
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

    /// The find bar: what is typed into it, a caret after it, and what was
    /// found, along the view's foot.
    fn find_bar(&self, b: &mut Builder, f: &Finding) {
        let look = &self.look;
        let typed = format!("{FIND}{}", f.typed);
        let caret = FIND_PAD + typed.chars().count() as f32 * look.advance;
        b.child(Node::fill(Style::stack().w(self.size.w).h(self.find_h()), look.find_bar), |b| {
            let line = |text: String, align, finish| Node {
                style: Style::inset_fill(FIND_PAD),
                paint: lines_paint(Arc::from([Str::from(text)]), Arc::from([]), look, align, 0.0, finish),
                ..Default::default()
            };
            b.leaf(line(typed, TextAlign::Left, look.text));
            b.leaf(line(self.found_said(), TextAlign::Right, look.numbers));
            b.leaf(Node::fill(Style::stack().at(caret, FIND_PAD).size(CARET, look.line), look.caret));
        });
    }
}

impl View {
    /// The matches' rectangles on `rows`, the first of which is at `top`,
    /// while the find bar is open.
    fn found_marks(&self, rows: Range<usize>, top: f32) -> Vec<Rect> {
        let text = self.editor.buffer().text();
        if self.finding.is_none() || rows.is_empty() {
            return Vec::new();
        }
        let shown = text.line_range(rows.start).start..text.line_range(rows.end - 1).end;
        let all = &self.found.matches;
        let first = all.partition_point(|r| r.end < shown.start);
        let mut out = Vec::new();
        for r in all[first..].iter().take_while(|r| r.start <= shown.end) {
            let (from, to) = (text.offset_to_point(r.start).row, text.offset_to_point(r.end).row);
            for row in from.max(rows.start)..=to.min(rows.end - 1) {
                let l = text.line_range(row);
                let (a, z) = (r.start.max(l.start), r.end.min(l.end));
                let y = top + (row - rows.start) as f32 * self.look.line;
                let x = (self.editor.column_of(a) as f32 - self.left) * self.look.advance;
                let w = (self.editor.column_of(z) - self.editor.column_of(a)) as f32 * self.look.advance;
                out.push(Rect::new(x, y, w, self.look.line));
            }
        }
        out
    }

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
                    let x = (from as f32 - self.left) * advance;
                    selections.push(Rect::new(x, y, (to - from) as f32 * advance, line));
                }
                // A caret left of the view is not drawn, and one at its
                // edge is drawn whole.
                let column = self.editor.column_of(span.head) as f32;
                if (l.start..=l.end).contains(&span.head) && column >= self.left {
                    let x = (column - self.left) * advance - CARET / 2.0;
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

/// Line `row` as it is drawn in `columns`, and its tints: tabs to the next
/// multiple of `tab` columns, and nothing past the last, so a line of
/// megabytes costs what fits. `colours` are by the text's offsets, in
/// order.
fn shown(
    text: &Rope,
    row: usize,
    tab: usize,
    columns: Range<usize>,
    colours: &[(Range<usize>, Color)],
) -> (String, Vec<Tint>) {
    let (mut out, mut tints) = (String::new(), Vec::<Tint>::new());
    let mut column = 0;
    let line = text.line_range(row);
    let mut at = line.start;
    let mut k = colours.partition_point(|(r, _)| r.end <= at);
    'chunks: for chunk in text.chunks_in(line) {
        for c in chunk.chars() {
            if column >= columns.end {
                break 'chunks;
            }
            let start = out.len() as u32;
            let to = if c == '\t' { (column / tab + 1) * tab } else { column + 1 };
            // Of a tab cut by the view's left edge, only what is in view.
            if to > columns.start {
                match c {
                    '\t' => out.extend(std::iter::repeat_n(' ', to - column.max(columns.start))),
                    _ => out.push(c),
                }
            }
            column = to;
            while colours.get(k).is_some_and(|(r, _)| r.end <= at) {
                k += 1;
            }
            if let Some((r, color)) = colours.get(k)
                && r.start <= at
                && out.len() as u32 > start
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
