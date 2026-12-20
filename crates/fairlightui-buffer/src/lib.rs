//! Text for fairlightui's code editor.
//!
//! A [`Rope`] is text as a [`fairlightui_sumtree::SumTree`] of small
//! chunks, each summed as a [`TextSummary`]: so an edit anywhere, and the
//! turning of a position in any unit (bytes, chars, UTF-16 code units, a
//! line and column) into any other, are O(log n), and a clone is an O(1)
//! snapshot another thread can read while this one edits.
//!
//! See `botdocs/plan-code-editor.md` for where this is going: anchors, undo
//! as transactions, and the display map, on the same tree.

mod rope;
mod summary;

pub use rope::{Chunks, Rope};
pub use summary::{Bytes, Chars, Point, TextSummary, Utf16};
