//! Declared meaning: role, value and available actions.
//!
//! The second metadata plane. Nothing in the MVP reads it, and it is here
//! anyway: adding a field now is cheap, and retrofitting one through every
//! widget later is not. Consumers are accessibility, the UX-audit harness, and
//! host automation, all of which otherwise have to reconstruct intent from a
//! tree of anonymous rectangles.

use std::sync::Arc;

use crate::text::Str;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// What a node is, for consumers that need meaning rather than pixels.
///
/// Purely descriptive. Nothing routes input by role: what a node accepts is
/// [`Actions`] and how it is driven is [`Control`], both declared. This enum is
/// meant to stay small and closed so it can map onto a screen reader's
/// vocabulary, which it cannot do if a new control shape means a new variant.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Role {
    /// Decorative or structural; carries no meaning on its own.
    #[default]
    None,
    Group,
    Label,
    Button,
    /// A continuous rotary control.
    Knob,
    Slider,
    /// A read-only level display.
    Meter,
    Checkbox,
    TextField,
    ScrollArea,
    List,
    ListItem,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// The actions a node accepts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Actions(u16);

impl Actions {
    pub const NONE: Actions = Actions(0);
    pub const ACTIVATE: Actions = Actions(1 << 0);
    pub const SET_VALUE: Actions = Actions(1 << 1);
    pub const INCREMENT: Actions = Actions(1 << 2);
    pub const DECREMENT: Actions = Actions(1 << 3);
    pub const SCROLL: Actions = Actions(1 << 4);
    pub const FOCUS: Actions = Actions(1 << 5);
    /// Takes the keyboard and is typed into; see [`TextField`].
    pub const EDIT_TEXT: Actions = Actions(1 << 6);
    /// Takes the keyboard and does with it what it likes: a press gives it
    /// the keyboard, and it is sent every key, what each types, and where
    /// a press or a drag on it lands, as [`Action::Key`], [`Action::Type`]
    /// and [`Action::Caret`], and a scroll sideways over it, as
    /// [`Action::Sideways`]. A code editor, which keeps its text and its
    /// selections itself.
    ///
    /// [`Action::Sideways`]: crate::ui::Action::Sideways
    /// [`Action::Key`]: crate::ui::Action::Key
    /// [`Action::Type`]: crate::ui::Action::Type
    /// [`Action::Caret`]: crate::ui::Action::Caret
    pub const KEYS: Actions = Actions(1 << 7);

    /// The common case for a draggable continuous control.
    pub const ADJUSTABLE: Actions =
        Actions(Self::SET_VALUE.0 | Self::INCREMENT.0 | Self::DECREMENT.0 | Self::FOCUS.0);

    pub const fn contains(self, other: Actions) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn union(self, other: Actions) -> Actions {
        Actions(self.0 | other.0)
    }
}

impl core::ops::BitOr for Actions {
    type Output = Actions;

    fn bitor(self, rhs: Actions) -> Actions {
        self.union(rhs)
    }
}

/// Pixels of travel for a knob's full range.
///
/// The audio convention: a fixed distance rather than the control's own size,
/// because a knob's rect is small and its range is not.
pub const KNOB_TRAVEL: f32 = 200.0;

/// Value change for one wheel notch.
pub const WHEEL_STEP: f32 = 0.01;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How far the pointer must travel to sweep a control's whole range.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Travel {
    /// Not draggable. A button, or a read-only display.
    #[default]
    None,
    /// Value rises as the pointer moves up, over this distance.
    Vertical(Extent),
    /// Value rises as the pointer moves right, over this distance.
    Horizontal(Extent),
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A distance a control can name before it knows how big it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Extent {
    /// A fixed distance in logical pixels.
    Px(f32),
    /// The control's own rectangle along the travel axis, which is what a
    /// slider wants: the thumb follows the pointer across the track. Only the
    /// layout knows that length, so this is the way to ask for it.
    Own,
    /// The control's own length less this many pixels: what a thumb's
    /// centre travels when the control is the whole track, so the thumb
    /// can be grabbed wherever it is drawn and still follows the pointer.
    OwnLess(f32),
}

impl Extent {
    /// Resolve against the control's own length along the travel axis.
    pub fn px(self, own: f32) -> f32 {
        match self {
            Extent::Px(v) => v,
            Extent::Own => own,
            // A control shorter than what it takes off has no travel left;
            // a pixel keeps a drag from dividing by nothing.
            Extent::OwnLess(v) => (own - v).max(1.0),
        }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a control is driven.
///
/// Declared by the widget, never inferred. The router used to switch on
/// [`Role`] to decide sensitivity, which made the role enum do two jobs at
/// once: describe a node for accessibility *and* index a table of behaviour. A
/// control that dragged differently had nowhere to say so, and one that wanted
/// a novel feel had to pick the role whose feel it wanted rather than the role
/// it was.
///
/// This is the same argument [`Semantics`] rests on. A consumer should not have
/// to reconstruct intent; the component declares it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Control {
    pub travel: Travel,
    /// Value change for one wheel notch, or zero for no wheel response.
    pub wheel: f32,
    /// Whether a press acts at once and a drag carries on to its neighbours.
    ///
    /// For a button that is one of many in a grid -- a cell to paint, a step
    /// in a sequencer -- where a run is entered with one stroke rather than a
    /// click apiece. See [`Action::StrokeOver`](crate::ui::Action::StrokeOver).
    pub stroke: bool,
}

impl Control {
    /// Not driveable by the pointer.
    pub const NONE: Control = Control { travel: Travel::None, wheel: 0.0, stroke: false };

    /// A rotary control: a fixed vertical travel regardless of its size.
    pub const KNOB: Control = Control {
        travel: Travel::Vertical(Extent::Px(KNOB_TRAVEL)),
        wheel: WHEEL_STEP,
        stroke: false,
    };

    /// A horizontal track whose thumb follows the pointer.
    ///
    /// A vertical one is `Travel::Vertical(Extent::Own)`; there is no constant
    /// for it because nothing here is one yet.
    pub const SLIDER: Control =
        Control { travel: Travel::Horizontal(Extent::Own), wheel: WHEEL_STEP, stroke: false };

    /// A button that is painted with a stroke rather than clicked.
    pub const STROKE: Control = Control { travel: Travel::None, wheel: 0.0, stroke: true };
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A node's current value, for controls that have one.
#[derive(Clone, PartialEq, Debug)]
pub struct Value {
    /// Position within the control's range, 0 to 1.
    pub normalized: f32,
    /// How the value should be spoken or shown, for example `"-6.0 dB"`.
    pub display: Str,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// The meaning of a node, as declared by the widget that built it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Semantics {
    pub role: Role,
    pub label: Option<Str>,
    pub value: Option<Value>,
    pub actions: Actions,
    /// How a gesture drives this node. See [`Control`].
    pub control: Control,
    /// What a text field holds, for one that is typed into.
    pub field: Option<TextField>,
    /// What the pointer looks like over it, and while it is held.
    pub cursor: Cursor,
    /// Turned off: it keeps its role and its actions, which say what it
    /// would do, but takes no pointer and no keyboard. How it looks is its
    /// builder's to say.
    pub disabled: bool,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// What the pointer looks like: the shapes every window system has.
///
/// A promise about what a press will do, so a control says it rather than
/// the host guessing from its role: a panel's edge is no different from a
/// slider to the router, and only the cursor says it resizes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cursor {
    /// The arrow.
    #[default]
    Arrow,
    /// The hand: a press activates something.
    Pointer,
    /// The I-beam: text to type into or select.
    Text,
    /// Left and right: dragging resizes across.
    ResizeX,
    /// Up and down: dragging resizes along.
    ResizeY,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A field that is typed into: what it holds, and where its characters are
/// drawn.
///
/// The positions are what lets a click put the caret between two
/// characters without the router shaping anything: whoever built the field
/// measured them, as it measured the text to draw it.
#[derive(Clone, PartialEq, Debug)]
pub struct TextField {
    pub text: Str,
    /// Every place a caret can go, in order: a byte offset on a grapheme
    /// boundary, and its x from the node's left edge, as drawn.
    pub stops: Arc<[Stop]>,
    /// Whether every change is written as it is made, or only when the
    /// field is let go of with Enter or by focusing something else.
    pub live: bool,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A place a caret can go; see [`TextField::stops`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stop {
    pub at: u32,
    pub x: f32,
}

impl TextField {
    /// The place nearest `x`, measured from the node's left edge.
    pub fn nearest(&self, x: f32) -> usize {
        self.stops
            .iter()
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
            .map_or(self.text.len(), |s| s.at as usize)
    }
}

impl Semantics {
    pub const NONE: Semantics = Semantics {
        role: Role::None,
        label: None,
        value: None,
        actions: Actions::NONE,
        control: Control::NONE,
        field: None,
        cursor: Cursor::Arrow,
        disabled: false,
    };

    pub fn new(role: Role) -> Self {
        Semantics { role, ..Default::default() }
    }

    pub fn label(mut self, label: impl Into<Str>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn value(mut self, normalized: f32, display: impl Into<Str>) -> Self {
        self.value = Some(Value { normalized, display: display.into() });
        self
    }

    pub fn actions(mut self, actions: Actions) -> Self {
        self.actions = actions;
        self
    }

    pub fn control(mut self, control: Control) -> Self {
        self.control = control;
        self
    }

    /// A field typed into, which takes the keyboard.
    pub fn field(mut self, field: TextField) -> Self {
        self.field = Some(field);
        self.actions = self.actions | Actions::EDIT_TEXT;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Whether this node wants pointer input, which is what hit-testing asks.
    pub fn accepts_pointer(&self) -> bool {
        !self.actions.is_empty() && !self.disabled
    }

    /// Whether this node is a field that can take the keyboard.
    pub fn takes_keyboard(&self) -> bool {
        self.field.is_some() && !self.disabled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_sets_compose() {
        let a = Actions::ACTIVATE | Actions::FOCUS;
        assert!(a.contains(Actions::ACTIVATE));
        assert!(a.contains(Actions::FOCUS));
        assert!(!a.contains(Actions::SET_VALUE));
    }

    #[test]
    fn adjustable_covers_the_knob_case() {
        assert!(Actions::ADJUSTABLE.contains(Actions::SET_VALUE));
        assert!(Actions::ADJUSTABLE.contains(Actions::INCREMENT));
        assert!(!Actions::ADJUSTABLE.contains(Actions::ACTIVATE));
    }

    #[test]
    fn decorative_nodes_do_not_take_input() {
        assert!(!Semantics::default().accepts_pointer());
        assert!(Semantics::new(Role::Button).actions(Actions::ACTIVATE).accepts_pointer());
        assert!(!Semantics::new(Role::Button).actions(Actions::ACTIVATE).disabled(true).accepts_pointer());
    }

    #[test]
    fn a_node_is_undriveable_until_it_says_otherwise() {
        // The default has to be inert. When the router inferred travel from the
        // role, anything adjustable fell through to a knob's feel whether or not
        // it was a knob; silence now means silence.
        assert_eq!(Semantics::default().control, Control::NONE);
        assert_eq!(Control::default().travel, Travel::None);
    }

    #[test]
    fn a_slider_sizes_its_travel_from_itself_and_a_knob_does_not() {
        // The distinction the role enum used to carry.
        assert_eq!(Control::SLIDER.travel, Travel::Horizontal(Extent::Own));
        assert_eq!(Control::KNOB.travel, Travel::Vertical(Extent::Px(KNOB_TRAVEL)));
    }
}
