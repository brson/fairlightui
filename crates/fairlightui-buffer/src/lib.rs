//! Text for fairlightui's code editor.
//!
//! A [`Rope`] is text as a [`fairlightui_sumtree::SumTree`] of small
//! chunks, each summed as a [`TextSummary`]: so an edit anywhere, and the
//! turning of a position in any unit (bytes, chars, UTF-16 code units, a
//! line and column) into any other, are O(log n), and a clone is an O(1)
//! snapshot another thread can read while this one edits.
//!
//! A [`Buffer`] is a rope that keeps its history, on the same tree: an
//! [`Anchor`] is a place in the text that stays beside the char it was
//! made beside whatever is edited around it, and undo and redo take back
//! and put back whole transactions of edits.
//!
//! See `botdocs/plan-code-editor.md` for where this is going: selections
//! and the display map.

mod buffer;
mod rope;
mod summary;

pub use buffer::{Anchor, Buffer, Snapshot, TransactionId};
pub use fairlightui_sumtree::Bias;
pub use rope::{Chunks, ReversedChunks, Rope};
pub use summary::{Bytes, Chars, Point, TextSummary, Utf16};
