//! The browser's selection, outlined over the viewed scene.
//!
//! `mark.fui` is drawn in the viewed scene's own units and placed with the
//! canvas's fit, so it pans and zooms with the scene in the frame the scene
//! does. It is told the selected element's box and how many of the scene's
//! units make a logical pixel, so its outline keeps its width on screen.

use std::sync::Arc;

use fairlightui_core::geom::Rect;
use fairlightui_core::scene::Scene;
use fairlightui_core::text::TextMeasure;
use fairlightui_host::document::DocumentView;
use fairlightui_lang::{Document, Hosted, Value};

use crate::panel;

/// The outline: its document, and what it is told.
pub struct Mark {
    view: DocumentView,
    /// The selected element's box, in the viewed scene's units.
    pub rect: Option<Rect>,
    /// The viewed scene's units per logical pixel where it is drawn.
    pub px: f32,
}

impl Mark {
    /// The outline, with nothing selected.
    pub fn open() -> Result<Mark, String> {
        let hosted = Hosted::new(Document::open_in(panel::files()?, panel::path("mark.fui"))?);
        Ok(Mark { view: DocumentView::new(hosted), rect: None, px: 1.0 })
    }

    /// The outline, or nothing drawn when nothing is selected: the scene
    /// last built, unless what it shows has changed since.
    pub fn scene(&mut self, metrics: &mut dyn TextMeasure) -> Arc<Scene> {
        let m = &mut self.view.hosted_mut().doc.model;
        m.set("on", Value::Bool(self.rect.is_some()));
        if let Some(rect) = self.rect {
            m.set("x", Value::num(rect.x));
            m.set("y", Value::num(rect.y));
            m.set("w", Value::num(rect.w));
            m.set("h", Value::num(rect.h));
        }
        m.set("px", Value::num(self.px));
        self.view.scene(0.0, metrics)
    }

    /// The document drawn, which reloads itself when saved, says what it
    /// has to, and keeps its last scene.
    pub fn view(&mut self) -> &mut DocumentView {
        &mut self.view
    }
}
