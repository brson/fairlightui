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
    assert_eq!(shown(&r, 0, 4, 80), "    ab  c");
    assert_eq!(shown(&r, 0, 4, 6), "    ab");
    assert_eq!(shown(&r, 1, 4, 3), "one");
    assert_eq!(shown(&r, 2, 4, 80), "");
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
