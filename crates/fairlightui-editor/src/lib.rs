//! fairlightui's code editor.
//!
//! A [`Viewport`] is where a view of a [`fairlightui_buffer::Buffer`] is
//! scrolled to, as an anchor and not a number of pixels; a [`View`] draws
//! the lines in it, with a gutter of line numbers and a scrollbar, as a
//! handful of nodes however long the text.
//!
//! See `botdocs/plan-code-editor.md` for where this is going: editing,
//! colouring, and the display map.

mod colour;
mod diff;
mod editor;
pub mod keymap;
mod search;
mod view;
mod viewport;

pub use colour::{Colourer, Colouring, Colours};
pub use diff::{changed, changes};
pub use editor::{Command, Editor, Motion, Span};
pub use search::Query;
pub use view::{Look, View};
pub use viewport::Viewport;
