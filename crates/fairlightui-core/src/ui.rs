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
//! # More than one pointer
//!
//! An event says which [`Pointer`] it is from: the mouse, or a finger. Each
//! has its own gesture -- what it grabbed, pressed or is stroking, and the
//! content it is scrolling -- so two fingers drag two faders at once. A
//! control or a scrolled node another pointer holds is not taken by a new
//! one. The hover, the right button and the scrolls are one for all.
//!
//! # Scrolling
//!
//! How far each scrolled node's content is scrolled is here too, by the
//! node's [`Key`], since it is the same kind of state: nothing writes it,
//! nothing undoes it, and it is carried from frame to frame while the
//! scene is rebuilt under it. It is applied to the display list after it
//! is built, by [`Ui::scrolled`], so a scroll never builds the scene again
//! and a transition does not spring as the content moves. Events are
//! hit-tested against the list as scrolled.
//!
//! A press on a scrolled node's content is a scroll or a click, and which
//! is not known at once: one that moves [`SCROLL_SLOP`] along the node's
//! axis before it is released is a scroll, and the control it landed on is
//! let go without acting. A control with a travel of its own is grabbed at
//! the press as anywhere else, so a slider in a list moves the slider. A
//! scroll released while moving coasts, slowing over [`COAST`], and a
//! press on the content stops it. A wheel notch goes to the first control
//! under it that takes the wheel, and otherwise to the scrolled node it is
//! in; but a notch that scrolls a node holds the wheel for it until the
//! wheel has been still for [`WHEEL_LATCH`], so a control the content
//! carries under the pointer is scrolled past rather than turned.
//!
//! # Everything here is testable without a window
//!
//! Events are values carrying their own timestamps, so a gesture is a `Vec` of
//! events and the assertion is on the `Vec<Action>` that comes back.

use std::borrow::Cow;
use rmx::rustc_hash::FxHashMap;

use crate::display::{DisplayList, ScrollRegion, SemanticEntry};
use crate::edit::TextEdit;
use crate::fit::Fit;
use crate::window::DevicePoint;
use crate::semantics::Cursor;
use crate::geom::{Point, Rect};
use crate::hit::{hit_test, hit_test_all};
use crate::interact::{Button, Click, Event, EventKind, Interaction, KeyName, KeyPress, Modifiers, PIXELS_PER_NOTCH, Phase, Pointer};
use crate::node::{Id, Key, ScrollAxis};
use crate::semantics::{Actions, TextField, Travel};
use crate::text::Str;

/// What the user asked for.
///
/// Values, not calls: storable, comparable, loggable, replayable. Nothing here
/// borrows, holds a closure, or has a lifetime -- see the design doc's rules.
#[derive(Clone, PartialEq, Debug)]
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
    /// it, so a hand that wanders does not paint the next row too. A stroke
    /// can turn a corner: once the pointer is a whole control's breadth off
    /// its line, it takes the other line through the last control it
    /// reported, so a drag left and then down paints an L.
    StrokeOver { id: Id },
    /// A text field's text, as typed: on every change for a field that
    /// writes as it goes, and when it is let go of for one that does not.
    SetText { id: Id, text: Str },
    /// A key pressed while a control that takes the keys itself has them;
    /// see [`Actions::KEYS`]. What the key types comes as [`Action::Type`].
    Key { id: Id, press: KeyPress },
    /// Text typed while a control that takes the keys itself has them, as
    /// the system says it was typed, control characters and all.
    Type { id: Id, text: Str },
    /// A press on a control that takes the keys itself, or the pointer
    /// dragged on from one: where, from the control's top left. A press is
    /// `clicks` 1 and extends with Shift held; a drag extends; and a
    /// second or third click in the same place is said again at its
    /// release, with its count.
    Caret { id: Id, at: Point, extend: bool, clicks: u32 },
    /// A scroll sideways over a control that takes the keys itself: a
    /// touchpad's, or a wheel turned with Shift held. In notches, positive
    /// to the left, as [`EventKind::Scroll`] has them.
    Sideways { id: Id, notches: f32 },
}

/// How long a wheel that scrolled a node keeps scrolling it, in seconds,
/// whatever control comes under the pointer: from each notch, so a wheel
/// spun steadily keeps the node however long it spins.
pub const WHEEL_LATCH: f64 = 0.4;

/// Divisor applied while shift is held.
pub const FINE_RATIO: f32 = 8.0;

/// How far a press on scrolled content moves along its axis before it is
/// a scroll rather than a click, in the scene's pixels: dp on a phone,
/// where Android's touch slop is the same.
pub const SCROLL_SLOP: f32 = 8.0;

/// The time constant a coasting scroll slows by, in seconds: its speed
/// falls by a factor of e in this long, and it goes this far times the
/// speed it was let go at.
pub const COAST: f64 = 0.35;

/// How far back a scroll's speed is measured from where it is let go, in
/// seconds. A finger that stops before it lifts does not coast.
const COAST_WINDOW: f64 = 0.1;

/// Slower than this, in pixels a second, a scroll is not coasting.
const COAST_MIN: f32 = 20.0;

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
    /// Where the press landed, in the window's device pixels.
    ///
    /// Not the display list's: a control whose document moves while it is
    /// dragged -- the edge of a panel being resized, which moves with the
    /// pointer -- would see the pointer stand still in its own pixels, and
    /// never move. The drag is measured in the window and brought into the
    /// scene's pixels by the fit's scale as it is now.
    start: DevicePoint,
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

impl Axis {
    fn other(self) -> Axis {
        match self {
            Axis::Row => Axis::Column,
            Axis::Column => Axis::Row,
        }
    }
}

/// A stroke in progress.
#[derive(Clone, Copy, Debug)]
struct Stroke {
    button: Button,
    /// The control the stroke began on.
    first: Id,
    start: Point,
    /// The control its line runs through: the first, or the one it last
    /// turned at.
    rect: Rect,
    axis: Option<Axis>,
    /// Where the stroke was last read, on its axis.
    at: Point,
    /// The control it last reported, so standing still reports nothing.
    last: Id,
    /// Where that control is, for a turn there.
    last_rect: Rect,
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

    /// Whether `p` is far enough off the line to turn onto the other one.
    fn turns(&self, p: Point) -> bool {
        let c = self.rect.center();
        match self.axis {
            Some(Axis::Row) => (p.y - c.y).abs() > self.rect.h,
            Some(Axis::Column) => (p.x - c.x).abs() > self.rect.w,
            None => false,
        }
    }
}

/// A press on scrolled content: a scroll, or not yet known to be one.
#[derive(Clone, Debug)]
struct Pan {
    key: Key,
    axis: ScrollAxis,
    max: f32,
    /// Where the press landed, and once it is a scroll, where along the
    /// axis it became one.
    start: Point,
    /// The scroll at the press.
    origin: f32,
    scrolling: bool,
    /// Recent scrolls and when, for the speed it is let go at.
    recent: Vec<(f64, f32)>,
}

/// A scroll let go while moving.
#[derive(Clone, Copy, Debug)]
struct Coast {
    key: Key,
    max: f32,
    from: f32,
    /// Pixels a second, positive further on.
    speed: f32,
    since: f64,
}

impl Coast {
    /// Where it has got to at `t`, and whether it is still going.
    fn at(&self, t: f64) -> (f32, bool) {
        let dt = (t - self.since).max(0.0);
        let decay = (-dt / COAST).exp();
        let to = self.from + (f64::from(self.speed) * COAST * (1.0 - decay)) as f32;
        let clamped = to.clamp(0.0, self.max);
        let going = clamped == to && (f64::from(self.speed.abs()) * decay) as f32 > COAST_MIN;
        (clamped, going)
    }
}

/// Where `p` is from `rect`'s top left.
fn from(rect: Rect, p: Point) -> Point {
    Point::new(p.x - rect.x, p.y - rect.y)
}

fn along(axis: ScrollAxis, p: Point) -> f32 {
    match axis {
        ScrollAxis::Vertical => p.y,
        ScrollAxis::Horizontal => p.x,
    }
}

/// What one pointer is doing, from its press to its release.
#[derive(Clone, Debug)]
struct Gesture {
    grab: Option<Grab>,
    /// A text field being selected across by a drag.
    select: Option<Id>,
    /// A control that takes the keys itself being dragged across.
    drag: Option<Id>,
    /// Counts clicks on a text field, for selecting a word or the field.
    click: Click,
    press: Option<Id>,
    stroke: Option<Stroke>,
    pan: Option<Pan>,
}

impl Gesture {
    fn new() -> Self {
        Gesture { grab: None, select: None, drag: None, click: Click::new(), press: None, stroke: None, pan: None }
    }

    fn idle(&self) -> bool {
        self.grab.is_none() && self.select.is_none() && self.drag.is_none() && self.press.is_none() && self.stroke.is_none() && self.pan.is_none()
    }

    /// Whether it holds `id`: dragging it, pressing it, or stroking from it.
    fn holds(&self, id: Id) -> bool {
        self.grab.is_some_and(|g| g.id == id) || self.press == Some(id) || self.stroke.is_some_and(|s| s.first == id)
    }

    /// The control it holds down, for drawing it so.
    fn pressed(&self) -> Option<Id> {
        self.grab.map(|g| g.id).or(self.press)
    }
}

/// Routes events to controls and emits intents.
pub struct Ui {
    fit: Fit,
    /// Where the event being routed is, in the window's device pixels,
    /// before the fit took it into the scene's.
    device: DevicePoint,
    hover: Option<Id>,
    /// The gesture of the pointer the last event was from, which is where
    /// each event's is put while it is routed.
    g: Gesture,
    pointer: Pointer,
    /// Every other pointer's gesture in progress.
    others: Vec<(Pointer, Gesture)>,
    /// The right button's own press, for [`Action::AltActivate`]. Only a
    /// mouse has one.
    alt_press: Option<Id>,
    /// How far each scrolled node is scrolled, by its key, as last set:
    /// a list built since may hold it to less.
    scrolls: FxHashMap<Key, f32>,
    coasts: Vec<Coast>,
    /// The scrolled node the wheel last moved, and when: see
    /// [`WHEEL_LATCH`].
    wheel: Option<(Key, f64)>,
    /// Counts every change to a scroll, so a host can tell one happened.
    moves: u64,
    /// The text field that has the keyboard.
    focus: Option<Focus>,
    /// The control that takes the keys itself and has them, if no field
    /// has.
    keys: Option<Id>,
    /// Counts every change to the focused field, its focus included.
    edits: u64,
}

/// A text field with the keyboard, and the edit it is in.
#[derive(Clone, Debug)]
struct Focus {
    id: Id,
    edit: TextEdit,
    live: bool,
    /// What it held when it was focused, which Escape puts back.
    original: String,
    /// What the application was last told it holds.
    written: String,
}

/// The system's clipboard, as a host reaches it.
pub trait Clipboard {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: &str);
}

/// A clipboard of the router's own, for a host that has no system one to
/// lend: what is cut or copied pastes back, within the window.
#[derive(Default, Debug)]
pub struct LocalClipboard(Option<String>);

impl Clipboard for LocalClipboard {
    fn get(&mut self) -> Option<String> {
        self.0.clone()
    }

    fn set(&mut self, text: &str) {
        self.0 = Some(text.to_string());
    }
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            fit: Fit::default(),
            device: DevicePoint::ZERO,
            hover: None,
            g: Gesture::new(),
            pointer: Pointer::MOUSE,
            others: Vec::new(),
            alt_press: None,
            scrolls: FxHashMap::default(),
            coasts: Vec::new(),
            wheel: None,
            moves: 0,
            focus: None,
            keys: None,
            edits: 0,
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

    /// How the scene is presented, as last told: its units to the window's.
    pub fn fit(&self) -> Fit {
        self.fit
    }

    pub fn hover(&self) -> Option<Id> {
        self.hover
    }

    /// What the pointer should look like over `list`, as this router last
    /// routed: the cursor of the control it holds, wherever the pointer has
    /// gone, or else of the one under it.
    ///
    /// A drag that leaves a panel's edge keeps the resize arrows, as it
    /// keeps the edge.
    pub fn cursor(&self, list: &DisplayList) -> Cursor {
        let Some(id) = self.g.grab.map(|g| g.id).or(self.hover) else { return Cursor::Arrow };
        list.semantics.iter().rev().find(|e| e.id == Some(id)).map_or(Cursor::Arrow, |e| e.semantics.cursor)
    }

    /// A control being dragged, if any is: the last pointer's, or else
    /// any other's.
    pub fn active(&self) -> Option<Id> {
        self.g.grab.or_else(|| self.others.iter().find_map(|(_, g)| g.grab)).map(|g| g.id)
    }

    /// Every control held down, for drawing them so: one for each pointer
    /// that holds one, in the order of their ids, so it is the same however
    /// the fingers came down.
    ///
    /// A button is pressed while it is held and the pointer is over it, so a
    /// press that slides off shows it let go, as a release there would; one
    /// being dragged is pressed wherever the pointer is. Only the last
    /// pointer has a hover to be over, so another's press is shown however
    /// far its finger has slid.
    pub fn pressed(&self) -> Vec<Id> {
        let mine = self.g.grab.map(|g| g.id).or(self.g.press.or(self.alt_press).filter(|&p| self.hover == Some(p)));
        let mut held: Vec<Id> = mine.into_iter().chain(self.others.iter().filter_map(|(_, g)| g.pressed())).collect();
        held.sort_unstable();
        held
    }

    /// The text field that has the keyboard, and the edit it is in: what it
    /// draws while it is focused, rather than the application's copy.
    pub fn focused(&self) -> Option<(Id, &TextEdit)> {
        self.focus.as_ref().map(|f| (f.id, &f.edit))
    }

    /// The control that takes the keys itself and has them.
    pub fn keyed(&self) -> Option<Id> {
        self.keys
    }

    /// Let the keyboard go, as a press on another router's scene does: the
    /// focused field is let go of as a press elsewhere would, writing what
    /// it holds, and a control that takes the keys loses them.
    pub fn let_go_of_keyboard(&mut self) -> Vec<Action> {
        self.key_to(None);
        self.blur()
    }

    /// Give the keys to `id`, or to nothing.
    fn key_to(&mut self, id: Option<Id>) {
        if self.keys != id {
            self.keys = id;
            self.edits += 1;
        }
    }

    /// A count that changes whenever the focused field does, or the focus:
    /// a caret moved is drawn, though it writes nothing.
    pub fn edits(&self) -> u64 {
        self.edits
    }

    /// A key pressed, for the field that has the keyboard; what it types
    /// comes to [`text`](Self::text). Nothing happens without a focused
    /// field.
    ///
    /// Enter lets the field go, Escape puts back what it held when it was
    /// focused and lets it go, and Tab moves to the next field in `list`,
    /// Shift+Tab to the one before, with all of its text selected.
    pub fn key(&mut self, press: KeyPress, list: &DisplayList, clipboard: &mut dyn Clipboard) -> Vec<Action> {
        if let Some(id) = self.keys {
            // One no longer drawn, or no longer taking keys, has let them go.
            let drawn = list.semantics.iter().find(|e| e.id == Some(id));
            if drawn.is_none_or(|e| !e.semantics.actions.contains(Actions::KEYS) || e.semantics.disabled) {
                self.key_to(None);
                return Vec::new();
            }
            return vec![Action::Key { id, press }];
        }
        let Some(f) = self.focus.as_mut() else { return Vec::new() };
        // A field that is no longer drawn has nothing to type into, and one
        // turned off takes nothing written.
        let drawn = list.semantics.iter().find(|e| e.id == Some(f.id));
        match drawn {
            None => return self.blur(),
            Some(e) if !e.semantics.takes_keyboard() => return self.let_go_of_field(),
            Some(_) => {}
        }
        let Some(f) = self.focus.as_mut() else { unreachable!("focused, as above") };
        let m = press.mods;
        let (word, cmd) = (m.ctrl || m.alt, m.ctrl);
        let e = &mut f.edit;
        match press.key {
            KeyName::Left => e.left(word, m.shift),
            KeyName::Right => e.right(word, m.shift),
            KeyName::Home | KeyName::Up => e.home(m.shift),
            KeyName::End | KeyName::Down => e.end(m.shift),
            KeyName::Backspace => e.backspace(word),
            KeyName::Delete => e.delete(word),
            KeyName::Char('a') if cmd => e.select_all(),
            KeyName::Char('c') if cmd => {
                if !e.selected().is_empty() {
                    clipboard.set(e.selected());
                }
            }
            KeyName::Char('x') if cmd => {
                if let Some(taken) = e.cut() {
                    clipboard.set(&taken);
                }
            }
            KeyName::Char('v') if cmd => {
                if let Some(s) = clipboard.get() {
                    e.insert(&one_line(&s));
                }
            }
            KeyName::Char('z') if cmd && m.shift => {
                e.redo();
            }
            KeyName::Char('z') if cmd => {
                e.undo();
            }
            KeyName::Char('y') if cmd => {
                e.redo();
            }
            KeyName::Enter => return self.blur(),
            KeyName::Escape => return self.revert(),
            KeyName::Tab => return self.tab(list, m.shift),
            KeyName::Char(_) => return Vec::new(),
        }
        self.changed()
    }

    /// Text typed into the field that has the keyboard, over its selection.
    /// A field is one line, so line breaks and other control characters
    /// are dropped.
    pub fn text(&mut self, s: &str) -> Vec<Action> {
        if let Some(id) = self.keys {
            return vec![Action::Type { id, text: Str::from(s.to_string()) }];
        }
        let Some(f) = self.focus.as_mut() else { return Vec::new() };
        let s = one_line(s);
        if s.is_empty() {
            return Vec::new();
        }
        f.edit.insert(&s);
        self.changed()
    }

    /// The focused field changed: drawn again, and written if it writes as
    /// it goes and its text is not what was last written.
    fn changed(&mut self) -> Vec<Action> {
        self.edits += 1;
        let f = self.focus.as_mut().expect("a focused field changed");
        if !f.live || f.edit.text() == f.written {
            return Vec::new();
        }
        f.written = f.edit.text().to_string();
        vec![Action::SetText { id: f.id, text: Str::from(f.written.clone()) }]
    }

    /// Give `id` the keyboard, holding `field`'s text.
    fn focus_on(&mut self, id: Id, field: &TextField) {
        let text = field.text.as_str().to_string();
        self.focus =
            Some(Focus { id, edit: TextEdit::new(text.clone()), live: field.live, original: text.clone(), written: text });
        self.edits += 1;
    }

    /// Let the focused field go, writing what it holds if it has not been.
    fn blur(&mut self) -> Vec<Action> {
        let Some(f) = self.focus.take() else { return Vec::new() };
        self.edits += 1;
        if f.edit.text() == f.written {
            return Vec::new();
        }
        vec![Action::SetText { id: f.id, text: Str::from(f.edit.text().to_string()) }]
    }

    /// Let the focused field go as it is, writing nothing: what a live one
    /// wrote as it was typed in stays, and what one that writes when it is
    /// let go of holds is not written. A field turned off takes nothing.
    fn let_go_of_field(&mut self) -> Vec<Action> {
        if self.focus.take().is_some() {
            self.edits += 1;
        }
        Vec::new()
    }

    /// Let the focused field go, putting back what it held when it was
    /// focused if anything else was written.
    fn revert(&mut self) -> Vec<Action> {
        let Some(f) = self.focus.take() else { return Vec::new() };
        self.edits += 1;
        if f.written == f.original {
            return Vec::new();
        }
        vec![Action::SetText { id: f.id, text: Str::from(f.original) }]
    }

    /// Let the focused field go and focus the next one in `list`, or the one
    /// before, with its text selected.
    fn tab(&mut self, list: &DisplayList, back: bool) -> Vec<Action> {
        let fields: Vec<(Id, &TextField)> =
            list.semantics.iter().filter(|e| e.semantics.takes_keyboard()).filter_map(|e| Some((e.id?, e.semantics.field.as_ref()?))).collect();
        let from = self.focus.as_ref().and_then(|f| fields.iter().position(|(id, _)| *id == f.id));
        let mut out = self.blur();
        let Some(from) = from else { return out };
        let n = fields.len();
        let (id, field) = fields[if back { (from + n - 1) % n } else { (from + 1) % n }];
        self.focus_on(id, field);
        self.focus.as_mut().expect("just focused").edit.select_all();
        out.extend(self.changed());
        out
    }

    /// Route the next event as `pointer`'s, with its gesture in hand.
    fn switch_to(&mut self, pointer: Pointer) {
        if pointer == self.pointer {
            return;
        }
        let theirs = match self.others.iter().position(|(p, _)| *p == pointer) {
            Some(i) => self.others.swap_remove(i).1,
            None => Gesture::new(),
        };
        let mine = std::mem::replace(&mut self.g, theirs);
        // A finger that has lifted is forgotten; its number may come back
        // as another finger.
        if !mine.idle() {
            self.others.push((self.pointer, mine));
        }
        self.pointer = pointer;
    }

    /// Whether a pointer other than this event's holds `id`.
    fn held_elsewhere(&self, id: Id) -> bool {
        self.others.iter().any(|(_, g)| g.holds(id))
    }

    /// Whether a pointer other than this event's is dragging the content
    /// of the scrolled node `key`.
    fn panned_elsewhere(&self, key: Key) -> bool {
        self.others.iter().any(|(_, g)| g.pan.as_ref().is_some_and(|p| p.key == key))
    }

    /// `list` with each scrolled node's content where it is scrolled to.
    ///
    /// What a host draws, after the animator: hit-testing reads the list
    /// so scrolled.
    pub fn scrolled<'a>(&self, list: &'a DisplayList) -> Cow<'a, DisplayList> {
        list.scrolled(|r| self.scrolls.get(&r.key).copied().unwrap_or(0.0))
    }

    /// Carry a coasting scroll on to `t`, in seconds on the clock events
    /// are stamped with. A host calls it before drawing.
    pub fn advance(&mut self, t: f64) {
        let mut coasts = std::mem::take(&mut self.coasts);
        coasts.retain(|c| {
            let (at, going) = c.at(t);
            self.set_scroll(c.key, at);
            going
        });
        self.coasts = coasts;
    }

    /// Whether a scroll is coasting, which wants a frame at every refresh.
    pub fn coasting(&self) -> bool {
        !self.coasts.is_empty()
    }

    /// A count that changes whenever a scroll does, so a host can tell that
    /// an event, or [`advance`](Self::advance), moved one: there is no
    /// [`Action`] for it, and the scene is not built again for it.
    pub fn scroll_moves(&self) -> u64 {
        self.moves
    }

    fn set_scroll(&mut self, key: Key, to: f32) {
        let was = self.scrolls.insert(key, to);
        if was != Some(to) {
            self.moves += 1;
        }
    }

    fn scroll_of(&self, r: &ScrollRegion) -> f32 {
        self.scrolls.get(&r.key).copied().unwrap_or(0.0).clamp(0.0, r.max().max(0.0))
    }

    /// Feed one event, in the window's **device** pixels, and get what the user
    /// asked for.
    pub fn event(&mut self, ev: Event, list: &DisplayList) -> Vec<Action> {
        self.device = ev.pos;
        let ev = ev.at(self.fit.unpoint(ev.pos));
        self.advance(ev.time);
        self.switch_to(ev.pointer);
        let scrolled = self.scrolled(list);
        let list = scrolled.as_ref();

        let mut out = self.let_go_of_disabled(list);
        out.extend(match ev.kind {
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
        });
        out
    }

    /// Let go of every control turned off since it was taken hold of: a
    /// press is dropped, so its release activates nothing, a drag is
    /// cancelled, and a focused field is let go of, writing nothing.
    fn let_go_of_disabled(&mut self, list: &DisplayList) -> Vec<Action> {
        let off = |id: Id| list.semantics.iter().any(|e| e.id == Some(id) && e.semantics.disabled);
        let mut out = Vec::new();
        for g in std::iter::once(&mut self.g).chain(self.others.iter_mut().map(|(_, g)| g)) {
            if g.press.is_some_and(off) {
                g.press = None;
            }
            if let Some(grab) = g.grab.filter(|grab| off(grab.id)) {
                g.grab = None;
                g.press = None;
                out.push(Action::Cancel { id: grab.id });
            }
        }
        if self.alt_press.is_some_and(off) {
            self.alt_press = None;
        }
        if self.focus.as_ref().is_some_and(|f| off(f.id)) {
            out.extend(self.let_go_of_field());
        }
        out
    }

    fn press(&mut self, ev: Event<Point>, list: &DisplayList) -> Vec<Action> {
        self.g.click.step(&ev);
        // One click at a time: a left press abandons a right one in progress.
        self.alt_press = None;
        let mut out = self.end_stroke();
        // A grab still held at a press never had its release: something else
        // took the pointer. It is abandoned, not left begun.
        if let Some(g) = self.g.grab.take() {
            out.push(Action::Cancel { id: g.id });
        }
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        self.g.pan = None;
        let hit = hit_test(list, ev.pos);
        // A press anywhere but the focused field lets it go; one on a field
        // focuses it and puts the caret where it landed, and a drag from
        // there selects.
        let field = hit.as_ref().and_then(|h| Some((h.id, h.entry.rect, h.entry.semantics.field.as_ref()?)));
        if self.focus.as_ref().is_some_and(|f| field.is_none_or(|(id, ..)| id != f.id)) {
            out.extend(self.blur());
        }
        // So does one on anything but the control that has the keys, and
        // one on a control that takes them gives them to it.
        let keyed = hit
            .as_ref()
            .filter(|h| h.entry.semantics.actions.contains(Actions::KEYS) && !self.held_elsewhere(h.id))
            .map(|h| (h.id, h.entry.rect));
        self.key_to(keyed.map(|(id, _)| id));
        if let Some((id, rect)) = keyed {
            self.g.drag = Some(id);
            self.g.press = None;
            out.push(Action::Caret { id, at: from(rect, ev.pos), extend: ev.mods.shift, clicks: 1 });
            return out;
        }
        if let Some((id, rect, field)) = field
            && !self.held_elsewhere(id)
        {
            if self.focus.is_none() {
                self.focus_on(id, field);
            }
            let at = field.nearest(ev.pos.x - rect.x);
            self.focus.as_mut().expect("focused above").edit.set_caret(at, ev.mods.shift);
            self.g.select = Some(id);
            self.g.press = None;
            out.extend(self.changed());
            return out;
        }
        let region = match &hit {
            Some(h) => scrollable(list, h.entry.scroll.map(|s| s.region)),
            None => region_at(list, ev.pos),
        };
        // A press on content that is coasting stops it, and does nothing
        // else: what is under the finger is not what was aimed at.
        if let Some(r) = region {
            let key = list.scrolls[r].key;
            if let Some(i) = self.coasts.iter().position(|c| c.key == key) {
                self.coasts.swap_remove(i);
                self.g.press = None;
                self.start_pan(list, region, ev.pos, true);
                return out;
            }
        }
        // What another finger holds is theirs.
        let hit = hit.filter(|h| !self.held_elsewhere(h.id));
        let Some(hit) = hit else {
            self.g.press = None;
            self.start_pan(list, region, ev.pos, false);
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
                return out;
            };
            self.g.grab = Some(Grab { id: hit.id, start: self.device, origin: value.normalized, sweep });
            self.g.press = Some(hit.id);
            // Begin only. The value has not changed yet, and a press that
            // never moves should not write one.
            out.push(Action::Begin { id: hit.id });
            return out;
        }

        if sem.actions.contains(Actions::ACTIVATE) {
            self.g.press = Some(hit.id);
        } else {
            self.g.press = None;
        }
        self.start_pan(list, region, ev.pos, false);
        out
    }

    /// Hold a press on the content of the region at `region`, if any, as a
    /// scroll or one it might become.
    fn start_pan(&mut self, list: &DisplayList, region: Option<usize>, at: Point, scrolling: bool) {
        let region = region.filter(|&i| !self.panned_elsewhere(list.scrolls[i].key));
        self.g.pan = region.map(|i| {
            let r = &list.scrolls[i];
            Pan {
                key: r.key,
                axis: r.axis,
                max: r.max(),
                start: at,
                origin: self.scroll_of(r),
                scrolling,
                recent: Vec::new(),
            }
        });
    }

    /// Carry a press on scrolled content to `ev`, and say whether it is a
    /// scroll.
    fn pan_to(&mut self, ev: &Event<Point>) -> bool {
        let Some(p) = self.g.pan.as_mut() else { return false };
        let d = along(p.axis, ev.pos) - along(p.axis, p.start);
        if !p.scrolling {
            if d.abs() < SCROLL_SLOP {
                return false;
            }
            // From where it crossed the slop, so the content does not jump
            // by it.
            p.scrolling = true;
            let past = d.signum() * SCROLL_SLOP;
            p.start = match p.axis {
                ScrollAxis::Vertical => Point::new(p.start.x, p.start.y + past),
                ScrollAxis::Horizontal => Point::new(p.start.x + past, p.start.y),
            };
            self.g.press = None;
            self.hover = None;
        }
        let d = along(p.axis, ev.pos) - along(p.axis, p.start);
        let to = (p.origin - d).clamp(0.0, p.max.max(0.0));
        p.recent.retain(|&(t, _)| ev.time - t <= COAST_WINDOW);
        p.recent.push((ev.time, to));
        let key = p.key;
        self.set_scroll(key, to);
        true
    }

    fn movement(&mut self, ev: Event<Point>, list: &DisplayList) -> Vec<Action> {
        self.g.click.step(&ev);
        if self.g.stroke.is_some() {
            return self.stroke_to(ev.pos, list);
        }
        if let Some(g) = self.g.grab {
            let (dx, dy) = self.device.since(g.start);
            let (dx, dy) = (dx / self.fit.scale, dy / self.fit.scale);
            // Measured from the press, not the previous event, so the drag is
            // idempotent under dropped moves.
            let v = (g.origin + g.sweep.apply(dx, dy, ev.mods)).clamp(0.0, 1.0);
            return vec![Action::SetValue { id: g.id, normalized: v }];
        }
        if let Some(id) = self.g.select {
            return self.select_to(id, ev.pos, list);
        }
        if let Some(id) = self.g.drag {
            let Some(e) = list.semantics.iter().find(|e| e.id == Some(id)) else { return Vec::new() };
            return vec![Action::Caret { id, at: from(e.rect, ev.pos), extend: true, clicks: 1 }];
        }
        if self.pan_to(&ev) {
            return Vec::new();
        }
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        Vec::new()
    }

    /// Carry a selection being dragged across field `id` to `p`.
    fn select_to(&mut self, id: Id, p: Point, list: &DisplayList) -> Vec<Action> {
        let Some(e) = list.semantics.iter().find(|e| e.id == Some(id)) else { return Vec::new() };
        let (Some(field), Some(f)) = (e.semantics.field.as_ref(), self.focus.as_mut()) else { return Vec::new() };
        let at = field.nearest(p.x - e.rect.x);
        if at == f.edit.caret() {
            return Vec::new();
        }
        f.edit.set_caret(at, true);
        self.changed()
    }

    fn release(&mut self, ev: Event<Point>, list: &DisplayList) -> Vec<Action> {
        let clicked = self.g.click.step(&ev);
        if self.g.stroke.is_some_and(|s| s.button == Button::Left) {
            return self.end_stroke();
        }
        if let Some(g) = self.g.grab.take() {
            self.g.press = None;
            return vec![Action::End { id: g.id }];
        }
        if let Some(id) = self.g.drag.take() {
            let Phase::End(click) = clicked else { return Vec::new() };
            let Some(e) = list.semantics.iter().find(|e| e.id == Some(id)) else { return Vec::new() };
            if click.count < 2 {
                return Vec::new();
            }
            return vec![Action::Caret { id, at: from(e.rect, click.pos), extend: false, clicks: click.count }];
        }
        if self.g.select.take().is_some() {
            // A second click selects the word there, a third the field.
            let Phase::End(click) = clicked else { return Vec::new() };
            let Some(f) = self.focus.as_mut() else { return Vec::new() };
            match click.count {
                2 => f.edit.select_word(f.edit.caret()),
                n if n >= 3 => f.edit.select_all(),
                _ => return Vec::new(),
            }
            return self.changed();
        }
        if self.pan_to(&ev) {
            let p = self.g.pan.take().expect("a scroll in progress");
            self.let_go(p, ev.time);
            return Vec::new();
        }
        self.g.pan = None;
        // A button activates if the release lands on the control that was
        // pressed, however far the pointer went between: what is drawn
        // pressed is what a release would activate. A press that became a
        // scroll was already let go.
        let out = match (self.g.press.take(), hit_test(list, ev.pos)) {
            (Some(pressed), Some(hit)) if pressed == hit.id => vec![Action::Activate { id: pressed }],
            _ => Vec::new(),
        };
        self.hover = hit_test(list, ev.pos).map(|h| h.id);
        out
    }

    /// A right press. During a drag it is still the way out, so it cancels
    /// the drag and starts nothing.
    fn alt_press(&mut self, ev: Event<Point>, list: &DisplayList) -> Vec<Action> {
        if self.g.grab.is_some() {
            return self.cancel();
        }
        self.g.press = None;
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
    /// that was pressed.
    fn alt_release(&mut self, ev: Event<Point>, list: &DisplayList) -> Vec<Action> {
        if self.g.stroke.is_some_and(|s| s.button == Button::Right) {
            return self.end_stroke();
        }
        match (self.alt_press.take(), hit_test(list, ev.pos)) {
            (Some(pressed), Some(hit)) if pressed == hit.id => vec![Action::AltActivate { id: pressed }],
            _ => Vec::new(),
        }
    }

    /// A scroll let go at `t`: it coasts, if it was moving.
    fn let_go(&mut self, p: Pan, t: f64) {
        let (&(t0, from), &(t1, to)) = (p.recent.first().expect("let go where it was"), p.recent.last().expect("let go where it was"));
        // Only what moved lately: a finger held still before it lifted
        // has nothing in the window but where it lifted.
        let speed = if t1 - t0 > 1e-3 && t - t1 <= COAST_WINDOW { (to - from) / (t1 - t0) as f32 } else { 0.0 };
        if speed.abs() > COAST_MIN {
            self.coasts.push(Coast { key: p.key, max: p.max.max(0.0), from: to, speed, since: t });
        }
    }

    fn leave(&mut self) -> Vec<Action> {
        self.hover = None;
        self.cancel()
    }

    fn cancel(&mut self) -> Vec<Action> {
        self.g.press = None;
        self.alt_press = None;
        // Where it has scrolled to stays: there is nothing to restore.
        self.g.pan = None;
        // A stroke has already done what it did, cell by cell, so there is
        // nothing to restore: it ends rather than cancels.
        let mut out = self.end_stroke();
        if let Some(g) = self.g.grab.take() {
            out.push(Action::Cancel { id: g.id });
        }
        out
    }

    /// Act on the first control at once, and hold the stroke.
    fn begin_stroke(&mut self, button: Button, id: Id, rect: Rect, at: Point) -> Vec<Action> {
        self.g.press = None;
        self.alt_press = None;
        self.g.stroke = Some(Stroke { button, first: id, start: at, rect, axis: None, at, last: id, last_rect: rect });
        let act = match button {
            Button::Right => Action::AltActivate { id },
            _ => Action::Activate { id },
        };
        vec![Action::Begin { id }, act]
    }

    fn end_stroke(&mut self) -> Vec<Action> {
        match self.g.stroke.take() {
            Some(s) => vec![Action::End { id: s.first }],
            None => Vec::new(),
        }
    }

    /// Carry the stroke to `p`, reporting each control it crosses.
    fn stroke_to(&mut self, p: Point, list: &DisplayList) -> Vec<Action> {
        let s = self.g.stroke.as_mut().expect("a stroke in progress");
        match s.axis {
            None => {
                if s.rect.contains(p) {
                    return Vec::new();
                }
                let (dx, dy) = (p.x - s.start.x, p.y - s.start.y);
                s.axis = Some(if dx.abs() >= dy.abs() { Axis::Row } else { Axis::Column });
                s.at = s.project(s.start);
                Self::stroke_along(s, p, list)
            }
            Some(axis) if s.turns(p) => {
                // Finish along the line first, so the corner is the control
                // nearest where the pointer left it.
                let mut out = Self::stroke_along(s, p, list);
                s.rect = s.last_rect;
                s.axis = Some(axis.other());
                s.at = s.rect.center();
                out.extend(Self::stroke_along(s, p, list));
                out
            }
            Some(_) => Self::stroke_along(s, p, list),
        }
    }

    /// Carry the stroke along its line to `p`'s projection onto it.
    fn stroke_along(s: &mut Stroke, p: Point, list: &DisplayList) -> Vec<Action> {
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
                s.last_rect = hit.entry.rect;
                out.push(Action::StrokeOver { id: hit.id });
            }
        }
        s.at = to;
        out
    }

    /// A wheel notch: to the first control under it that takes the wheel,
    /// and otherwise to the scrolled node it is over.
    ///
    /// Only controls inside that node are asked, which are the ones drawn
    /// over it; and the first that takes the wheel keeps it even at the end
    /// of its range, so a knob at its limit does not start the list
    /// moving.
    fn scroll(&mut self, ev: Event<Point>, dx: f32, dy: f32, list: &DisplayList) -> Vec<Action> {
        if self.g.grab.is_some() || self.g.pan.as_ref().is_some_and(|p| p.scrolling) {
            return Vec::new();
        }
        // A control that takes the keys is scrolled sideways itself, and
        // Shift turns a wheel sideways over it.
        let mut out = Vec::new();
        let (mut dx, mut dy) = (dx, dy);
        if let Some(hit) = hit_test(list, ev.pos).filter(|h| h.entry.semantics.actions.contains(Actions::KEYS)) {
            if ev.mods.shift && dx == 0.0 {
                (dx, dy) = (dy, 0.0);
            }
            if dx != 0.0 {
                out.push(Action::Sideways { id: hit.id, notches: dx });
            }
            if dy == 0.0 {
                return out;
            }
        }
        let region = region_at(list, ev.pos);
        let latched = self.wheel.is_some_and(|(key, at)| {
            ev.time - at < WHEEL_LATCH && region.is_some_and(|r| list.scrolls[r].key == key)
        });
        let taker = hit_test_all(list, ev.pos)
            .filter(|h| region.is_none_or(|r| within(list, h.entry, r)))
            .find(|h| takes_wheel(h.entry))
            .filter(|_| !latched);
        if let Some(hit) = taker {
            self.wheel = None;
            out.extend(self.notch(ev, dy, hit.id, hit.entry));
            return out;
        }
        let Some(r) = region else { return out };
        let region = &list.scrolls[r];
        self.wheel = Some((region.key, ev.time));
        // A wheel that only turns moves a sideways list too.
        let notches = match region.axis {
            ScrollAxis::Vertical => dy,
            ScrollAxis::Horizontal if dx != 0.0 => dx,
            ScrollAxis::Horizontal => dy,
        };
        let key = region.key;
        self.coasts.retain(|c| c.key != key);
        let to = (self.scroll_of(region) - notches * PIXELS_PER_NOTCH).clamp(0.0, region.max().max(0.0));
        self.set_scroll(key, to);
        out
    }

    /// A wheel notch over an adjustable control.
    ///
    /// Bracketed as its own gesture, so a host records one undoable edit per
    /// notch rather than a stream of ungrouped points.
    fn notch(&mut self, ev: Event<Point>, dy: f32, id: Id, entry: &SemanticEntry) -> Vec<Action> {
        let sem = &entry.semantics;
        let value = sem.value.as_ref().expect("a control that takes the wheel has a value");
        // Declared, like the travel: a stepped parameter wants a coarser notch
        // than a continuous one, and zero means the control ignores the wheel.
        let notch = sem.control.wheel;
        let step = if ev.mods.shift { notch / FINE_RATIO } else { notch };
        let v = (value.normalized + dy.signum() * step).clamp(0.0, 1.0);
        if v == value.normalized {
            return Vec::new();
        }
        vec![Action::Begin { id }, Action::SetValue { id, normalized: v }, Action::End { id }]
    }
}

/// `s` as a field holds it, which is on one line: what a paste or a key
/// brings that is not text to show, line breaks included, is dropped.
fn one_line(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

fn takes_wheel(e: &SemanticEntry) -> bool {
    e.semantics.actions.contains(Actions::SET_VALUE) && e.semantics.value.is_some() && e.semantics.control.wheel > 0.0
}

/// The region at `region` if it can scroll, or the nearest one around it
/// that can.
fn scrollable(list: &DisplayList, mut region: Option<u32>) -> Option<usize> {
    while let Some(i) = region {
        let r = &list.scrolls[i as usize];
        if r.max() > 0.0 {
            return Some(i as usize);
        }
        region = r.parent;
    }
    None
}

/// The innermost region under `p` that can scroll.
///
/// The last drawn that holds it, since one inside another comes after it.
fn region_at(list: &DisplayList, p: Point) -> Option<usize> {
    let i = list.scrolls.iter().rposition(|r| r.clip.contains(p))?;
    scrollable(list, Some(i as u32))
}

/// Whether `e` is in the content of the region at `region`, however deep.
fn within(list: &DisplayList, e: &SemanticEntry, region: usize) -> bool {
    let mut at = e.scroll.map(|s| s.region);
    while let Some(i) = at {
        if i as usize == region {
            return true;
        }
        at = list.scrolls[i as usize].parent;
    }
    false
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
    use crate::window::DevicePoint;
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

    /// `l` with the control `id` turned off.
    fn off(l: &DisplayList, id: Id) -> DisplayList {
        let mut l = l.clone();
        let e = l.semantics.iter_mut().find(|e| e.id == Some(id)).expect("the control is in the list");
        e.semantics.disabled = true;
        l
    }

    #[test]
    fn a_control_turned_off_takes_no_pointer() {
        let l = off(&off(&list(0.5), BUTTON), KNOB);
        let mut ui = Ui::new();
        let on_button = DevicePoint::new(30.0, 112.0);
        assert_eq!(ui.event(Event::down(on_button, 0.0), &l), vec![]);
        assert_eq!(ui.pressed(), vec![], "never drawn held");
        assert_eq!(ui.event(Event::up(on_button, 0.1), &l), vec![]);
        assert_eq!(ui.event(right(Event::down(on_button, 0.2)), &l), vec![]);
        assert_eq!(ui.event(right(Event::up(on_button, 0.3)), &l), vec![]);
        assert_eq!(drag(&mut ui, &l, DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, 10.0)), vec![]);
        // The slider beside them still works.
        assert!(value_of(&drag(&mut ui, &l, DevicePoint::new(200.0, 10.0), DevicePoint::new(250.0, 10.0))).is_some());
    }

    #[test]
    fn a_control_turned_off_while_held_is_let_go() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let on = DevicePoint::new(30.0, 112.0);
        ui.event(Event::down(on, 0.0), &l);
        assert_eq!(ui.pressed(), vec![BUTTON]);
        let l_off = off(&l, BUTTON);
        assert_eq!(ui.event(Event::moved(on, 0.1), &l_off), vec![]);
        assert_eq!(ui.pressed(), vec![]);
        assert_eq!(ui.event(Event::up(on, 0.2), &l), vec![], "on again by the release, but let go of");

        ui.event(right(Event::down(on, 0.3)), &l);
        assert_eq!(ui.event(right(Event::up(on, 0.4)), &l_off), vec![]);

        let knob = DevicePoint::new(40.0, 40.0);
        assert_eq!(ui.event(Event::down(knob, 0.5), &l), vec![Action::Begin { id: KNOB }]);
        let l_off = off(&l, KNOB);
        assert_eq!(ui.event(Event::moved(DevicePoint::new(40.0, 10.0), 0.6), &l_off), vec![Action::Cancel { id: KNOB }]);
        assert_eq!(ui.active(), None);
        assert_eq!(ui.event(Event::up(DevicePoint::new(40.0, 10.0), 0.7), &l), vec![]);
    }

    fn drag(ui: &mut Ui, l: &DisplayList, from: DevicePoint, to: DevicePoint) -> Vec<Action> {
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
        let out = drag(&mut ui, &l, DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, 20.0));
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
        let out = ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
        assert_eq!(out, vec![Action::Begin { id: KNOB }]);
    }

    #[test]
    fn dragging_up_raises_the_value() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, 20.0));
        // 20px up over a 200px travel is a tenth of the range.
        assert_eq!(value_of(&out), Some(0.6));
    }

    #[test]
    fn a_drag_is_relative_to_the_value_at_the_press() {
        // The same gesture on a control sitting at a different value must move
        // it by the same amount, not to the same place.
        let mut ui = Ui::new();
        let a = drag(&mut ui, &list(0.2), DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, 20.0));
        let mut ui = Ui::new();
        let b = drag(&mut ui, &list(0.7), DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, 20.0));
        assert_eq!(value_of(&a), Some(0.3));
        assert_eq!(value_of(&b), Some(0.8));
    }

    #[test]
    fn a_drag_measures_from_the_press_so_dropped_moves_do_not_matter() {
        let l = list(0.5);
        let with_all = {
            let mut ui = Ui::new();
            let mut o = ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
            for step in 1..=4 {
                o.extend(ui.event(Event::moved(DevicePoint::new(40.0, 40.0 - step as f32 * 5.0), 0.1), &l));
            }
            value_of(&o)
        };
        let with_one = {
            let mut ui = Ui::new();
            let mut o = ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
            o.extend(ui.event(Event::moved(DevicePoint::new(40.0, 20.0), 0.1), &l));
            value_of(&o)
        };
        assert_eq!(with_all, with_one);
    }

    #[test]
    fn a_control_that_moves_with_the_pointer_is_still_dragged_by_it() {
        // A panel's edge being resized: each step of the drag moves the
        // document under the pointer by as much as the pointer moved, so in
        // the document's own pixels the pointer stands still. Measured in
        // the window, the drag is what the hand did.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
        ui.set_fit(Fit { scale: 1.0, dx: 0.0, dy: -20.0 });
        let out = ui.event(Event::moved(DevicePoint::new(40.0, 20.0), 0.1), &l);
        assert_eq!(value_of(&out), Some(0.6));

        // And at a scale, a window pixel is that much less of the scene.
        let mut ui = Ui::new();
        ui.set_fit(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        ui.event(Event::down(DevicePoint::new(80.0, 80.0), 0.0), &l);
        let out = ui.event(Event::moved(DevicePoint::new(80.0, 40.0), 0.1), &l);
        assert_eq!(value_of(&out), Some(0.6));
    }

    #[test]
    fn the_cursor_is_the_held_controls_wherever_the_pointer_goes() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            let mut sem = Semantics::new(Role::Slider).value(0.5, "0.5");
            sem.actions = Actions::ADJUSTABLE;
            sem.control = Control::SLIDER;
            sem.cursor = Cursor::ResizeX;
            b.leaf(Node::new(Style::stack().at(0.0, 0.0).size(10.0, 100.0)).semantics(sem).id(KNOB));
        });
        let l = display::flatten(tree, &layout::solve(tree, Size::new(200.0, 100.0), &mut FixedMetrics::default()));
        let mut ui = Ui::new();
        ui.event(Event::moved(DevicePoint::new(100.0, 50.0), 0.0), &l);
        assert_eq!(ui.cursor(&l), Cursor::Arrow);
        ui.event(Event::moved(DevicePoint::new(5.0, 50.0), 0.1), &l);
        assert_eq!(ui.cursor(&l), Cursor::ResizeX);
        ui.event(Event::down(DevicePoint::new(5.0, 50.0), 0.2), &l);
        ui.event(Event::moved(DevicePoint::new(150.0, 50.0), 0.3), &l);
        assert_eq!(ui.cursor(&l), Cursor::ResizeX, "the drag left it and still holds it");
        ui.event(Event::up(DevicePoint::new(150.0, 50.0), 0.4), &l);
        ui.event(Event::moved(DevicePoint::new(151.0, 50.0), 0.5), &l);
        assert_eq!(ui.cursor(&l), Cursor::Arrow);
    }

    #[test]
    fn shift_is_fine_adjustment() {
        let l = list(0.5);
        let mods = Modifiers { shift: true, ..Default::default() };
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0).with_mods(mods), &l);
        let out = ui.event(Event::moved(DevicePoint::new(40.0, 20.0), 0.1).with_mods(mods), &l);
        assert_eq!(value_of(&out), Some(0.5 + 0.1 / FINE_RATIO));
    }

    #[test]
    fn a_slider_sweeps_along_its_own_length() {
        // Not the knob's fixed travel: a slider's appearance promises that the
        // thumb follows the pointer across the track.
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, DevicePoint::new(150.0, 10.0), DevicePoint::new(250.0, 10.0));
        // 100px across a 200px-wide track is half the range.
        assert_eq!(value_of(&out), Some(1.0));
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, DevicePoint::new(150.0, 10.0), DevicePoint::new(200.0, 10.0));
        assert_eq!(value_of(&out), Some(0.75));
    }

    #[test]
    fn values_are_clamped_to_the_range() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, -400.0));
        assert_eq!(value_of(&out), Some(1.0));
        let mut ui = Ui::new();
        let out = drag(&mut ui, &l, DevicePoint::new(40.0, 40.0), DevicePoint::new(40.0, 400.0));
        assert_eq!(value_of(&out), Some(0.0));
    }

    #[test]
    fn a_drag_keeps_the_pointer_after_it_leaves_the_control() {
        // Dragging off the knob must keep adjusting it, not retarget to
        // whatever is underneath.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
        let out = ui.event(Event::moved(DevicePoint::new(250.0, 20.0), 0.1), &l);
        assert!(
            matches!(out.first(), Some(Action::SetValue { id, .. }) if *id == KNOB),
            "the drag retargeted: {out:?}"
        );
    }

    #[test]
    fn a_drag_goes_on_outside_the_window_and_ends_there() {
        // A host keeps a drag's moves and release coming once the pointer
        // leaves the window, at points outside it.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
        let out = ui.event(Event::moved(DevicePoint::new(-30.0, -60.0), 0.1), &l);
        assert_eq!(out, vec![Action::SetValue { id: KNOB, normalized: 1.0 }]);
        let out = ui.event(Event::moved(DevicePoint::new(-30.0, 30.0), 0.2), &l);
        assert_eq!(out, vec![Action::SetValue { id: KNOB, normalized: 0.55 }]);
        let out = ui.event(Event::up(DevicePoint::new(-30.0, 500.0), 0.3), &l);
        assert_eq!(out, vec![Action::End { id: KNOB }]);
        assert!(ui.active().is_none());
    }

    #[test]
    fn a_press_with_a_grab_still_held_cancels_it() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
        ui.event(Event::moved(DevicePoint::new(40.0, 20.0), 0.1), &l);
        let out = ui.event(Event::down(DevicePoint::new(200.0, 10.0), 0.2), &l);
        assert_eq!(out, vec![Action::Cancel { id: KNOB }, Action::Begin { id: SLIDER }]);
    }

    #[test]
    fn leaving_the_surface_cancels_rather_than_ending() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.0), &l);
        ui.event(Event::moved(DevicePoint::new(40.0, 20.0), 0.1), &l);
        let out = ui.event(
            Event::new(EventKind::PointerLeave, DevicePoint::new(40.0, 20.0), 0.2),
            &l,
        );
        assert_eq!(out, vec![Action::Cancel { id: KNOB }]);
        assert!(ui.active().is_none());
    }

    #[test]
    fn a_button_activates_on_release_over_itself() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = DevicePoint::new(20.0, 110.0);
        assert_eq!(ui.event(Event::down(p, 0.0), &l), vec![]);
        assert_eq!(ui.event(Event::up(p, 0.1), &l), vec![Action::Activate { id: BUTTON }]);
    }

    #[test]
    fn a_button_does_not_activate_if_the_release_lands_elsewhere() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::down(DevicePoint::new(20.0, 110.0), 0.0), &l);
        ui.event(Event::moved(DevicePoint::new(40.0, 40.0), 0.1), &l);
        assert_eq!(ui.event(Event::up(DevicePoint::new(40.0, 40.0), 0.2), &l), vec![]);
    }

    fn right(e: Event) -> Event {
        e.with_button(Button::Right)
    }

    #[test]
    fn a_right_click_on_a_button_is_an_alt_activate() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = DevicePoint::new(20.0, 110.0);
        assert_eq!(ui.event(right(Event::down(p, 0.0)), &l), vec![]);
        assert_eq!(ui.event(right(Event::up(p, 0.1)), &l), vec![Action::AltActivate { id: BUTTON }]);
    }

    #[test]
    fn a_right_click_released_off_its_button_does_nothing() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let (on, off) = (DevicePoint::new(20.0, 110.0), DevicePoint::new(40.0, 40.0));
        ui.event(right(Event::down(on, 0.0)), &l);
        ui.event(Event::moved(off, 0.1), &l);
        assert_eq!(ui.event(right(Event::up(off, 0.2)), &l), vec![]);
        // Anywhere on the button counts, however far the pointer went
        // between, as for a left click.
        ui.event(right(Event::down(DevicePoint::new(5.0, 105.0), 0.3)), &l);
        ui.event(Event::moved(DevicePoint::new(50.0, 110.0), 0.4), &l);
        assert_eq!(ui.event(right(Event::up(DevicePoint::new(50.0, 110.0), 0.5)), &l), vec![Action::AltActivate { id: BUTTON }]);
        ui.event(right(Event::down(on, 0.6)), &l);
        ui.event(Event::moved(off, 0.7), &l);
        assert_eq!(ui.pressed(), vec![]);
        ui.event(Event::moved(on, 0.8), &l);
        assert_eq!(ui.pressed(), vec![BUTTON]);
        assert_eq!(ui.event(right(Event::up(on, 0.9)), &l), vec![Action::AltActivate { id: BUTTON }]);
    }

    #[test]
    fn a_right_click_on_a_knob_is_not_an_activation() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = DevicePoint::new(40.0, 40.0);
        ui.event(right(Event::down(p, 0.0)), &l);
        assert_eq!(ui.event(right(Event::up(p, 0.1)), &l), vec![]);
    }

    #[test]
    fn the_buttons_do_not_complete_each_others_clicks() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let p = DevicePoint::new(20.0, 110.0);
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
    fn at(r: usize, c: usize, dx: f32, dy: f32) -> DevicePoint {
        DevicePoint::new(c as f32 * 20.0 + 10.0 + dx, r as f32 * 20.0 + 10.0 + dy)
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
            out.extend(ui.event(Event::moved(DevicePoint::new(x, 10.0), 0.1 * i as f64), &l));
        }
        out.extend(ui.event(Event::up(DevicePoint::new(70.0, 10.0), 1.0), &l));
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
        // Leaves sideways, so it is a row; then wanders most of a cell
        // down, which is still read as the row.
        let mut out = ui.event(Event::moved(at(1, 1, 0.0, 3.0), 0.1), &l);
        out.extend(ui.event(Event::moved(at(2, 3, 0.0, -4.0), 0.2), &l));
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
    fn a_stroke_turns_a_corner() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(0, 3, 0.0, 0.0), 0.0), &l);
        // Left two cells, then down two, overshooting the corner a little.
        let mut out = ui.event(Event::moved(at(0, 2, 0.0, 2.0), 0.1), &l);
        out.extend(ui.event(Event::moved(at(0, 1, -3.0, 4.0), 0.2), &l));
        out.extend(ui.event(Event::moved(at(1, 1, -5.0, 0.0), 0.3), &l));
        out.extend(ui.event(Event::moved(at(2, 1, 2.0, 0.0), 0.4), &l));
        // Then right again, at the bottom of the column.
        out.extend(ui.event(Event::moved(at(2, 3, 0.0, 3.0), 0.5), &l));
        assert_eq!(
            out,
            vec![
                Action::StrokeOver { id: cell(0, 2) },
                Action::StrokeOver { id: cell(0, 1) },
                Action::StrokeOver { id: cell(1, 1) },
                Action::StrokeOver { id: cell(2, 1) },
                Action::StrokeOver { id: cell(2, 2) },
                Action::StrokeOver { id: cell(2, 3) },
            ]
        );
    }

    #[test]
    fn a_fast_turn_does_not_cut_the_corner() {
        let l = grid();
        let mut ui = Ui::new();
        ui.event(Event::down(at(0, 0, 0.0, 0.0), 0.0), &l);
        ui.event(Event::moved(at(0, 1, 0.0, 0.0), 0.1), &l);
        // One event from the row straight to two cells down and one across.
        let out = ui.event(Event::moved(at(2, 2, 0.0, 0.0), 0.2), &l);
        assert_eq!(
            out,
            vec![
                Action::StrokeOver { id: cell(0, 2) },
                Action::StrokeOver { id: cell(1, 2) },
                Action::StrokeOver { id: cell(2, 2) },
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
            Event::new(EventKind::PointerLeave, at(0, 1, 0.0, 0.0), 0.2),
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
        let out = drag(&mut ui, &l, DevicePoint::new(380.0, 190.0), DevicePoint::new(380.0, 150.0));
        assert_eq!(out, vec![]);
    }

    #[test]
    fn a_button_is_pressed_while_held_over_it_and_a_knob_while_dragged() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let on = DevicePoint::new(30.0, 112.0);
        let off = DevicePoint::new(380.0, 190.0);
        assert_eq!(ui.pressed(), vec![]);
        ui.event(Event::down(on, 0.0), &l);
        assert_eq!(ui.pressed(), vec![BUTTON]);
        // Slid off it lets go, and back on presses it again, so a release
        // there activates it.
        ui.event(Event::moved(off, 0.1), &l);
        assert_eq!(ui.pressed(), vec![]);
        ui.event(Event::moved(on, 0.2), &l);
        assert_eq!(ui.pressed(), vec![BUTTON]);
        assert_eq!(ui.event(Event::up(on, 0.3), &l), vec![Action::Activate { id: BUTTON }]);
        assert_eq!(ui.pressed(), vec![]);

        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.4), &l);
        ui.event(Event::moved(off, 0.5), &l);
        assert_eq!(ui.pressed(), vec![KNOB]);
        ui.event(Event::up(off, 0.6), &l);
        assert_eq!(ui.pressed(), vec![]);
    }

    #[test]
    fn hover_follows_the_pointer_but_not_during_a_drag() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(Event::moved(DevicePoint::new(40.0, 40.0), 0.0), &l);
        assert_eq!(ui.hover(), Some(KNOB));
        ui.event(Event::moved(DevicePoint::new(380.0, 190.0), 0.1), &l);
        assert_eq!(ui.hover(), None);
        // During a drag the hover must not wander onto what the pointer passes.
        ui.event(Event::down(DevicePoint::new(40.0, 40.0), 0.2), &l);
        ui.event(Event::moved(DevicePoint::new(150.0, 10.0), 0.3), &l);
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
        let out = ui.event(Event::down(DevicePoint::new(80.0, 80.0), 0.0), &l);
        assert_eq!(out, vec![Action::Begin { id: KNOB }]);
    }

    #[test]
    fn a_drag_under_a_fit_moves_by_the_scene_distance_not_the_window_one() {
        // At 2x, dragging 40 window pixels is 20 scene pixels, so the value
        // must move a tenth -- otherwise a zoomed UI is twice as sensitive.
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.set_fit(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        ui.event(Event::down(DevicePoint::new(80.0, 80.0), 0.0), &l);
        let out = ui.event(Event::moved(DevicePoint::new(80.0, 40.0), 0.1), &l);
        assert_eq!(value_of(&out), Some(0.6));
    }

    #[test]
    fn a_wheel_notch_is_its_own_gesture() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let out = ui.event(Event::scroll(DevicePoint::new(40.0, 40.0), 0.0, 1.0, 0.0), &l);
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
        assert_eq!(ui.event(Event::scroll(DevicePoint::new(20.0, 110.0), 0.0, 1.0, 0.0), &l), vec![]);
        assert_eq!(ui.event(Event::scroll(DevicePoint::new(380.0, 190.0), 0.0, 1.0, 0.0), &l), vec![]);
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

        let p = DevicePoint::new(10.0, 10.0);
        let mut ui = Ui::new();
        // 20px up against a 200px fixed travel is a tenth.
        let out = drag(&mut ui, &feels_like_a_knob, p, DevicePoint::new(10.0, -10.0));
        assert_eq!(value_of(&out), Some(0.6));

        let mut ui = Ui::new();
        // 100px right across a 200px-wide rect is half.
        let out = drag(&mut ui, &feels_like_a_slider, p, DevicePoint::new(110.0, 10.0));
        assert_eq!(value_of(&out), Some(1.0));
    }

    #[test]
    fn an_adjustable_control_that_declares_no_travel_is_not_grabbed() {
        // Rather than falling through to a knob's feel, which is what the role
        // table's catch-all arm used to do to anything it did not recognise.
        let l = one(Semantics::new(Role::Meter).value(0.5, "").actions(Actions::ADJUSTABLE));
        let mut ui = Ui::new();
        let out = ui.event(Event::down(DevicePoint::new(10.0, 10.0), 0.0), &l);
        assert_eq!(out, vec![]);
        assert!(ui.active().is_none());
    }

    #[test]
    fn a_control_that_declares_no_notch_ignores_the_wheel() {
        let l = one(Semantics::new(Role::Slider).value(0.5, "").actions(Actions::ADJUSTABLE));
        let mut ui = Ui::new();
        assert_eq!(ui.event(Event::scroll(DevicePoint::new(10.0, 10.0), 0.0, 1.0, 0.0), &l), vec![]);
    }

    #[test]
    fn actions_are_plain_values() {
        // The property the whole model rests on: comparable, cloneable, and
        // free of anything borrowed. Not `Copy`, since a field's text is a
        // string.
        let a = Action::SetValue { id: KNOB, normalized: 0.5 };
        let b = a.clone();
        assert_eq!(a, b);
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
    }

    const ROW: Id = Id::new("row");

    /// A list 100 tall at the top of the scene, of five buttons 40 tall and
    /// a knob, so 140 past its box.
    fn scroller() -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            let style = Style::stack().at(0.0, 0.0).size(100.0, 100.0).scroll(ScrollAxis::Vertical);
            b.child(Node::new(style), |b| {
                let mut column = Style::column();
                column.width = Dim::Pct(1.0);
                b.child(Node::new(column), |b| {
                    let mut tall = Style::stack();
                    tall.height = Dim::Px(40.0);
                    for i in 0..5 {
                        b.leaf(
                            Node::new(tall.clone())
                                .id(ROW.indexed(i))
                                .semantics(Semantics::new(Role::Button).actions(Actions::ACTIVATE)),
                        );
                    }
                    b.leaf(
                        Node::new(tall.clone()).id(KNOB).semantics(
                            Semantics::new(Role::Knob).value(0.5, "").actions(Actions::ADJUSTABLE).control(Control::KNOB),
                        ),
                    );
                });
            });
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(400.0, 200.0), &mut m);
        display::flatten(tree, &l)
    }

    /// How far the list is scrolled, by where its first row is drawn.
    fn scrolled_by(ui: &Ui, l: &DisplayList) -> f32 {
        let shown = ui.scrolled(l);
        -shown.semantics.iter().find(|e| e.id == Some(ROW.indexed(0))).unwrap().rect.y
    }

    fn p(x: f32, y: f32) -> DevicePoint {
        DevicePoint::new(x, y)
    }

    #[test]
    fn a_drag_on_a_button_in_a_list_scrolls_it_and_does_not_click() {
        let l = scroller();
        let mut ui = Ui::new();
        let mut out = ui.event(Event::down(p(50.0, 50.0), 0.0), &l);
        assert_eq!(ui.pressed(), vec![ROW.indexed(1)], "pressed, until it is known not to be a click");
        out.extend(ui.event(Event::moved(p(50.0, 20.0), 0.2), &l));
        assert_eq!(ui.pressed(), vec![]);
        out.extend(ui.event(Event::up(p(50.0, 20.0), 0.5), &l));
        assert_eq!(out, vec![]);
        assert_eq!(scrolled_by(&ui, &l), 22.0, "as far as the finger went past the slop");
        assert!(!ui.coasting(), "held still before it was let go");
    }

    #[test]
    fn a_tap_on_a_button_in_a_list_still_clicks() {
        let l = scroller();
        let mut ui = Ui::new();
        let mut out = ui.event(Event::down(p(50.0, 50.0), 0.0), &l);
        out.extend(ui.event(Event::moved(p(50.0, 47.0), 0.05), &l));
        out.extend(ui.event(Event::up(p(50.0, 47.0), 0.1), &l));
        assert_eq!(out, vec![Action::Activate { id: ROW.indexed(1) }]);
        assert_eq!(scrolled_by(&ui, &l), 0.0);
    }

    #[test]
    fn what_is_hit_is_where_the_list_is_scrolled_to() {
        let l = scroller();
        let mut ui = Ui::new();
        ui.event(Event::scroll(p(50.0, 50.0), 0.0, -2.0, 0.0), &l);
        assert_eq!(scrolled_by(&ui, &l), 100.0);
        let mut out = ui.event(Event::down(p(50.0, 10.0), 1.0), &l);
        out.extend(ui.event(Event::up(p(50.0, 10.0), 1.1), &l));
        assert_eq!(out, vec![Action::Activate { id: ROW.indexed(2) }]);
    }

    #[test]
    fn a_control_with_a_travel_in_a_list_is_dragged_and_not_the_list() {
        let l = scroller();
        let mut ui = Ui::new();
        ui.event(Event::scroll(p(50.0, 50.0), 0.0, -3.0, 0.0), &l);
        let before = ui.scroll_moves();
        // The knob is now from 60 to 100.
        let out = drag(&mut ui, &l, p(50.0, 80.0), p(50.0, 40.0));
        assert_eq!(out.first(), Some(&Action::Begin { id: KNOB }));
        assert_eq!(value_of(&out), Some(0.7));
        assert_eq!(ui.scroll_moves(), before);
    }

    #[test]
    fn a_scroll_let_go_while_moving_coasts_and_a_press_stops_it() {
        let l = scroller();
        let mut ui = Ui::new();
        ui.event(Event::down(p(50.0, 90.0), 0.0), &l);
        for i in 1..=4 {
            ui.event(Event::moved(p(50.0, 90.0 - 10.0 * i as f32), 0.01 * f64::from(i)), &l);
        }
        let out = ui.event(Event::up(p(50.0, 50.0), 0.04), &l);
        assert_eq!(out, vec![]);
        assert!(ui.coasting());
        let let_go = scrolled_by(&ui, &l);
        ui.advance(0.1);
        let later = scrolled_by(&ui, &l);
        assert!(later > let_go, "{later} after {let_go}");

        let out = ui.event(Event::down(p(50.0, 50.0), 0.15), &l);
        assert!(!ui.coasting());
        let caught = scrolled_by(&ui, &l);
        assert!(caught > later);
        let mut out = out;
        out.extend(ui.event(Event::up(p(50.0, 50.0), 0.2), &l));
        assert_eq!(out, vec![], "the press that caught it is not a click");
        ui.advance(1.0);
        assert_eq!(scrolled_by(&ui, &l), caught);
    }

    #[test]
    fn a_coast_stops_at_the_end() {
        let l = scroller();
        let mut ui = Ui::new();
        ui.event(Event::down(p(50.0, 90.0), 0.0), &l);
        ui.event(Event::moved(p(50.0, 50.0), 0.01), &l);
        ui.event(Event::moved(p(50.0, 10.0), 0.02), &l);
        ui.event(Event::up(p(50.0, 10.0), 0.02), &l);
        assert!(ui.coasting());
        ui.advance(0.5);
        assert_eq!(scrolled_by(&ui, &l), 140.0);
        assert!(!ui.coasting());
    }

    #[test]
    fn the_wheel_scrolls_a_list_unless_a_control_in_it_takes_the_wheel() {
        let l = scroller();
        let mut ui = Ui::new();
        assert_eq!(ui.event(Event::scroll(p(50.0, 10.0), 0.0, -1.0, 0.0), &l), vec![]);
        assert_eq!(scrolled_by(&ui, &l), PIXELS_PER_NOTCH);
        let out = ui.event(Event::scroll(p(50.0, 10.0), 0.0, 4.0, 0.0), &l);
        assert_eq!((out, scrolled_by(&ui, &l)), (vec![], 0.0), "and not back past the start");

        ui.event(Event::scroll(p(50.0, 50.0), 0.0, -3.0, 0.0), &l);
        // Once the wheel has been still long enough to let the list go.
        let out = ui.event(Event::scroll(p(50.0, 80.0), 0.0, 1.0, 1.0), &l);
        assert_eq!(out[1], Action::SetValue { id: KNOB, normalized: 0.51 });
        assert_eq!(scrolled_by(&ui, &l), 140.0);
    }

    /// A wheel scrolling a list keeps it while it turns, so a control the
    /// list carries under the pointer is scrolled past, not turned; still
    /// for long enough, the wheel turns the control again.
    #[test]
    fn a_wheel_scrolling_a_list_keeps_it_while_it_turns() {
        let l = scroller();
        let mut ui = Ui::new();
        let knob = p(50.0, 80.0);
        // To the end, which brings the knob under `knob`.
        ui.event(Event::scroll(p(50.0, 10.0), 0.0, -3.0, 0.0), &l);
        let end = scrolled_by(&ui, &l);
        // Over the knob, but the wheel is still the list's.
        let out = ui.event(Event::scroll(knob, 0.0, 1.0, 0.1), &l);
        assert_eq!((out, scrolled_by(&ui, &l)), (vec![], end - PIXELS_PER_NOTCH));
        // Kept from each notch, not from the first.
        let out = ui.event(Event::scroll(p(50.0, 10.0), 0.0, -3.0, 0.1 + 0.9 * WHEEL_LATCH), &l);
        assert_eq!((out, scrolled_by(&ui, &l)), (vec![], end));
        // Still past the latch, the knob takes it.
        let out = ui.event(Event::scroll(knob, 0.0, 1.0, 2.0), &l);
        assert_eq!(out[1], Action::SetValue { id: KNOB, normalized: 0.51 });
        assert_eq!(scrolled_by(&ui, &l), end);
    }

    fn finger(n: u64, e: Event) -> Event {
        e.from(Pointer(n))
    }

    #[test]
    fn two_fingers_drag_two_controls_at_once() {
        let l = list(0.5);
        let mut ui = Ui::new();
        let mut out = ui.event(finger(1, Event::down(p(40.0, 40.0), 0.0)), &l);
        out.extend(ui.event(finger(2, Event::down(p(200.0, 10.0), 0.0)), &l));
        assert_eq!(out, vec![Action::Begin { id: KNOB }, Action::Begin { id: SLIDER }]);

        let out = ui.event(finger(1, Event::moved(p(40.0, 20.0), 0.1)), &l);
        assert_eq!(out, vec![Action::SetValue { id: KNOB, normalized: 0.6 }]);
        let out = ui.event(finger(2, Event::moved(p(250.0, 10.0), 0.1)), &l);
        assert_eq!(out, vec![Action::SetValue { id: SLIDER, normalized: 0.75 }]);

        assert_eq!(ui.event(finger(1, Event::up(p(40.0, 20.0), 0.2)), &l), vec![Action::End { id: KNOB }]);
        let out = ui.event(finger(2, Event::moved(p(300.0, 10.0), 0.3)), &l);
        assert_eq!(out, vec![Action::SetValue { id: SLIDER, normalized: 1.0 }], "the other finger lifting let it go");
        assert_eq!(ui.event(finger(2, Event::up(p(300.0, 10.0), 0.4)), &l), vec![Action::End { id: SLIDER }]);
        assert_eq!(ui.active(), None);
    }

    #[test]
    fn every_control_a_finger_holds_is_pressed() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(finger(2, Event::down(p(200.0, 10.0), 0.0)), &l);
        ui.event(finger(1, Event::down(p(40.0, 40.0), 0.0)), &l);
        let mut both = vec![KNOB, SLIDER];
        both.sort_unstable();
        assert_eq!(ui.pressed(), both, "in the order of their ids, not of the fingers");
        ui.event(finger(2, Event::up(p(200.0, 10.0), 0.1)), &l);
        assert_eq!(ui.pressed(), vec![KNOB]);
    }

    #[test]
    fn a_second_finger_on_a_control_another_holds_does_nothing() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(finger(1, Event::down(p(40.0, 40.0), 0.0)), &l);
        let mut out = ui.event(finger(2, Event::down(p(40.0, 40.0), 0.1)), &l);
        out.extend(ui.event(finger(2, Event::moved(p(40.0, 0.0), 0.2)), &l));
        out.extend(ui.event(finger(2, Event::up(p(40.0, 0.0), 0.3)), &l));
        assert_eq!(out, vec![]);
        let out = ui.event(finger(1, Event::moved(p(40.0, 20.0), 0.4)), &l);
        assert_eq!(out, vec![Action::SetValue { id: KNOB, normalized: 0.6 }], "the first still has it");

        // Nor a button another finger is holding down.
        let mut out = ui.event(finger(3, Event::down(p(20.0, 110.0), 0.5)), &l);
        out.extend(ui.event(finger(4, Event::down(p(20.0, 110.0), 0.5)), &l));
        out.extend(ui.event(finger(4, Event::up(p(20.0, 110.0), 0.6)), &l));
        assert_eq!(out, vec![]);
        let out = ui.event(finger(3, Event::up(p(20.0, 110.0), 0.6)), &l);
        assert_eq!(out, vec![Action::Activate { id: BUTTON }]);
    }

    #[test]
    fn a_finger_leaving_cancels_its_own_gesture_and_no_other() {
        let l = list(0.5);
        let mut ui = Ui::new();
        ui.event(finger(1, Event::down(p(40.0, 40.0), 0.0)), &l);
        ui.event(finger(2, Event::down(p(200.0, 10.0), 0.0)), &l);
        let out = ui.event(finger(2, Event::new(EventKind::PointerLeave, p(200.0, 10.0), 0.1)), &l);
        assert_eq!(out, vec![Action::Cancel { id: SLIDER }]);
        assert_eq!(ui.active(), Some(KNOB));
        let out = ui.event(finger(1, Event::moved(p(40.0, 20.0), 0.2)), &l);
        assert_eq!(out, vec![Action::SetValue { id: KNOB, normalized: 0.6 }]);
    }

    #[test]
    fn one_finger_scrolls_a_list_while_another_drags_in_it() {
        let l = scroller();
        let mut ui = Ui::new();
        // As far as it goes, 140: the knob is from 60 to 100.
        ui.event(Event::scroll(p(50.0, 50.0), 0.0, -3.0, 0.0), &l);
        assert_eq!(scrolled_by(&ui, &l), 140.0);
        let out = ui.event(finger(1, Event::down(p(50.0, 80.0), 1.0)), &l);
        assert_eq!(out, vec![Action::Begin { id: KNOB }]);
        ui.event(finger(2, Event::down(p(50.0, 30.0), 1.0)), &l);
        ui.event(finger(2, Event::moved(p(50.0, 50.0), 1.1)), &l);
        assert_eq!(scrolled_by(&ui, &l), 128.0, "back twenty, less the slop");
        let out = ui.event(finger(1, Event::moved(p(50.0, 60.0), 1.2)), &l);
        assert_eq!(out, vec![Action::SetValue { id: KNOB, normalized: 0.6 }], "measured from the press, scrolled or not");
    }


    #[test]
    fn a_travel_of_its_own_length_less_a_thumb_is_that_many_pixels() {
        use crate::semantics::Extent;
        let l = one(
            Semantics::new(Role::Slider)
                .value(0.0, "")
                .actions(Actions::ADJUSTABLE)
                .control(Control { travel: Travel::Horizontal(Extent::OwnLess(40.0)), wheel: 0.0, stroke: false }),
        );
        let mut ui = Ui::new();
        // The control is 200 wide, so 160 is the whole range and 80 half.
        let out = drag(&mut ui, &l, p(100.0, 10.0), p(180.0, 10.0));
        assert_eq!(value_of(&out), Some(0.5));
    }

    const NAME: Id = Id::new("name");
    const GAIN: Id = Id::new("gain");

    /// Ten pixels a character, from a field's left edge.
    fn field(text: &str, live: bool) -> crate::semantics::TextField {
        use crate::semantics::Stop;
        let stops: Vec<Stop> = (0..=text.len()).map(|i| Stop { at: i as u32, x: i as f32 * 10.0 }).collect();
        crate::semantics::TextField { text: Str::from(text.to_string()), stops: stops.into(), live }
    }

    /// A field that writes as it goes, at y 0, one that writes when let go,
    /// at y 50, and the button at y 100.
    fn fields(name: &str, gain: &str) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            for (id, y, f) in [(NAME, 0.0, field(name, true)), (GAIN, 50.0, field(gain, false))] {
                b.leaf(
                    Node::new(Style::stack().at(0.0, y).size(200.0, 30.0))
                        .id(id)
                        .semantics(Semantics::new(Role::TextField).field(f)),
                );
            }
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

    fn click(ui: &mut Ui, l: &DisplayList, at: DevicePoint, t: f64) -> Vec<Action> {
        let mut out = ui.event(Event::down(at, t), l);
        out.extend(ui.event(Event::up(at, t + 0.05), l));
        out
    }

    fn set(id: Id, text: &str) -> Action {
        Action::SetText { id, text: Str::from(text.to_string()) }
    }

    fn key(k: KeyName) -> KeyPress {
        KeyPress::new(k)
    }

    fn ctrl(c: char) -> KeyPress {
        KeyPress::new(KeyName::Char(c)).with_mods(Modifiers { ctrl: true, ..Default::default() })
    }

    #[test]
    fn a_click_focuses_a_field_with_the_caret_where_it_landed() {
        let l = fields("hello", "");
        let mut ui = Ui::new();
        assert_eq!(click(&mut ui, &l, p(24.0, 10.0), 0.0), vec![]);
        let (id, e) = ui.focused().unwrap();
        assert_eq!((id, e.caret()), (NAME, 2), "between the l and the e, nearest 24");
        assert_eq!(ui.text("XY"), vec![set(NAME, "heXYllo")], "a field that writes as it goes");
    }

    #[test]
    fn a_field_that_writes_when_let_go_writes_on_enter_or_a_click_elsewhere() {
        let l = fields("", "6");
        let mut ui = Ui::new();
        click(&mut ui, &l, p(150.0, 60.0), 0.0);
        assert_eq!(ui.text("5"), vec![]);
        assert_eq!(ui.key(key(KeyName::Backspace), &l, &mut LocalClipboard::default()), vec![]);
        ui.text("-3");
        assert_eq!(ui.key(key(KeyName::Enter), &l, &mut LocalClipboard::default()), vec![set(GAIN, "6-3")]);
        assert!(ui.focused().is_none());

        click(&mut ui, &l, p(150.0, 60.0), 1.0);
        ui.text("0");
        let out = click(&mut ui, &l, p(20.0, 110.0), 2.0);
        assert_eq!(out, vec![set(GAIN, "60"), Action::Activate { id: BUTTON }], "written, and the button clicked");
    }

    #[test]
    fn a_field_turned_off_is_not_focused_or_tabbed_to_and_lets_the_keyboard_go() {
        let l = fields("abc", "7");
        let mut ui = Ui::new();
        let gain_off = off(&l, GAIN);
        assert_eq!(click(&mut ui, &gain_off, p(150.0, 60.0), 0.0), vec![]);
        assert!(ui.focused().is_none(), "a click does not focus it");

        click(&mut ui, &gain_off, p(150.0, 10.0), 1.0);
        assert_eq!(ui.focused().unwrap().0, NAME);
        ui.key(key(KeyName::Tab), &gain_off, &mut LocalClipboard::default());
        assert_eq!(ui.focused().unwrap().0, NAME, "Tab passes over it, round to where it was");

        // Turned off while it has the keyboard, it is let go of, and what
        // was typed into it and not yet written is not: it takes nothing.
        ui.text("d");
        let name_off = off(&l, NAME);
        assert_eq!(ui.key(key(KeyName::Char('e')), &name_off, &mut LocalClipboard::default()), vec![]);
        assert!(ui.focused().is_none());
        click(&mut ui, &l, p(150.0, 60.0), 2.0);
        assert_eq!(ui.focused().unwrap().0, GAIN);
        ui.text("8");
        let out = ui.event(Event::moved(p(150.0, 60.0), 3.0), &off(&l, GAIN));
        assert!(ui.focused().is_none(), "an event lets it go too");
        assert_eq!(out, vec![], "the 8 is not written");
    }

    #[test]
    fn escape_puts_back_what_the_field_held() {
        let l = fields("abc", "7");
        let mut ui = Ui::new();
        click(&mut ui, &l, p(150.0, 10.0), 0.0);
        ui.text("d");
        let out = ui.key(key(KeyName::Escape), &l, &mut LocalClipboard::default());
        assert_eq!(out, vec![set(NAME, "abc")], "a field that wrote as it went is written back");
        click(&mut ui, &l, p(150.0, 60.0), 1.0);
        ui.text("8");
        assert_eq!(ui.key(key(KeyName::Escape), &l, &mut LocalClipboard::default()), vec![], "one that did not, is not");
    }

    const CODE: Id = Id::new("code");

    /// A control that takes the keys itself, at (0, 200), beside the
    /// fields and the button.
    fn coded() -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::new(Style::stack().at(0.0, 0.0).size(200.0, 30.0))
                    .id(NAME)
                    .semantics(Semantics::new(Role::TextField).field(field("", true))),
            );
            b.leaf(
                Node::new(Style::stack().at(0.0, 100.0).size(60.0, 24.0))
                    .id(BUTTON)
                    .semantics(Semantics::new(Role::Button).actions(Actions::ACTIVATE)),
            );
            b.leaf(
                Node::new(Style::stack().at(0.0, 200.0).size(300.0, 100.0))
                    .id(CODE)
                    .semantics(Semantics::new(Role::TextField).actions(Actions::KEYS)),
            );
        });
        let mut m = FixedMetrics::default();
        let layout = crate::layout::solve(tree, Size::new(400.0, 400.0), &mut m);
        display::flatten(tree, &layout)
    }

    fn caret(x: f32, y: f32, extend: bool, clicks: u32) -> Action {
        Action::Caret { id: CODE, at: Point::new(x, y), extend, clicks }
    }

    #[test]
    fn a_control_that_takes_the_keys_has_every_key_and_every_press() {
        let l = coded();
        let mut ui = Ui::new();
        let clip = &mut LocalClipboard::default();
        assert_eq!(ui.event(Event::down(p(10.0, 220.0), 0.0), &l), vec![caret(10.0, 20.0, false, 1)]);
        assert_eq!(ui.keyed(), Some(CODE));
        assert_eq!(ui.event(Event::moved(p(40.0, 250.0), 0.1), &l), vec![caret(40.0, 50.0, true, 1)]);
        assert_eq!(ui.event(Event::up(p(40.0, 250.0), 0.2), &l), vec![]);

        // Every key, Tab and Escape and shortcuts included, and what is typed
        // as it was typed.
        for k in [key(KeyName::Tab), key(KeyName::Escape), ctrl('v'), key(KeyName::Enter)] {
            assert_eq!(ui.key(k, &l, clip), vec![Action::Key { id: CODE, press: k }]);
        }
        assert_eq!(ui.text("a\nb"), vec![Action::Type { id: CODE, text: Str::from("a\nb") }]);

        // A double click says so at its release.
        click(&mut ui, &l, p(5.0, 205.0), 1.0);
        let out = click(&mut ui, &l, p(5.0, 205.0), 1.1);
        assert_eq!(out, vec![caret(5.0, 5.0, false, 1), caret(5.0, 5.0, false, 2)]);

        // A click on a field gives it the keys instead.
        click(&mut ui, &l, p(10.0, 10.0), 2.0);
        assert_eq!((ui.keyed(), ui.focused().map(|f| f.0)), (None, Some(NAME)));
        click(&mut ui, &l, p(10.0, 220.0), 3.0);
        assert_eq!((ui.keyed(), ui.focused().map(|f| f.0)), (Some(CODE), None));

        // A press on a button lets them go, and clicks it.
        assert_eq!(click(&mut ui, &l, p(10.0, 110.0), 4.0), vec![Action::Activate { id: BUTTON }]);
        assert_eq!(ui.keyed(), None);
        assert_eq!(ui.key(key(KeyName::Tab), &l, clip), vec![]);
        assert_eq!(ui.text("x"), vec![]);

        // Let go of from outside, as a press on another scene does: the
        // keys, and a field, which this one, being live, has already
        // written.
        click(&mut ui, &l, p(10.0, 220.0), 5.0);
        assert_eq!(ui.let_go_of_keyboard(), vec![]);
        assert_eq!(ui.keyed(), None);
        click(&mut ui, &l, p(10.0, 10.0), 6.0);
        assert_eq!(ui.text("z"), vec![set(NAME, "z")]);
        assert_eq!(ui.let_go_of_keyboard(), vec![]);
        assert_eq!(ui.focused().map(|f| f.0), None);
    }

    #[test]
    fn a_control_that_takes_the_keys_is_scrolled_sideways_itself() {
        let l = coded();
        let mut ui = Ui::new();
        let shift = Modifiers { shift: true, ..Modifiers::default() };
        let sideways = |notches| Action::Sideways { id: CODE, notches };
        assert_eq!(ui.event(Event::scroll(p(10.0, 220.0), -1.5, 0.0, 0.0), &l), vec![sideways(-1.5)]);
        assert_eq!(ui.event(Event::scroll(p(10.0, 220.0), 0.0, 1.0, 1.0).with_mods(shift), &l), vec![sideways(1.0)], "Shift turns a wheel");
        assert_eq!(ui.event(Event::scroll(p(10.0, 220.0), 0.0, 1.0, 2.0), &l), vec![], "it takes no wheel up and down");
        assert_eq!(ui.event(Event::scroll(p(10.0, 110.0), -1.0, 0.0, 3.0), &l), vec![], "a button is not scrolled");
    }

    #[test]
    fn a_drag_selects_and_more_clicks_select_more() {
        let l = fields("one two", "");
        let mut ui = Ui::new();
        ui.event(Event::down(p(1.0, 10.0), 0.0), &l);
        ui.event(Event::moved(p(29.0, 10.0), 0.1), &l);
        ui.event(Event::up(p(29.0, 10.0), 0.2), &l);
        assert_eq!(ui.focused().unwrap().1.selected(), "one");

        click(&mut ui, &l, p(51.0, 10.0), 1.0);
        click(&mut ui, &l, p(51.0, 10.0), 1.1);
        assert_eq!(ui.focused().unwrap().1.selected(), "two", "a double click, a word");
        click(&mut ui, &l, p(51.0, 10.0), 1.2);
        assert_eq!(ui.focused().unwrap().1.selected(), "one two", "a triple, the field");
    }

    #[test]
    fn cut_copy_and_paste_go_through_the_hosts_clipboard() {
        let l = fields("one two", "");
        let mut ui = Ui::new();
        let mut clip = LocalClipboard::default();
        click(&mut ui, &l, p(1.0, 10.0), 0.0);
        ui.key(key(KeyName::Right).with_mods(Modifiers { shift: true, ctrl: true, ..Default::default() }), &l, &mut clip);
        ui.key(ctrl('c'), &l, &mut clip);
        assert_eq!(clip.get().as_deref(), Some("one"));
        ui.key(key(KeyName::End), &l, &mut clip);
        assert_eq!(ui.key(ctrl('v'), &l, &mut clip), vec![set(NAME, "one twoone")]);
        ui.key(ctrl('a'), &l, &mut clip);
        assert_eq!(ui.key(ctrl('x'), &l, &mut clip), vec![set(NAME, "")]);
        assert_eq!(ui.key(ctrl('v'), &l, &mut clip), vec![set(NAME, "one twoone")], "pasted back");
        assert_eq!(ui.key(ctrl('z'), &l, &mut clip), vec![set(NAME, "")], "and undone");
        ui.key(ctrl('a'), &l, &mut clip);
        clip.set("a\nb");
        assert_eq!(ui.key(ctrl('v'), &l, &mut clip), vec![set(NAME, "ab")], "on one line");
    }

    #[test]
    fn tab_moves_to_the_next_field_with_its_text_selected() {
        let l = fields("abc", "12");
        let mut ui = Ui::new();
        click(&mut ui, &l, p(1.0, 10.0), 0.0);
        ui.text("x");
        assert_eq!(ui.key(key(KeyName::Tab), &l, &mut LocalClipboard::default()), vec![]);
        let (id, e) = ui.focused().unwrap();
        assert_eq!((id, e.selected()), (GAIN, "12"));
        ui.key(key(KeyName::Tab).with_mods(Modifiers { shift: true, ..Default::default() }), &l, &mut LocalClipboard::default());
        assert_eq!(ui.focused().unwrap().0, NAME, "and back, round the end");
    }

    #[test]
    fn keys_and_text_with_no_field_focused_do_nothing() {
        let l = fields("abc", "");
        let mut ui = Ui::new();
        assert_eq!(ui.text("x"), vec![]);
        assert_eq!(ui.key(key(KeyName::Backspace), &l, &mut LocalClipboard::default()), vec![]);
        let before = ui.edits();
        click(&mut ui, &l, p(20.0, 110.0), 0.0);
        assert_eq!(ui.edits(), before);
    }
}
