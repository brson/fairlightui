//! What a renderer draws: one frame's display list, the materials it indexes,
//! and the rig lighting it.
//!
//! Every producer of a frame makes one -- an app, a document, a scene file --
//! and every host draws one. It is the whole of what passes between them.
//!
//! # What is deliberately not in here
//!
//! No display capability and no output transform. Those are properties of the
//! machine showing the scene, not of the scene, and carrying them would mean a
//! scene made on an HDR laptop looked wrong on an SDR desktop. The renderer
//! picks them from the surface it is drawing to.

use crate::display::DisplayList;
use crate::geom::Size;
use crate::lighting::Lighting;
use crate::material::MaterialTable;
use crate::source::Sources;

use std::sync::Arc;

/// Everything needed to render one frame.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
pub struct Scene {
    pub lighting: Lighting,
    pub materials: MaterialTable,
    pub display: DisplayList,
    /// Where its finishes were written, when the producer was asked and
    /// knows; see [`crate::source`]. Not part of the wire format.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub sources: Option<Arc<Sources>>,
}

impl Scene {
    pub fn new(display: DisplayList, materials: MaterialTable, lighting: Lighting) -> Self {
        Scene { lighting, materials, display, sources: None }
    }

    /// The size the scene was laid out at, in points: the size a host fits
    /// it to its window from.
    pub fn viewport(&self) -> Size {
        self.display.viewport
    }
}
