//! Test harnesses for fairlightui.
//!
//! The primary harness is a text snapshot of the display list. It needs no
//! GPU, no window, no platform impl and no installed font, it runs in
//! microseconds, and when it fails it names the element and the pixel delta
//! instead of showing a changed PNG.

pub mod audit;
pub mod snapshot;

pub use audit::{Audit, Finding};
pub use snapshot::assert_snapshot_in;
