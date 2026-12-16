//! The compressor front panel, for the frame-time bench and the tests that need
//! a real device to drive.
//!
//! It is a document, `crates/fairlightui-lang/examples/compressor.fui`, built
//! from the controls in `uilib/`. It was Rust until the document could say all
//! of it; what is left here is where to find it and what size it is. The
//! viewer opens it with
//! `fairlightui-view crates/fairlightui-lang/examples/compressor.fui`.
//!
//! The document is found where the source tree has it, so this is a viewer for
//! working on the toolkit rather than something to install.

use std::path::PathBuf;

use fairlightui_core::text::TextMeasure;
use fairlightui_lang::Document;

use crate::document::DocumentApp;

/// The scene's width and height, as the document's `scene` block declares
/// them.
pub const WIDTH: f32 = 840.0;
pub const HEIGHT: f32 = 340.0;

/// Where the document is.
pub fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../fairlightui-lang/examples/compressor.fui"))
}

/// The compressor as the viewer hosts a document: reloaded when it is saved.
pub fn app() -> DocumentApp {
    DocumentApp::open(path()).unwrap_or_else(|e| panic!("{e}"))
}

/// The document, refusing anything it would otherwise repair, since a scene a
/// test or a measurement reads should be the one the file says.
pub fn document() -> Document {
    Document::open_strict(path()).unwrap_or_else(|e| panic!("{e}"))
}

/// A frame of the compressor at time `t`, measured with `metrics`, which must
/// be the font that renders it.
pub fn scene_with(doc: &Document, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
    doc.scene(t, metrics).unwrap_or_else(|e| panic!("{e}"))
}

/// A frame of the compressor at time `t`, measured with the bundled font.
///
/// No fallback: the font is compiled in, so this lays out the same way on
/// every machine and there is no branch where it does not.
pub fn scene(t: f64) -> fairlightui_core::scene::Scene {
    scene_with(&document(), t, &mut fairlightui_text::bundled::shaper())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_size_is_the_one_the_document_declares() {
        let s = scene(0.0);
        assert_eq!((s.display.viewport.w, s.display.viewport.h), (WIDTH, HEIGHT));
    }

    #[test]
    fn it_draws_without_a_complaint() {
        let doc = document();
        scene_with(&doc, 0.0, &mut fairlightui_text::bundled::shaper());
        assert!(doc.take_warnings().is_empty());
    }
}
