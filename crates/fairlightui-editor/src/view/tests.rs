use super::*;
use fairlightui_core::display::Cmd;
use fairlightui_core::interact::{Event, KeyName, KeyPress, Modifiers};
use fairlightui_core::ui::LocalClipboard;
use fairlightui_core::window::DevicePoint;

fn look() -> Look {
    Look::new(Font::new(13.0).face(Face::Mono), &mut FixedMetrics::default())
}

fn numbered(n: usize) -> String {
    (1..=n).map(|i| format!("line {i}\n")).collect()
}

fn list(view: &View, size: Size) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| view.build(b));
    let layout = layout::solve(tree, size, &mut FixedMetrics::default());
    display::flatten(tree, &layout)
}

/// The text drawn, each as where it is and what it says.
fn drawn(view: &View, size: Size) -> Vec<(Rect, String)> {
    list(view, size)
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { rect, spec, .. } => Some((*rect, spec.text.to_string())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_line_is_drawn_with_its_tabs_and_no_further_than_fits() {
    let r = Rope::from("\tab\tc\none two three\n");
    let line = |row, columns| shown(&r, row, 4, columns, &[]).0;
    assert_eq!(line(0, 0..80), "    ab  c");
    assert_eq!(line(0, 0..6), "    ab");
    assert_eq!(line(1, 0..3), "one");
    assert_eq!(line(2, 0..80), "");
    // Scrolled sideways, from a column: of a tab cut by the edge, what is
    // in view.
    assert_eq!(line(0, 2..80), "  ab  c");
    assert_eq!(line(0, 5..7), "b  ");
    assert_eq!(line(1, 4..7), "two");
    assert_eq!(line(1, 40..80), "");
}

#[test]
fn a_line_is_tinted_where_its_text_is_coloured_as_drawn() {
    let r = Rope::from("\tab\tc\none two three\n");
    let (a, b) = (Color::hex(0xff0000), Color::hex(0x00ff00));
    // A colour over a tab is over the spaces it is drawn as, and one over
    // a line's break goes on to the next.
    let colours = [(0..2, a), (4..8, b)];
    let tint = |start, end, color| Tint { start, end, color };
    assert_eq!(shown(&r, 0, 4, 0..80, &colours), ("    ab  c".into(), vec![tint(0, 5, a), tint(8, 9, b)]));
    assert_eq!(shown(&r, 0, 4, 0..6, &colours), ("    ab".into(), vec![tint(0, 5, a)]));
    assert_eq!(shown(&r, 0, 4, 2..80, &colours), ("  ab  c".into(), vec![tint(0, 3, a), tint(6, 7, b)]));
    assert_eq!(shown(&r, 0, 4, 5..80, &colours).1, [tint(3, 4, b)]);
    assert_eq!(shown(&r, 1, 4, 0..80, &colours).1, [tint(0, 2, b)]);
    // Colours that meet are one tint.
    assert_eq!(shown(&r, 1, 4, 0..80, &[(6..8, a), (8..10, a)]).1, [tint(0, 4, a)]);
}

#[test]
fn only_the_lines_in_view_are_drawn() {
    let size = Size::new(400.0, 200.0);
    let mut view = View::new(Buffer::new(&numbered(1_000_000)), look(), Id::new("code"));
    view.resize(size);
    let line = view.look().line;

    let texts = drawn(&view, size);
    let rows = (200.0 / line).ceil() as usize;
    // A number and a line for each row in view.
    assert_eq!(texts.len(), 2 * rows);
    assert_eq!(texts[0].1, "1");
    assert_eq!(texts[rows].1, "line 1");
    assert_eq!(texts[rows].0.y, 0.0);

    // Half a line down, the first is half out of view and one more shows.
    view.scroll_by(f64::from(line) * 500_000.5);
    let texts = drawn(&view, size);
    let rows = texts.len() / 2;
    assert_eq!(texts[0].1, "500001");
    assert_eq!(texts[rows].1, "line 500001");
    assert_eq!(texts[rows].0.y, -line / 2.0);
    assert!(texts.iter().all(|(r, _)| r.y < 200.0 && r.y + r.h > 0.0));
}

#[test]
fn the_wheel_and_the_scrollbar_scroll_the_view() {
    let mut view = View::new(Buffer::new(&numbered(100)), look(), Id::new("code"));
    view.resize(Size::new(400.0, 200.0));
    assert!(view.apply(&Action::SetValue { id: view.bar_id(), normalized: 0.0 }, &mut LocalClipboard::default()));
    assert_eq!(view.viewport().fraction(view.buffer()), 1.0);
    assert!(view.apply(&Action::SetValue { id: view.text_id(), normalized: 1.0 }, &mut LocalClipboard::default()));
    assert_eq!(view.viewport().y(view.buffer()), 0.0);
    assert!(!view.apply(&Action::SetValue { id: Id::new("other"), normalized: 0.0 }, &mut LocalClipboard::default()));
}

/// Every intent `event` makes, on the view as drawn, applied to it.
fn hear(ui: &mut Ui, view: &mut View, size: Size, event: Event) {
    for action in ui.event(event, &list(view, size)) {
        view.apply(&action, &mut LocalClipboard::default());
    }
}

#[test]
fn the_wheel_and_a_drag_reach_the_view_through_the_router() {
    let size = Size::new(400.0, 200.0);
    let mut view = View::new(Buffer::new(&numbered(10_000)), look(), Id::new("code"));
    view.resize(size);
    let line = f64::from(view.look().line);
    let mut ui = Ui::new();

    // A notch down over the text is three lines down, as near as the
    // scrollbar's `f32` says.
    hear(&mut ui, &mut view, size, Event::scroll(DevicePoint::new(200.0, 100.0), 0.0, -1.0, 0.0));
    assert!((view.viewport().y(view.buffer()) - 3.0 * line).abs() < 0.01, "{}", view.viewport().y(view.buffer()));

    // The thumb dragged to the bottom of its track is the end of the text.
    let x = size.w - BAR / 2.0;
    hear(&mut ui, &mut view, size, Event::down(DevicePoint::new(x, 2.0), 1.0));
    hear(&mut ui, &mut view, size, Event::moved(DevicePoint::new(x, 400.0), 1.1));
    hear(&mut ui, &mut view, size, Event::up(DevicePoint::new(x, 400.0), 1.2));
    assert_eq!(view.viewport().fraction(view.buffer()), 1.0);
    let texts = drawn(&view, size);
    assert_eq!(texts.last().map(|t| t.1.as_str()), Some("line 10000"));
}

#[test]
fn a_click_types_and_selects_where_it_landed() {
    let size = Size::new(400.0, 200.0);
    let mut view = View::new(Buffer::new("fn main() {\n    body\n}\n"), look(), Id::new("code"));
    view.resize(size);
    let (line, advance) = (view.look().line, view.look().advance);
    let mut ui = Ui::new();
    let mut clipboard = LocalClipboard::default();
    let l = list(&view, size);
    let view_at = l.semantics.iter().find(|e| e.id == Some(view.text_id())).expect("the text").rect;
    // The text is after the gutter, of two advances for three lines, and
    // two more.
    let text = Rect::new(view_at.x + 4.0 * advance, view_at.y, view_at.w - 4.0 * advance, view_at.h);

    // On line 1, nearest column 4, before `body`.
    let at = DevicePoint::new(text.x + 4.2 * advance, text.y + 1.5 * line);
    for event in [Event::down(at, 0.0), Event::up(at, 0.05)] {
        for action in ui.event(event, &l) {
            view.apply(&action, &mut clipboard);
        }
    }
    fn send(view: &mut View, clipboard: &mut LocalClipboard, actions: Vec<Action>) {
        for action in actions {
            view.apply(&action, clipboard);
        }
    }
    send(&mut view, &mut clipboard, ui.text("my_"));
    assert_eq!(view.buffer().text().to_string(), "fn main() {\n    my_body\n}\n");

    let shift = Modifiers { shift: true, ..Modifiers::default() };
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    let l = list(&view, size);
    let keys = ui.key(KeyPress::new(KeyName::End).with_mods(shift), &l, &mut LocalClipboard::default());
    send(&mut view, &mut clipboard, keys);
    let keys = ui.key(KeyPress::new(KeyName::Char('c')).with_mods(ctrl), &l, &mut LocalClipboard::default());
    send(&mut view, &mut clipboard, keys);
    assert_eq!(clipboard.get().as_deref(), Some("body"));

    // The selection is drawn behind `body`, and the caret after it.
    let drawn = list(&view, size);
    let rects: Vec<Rect> = drawn
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { rect, finish, .. } if *finish == view.look().selection => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(rects, vec![Rect::new(text.x + 7.0 * advance, text.y + line, 4.0 * advance, line)]);

    let keys = ui.key(KeyPress::new(KeyName::Char('z')).with_mods(ctrl), &l, &mut LocalClipboard::default());
    send(&mut view, &mut clipboard, keys);
    assert_eq!(view.buffer().text().to_string(), "fn main() {\n    body\n}\n");
}

/// Every run of digits, in red.
fn digits(text: &Rope) -> Vec<(Range<usize>, Color)> {
    let text = text.to_string();
    let mut out: Vec<(Range<usize>, Color)> = Vec::new();
    for (i, c) in text.char_indices().filter(|(_, c)| c.is_ascii_digit()) {
        match out.last_mut() {
            Some((r, _)) if r.end == i => r.end = i + c.len_utf8(),
            _ => out.push((i..i + c.len_utf8(), RED)),
        }
    }
    out
}

const RED: Color = Color::hex(0xff0000);

/// The tints of each line drawn.
fn tints(view: &View, size: Size) -> Vec<(String, Vec<(u32, u32)>)> {
    list(view, size)
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Text { spec, .. } => Some((
                spec.text.to_string(),
                spec.tints.iter().map(|t| (t.start, t.end)).collect(),
            )),
            _ => None,
        })
        .filter(|(text, _)| !text.chars().all(|c| c.is_ascii_digit()))
        .collect()
}

#[test]
fn the_text_is_drawn_in_its_colours_moved_through_the_edits_since() {
    let size = Size::new(400.0, 200.0);
    let mut view = View::new(Buffer::new("let x = 42;\n\tf(7)\n"), look(), Id::new("code"));
    view.resize(size);
    let mut clipboard = LocalClipboard::default();
    let (tx, rx) = std::sync::mpsc::channel();
    view.colour_by(Colourer::new(digits, move |c| tx.send(c).unwrap()));
    let first = rx.recv_timeout(std::time::Duration::from_secs(10)).expect("colours");
    view.set_colours(first.clone());
    let lines = |view: &View| tints(view, size);
    assert_eq!(lines(&view), [("let x = 42;".into(), vec![(8, 10)]), ("    f(7)".into(), vec![(6, 7)])]);

    // Typed, the colours move with their text before the new ones come.
    let text = view.text_id();
    view.apply(&Action::Type { id: text, text: "1".into() }, &mut clipboard);
    assert_eq!(lines(&view), [("1let x = 42;".into(), vec![(9, 11)]), ("    f(7)".into(), vec![(6, 7)])]);
    let second = rx.recv_timeout(std::time::Duration::from_secs(10)).expect("colours");
    assert_eq!(second.version(), view.buffer().version());
    view.set_colours(second);
    assert_eq!(lines(&view)[0], ("1let x = 42;".into(), vec![(0, 1), (9, 11)]));
    // Colours of an older text, come late, are not drawn over newer ones.
    view.set_colours(first);
    assert_eq!(lines(&view)[0].1, [(0, 1), (9, 11)]);
}

/// What a view with a find bar is sent, and what it has selected.
struct Finding {
    view: View,
    clipboard: LocalClipboard,
}

impl Finding {
    fn new(text: &str) -> Finding {
        let mut view = View::new(Buffer::new(text), look(), Id::new("code"));
        view.resize(Size::new(400.0, 300.0));
        Finding { view, clipboard: LocalClipboard::default() }
    }

    fn key(&mut self, key: KeyName, mods: Modifiers) {
        let id = self.view.text_id();
        self.view.apply(&Action::Key { id, press: KeyPress::new(key).with_mods(mods) }, &mut self.clipboard);
    }

    fn ctrl(&mut self, c: char) {
        self.key(KeyName::Char(c), Modifiers { ctrl: true, shift: false, alt: false });
    }

    /// Type `text` as a desktop host does: each key, then what it types.
    fn typed(&mut self, text: &str) {
        let id = self.view.text_id();
        for c in text.chars() {
            let mods = Modifiers { shift: c.is_uppercase(), ..Modifiers::default() };
            self.key(KeyName::Char(c.to_ascii_lowercase()), mods);
            self.view.apply(&Action::Type { id, text: c.to_string().into() }, &mut self.clipboard);
        }
    }

    /// What is selected, as text, each selection apart.
    fn selected(&self) -> Vec<String> {
        let text = self.view.buffer().text();
        self.view.editor().spans().iter().map(|s| text.chunks_in(s.range()).collect()).collect()
    }

    fn heads(&self) -> Vec<usize> {
        self.view.editor().spans().iter().map(|s| s.head).collect()
    }

    /// What the find bar says, as drawn, and how many matches are marked.
    fn bar(&self) -> (Vec<String>, usize) {
        let size = Size::new(400.0, 300.0);
        let said = drawn(&self.view, size).into_iter().map(|(_, t)| t).filter(|t| t.starts_with(FIND) || t.contains("of") || t.contains("match")).collect();
        let marked = list(&self.view, size)
            .cmds
            .iter()
            .filter(|c| matches!(c, Cmd::Rect { finish, .. } if *finish == self.view.look().found))
            .count();
        (said, marked)
    }
}

const SHIFT: Modifiers = Modifiers { ctrl: false, shift: true, alt: false };
const ALT: Modifiers = Modifiers { ctrl: false, shift: false, alt: true };

#[allow(clippy::single_range_in_vec_init)]
#[test]
fn what_is_typed_into_the_find_bar_is_found_as_it_is_typed_and_not_typed_into_the_text() {
    let text = "stack { }\nrow { stack { } }\nStack\n";
    let mut f = Finding::new(text);
    f.ctrl('f');
    assert_eq!(f.view.finding(), Some(""));
    f.typed("st");
    assert_eq!((f.selected(), f.heads()), (vec!["st".to_string()], vec![2]));
    f.typed("ack");
    assert_eq!(f.selected(), ["stack"]);
    assert_eq!(f.view.buffer().text().to_string(), text, "the text as it was");
    // In any case, as the query has no capital.
    assert_eq!(f.view.matches(), [0..5, 16..21, 28..33]);
    assert_eq!(f.bar(), (vec!["find: stack".to_string(), "1 of 3".to_string()], 3));

    // Enter goes on, Shift+Enter back, both round.
    f.key(KeyName::Enter, Modifiers::default());
    assert_eq!(f.heads(), [21]);
    f.key(KeyName::Enter, Modifiers::default());
    f.key(KeyName::Enter, Modifiers::default());
    assert_eq!(f.heads(), [5], "round to the first");
    f.key(KeyName::Enter, SHIFT);
    assert_eq!(f.heads(), [33], "back round to the last");
    assert_eq!(f.bar().0[1], "3 of 3");

    // A capital makes it the case written.
    f.key(KeyName::Backspace, Modifiers { ctrl: true, shift: false, alt: false });
    f.typed("Stack");
    assert_eq!(f.view.matches(), [28..33]);

    // Escape closes it, leaving the match selected and nothing marked.
    f.key(KeyName::Escape, Modifiers::default());
    assert_eq!(f.view.finding(), None);
    assert_eq!(f.selected(), ["Stack"]);
    assert_eq!(f.bar(), (vec![], 0));
    // And what is typed now is the text's.
    f.typed("x");
    assert_eq!(f.view.buffer().text().to_string(), "stack { }\nrow { stack { } }\nx\n");
}

// A list of one match is a list of one range, which is what is meant.
#[allow(clippy::single_range_in_vec_init)]
#[test]
fn the_selection_is_looked_for_and_the_last_query_goes_on_with_the_bar_closed() {
    let mut f = Finding::new("ab x ab x ab");
    f.view.editor.select(&[3..4]);
    f.ctrl('f');
    assert_eq!(f.view.finding(), Some("x"));
    f.key(KeyName::Escape, Modifiers::default());
    f.view.editor.select(&[0..2]);
    f.ctrl('f');
    assert_eq!(f.view.finding(), Some("ab"));
    f.key(KeyName::Escape, Modifiers::default());
    // Ctrl+G and Ctrl+Shift+G with it closed.
    f.ctrl('g');
    assert_eq!(f.heads(), [7]);
    f.key(KeyName::Char('g'), Modifiers { ctrl: true, shift: true, alt: false });
    assert_eq!(f.heads(), [2]);
    // Alt+Enter selects every match.
    f.ctrl('f');
    f.key(KeyName::Enter, ALT);
    assert_eq!(f.selected(), ["ab", "ab", "ab"]);
    assert_eq!(f.view.finding(), None);
}

#[test]
fn a_key_not_of_the_search_closes_it_and_is_the_texts() {
    let mut f = Finding::new("one two\n");
    f.ctrl('f');
    f.typed("two");
    // The bar takes from the text's height while it is open.
    let rows = f.view.viewport().rows(f.view.buffer());
    f.key(KeyName::Right, Modifiers::default());
    assert_eq!(f.view.finding(), None);
    assert_eq!(f.heads(), [7], "the selection collapsed to its end");
    assert!(f.view.viewport().rows(f.view.buffer()).end >= rows.end);
    // Nothing found leaves the selection where it was.
    f.ctrl('f');
    f.key(KeyName::Backspace, Modifiers { ctrl: true, shift: false, alt: false });
    f.typed("zz");
    assert_eq!(f.heads(), [7]);
    assert_eq!(f.bar().0, ["find: zz", "no matches"]);
}

/// Through the router, as a window sends them: a press on the find bar
/// keeps the keys, typed letters are the query's, and once it closes they
/// are the text's again.
#[test]
fn the_find_bar_keeps_the_keys_through_the_router() {
    let size = Size::new(400.0, 300.0);
    let mut view = View::new(Buffer::new("stack\nrow\nstack\n"), look(), Id::new("code"));
    view.resize(size);
    let mut ui = Ui::new();
    let mut clipboard = LocalClipboard::default();
    fn send(view: &mut View, clipboard: &mut LocalClipboard, actions: Vec<Action>) {
        for action in actions {
            view.apply(&action, clipboard);
        }
    }
    let click = |ui: &mut Ui, view: &mut View, clipboard: &mut LocalClipboard, at: DevicePoint| {
        let l = list(view, size);
        for event in [Event::down(at, 0.0), Event::up(at, 0.05)] {
            let actions = ui.event(event, &l);
            send(view, clipboard, actions);
        }
    };
    let press = |ui: &mut Ui, view: &mut View, clipboard: &mut LocalClipboard, key: KeyName, mods: Modifiers, typed: Option<&str>| {
        let l = list(view, size);
        let actions = ui.key(KeyPress::new(key).with_mods(mods), &l, &mut LocalClipboard::default());
        send(view, clipboard, actions);
        if let Some(t) = typed {
            let actions = ui.text(t);
            send(view, clipboard, actions);
        }
    };

    click(&mut ui, &mut view, &mut clipboard, DevicePoint::new(100.0, 10.0));
    press(&mut ui, &mut view, &mut clipboard, KeyName::Char('f'), Modifiers { ctrl: true, ..Modifiers::default() }, None);
    assert_eq!(view.finding(), Some(""));
    click(&mut ui, &mut view, &mut clipboard, DevicePoint::new(100.0, size.h - 4.0));
    assert_eq!(ui.keyed(), Some(view.text_id()), "the bar is the view's");
    for c in "row".chars() {
        press(&mut ui, &mut view, &mut clipboard, KeyName::Char(c), Modifiers::default(), Some(&c.to_string()));
    }
    assert_eq!(view.finding(), Some("row"));
    assert_eq!(view.buffer().text().to_string(), "stack\nrow\nstack\n");
    press(&mut ui, &mut view, &mut clipboard, KeyName::Escape, Modifiers::default(), None);
    assert_eq!(view.finding(), None);
    press(&mut ui, &mut view, &mut clipboard, KeyName::Char('x'), Modifiers::default(), Some("x"));
    assert_eq!(view.buffer().text().to_string(), "stack\nx\nstack\n", "over the match, still selected");
}

/// A caret moved off the view's right edge scrolls it sideways, with a few
/// columns beyond, and one moved back to the start scrolls it back.
#[test]
fn the_caret_is_kept_in_view_sideways() {
    let long = "x".repeat(200);
    let mut f = Finding::new(&format!("short\n{long}\n"));
    let none = Modifiers::default();
    f.key(KeyName::Down, none);
    f.key(KeyName::End, none);
    let shown = f.view.columns();
    assert_eq!(f.view.left(), 200.0 - shown + REVEAL_MARGIN + 1.0);
    // The caret is drawn inside the text, and the line from where it is
    // scrolled to.
    let size = Size::new(400.0, 300.0);
    let carets: Vec<Rect> = list(&f.view, size)
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { rect, finish, .. } if *finish == f.view.look().caret => Some(*rect),
            _ => None,
        })
        .collect();
    let text_x = f.view.gutter() + GAP_ADVANCES * f.view.look().advance;
    assert_eq!(carets.len(), 1);
    assert!(carets[0].x > text_x && carets[0].x < text_x + f.view.text_w(), "{carets:?}");
    // Moving left within the margin leaves it; Home goes back.
    f.key(KeyName::Left, none);
    assert_eq!(f.view.left(), 200.0 - shown + REVEAL_MARGIN + 1.0);
    f.key(KeyName::Home, none);
    assert_eq!(f.view.left(), 0.0);
    assert_eq!(f.view.editor().column_of(f.heads()[0]), 0);
}

/// Scrolled sideways, no further than the longest line's end, and a click
/// lands in the column it is over.
#[test]
fn the_text_scrolls_sideways_and_a_click_lands_where_it_is_scrolled() {
    let long = "x".repeat(200);
    let mut f = Finding::new(&format!("short\n{long}\n"));
    let id = f.view.text_id();
    let sideways = |f: &mut Finding, notches| f.view.apply(&Action::Sideways { id, notches }, &mut f.clipboard);
    sideways(&mut f, -1.0);
    assert_eq!(f.view.left(), NOTCH_COLUMNS);
    sideways(&mut f, -100.0);
    assert_eq!(f.view.left(), 201.0 - f.view.columns(), "the longest line's end, and a column after it");
    sideways(&mut f, 100.0);
    assert_eq!(f.view.left(), 0.0);

    sideways(&mut f, -2.0);
    let text_x = f.view.gutter() + GAP_ADVANCES * f.view.look().advance;
    let (line, advance) = (f.view.look().line, f.view.look().advance);
    let at = Point::new(text_x + 3.0 * advance, 1.5 * line);
    f.view.apply(&Action::Caret { id, at, extend: false, clicks: 1 }, &mut f.clipboard);
    assert_eq!(f.view.editor().column_of(f.heads()[0]), 2 * NOTCH_COLUMNS as usize + 3);
    assert_eq!(f.view.left(), 2.0 * NOTCH_COLUMNS, "a click in view does not scroll");
}
