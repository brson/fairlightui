//! Interactions as first-class state machines, separate from commands.
//!
//! Following Interacto (Blouin & Jézéquel, arXiv:2105.13428): an interaction
//! is an FSM over raw pointer events that emits a typed lifecycle, and a
//! binding turns that lifecycle into a command. Widgets do not hand-roll "on
//! down record the anchor, on move if pressed compute the delta" — the three
//! controls in the compressor UI each did that separately.
//!
//! The lifecycle is also where a plugin's parameter gestures belong:
//! [`Phase::Start`] is `begin_gesture`, [`Phase::Update`] is `set_param`, and
//! [`Phase::End`] is `end_gesture`. The Slint UI this replaces emitted no
//! gestures at all, so hosts recorded automation as unrelated point events.

use crate::geom::Point;
use crate::window::DevicePoint;

/// Which pointer button an event concerns.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Keyboard modifiers held during a pointer event.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// Pixels of a fine-grained scroll to one notch of a wheel, which is what
/// [`EventKind::Scroll`] counts in.
///
/// A touchpad or a browser reports pixels, far finer than a notch, and at one
/// notch a pixel a single flick would sweep a control's whole range.
/// Chromium reports 100 for one notch of a wheel, which this makes two.
pub const PIXELS_PER_NOTCH: f32 = 50.0;

/// What happened.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EventKind {
    PointerDown(Button),
    PointerMove,
    PointerUp(Button),
    /// A wheel or touchpad scroll, in notches of a wheel, positive away from
    /// the user and to the left: what is scrolled moves down and right, as
    /// winit has it. A host given pixels divides by [`PIXELS_PER_NOTCH`].
    Scroll { dx: f32, dy: f32 },
    /// The pointer is gone from the surface, which cancels anything in
    /// progress.
    ///
    /// A mouse that leaves the window mid-drag is not gone: the window
    /// system keeps sending its moves and release, and a host holds this
    /// back until the release. See `fairlightui_host::Held`.
    PointerLeave,
}

/// A key that moves or edits, or one with a shortcut on it.
///
/// What a key types is not here: it arrives as text of its own, since a
/// keyboard layout or an input method decides it, and one key may type
/// nothing while several type one character. `Char` is the character a key
/// is for, lowercase, for shortcuts such as Ctrl+C.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyName {
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Escape,
    Tab,
    Char(char),
}

/// A key pressed, with the modifiers held.
///
/// Ctrl stands for Command on macOS, as everywhere in the toolkit. A word
/// at a time is Ctrl elsewhere and Option on macOS, so either moves by
/// words.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyPress {
    pub key: KeyName,
    pub mods: Modifiers,
}

impl KeyPress {
    pub fn new(key: KeyName) -> Self {
        KeyPress { key, mods: Modifiers::default() }
    }

    pub fn with_mods(mut self, mods: Modifiers) -> Self {
        self.mods = mods;
        self
    }
}

/// Which pointer an event is from: the mouse, or one finger of several.
///
/// A finger keeps its number from landing to lifting, and the window system
/// says what it is. Each pointer has a gesture of its own, so two fingers
/// drag two faders at once.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Pointer(pub u64);

impl Pointer {
    /// The mouse, or the one pointer a host has.
    pub const MOUSE: Pointer = Pointer(0);
}

/// A raw input event, at a position of type `P`.
///
/// As a host makes one it is in the window's device pixels, which is what
/// every platform reports and what [`Ui::event`](crate::ui::Ui::event)
/// takes. The router moves it into the scene's pixels, an `Event<Point>`,
/// before anything hit-tests it, and that is what an [`Interaction`] steps
/// on.
///
/// `time` is seconds on any monotonic clock. It is part of the event rather
/// than read from a global so that double-click timing is testable without a
/// clock.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Event<P = DevicePoint> {
    pub kind: EventKind,
    pub pos: P,
    pub mods: Modifiers,
    pub time: f64,
    pub pointer: Pointer,
}

impl<P: Copy> Event<P> {
    /// An event from the mouse.
    pub fn new(kind: EventKind, pos: P, time: f64) -> Self {
        Event { kind, pos, mods: Modifiers::default(), time, pointer: Pointer::MOUSE }
    }

    pub fn down(pos: P, time: f64) -> Self {
        Event::new(EventKind::PointerDown(Button::Left), pos, time)
    }

    pub fn up(pos: P, time: f64) -> Self {
        Event::new(EventKind::PointerUp(Button::Left), pos, time)
    }

    pub fn moved(pos: P, time: f64) -> Self {
        Event::new(EventKind::PointerMove, pos, time)
    }

    pub fn scroll(pos: P, dx: f32, dy: f32, time: f64) -> Self {
        Event::new(EventKind::Scroll { dx, dy }, pos, time)
    }

    /// The same event at another position, in whatever that is in.
    pub fn at<Q>(self, pos: Q) -> Event<Q> {
        Event { kind: self.kind, pos, mods: self.mods, time: self.time, pointer: self.pointer }
    }

    /// The same, from another pointer.
    pub fn from(mut self, pointer: Pointer) -> Self {
        self.pointer = pointer;
        self
    }

    /// The same press or release, with another button.
    pub fn with_button(mut self, button: Button) -> Self {
        self.kind = match self.kind {
            EventKind::PointerDown(_) => EventKind::PointerDown(button),
            EventKind::PointerUp(_) => EventKind::PointerUp(button),
            other => panic!("{other:?} has no button"),
        };
        self
    }

    pub fn with_mods(mut self, mods: Modifiers) -> Self {
        self.mods = mods;
        self
    }
}

/// Where an interaction is in its lifecycle.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase<T> {
    /// Nothing to report.
    Idle,
    /// The interaction began. For a parameter control, `begin_gesture`.
    Start(T),
    /// The interaction produced a new value.
    Update(T),
    /// The interaction finished normally. For a parameter control, `end_gesture`.
    End(T),
    /// The interaction was abandoned; any provisional change should be undone.
    Cancel,
}

impl<T> Phase<T> {
    pub fn data(&self) -> Option<&T> {
        match self {
            Phase::Start(t) | Phase::Update(t) | Phase::End(t) => Some(t),
            Phase::Idle | Phase::Cancel => None,
        }
    }

    pub fn is_idle(&self) -> bool {
        matches!(self, Phase::Idle)
    }
}

/// An interaction: a state machine over raw events emitting a typed lifecycle.
pub trait Interaction {
    type Data;

    /// Feed one event and get the resulting lifecycle step.
    fn step(&mut self, ev: &Event<Point>) -> Phase<Self::Data>;

    /// Whether the interaction currently owns the pointer, and so should keep
    /// receiving events even when they fall outside the target.
    fn is_active(&self) -> bool;
}

/// What a drag reports.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct DragData {
    /// Where the press landed.
    pub start: Point,
    /// Where the pointer is now.
    pub pos: Point,
    /// Total movement since the press, not since the last event.
    pub dx: f32,
    pub dy: f32,
    pub mods: Modifiers,
}

/// A press, move, release drag.
///
/// Reports a total delta from the press rather than a per-event one, because
/// every control in the ported UIs anchors on the value at press time. That is
/// also what makes a drag idempotent under dropped move events.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drag {
    start: Option<Point>,
}

impl Drag {
    pub fn new() -> Self {
        Drag::default()
    }

    fn data(&self, ev: &Event<Point>) -> DragData {
        let start = self.start.unwrap_or(ev.pos);
        DragData {
            start,
            pos: ev.pos,
            dx: ev.pos.x - start.x,
            dy: ev.pos.y - start.y,
            mods: ev.mods,
        }
    }
}

impl Interaction for Drag {
    type Data = DragData;

    fn step(&mut self, ev: &Event<Point>) -> Phase<DragData> {
        match ev.kind {
            EventKind::PointerDown(Button::Left) => {
                self.start = Some(ev.pos);
                Phase::Start(self.data(ev))
            }
            EventKind::PointerMove if self.start.is_some() => Phase::Update(self.data(ev)),
            EventKind::PointerUp(Button::Left) if self.start.is_some() => {
                let d = self.data(ev);
                self.start = None;
                Phase::End(d)
            }
            EventKind::PointerLeave if self.start.is_some() => {
                self.start = None;
                Phase::Cancel
            }
            _ => Phase::Idle,
        }
    }

    fn is_active(&self) -> bool {
        self.start.is_some()
    }
}

/// What a click reports.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ClickData {
    pub pos: Point,
    pub mods: Modifiers,
    /// 1 for a single click, 2 for a double click, and so on.
    pub count: u32,
}

/// A press and release without travelling far, counting repeats.
///
/// `slop` is how far the pointer may move and still count as a click, and
/// `interval` is the window within which a second click counts as a double.
/// `button` is the one it listens to, and the others pass it by.
#[derive(Clone, Copy, Debug)]
pub struct Click {
    button: Button,
    slop: f32,
    interval: f64,
    down: Option<Point>,
    moved_too_far: bool,
    last_time: f64,
    last_pos: Point,
    count: u32,
}

impl Default for Click {
    fn default() -> Self {
        Click {
            button: Button::Left,
            slop: 4.0,
            interval: 0.4,
            down: None,
            moved_too_far: false,
            last_time: f64::NEG_INFINITY,
            last_pos: Point::ZERO,
            count: 0,
        }
    }
}

impl Click {
    pub fn new() -> Self {
        Click::default()
    }

    pub fn button(mut self, button: Button) -> Self {
        self.button = button;
        self
    }

    pub fn slop(mut self, slop: f32) -> Self {
        self.slop = slop;
        self
    }

    pub fn interval(mut self, interval: f64) -> Self {
        self.interval = interval;
        self
    }

    fn within(&self, a: Point, b: Point, limit: f32) -> bool {
        (a.x - b.x).abs() <= limit && (a.y - b.y).abs() <= limit
    }
}

impl Interaction for Click {
    type Data = ClickData;

    fn step(&mut self, ev: &Event<Point>) -> Phase<ClickData> {
        match ev.kind {
            EventKind::PointerDown(b) if b == self.button => {
                self.down = Some(ev.pos);
                self.moved_too_far = false;
                Phase::Idle
            }
            EventKind::PointerMove => {
                if let Some(d) = self.down
                    && !self.within(d, ev.pos, self.slop)
                {
                    self.moved_too_far = true;
                }
                Phase::Idle
            }
            EventKind::PointerUp(b) if b == self.button => {
                let Some(_) = self.down.take() else {
                    return Phase::Idle;
                };
                if self.moved_too_far {
                    return Phase::Cancel;
                }
                let consecutive = ev.time - self.last_time <= self.interval
                    && self.within(self.last_pos, ev.pos, self.slop);
                self.count = if consecutive { self.count + 1 } else { 1 };
                self.last_time = ev.time;
                self.last_pos = ev.pos;
                Phase::End(ClickData { pos: ev.pos, mods: ev.mods, count: self.count })
            }
            EventKind::PointerLeave => {
                if self.down.take().is_some() { Phase::Cancel } else { Phase::Idle }
            }
            _ => Phase::Idle,
        }
    }

    fn is_active(&self) -> bool {
        self.down.is_some()
    }
}

/// What a scroll reports.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScrollData {
    pub pos: Point,
    pub dx: f32,
    pub dy: f32,
    pub mods: Modifiers,
}

/// A wheel or trackpad scroll.
///
/// Each event is self-contained, so this reports `Update` and never `Start` or
/// `End`. A control that needs gesture brackets around scrolling has to
/// synthesize them on a timeout, which is a decision for the plugin adapter
/// rather than this crate.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scroll;

impl Interaction for Scroll {
    type Data = ScrollData;

    fn step(&mut self, ev: &Event<Point>) -> Phase<ScrollData> {
        match ev.kind {
            EventKind::Scroll { dx, dy } => {
                Phase::Update(ScrollData { pos: ev.pos, dx, dy, mods: ev.mods })
            }
            _ => Phase::Idle,
        }
    }

    fn is_active(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f32, y: f32) -> Point {
        Point::new(x, y)
    }

    #[test]
    fn drag_reports_total_delta_from_the_press() {
        let mut d = Drag::new();
        assert!(matches!(d.step(&Event::down(p(10.0, 10.0), 0.0)), Phase::Start(_)));
        assert!(d.is_active());

        let Phase::Update(a) = d.step(&Event::moved(p(10.0, 30.0), 0.1)) else {
            panic!("expected update")
        };
        assert_eq!((a.dx, a.dy), (0.0, 20.0));

        let Phase::Update(b) = d.step(&Event::moved(p(15.0, 50.0), 0.2)) else {
            panic!("expected update")
        };
        // Total from the press, not since the previous move.
        assert_eq!((b.dx, b.dy), (5.0, 40.0));

        let Phase::End(c) = d.step(&Event::up(p(15.0, 50.0), 0.3)) else { panic!("expected end") };
        assert_eq!((c.dx, c.dy), (5.0, 40.0));
        assert!(!d.is_active());
    }

    #[test]
    fn drag_lifecycle_brackets_exactly_once() {
        // This is the property the CLAP gesture mapping depends on.
        let mut d = Drag::new();
        let evs = [
            Event::down(p(0.0, 0.0), 0.0),
            Event::moved(p(0.0, 5.0), 0.1),
            Event::moved(p(0.0, 9.0), 0.2),
            Event::up(p(0.0, 9.0), 0.3),
        ];
        let mut starts = 0;
        let mut ends = 0;
        for e in &evs {
            match d.step(e) {
                Phase::Start(_) => starts += 1,
                Phase::End(_) => ends += 1,
                _ => {}
            }
        }
        assert_eq!((starts, ends), (1, 1));
    }

    #[test]
    fn moves_before_a_press_are_ignored() {
        let mut d = Drag::new();
        assert!(d.step(&Event::moved(p(5.0, 5.0), 0.0)).is_idle());
        assert!(d.step(&Event::up(p(5.0, 5.0), 0.1)).is_idle());
    }

    #[test]
    fn leaving_cancels_a_drag_without_an_end() {
        let mut d = Drag::new();
        d.step(&Event::down(p(0.0, 0.0), 0.0));
        let ph = d.step(&Event::new(EventKind::PointerLeave, p(0.0, 0.0), 0.1));
        assert!(matches!(ph, Phase::Cancel));
        assert!(!d.is_active());
    }

    #[test]
    fn click_fires_on_release() {
        let mut c = Click::new();
        assert!(c.step(&Event::down(p(1.0, 1.0), 0.0)).is_idle());
        let Phase::End(d) = c.step(&Event::up(p(1.0, 1.0), 0.05)) else { panic!("expected end") };
        assert_eq!(d.count, 1);
    }

    #[test]
    fn a_click_hears_only_its_own_button() {
        let right = |e: Event<Point>| e.with_button(Button::Right);
        let mut c = Click::new().button(Button::Right);
        assert!(c.step(&Event::down(p(1.0, 1.0), 0.0)).is_idle());
        assert!(c.step(&Event::up(p(1.0, 1.0), 0.05)).is_idle());
        c.step(&right(Event::down(p(1.0, 1.0), 0.1)));
        assert!(matches!(c.step(&right(Event::up(p(1.0, 1.0), 0.15))), Phase::End(_)));
    }

    #[test]
    fn dragging_away_cancels_the_click() {
        let mut c = Click::new();
        c.step(&Event::down(p(0.0, 0.0), 0.0));
        c.step(&Event::moved(p(40.0, 0.0), 0.05));
        assert!(matches!(c.step(&Event::up(p(40.0, 0.0), 0.1)), Phase::Cancel));
    }

    #[test]
    fn double_click_counts_within_the_interval() {
        let mut c = Click::new();
        c.step(&Event::down(p(0.0, 0.0), 0.0));
        let Phase::End(a) = c.step(&Event::up(p(0.0, 0.0), 0.01)) else { panic!() };
        assert_eq!(a.count, 1);

        c.step(&Event::down(p(0.0, 0.0), 0.2));
        let Phase::End(b) = c.step(&Event::up(p(0.0, 0.0), 0.21)) else { panic!() };
        assert_eq!(b.count, 2, "second click inside the interval is a double");
    }

    #[test]
    fn a_slow_second_click_starts_over() {
        let mut c = Click::new();
        c.step(&Event::down(p(0.0, 0.0), 0.0));
        c.step(&Event::up(p(0.0, 0.0), 0.01));
        c.step(&Event::down(p(0.0, 0.0), 5.0));
        let Phase::End(b) = c.step(&Event::up(p(0.0, 0.0), 5.01)) else { panic!() };
        assert_eq!(b.count, 1);
    }

    #[test]
    fn a_distant_second_click_starts_over() {
        let mut c = Click::new();
        c.step(&Event::down(p(0.0, 0.0), 0.0));
        c.step(&Event::up(p(0.0, 0.0), 0.01));
        c.step(&Event::down(p(80.0, 80.0), 0.1));
        let Phase::End(b) = c.step(&Event::up(p(80.0, 80.0), 0.11)) else { panic!() };
        assert_eq!(b.count, 1);
    }

    #[test]
    fn scroll_is_self_contained() {
        let mut s = Scroll;
        let Phase::Update(d) = s.step(&Event::scroll(p(4.0, 4.0), 0.0, -120.0, 0.0)) else {
            panic!("expected update")
        };
        assert_eq!(d.dy, -120.0);
        assert!(!s.is_active());
        assert!(s.step(&Event::moved(p(4.0, 4.0), 0.1)).is_idle());
    }

    #[test]
    fn modifiers_reach_the_binding() {
        // The compressor's knobs read shift to drive the paired parameter.
        let mut d = Drag::new();
        let mods = Modifiers { shift: true, ..Default::default() };
        d.step(&Event::down(p(0.0, 0.0), 0.0).with_mods(mods));
        let Phase::Update(a) = d.step(&Event::moved(p(0.0, 10.0), 0.1).with_mods(mods)) else {
            panic!()
        };
        assert!(a.mods.shift);
    }
}
