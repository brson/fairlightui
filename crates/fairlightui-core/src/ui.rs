//! Turning pointer events into intents.
//!
//! The router between [`hit`](crate::hit) and the application. It owns the
//! transient state a gesture needs across frames -- which control has the
//! pointer, where the press landed, what the value was then -- and emits
//! [`Action`]s. It never touches application state.
//!
//! See `botdocs/fairlightui-design.md` §3.5 for why intents rather than
//! callbacks or mutation. The short version: the host writes the same
//! parameters concurrently, so the UI must not be an owner. Emitting intents
//! makes host automation and a user drag the same path.
//!
//! # No per-control registration
//!
//! The design once sketched `ui.bind(id, interaction, closure)`. That turned
//! out to be unnecessary: the display list already declares everything needed.
//! `Semantics` carries the [`Actions`] a node accepts, its current
//! [`Value`](crate::semantics::Value), and the
//! [`Control`](crate::semantics::Control) describing how it is driven. So this
//! reads the list and emits generic actions, which means a `.flui` file is
//! interactive with no application code at all.
//!
//! Note what is *not* consulted: [`Role`](crate::semantics::Role). Sensitivity
//! used to be inferred from it, which quietly made a closed accessibility
//! vocabulary into the table of every feel a control could have. A widget now
//! says how it is driven, and the router does no guessing.
//!
//! # Everything here is testable without a window
//!
//! Events are values carrying their own timestamps, so a gesture is a `Vec` of
//! events and the assertion is on the `Vec<Action>` that comes back.

use crate::display::DisplayList;
use crate::fit::Fit;
use crate::geom::{Point, Rect};
use crate::hit::hit_test;
use crate::interact::{Button, Click, Event, EventKind, Interaction, Modifiers, Phase};
use crate::node::Id;
use crate::semantics::{Actions, Travel};

/// What the user asked for.
///
/// Values, not calls: storable, comparable, loggable, replayable. Nothing here
/// borrows, holds a closure, or has a lifetime -- see the design doc's rules.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    /// A gesture began. A plugin maps this to `begin_gesture`.
    Begin { id: Id },
    /// A new value, normalized 0..1.
    SetValue { id: Id, normalized: f32 },
    /// The gesture finished. A plugin maps this to `end_gesture`.
    End { id: Id },
    /// The gesture was abandoned; the value should return to where it started.
    /// Distinct from [`Action::End`] because "restore" is not "finish".
    Cancel { id: Id },
    /// A button was pressed and released on itself.
    Activate { id: Id },
    /// The same, with the secondary button: a right click.
    ///
    /// Emitted for any control that accepts [`Action::Activate`], and what it
    /// means is the application's. A control with no secondary meaning
    /// ignores it, which is what a right click on a plain button should do.
    AltActivate { id: Id },
    /// A stroke crossed onto another control.
    ///
    /// A control that declares [`Control::stroke`](crate::semantics::Control)
    /// acts on the press rather than the release: `Begin`, then `Activate` or
    /// `AltActivate`, at once. Holding the button and dragging then reports
    /// each further stroked control the pointer reaches, and the release is
    /// `End` on the control the stroke began on.
    ///
    /// What crossing means is the application's, but the convention is that
    /// it repeats what the press did to its own control, to each control that
    /// was in the state the first one was in -- so a stroke that began by
    /// filling an empty cell fills empty cells, and leaves the rest alone.
    ///
    /// The stroke keeps to a line. Once the pointer leaves the first control,
    /// the larger of its two displacements picks a row or a column through
    /// that control's centre, and the pointer is read as its projection onto
    /// it, so a hand that wanders does not paint the next row too.
    StrokeOver { id: Id },
}

/// Divisor applied while shift is held.
pub const FINE_RATIO: f32 = 8.0;

/// A [`Travel`] resolved against the rectangle that declared it.
///
/// The declaration cannot name its own length -- only the layout knows it --
/// so [`Extent::Own`] is turned into pixels here, at the press, where the rect
/// is finally in hand.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Sweep {
    /// Value rises as the pointer moves up, over this many pixels.
    Vertical(f32),
    /// Value rises as the pointer moves right, over this many pixels.
    Horizontal(f32),
}

impl Sweep {
    fn resolve(travel: Travel, rect: Rect) -> Option<Sweep> {
        // A degenerate rect is a layout state rather than a bug -- a control in
        // a collapsed row has no length yet -- so `Own` floors at a pixel. A
        // declared `Px` is left as the widget wrote it.
        match travel {
            Travel::None => None,
            Travel::Vertical(e) => Some(Sweep::Vertical(e.px(rect.h.max(1.0)))),
            Travel::Horizontal(e) => Some(Sweep::Horizontal(e.px(rect.w.max(1.0)))),
        }
    }

    /// Value change for a pointer delta measured from the press.
    fn apply(self, dx: f32, dy: f32, mods: Modifiers) -> f32 {
        let raw = match self {
            // Screen y grows downward, so up is a rise.
            Sweep::Vertical(px) => -dy / px,
            Sweep::Horizontal(px) => dx / px,
        };
        if mods.shift { raw / FINE_RATIO } else { raw }
    }
}

/// A control currently holding the pointer.
#[derive(Clone, Copy, Debug)]
struct Grab {
    id: Id,
    /// Where the press landed, in display-list space.
    start: Point,
    /// The control's value when the press landed. A drag is relative to this,
    /// so grabbing a control never makes it jump to the cursor.
    origin: f32,
    sweep: Sweep,
}

/// The line a stroke keeps to, once it has left its first control.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Axis {
    Row,
    Column,
}

/// A stroke in progress.
#[derive(Clone, Copy, Debug)]
struct Stroke {
    button: Button,
    /// The control the stroke began on.
    first: Id,
    start: Point,
    rect: Rect,
    axis: Option<Axis>,
    /// Where the stroke was last read, on its axis.
    at: Point,
    /// The control it last reported, so standing still reports nothing.
    last: Id,
}

impl Stroke {
    /// The pointer, read onto the stroke's line.
    fn project(&self, p: Point) -> Point {
        let c = self.rect.center();
        match self.axis {
            Some(Axis::Row) => Point::new(p.x, c.y),
            Some(Axis::Column) => Point::new(c.x, p.y),
            None => p,
        }
    }
}

/// Routes events to controls and emits intents.
pub struct Ui {
    fit: Fit,
    hover: Option<Id>,
    grab: Option<Grab>,
    /// Reused for buttons so that a press which slides off does not activate.
    click: Click,
    press: Option<Id>,
    /// The right button's own click and press, for [`Action::AltActivate`].
    alt_click: Click,
    alt_press: Option<Id>,
    stroke: Option<Stroke>,
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            fit: Fit::default(),
            hover: None,
            grab: None,
            click: Click::new(),
            press: None,
            alt_click: Click::new().button(Button::Right),
            alt_press: None,
            stroke: None,
        }
    }
}

impl Ui {
    pub fn new() -> Self {
        Ui::default()
    }

    /// Tell the router how the scene is currently presented.
    ///
    /// Events arrive in window space and the display list is in its own, so
    /// without this every interaction is offset by the letterbox. Held here
    /// rather than asked of callers because a caller who forgets gets a bug
    /// that looks like bad hit-testing.
    pub fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
    }

    pub fn hover(&self) -> Option<Id> {
        self.hover
    }

    /// The control currently being dragged, if any.
    pub fn active(&self) -> Option<Id> {
        self.grab.map(|g| g.id)
    }

    /// The control held down, for drawing it so.
    ///
    /// A button is pressed while it is held and the pointer is over it, so a
    /// press that slides off shows it let go, as a release there would; one
    /// being dragged is pressed wherever the pointer is.
    pub fn pressed(&self) -> Option<Id> {
        self.active().or(self.press.or(self.alt_press).filter(|&p| self.hover == Some(p)))
    }

    /// Feed one event, in **window** space, and get what the user asked for.
    pub fn event(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        let (x, y) = self.fit.unpoint(ev.pos.x, ev.pos.y);
        let ev = Event { pos: Point::new(x, y), ..ev };

        match ev.kind {
            EventKind::PointerDown(Button::Left) => self.press(ev, list),
            EventKind::PointerMove => self.movement(ev, list),
            EventKind::PointerUp(Button::Left) => self.release(ev, list),
            EventKind::PointerDown(Button::Right) => self.alt_press(ev, list),
            EventKind::PointerUp(Button::Right) => self.alt_release(ev, list),
            EventKind::PointerLeave => self.leave(),
            EventKind::Scroll { dx, dy } => self.scroll(ev, dx, dy, list),
            // Other buttons cancel a drag rather than doing nothing, which is
            // the convention for "get me out of this without committing".
            EventKind::PointerDown(Button::Middle) => self.cancel(),
            EventKind::PointerUp(Button::Middle) => Vec::new(),
        }
    }

    fn press(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        self.click.step(&ev);
        // One click at a time: a left press abandons a right one in progress.
        self.alt_press = None;
        let mut out = self.end_stroke();
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        let Some(hit) = hit_test(list, ev.pos) else {
            self.press = None;
            return out;
        };
        let sem = &hit.entry.semantics;

        if sem.actions.contains(Actions::ACTIVATE) && sem.control.stroke {
            out.extend(self.begin_stroke(Button::Left, hit.id, hit.entry.rect, ev.pos));
            return out;
        }

        // Settable and draggable are separate declarations, and the second is
        // what a pointer needs. A control can be settable by automation or by
        // the keyboard and still refuse the drag, so a missing travel falls
        // through to the activate check rather than swallowing the press.
        if sem.actions.contains(Actions::SET_VALUE)
            && let Some(sweep) = Sweep::resolve(sem.control.travel, hit.entry.rect)
        {
            let Some(value) = sem.value.as_ref() else {
                debug_assert!(false, "{:?} declares SET_VALUE with no value", sem.role);
                return Vec::new();
            };
            self.grab = Some(Grab { id: hit.id, start: ev.pos, origin: value.normalized, sweep });
            self.press = Some(hit.id);
            // Begin only. The value has not changed yet, and a press that
            // never moves should not write one.
            return vec![Action::Begin { id: hit.id }];
        }

        if sem.actions.contains(Actions::ACTIVATE) {
            self.press = Some(hit.id);
        } else {
            self.press = None;
        }
        Vec::new()
    }

    fn movement(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        self.click.step(&ev);
        self.alt_click.step(&ev);
        if self.stroke.is_some() {
            return self.stroke_to(ev.pos, list);
        }
        if let Some(g) = self.grab {
            let dx = ev.pos.x - g.start.x;
            let dy = ev.pos.y - g.start.y;
            // Measured from the press, not the previous event, so the drag is
            // idempotent under dropped moves.
            let v = (g.origin + g.sweep.apply(dx, dy, ev.mods)).clamp(0.0, 1.0);
            return vec![Action::SetValue { id: g.id, normalized: v }];
        }
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        Vec::new()
    }

    fn release(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        let clicked = self.click.step(&ev);
        if self.stroke.is_some_and(|s| s.button == Button::Left) {
            return self.end_stroke();
        }
        if let Some(g) = self.grab.take() {
            self.press = None;
            return vec![Action::End { id: g.id }];
        }
        // A button activates only if the release lands on the control that was
        // pressed, and the pointer never strayed far enough to stop being a
        // click.
        let out = match (self.press.take(), hit_test(list, ev.pos)) {
            (Some(pressed), Some(hit))
                if pressed == hit.id && matches!(clicked, Phase::End(_)) =>
            {
                vec![Action::Activate { id: pressed }]
            }
            _ => Vec::new(),
        };
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        out
    }

    /// A right press. During a drag it is still the way out, so it cancels
    /// the drag and starts nothing.
    fn alt_press(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        if self.grab.is_some() {
            return self.cancel();
        }
        self.alt_click.step(&ev);
        self.press = None;
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        let mut out = self.end_stroke();
        let hit = hit_test(list, ev.pos)
            .filter(|h| h.entry.semantics.actions.contains(Actions::ACTIVATE));
        if let Some(h) = hit.as_ref().filter(|h| h.entry.semantics.control.stroke) {
            out.extend(self.begin_stroke(Button::Right, h.id, h.entry.rect, ev.pos));
            return out;
        }
        self.alt_press = hit.map(|h| h.id);
        out
    }

    /// A right release, under the same rule as a left one: on the control
    /// that was pressed, without having strayed.
    fn alt_release(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        let clicked = self.alt_click.step(&ev);
        if self.stroke.is_some_and(|s| s.button == Button::Right) {
            return self.end_stroke();
        }
        match (self.alt_press.take(), hit_test(list, ev.pos)) {
            (Some(pressed), Some(hit))
                if pressed == hit.id && matches!(clicked, Phase::End(_)) =>
            {
                vec![Action::AltActivate { id: pressed }]
            }
            _ => Vec::new(),
        }
    }

    fn leave(&mut self) -> Vec<Action> {
        self.hover = None;
        self.cancel()
    }

    fn cancel(&mut self) -> Vec<Action> {
        self.press = None;
        self.alt_press = None;
        // A stroke has already done what it did, cell by cell, so there is
        // nothing to restore: it ends rather than cancels.
        let mut out = self.end_stroke();
        if let Some(g) = self.grab.take() {
            out.push(Action::Cancel { id: g.id });
        }
        out
    }

    /// Act on the first control at once, and hold the stroke.
    fn begin_stroke(&mut self, button: Button, id: Id, rect: Rect, at: Point) -> Vec<Action> {
        self.press = None;
        self.alt_press = None;
        self.stroke = Some(Stroke { button, first: id, start: at, rect, axis: None, at, last: id });
        let act = match button {
            Button::Right => Action::AltActivate { id },
            _ => Action::Activate { id },
        };
        vec![Action::Begin { id }, act]
    }

    fn end_stroke(&mut self) -> Vec<Action> {
        match self.stroke.take() {
            Some(s) => vec![Action::End { id: s.first }],
            None => Vec::new(),
        }
    }

    /// Carry the stroke to `p`, reporting each control it crosses.
    fn stroke_to(&mut self, p: Point, list: &DisplayList) -> Vec<Action> {
        let s = self.stroke.as_mut().expect("a stroke in progress");
        if s.axis.is_none() {
            if s.rect.contains(p) {
                return Vec::new();
            }
            let (dx, dy) = (p.x - s.start.x, p.y - s.start.y);
            s.axis = Some(if dx.abs() >= dy.abs() { Axis::Row } else { Axis::Column });
            s.at = s.project(s.start);
        }
        let to = s.project(p);

        // Sampled along the way rather than only where the pointer landed, so
        // a fast flick does not skip the cells between two events. A third of
        // the first control is finer than any neighbour the same size.
        let step = (s.rect.w.min(s.rect.h) / 3.0).max(1.0);
        let (dx, dy) = (to.x - s.at.x, to.y - s.at.y);
        let n = ((dx.abs().max(dy.abs())) / step).ceil().max(1.0) as usize;
        let mut out = Vec::new();
        for i in 1..=n {
            let t = i as f32 / n as f32;
            let q = Point::new(s.at.x + dx * t, s.at.y + dy * t);
            let Some(hit) = hit_test(list, q) else { continue };
            let sem = &hit.entry.semantics;
            if hit.id != s.last && sem.actions.contains(Actions::ACTIVATE) && sem.control.stroke {
                s.last = hit.id;
                out.push(Action::StrokeOver { id: hit.id });
            }
        }
        s.at = to;
        out
    }

    /// A wheel notch over an adjustable control.
    ///
    /// Bracketed as its own gesture, so a host records one undoable edit per
    /// notch rather than a stream of ungrouped points.
    fn scroll(&mut self, ev: Event, _dx: f32, dy: f32, list: &DisplayList) -> Vec<Action> {
        if self.grab.is_some() {
            return Vec::new();
        }
        let Some(hit) = hit_test(list, ev.pos) else { return Vec::new() };
        let sem = &hit.entry.semantics;
        if !sem.actions.contains(Actions::SET_VALUE) {
            return Vec::new();
        }
        let Some(value) = sem.value.as_ref() else { return Vec::new() };
        // Declared, like the travel: a stepped parameter wants a coarser notch
        // than a continuous one, and zero means the control ignores the wheel.
        let notch = sem.control.wheel;
        let step = if ev.mods.shift { notch / FINE_RATIO } else { notch };
        let v = (value.normalized + dy.signum() * step).clamp(0.0, 1.0);
        if v == value.normalized {
            return Vec::new();
        }
        vec![
            Action::Begin { id: hit.id },
            Action::SetValue { id: hit.id, normalized: v },
            Action::End { id: hit.id },
        ]
    }
}

/// When a host's application next needs drawing, by its own account.
///
/// Input, a resize and an expose are drawn regardless; this is for
/// everything else. A frame that moves with the clock answers [`Now`], one
/// that changes at its own rate [`After`], and one that will look the same
/// until something happens to it [`Idle`].
///
/// [`Now`]: NextFrame::Now
/// [`After`]: NextFrame::After
/// [`Idle`]: NextFrame::Idle
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextFrame {
    /// At the next display refresh.
    Now,
    /// Once this long has passed, for something that moves at its own rate.
    After(std::time::Duration),
    /// Not until something wakes the window.
    Idle,
}

/// Light or dark: which of a document's schemed blocks are in force.
///
/// The host says which, as it says what time it is. Dark is what every
/// document was written in before there was a choice, so it is the default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Scheme {
    #[default]
    Dark,
    Light,
}

impl Scheme {
    pub const ALL: [Scheme; 2] = [Scheme::Dark, Scheme::Light];

    pub fn name(self) -> &'static str {
        match self {
            Scheme::Dark => "dark",
            Scheme::Light => "light",
        }
    }

    pub fn from_name(name: &str) -> Option<Scheme> {
        Scheme::ALL.into_iter().find(|s| s.name() == name)
    }

    /// Its place in a table indexed by scheme, such as `Document::schemes`.
    pub fn index(self) -> usize {
        self as usize
    }
}

impl std::fmt::Display for Scheme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// Something an application has to say, for its host to print.
///
/// A fault is something wrong: for a document, a load, a frame or a scheme
/// that failed, or a mistake it repaired. A note is news that is not a
/// mistake, such as a reload. `--check` fails on a fault and not on a note.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Fault(String),
    Note(String),
}

impl Notice {
    pub fn is_fault(&self) -> bool {
        matches!(self, Notice::Fault(_))
    }

    /// The text, ending in its own newline, since a rendered diagnostic
    /// already ends how it means to.
    pub fn text(&self) -> &str {
        match self {
            Notice::Fault(s) | Notice::Note(s) => s,
        }
    }
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;
    use crate::semantics::{Control, Role, Semantics};

    const KNOB: Id = Id::new("knob");
    const SLIDER: Id = Id::new("slider");
    const BUTTON: Id = Id::new("button");

    /// A scene with one knob, one horizontal slider and one button.
    fn list(knob_value: f32) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::new(Style::stack().at(0.0, 0.0).size(80.0, 80.0))
                    .id(KNOB)
                    .semantics(
                        Semantics::new(Role::Knob)
                            .value(knob_value, "")
                            .actions(Actions::ADJUSTABLE)
                            .control(Control::KNOB),
                    ),
            );
            b.leaf(
                Node::new(Style::stack().at(100.0, 0.0).size(200.0, 20.0))
                    .id(SLIDER)
                    .semantics(
                        Semantics::new(Role::Slider)
                            .value(0.5, "")
                            .actions(Actions::ADJUSTABLE)
                            .control(Control::SLIDER),
                    ),
            );
            b.leaf(
                Node::new(Style::stack().at(0.0, 100.0).size(60.0, 24.0))
                    .id(BUTTON)
                    .semantics(Semantics::new(Role::Button).actions(Actions::ACTIVATE)),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(400.0, 200.0), &mut m);
        display::flatten(tree, &l)
    }

    fn drag(ui: &mut Ui, l: &DisplayList, from: Point, to: Point) -> Vec<Action> {
        let mut out = ui.event(Event::down(from, 0.0), l);
        out.extend(ui.event(Event::moved(to, 0.1), l));
        out.extend(ui.event(Event::up(to, 0.2), l));
        out
    }

    fn value_of(actions: &[Action]) -> Option<f32> {
        actions.iter().rev().find_map(|a| match a {
            Action::SetValue { normalized, .. } => Some(*normalized),
            _ => None,
        })
    }

    #[test]
    fn a_drag_is_bracketed_by_begin_and_end() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(40.0, 40.0), Point::new(40.0, 20.0));
        assert!(matches!(out.first(), Some(Action::Begin { id }) if *id == KNOB));
        assert!(matches!(out.last(), Some(Action::End { id }) if *id == KNOB));
        // The bracket exists so a host can group the edit; without it, a
        // stream of SetValue is indistinguishable from automation.
        assert_eq!(out.iter().filter(|a| matches!(a, Action::Begin { .. })).count(), 1);
    }

    #[test]
    fn a_press_alone_writes_no_value() {
        // Grabbing a control must not change it. Emitting SetValue on press is
        // how a knob jumps to the cursor.
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = ui.event(Event::down(Point::new(40.0, 40.0), 0.0), &l);
        assert_eq!(out, vec![Action::Begin { id: KNOB }]);
    }

    #[test]
    fn dragging_up_raises_the_value() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(40.0, 40.0), Point::new(40.0, 20.0));
        // 20px up over a 200px travel is a tenth of the range.
        assert_eq!(value_of(&out), Some(0.6));
    }

    #[test]
    fn a_drag_is_relative_to_the_value_at_the_press() {
        // The same gesture on a control sitting at a different value must move
        // it by the same amount, not to the same place.
        let mut ui = Ui::new();
        let a = drag(&mut ui, &list(0.2), Point::new(40.0, 40.0), Point::new(40.0, 20.0));
        let mut ui = Ui::new();
        let b = drag(&mut ui, &list(0.7), Point::new(40.0, 40.0), Point::new(40.0, 20.0));
        assert_eq!(value_of(&a), Some(0.3));
        assert_eq!(value_of(&b), Some(0.8));
    }

    #[test]
    fn a_drag_measures_from_the_press_so_dropped_moves_do_not_matter() {
        let l = list(0.5);
        let with_all = {
            let mut ui = Ui::new();
            let mut o = ui.event(Event::down(Point::new(40.0, 40.0), 0.0), &l);
            for step in 1..=4 {
                o.extend(ui.event(Event::moved(Point::new(40.0, 40.0 - step as f32 * 5.0), 0.1), &l));
            }
            value_of(&o)
        };
        let with_one = {
            let mut ui = Ui::new();
            let mut o = ui.event(Event::down(Point::new(40.0, 40.0), 0.0), &l);
            o.extend(ui.event(Event::moved(Point::new(40.0, 20.0), 0.1), &l));
            value_of(&o)
        };
        assert_eq!(with_all, with_one);
    }

    #[test]
    fn shift_is_fine_adjustment() {
        let l = list(0.5);
        let mods = Modifiers { shift: true, ..Default::default() };
        let mut ui = Ui::new();
        ui.event(Event::down(Point::new(40.0, 40.0), 0.0).with_mods(mods), &l);
        let out = ui.event(Event::moved(Point::new(40.0, 20.0), 0.1).with_mods(mods), &l);
        assert_eq!(value_of(&out), Some(0.5 + 0.1 / FINE_RATIO));
    }

    #[test]
    fn a_slider_sweeps_along_its_own_length() {
        // Not the knob's fixed travel: a slider's appearance promises that the
        // thumb follows the pointer across the track.
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(150.0, 10.0), Point::new(250.0, 10.0));
        // 100px across a 200px-wide track is half the range.
        assert_eq!(value_of(&out), Some(1.0));
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(150.0, 10.0), Point::new(200.0, 10.0));
        assert_eq!(value_of(&out), Some(0.75));
    }

    #[test]
    fn values_are_clamped_to_the_range() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(40.0, 40.0), Point::new(40.0, -400.0));
        assert_eq!(value_of(&out), Some(1.0));
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(40.0, 40.0), Point::new(40.0, 400.0));
        assert_eq!(value_of(&out), Some(0.0));
    }

    #[test]
    fn a_drag_keeps_the_pointer_after_it_leaves_the_control() {
        // Dragging off the knob must keep adjusting it, not retarget to
        // whatever is underneath.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(Point::new(40.0, 40.0), 0.0), &l);
        let out = ui.event(Event::moved(Point::new(250.0, 20.0), 0.1), &l);
        assert!(
            matches!(out.first(), Some(Action::SetValue { id, .. }) if *id == KNOB),
            "the drag retargeted: {out:?}"
        );
    }

    #[test]
    fn leaving_the_surface_cancels_rather_than_ending() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(Point::new(40.0, 40.0), 0.0), &l);
        ui.event(Event::moved(Point::new(40.0, 20.0), 0.1), &l);
        let out = ui.event(
            Event { kind: EventKind::PointerLeave, pos: Point::new(40.0, 20.0), mods: Modifiers::default(), time: 0.2 },
            &l,
        );
        assert_eq!(out, vec![Action::Cancel { id: KNOB }]);
        assert!(ui.active().is_none());
    }

    #[test]
    fn a_button_activates_on_release_over_itself() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = Point::new(20.0, 110.0);
        assert_eq!(ui.event(Event::down(p, 0.0), &l), vec![]);
        assert_eq!(ui.event(Event::up(p, 0.1), &l), vec![Action::Activate { id: BUTTON }]);
    }

    #[test]
    fn a_button_does_not_activate_if_the_release_lands_elsewhere() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(Point::new(20.0, 110.0), 0.0), &l);
        ui.event(Event::moved(Point::new(40.0, 40.0), 0.1), &l);
        assert_eq!(ui.event(Event::up(Point::new(40.0, 40.0), 0.2), &l), vec![]);
    }

    fn right(e: Event) -> Event {
        e.with_button(Button::Right)
    }

    #[test]
    fn a_right_click_on_a_button_is_an_alt_activate() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = Point::new(20.0, 110.0);
        assert_eq!(ui.event(right(Event::down(p, 0.0)), &l), vec![]);
        assert_eq!(ui.event(right(Event::up(p, 0.1)), &l), vec![Action::AltActivate { id: BUTTON }]);
    }

    #[test]
    fn a_right_click_that_strays_does_nothing() {
        let l = list(0.5);
        let mut ui = Ui::new();
        // Off the button entirely.
        ui.event(right(Event::down(Point::new(20.0, 110.0), 0.0)), &l);
        ui.event(Event::moved(Point::new(40.0, 40.0), 0.1), &l);
        assert_eq!(ui.event(right(Event::up(Point::new(40.0, 40.0), 0.2)), &l), vec![]);
        // Still on the button, but past the click's slop.
        ui.event(right(Event::down(Point::new(5.0, 105.0), 0.3)), &l);
        ui.event(Event::moved(Point::new(50.0, 110.0), 0.4), &l);
        assert_eq!(ui.event(right(Event::up(Point::new(50.0, 110.0), 0.5)), &l), vec![]);
    }

    #[test]
    fn a_right_click_on_a_knob_is_not_an_activation() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = Point::new(40.0, 40.0);
        ui.event(right(Event::down(p, 0.0)), &l);
        assert_eq!(ui.event(right(Event::up(p, 0.1)), &l), vec![]);
    }

    #[test]
    fn the_buttons_do_not_complete_each_others_clicks() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = Point::new(20.0, 110.0);
        ui.event(Event::down(p, 0.0), &l);
        assert_eq!(ui.event(right(Event::up(p, 0.1)), &l), vec![]);
        ui.event(right(Event::down(p, 0.2)), &l);
        assert_eq!(ui.event(Event::up(p, 0.3), &l), vec![]);
        // And a press of the other button in the middle abandons the first.
        ui.event(right(Event::down(p, 0.4)), &l);
        ui.event(Event::down(p, 0.5), &l);
        assert_eq!(ui.event(right(Event::up(p, 0.6)), &l), vec![]);
    }

    /// A 4x4 grid of stroked cells, 20px each, from the origin.
    fn grid() -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            for r in 0..4 {
                for c in 0..4 {
                    b.leaf(
                        Node::new(Style::stack().at(c as f32 * 20.0, r as f32 * 20.0).size(20.0, 20.0))
                            .id(cell(r, c))
                            .semantics(
                                Semantics::new(Role::Button)
                                    .actions(Actions::ACTIVATE)
                                    .control(Control::STROKE),
                            ),
                    );
                }
            }
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(200.0, 200.0), &mut m);
        display::flatten(tree, &l)
    }

    fn cell(r: usize, c: usize) -> Id {
        Id::new("cell").indexed(r * 4 + c)
    }

    /// The centre of a cell, nudged.
    fn at(r: usize, c: usize, dx: f32, dy: f32) -> Point {
        Point::new(c as f32 * 20.0 + 10.0 + dx, r as f32 * 20.0 + 10.0 + dy)
    }

    #[test]
    fn a_stroked_control_acts_on_the_press() {
        let l = grid();
        let mut ui = Ui::new();
        let id = cell(1, 1);
        assert_eq!(
            ui.event(Event::down(at(1, 1, 0.0, 0.0), 0.0), &l),
            vec![Action::Begin { id }, Action::Activate { id }]
        );
        assert_eq!(ui.event(Event::up(at(1, 1, 0.0, 0.0), 0.1), &l), vec![Action::End { id }]);
    }

    #[test]
    fn a_stroke_reports_each_cell_it_crosses_once() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(0, 0, 0.0, 0.0), 0.0), &l);
        let mut out = Vec::new();
        // Inside the first cell, then across, lingering in the third.
        for (i, x) in [3.0, 15.0, 30.0, 45.0, 48.0, 70.0].into_iter().enumerate() {
            out.extend(ui.event(Event::moved(Point::new(x, 10.0), 0.1 * i as f64), &l));
        }
        out.extend(ui.event(Event::up(Point::new(70.0, 10.0), 1.0), &l));
        assert_eq!(
            out,
            vec![
                Action::StrokeOver { id: cell(0, 1) },
                Action::StrokeOver { id: cell(0, 2) },
                Action::StrokeOver { id: cell(0, 3) },
                Action::End { id: cell(0, 0) },
            ]
        );
    }

    #[test]
    fn a_fast_flick_does_not_skip_cells() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(0, 0, 0.0, 0.0), 0.0), &l);
        let out = ui.event(Event::moved(at(3, 0, 0.0, 0.0), 0.1), &l);
        assert_eq!(
            out,
            vec![
                Action::StrokeOver { id: cell(1, 0) },
                Action::StrokeOver { id: cell(2, 0) },
                Action::StrokeOver { id: cell(3, 0) },
            ]
        );
    }

    #[test]
    fn a_stroke_keeps_to_its_row() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(1, 0, 0.0, 0.0), 0.0), &l);
        // Leaves sideways, so it is a row; then wanders a cell and a half
        // down, which is still read as the row.
        let mut out = ui.event(Event::moved(at(1, 1, 0.0, 3.0), 0.1), &l);
        out.extend(ui.event(Event::moved(at(2, 3, 0.0, 8.0), 0.2), &l));
        assert_eq!(
            out,
            vec![
                Action::StrokeOver { id: cell(1, 1) },
                Action::StrokeOver { id: cell(1, 2) },
                Action::StrokeOver { id: cell(1, 3) },
            ]
        );
    }

    #[test]
    fn a_stroke_that_leaves_downward_is_a_column() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(0, 2, 0.0, 0.0), 0.0), &l);
        let out = ui.event(Event::moved(at(2, 3, -6.0, 0.0), 0.1), &l);
        assert_eq!(
            out,
            vec![Action::StrokeOver { id: cell(1, 2) }, Action::StrokeOver { id: cell(2, 2) }]
        );
    }

    #[test]
    fn a_right_stroke_begins_with_alt_activate_and_ends_on_its_own_release() {
        let l = grid();
        let mut ui = Ui::new();
        let id = cell(2, 2);
        let p = at(2, 2, 0.0, 0.0);
        assert_eq!(
            ui.event(right(Event::down(p, 0.0)), &l),
            vec![Action::Begin { id }, Action::AltActivate { id }]
        );
        // A left release is not this stroke's end.
        assert_eq!(ui.event(Event::up(p, 0.1), &l), vec![]);
        assert_eq!(ui.event(right(Event::up(p, 0.2)), &l), vec![Action::End { id }]);
    }

    #[test]
    fn leaving_ends_a_stroke_rather_than_cancelling_it() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(0, 0, 0.0, 0.0), 0.0), &l);
        ui.event(Event::moved(at(0, 1, 0.0, 0.0), 0.1), &l);
        let out = ui.event(
            Event { kind: EventKind::PointerLeave, pos: at(0, 1, 0.0, 0.0), mods: Modifiers::default(), time: 0.2 },
            &l,
        );
        assert_eq!(out, vec![Action::End { id: cell(0, 0) }]);
        // And the stroke is over: moving reports nothing.
        assert_eq!(ui.event(Event::moved(at(0, 3, 0.0, 0.0), 0.3), &l), vec![]);
    }

    #[test]
    fn a_press_on_nothing_produces_nothing() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, Point::new(380.0, 190.0), Point::new(380.0, 150.0));
        assert_eq!(out, vec![]);
    }

    #[test]
    fn a_button_is_pressed_while_held_over_it_and_a_knob_while_dragged() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let on = Point::new(30.0, 112.0);
        let off = Point::new(380.0, 190.0);
        assert_eq!(ui.pressed(), None);
        ui.event(Event::down(on, 0.0), &l);
        assert_eq!(ui.pressed(), Some(BUTTON));
        // Slid off it lets go, and back on presses it again.
        ui.event(Event::moved(off, 0.1), &l);
        assert_eq!(ui.pressed(), None);
        ui.event(Event::moved(on, 0.2), &l);
        assert_eq!(ui.pressed(), Some(BUTTON));
        ui.event(Event::up(on, 0.3), &l);
        assert_eq!(ui.pressed(), None);

        ui.event(Event::down(Point::new(40.0, 40.0), 0.4), &l);
        ui.event(Event::moved(off, 0.5), &l);
        assert_eq!(ui.pressed(), Some(KNOB));
        ui.event(Event::up(off, 0.6), &l);
        assert_eq!(ui.pressed(), None);
    }

    #[test]
    fn hover_follows_the_pointer_but_not_during_a_drag() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::moved(Point::new(40.0, 40.0), 0.0), &l);
        assert_eq!(ui.hover(), Some(KNOB));
        ui.event(Event::moved(Point::new(380.0, 190.0), 0.1), &l);
        assert_eq!(ui.hover(), None);
        // During a drag the hover must not wander onto what the pointer passes.
        ui.event(Event::down(Point::new(40.0, 40.0), 0.2), &l);
        ui.event(Event::moved(Point::new(150.0, 10.0), 0.3), &l);
        assert_ne!(ui.hover(), Some(SLIDER));
    }

    #[test]
    fn the_fit_is_undone_before_hit_testing() {
        // The scene drawn at 2x in a window: a click at window (80, 80) is a
        // click at list (40, 40), which is the knob. Without unpointing it
        // would miss entirely.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.set_fit(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        let out = ui.event(Event::down(Point::new(80.0, 80.0), 0.0), &l);
        assert_eq!(out, vec![Action::Begin { id: KNOB }]);
    }

    #[test]
    fn a_drag_under_a_fit_moves_by_the_scene_distance_not_the_window_one() {
        // At 2x, dragging 40 window pixels is 20 scene pixels, so the value
        // must move a tenth -- otherwise a zoomed UI is twice as sensitive.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.set_fit(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        ui.event(Event::down(Point::new(80.0, 80.0), 0.0), &l);
        let out = ui.event(Event::moved(Point::new(80.0, 40.0), 0.1), &l);
        assert_eq!(value_of(&out), Some(0.6));
    }

    #[test]
    fn a_wheel_notch_is_its_own_gesture() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = ui.event(Event::scroll(Point::new(40.0, 40.0), 0.0, 1.0, 0.0), &l);
        assert_eq!(
            out,
            vec![
                Action::Begin { id: KNOB },
                Action::SetValue { id: KNOB, normalized: 0.51 },
                Action::End { id: KNOB },
            ]
        );
    }

    #[test]
    fn the_wheel_does_nothing_over_a_button_or_empty_space() {
        let l = list(0.5);
        let mut ui = Ui::new();
        assert_eq!(ui.event(Event::scroll(Point::new(20.0, 110.0), 0.0, 1.0, 0.0), &l), vec![]);
        assert_eq!(ui.event(Event::scroll(Point::new(380.0, 190.0), 0.0, 1.0, 0.0), &l), vec![]);
    }

    /// A list holding one control with whatever semantics the test wants.
    fn one(sem: Semantics) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::new(Style::stack().at(0.0, 0.0).size(200.0, 20.0)).id(SLIDER).semantics(sem),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(400.0, 200.0), &mut m);
        display::flatten(tree, &l)
    }

    #[test]
    fn the_role_does_not_decide_how_a_control_is_driven() {
        // The property this whole arrangement exists for. Two controls with the
        // *same* rect and *opposite* roles, each driven by what it declared
        // rather than by what it is called.
        let feels_like_a_knob = one(Semantics::new(Role::Slider)
            .value(0.5, "")
            .actions(Actions::ADJUSTABLE)
            .control(Control::KNOB));
        let feels_like_a_slider = one(Semantics::new(Role::Knob)
            .value(0.5, "")
            .actions(Actions::ADJUSTABLE)
            .control(Control::SLIDER));

        let p = Point::new(10.0, 10.0);
        let mut ui = Ui::new();
        // 20px up against a 200px fixed travel is a tenth.
        let out = drag(&mut ui, &feels_like_a_knob, p, Point::new(10.0, -10.0));
        assert_eq!(value_of(&out), Some(0.6));

        let mut ui = Ui::new();
        // 100px right across a 200px-wide rect is half.
        let out = drag(&mut ui, &feels_like_a_slider, p, Point::new(110.0, 10.0));
        assert_eq!(value_of(&out), Some(1.0));
    }

    #[test]
    fn an_adjustable_control_that_declares_no_travel_is_not_grabbed() {
        // Rather than falling through to a knob's feel, which is what the role
        // table's catch-all arm used to do to anything it did not recognise.
        let l = one(Semantics::new(Role::Meter).value(0.5, "").actions(Actions::ADJUSTABLE));
        let mut ui = Ui::new();
        let out = ui.event(Event::down(Point::new(10.0, 10.0), 0.0), &l);
        assert_eq!(out, vec![]);
        assert!(ui.active().is_none());
    }

    #[test]
    fn a_control_that_declares_no_notch_ignores_the_wheel() {
        let l = one(Semantics::new(Role::Slider).value(0.5, "").actions(Actions::ADJUSTABLE));
        let mut ui = Ui::new();
        assert_eq!(ui.event(Event::scroll(Point::new(10.0, 10.0), 0.0, 1.0, 0.0), &l), vec![]);
    }

    #[test]
    fn actions_are_plain_values() {
        // The property the whole model rests on: comparable, copyable, and
        // free of anything borrowed.
        let a = Action::SetValue { id: KNOB, normalized: 0.5 };
        let b = a;
        assert_eq!(a, b);
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }
}
