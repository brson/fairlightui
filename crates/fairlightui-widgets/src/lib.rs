//! Audio-oriented widgets for fairlightui.
//!
//! Each widget is a function that appends nodes to a [`Builder`]. There is no
//! widget object, no retained state and no reactive property: the tree is
//! rebuilt from application state every frame, and per-widget interaction
//! state such as a drag anchor lives in the application rather than the tree.

pub mod theme;
pub mod widgets;

pub use theme::Materials;
pub use widgets::*;

use fairlightui_core::prelude::*;

/// Convenience alias for the builder callback shape widgets use.
pub type Build<'a> = &'a mut Builder;
