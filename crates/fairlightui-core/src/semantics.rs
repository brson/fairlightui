//! Declared meaning: role, value and available actions.
//!
//! The second metadata plane. Nothing in the MVP reads it, and it is here
//! anyway: adding a field now is cheap, and retrofitting one through every
//! widget later is not. Consumers are accessibility, the UX-audit harness, and
//! host automation, all of which otherwise have to reconstruct intent from a
//! tree of anonymous rectangles.

use crate::text::Str;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// What a node is, for consumers that need meaning rather than pixels.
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
}

impl Semantics {
    pub const NONE: Semantics =
        Semantics { role: Role::None, label: None, value: None, actions: Actions::NONE };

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

    /// Whether this node wants pointer input, which is what hit-testing asks.
    pub fn accepts_pointer(&self) -> bool {
        !self.actions.is_empty()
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
    }
}
