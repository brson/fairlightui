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
    assert_eq!(line(0, 80), "    ab  c");
    assert_eq!(line(0, 6), "    ab");
    assert_eq!(line(1, 3), "one");
    assert_eq!(line(2, 80), "");
}

#[test]
fn a_line_is_tinted_where_its_text_is_coloured_as_drawn() {
    let r = Rope::from("\tab\tc\none two three\n");
    let (a, b) = (Color::hex(0xff0000), Color::hex(0x00ff00));
    // A colour over a tab is over the spaces it is drawn as, and one over
    // a line's break goes on to the next.
    let colours = [(0..2, a), (4..8, b)];
    let tint = |start, end, color| Tint { start, end, color };
    assert_eq!(shown(&r, 0, 4, 80, &colours), ("    ab  c".into(), vec![tint(0, 5, a), tint(8, 9, b)]));
    assert_eq!(shown(&r, 0, 4, 6, &colours), ("    ab".into(), vec![tint(0, 5, a)]));
    assert_eq!(shown(&r, 1, 4, 80, &colours).1, [tint(0, 2, b)]);
    // Colours that meet are one tint.
    assert_eq!(shown(&r, 1, 4, 80, &[(6..8, a), (8..10, a)]).1, [tint(0, 4, a)]);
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
    let text = l.semantics.iter().find(|e| e.id == Some(view.text_id())).expect("the text").rect;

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
