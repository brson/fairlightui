//! The browser's selection, outlined over the viewed scene.
//!
//! `mark.fui` is drawn in the viewed scene's own units and placed with the
//! canvas's fit, so it pans and zooms with the scene in the frame the scene
//! does. It is told the selected element's box and how many of the scene's
//! units make a logical pixel, so its outline keeps its width on screen.

use fairlightui_core::display::DisplayList;
use fairlightui_core::geom::Rect;
use fairlightui_core::scene::Scene;
use fairlightui_core::text::TextMeasure;
use fairlightui_lang::{Scheme, Value};

use crate::panel::{self, PanelDoc, Refresh};

pub struct Mark {
    panel: PanelDoc,
    /// The selected element's box, in the viewed scene's units.
    pub rect: Option<Rect>,
    /// The viewed scene's units per logical pixel where it is drawn.
    pub px: f32,
}

impl Mark {
    pub fn open() -> Result<Mark, String> {
        Ok(Mark { panel: PanelDoc::open("mark", panel::path("mark.fui"))?, rect: None, px: 1.0 })
    }

    /// The outline, or nothing drawn when nothing is selected.
    pub fn scene(&mut self, metrics: &mut dyn TextMeasure) -> Scene {
        let doc = &mut self.panel.doc;
        let Some(rect) = self.rect else {
            return Scene::new(DisplayList::default(), doc.materials().clone(), *doc.lighting());
        };
        let m = &mut doc.model;
        m.set("on", Value::Bool(true));
        m.set("x", Value::num(rect.x));
        m.set("y", Value::num(rect.y));
        m.set("w", Value::num(rect.w));
        m.set("h", Value::num(rect.h));
        m.set("px", Value::num(self.px));
        doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Reload the document if it has been saved since; see
    /// [`PanelDoc::refresh`].
    pub fn refresh(&mut self) -> Option<String> {
        match self.panel.refresh() {
            Refresh::Unchanged => None,
            Refresh::Refused(said) | Refresh::Reloaded(said) => Some(said),
        }
    }

    pub fn saved(&self) -> bool {
        self.panel.saved()
    }

    /// Draw in `scheme`, as the scene beneath it is.
    pub fn scheme(&mut self, scheme: Scheme) -> Result<(), String> {
        self.panel.scheme(scheme)
    }
}
