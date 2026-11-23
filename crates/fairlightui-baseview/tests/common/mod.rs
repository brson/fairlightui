//! The scene both the example and the tests draw.
//!
//! Shared by `#[path]` from the example rather than living in the library,
//! because a window host has no business depending on a document or the
//! controls in it: this is a *use* of fairlightui-baseview, and uses belong
//! outside it.

use std::cell::RefCell;

use fairlightui_core::text::TextMeasure;
use fairlightui_lang::{Document, Value};

/// The size the scene is laid out at, as `meter.fui` declares it.
pub const WIDTH: f32 = 240.0;
pub const HEIGHT: f32 = 320.0;

thread_local! {
    /// Opened once per thread rather than once a frame: it is read from disk.
    static METER: RefCell<Document> = RefCell::new(
        Document::open(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/meter.fui"))
            .unwrap_or_else(|e| panic!("{e}")),
    );
}

/// A stereo loudness meter, `examples/meter.fui`, with its bars at `level`.
pub fn meter_scene(level: f32, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
    METER.with_borrow_mut(|doc| {
        doc.model.set("level", Value::num(level));
        doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}"))
    })
}
