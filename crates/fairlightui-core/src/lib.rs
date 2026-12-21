//! fairlightui: a UI toolkit whose drawing primitives carry physical surface
//! metadata alongside their color.
//!
//! This crate is the CPU half: the scene model, layout, and the display list
//! that everything downstream consumes. It has no GPU, windowing or font
//! dependency, which is what lets layout be tested without either.
//!
//! The pipeline is:
//!
//! ```text
//! Builder  ->  Tree  ->  layout::solve  ->  display::flatten  ->  DisplayList
//! ```
//!
//! and the [`DisplayList`](display::DisplayList) is the boundary. Renderers,
//! hit-testing, accessibility and tests are all consumers of that one
//! structure rather than of a trait, so a single tree walk can feed a color
//! pass and a material pass at once.
//!
//! ```
//! use fairlightui_core::prelude::*;
//!
//! let mut builder = Builder::new();
//! let tree = builder.build(Node::fill(Style::stack().fill(), Color::hex(0x101014)), |b| {
//!     b.leaf(
//!         Node::rounded(Style::stack().at(10.0, 10.0).size(60.0, 24.0), Color::hex(0x4fc3f7), 4.0)
//!             .elevation(0.1),
//!     );
//! });
//!
//! let mut metrics = FixedMetrics::default();
//! let layout = layout::solve(tree, Size::new(200.0, 100.0), &mut metrics);
//! let list = display::flatten(tree, &layout);
//! assert_eq!(list.len(), 2);
//! ```

pub mod build;
pub mod color;
pub mod display;
pub mod edit;
pub mod finish;
pub mod fit;
pub mod geom;
pub mod hit;
pub mod interact;
pub mod layout;
pub mod lighting;
pub mod material;
pub mod motion;
pub mod node;
pub mod path;
pub mod output;
pub mod relief;
pub mod scene;
pub mod paint_kind;
pub mod semantics;
pub mod source;
pub mod ui;
pub mod window;
pub mod text;
pub mod texture;

/// The names most UI code needs.
pub mod prelude {
    pub use crate::build::Builder;
    pub use crate::color::{Brush, Color};
    pub use crate::display::{Cmd, DisplayList, Physical};
    pub use crate::finish::Finish;
    pub use crate::fit::Fit;
    pub use crate::ui::{Action, Ui};
    pub use crate::geom::{Corners, Point, Rect, Size};
    pub use crate::hit::hit_test;
    pub use crate::interact::{Click, Drag, Event, Interaction, Modifiers, Phase, Pointer, Scroll};
    pub use crate::lighting::{Lighting, is_plausible_albedo, is_plausible_pairing, shade_flat};
    pub use crate::paint_kind::{Albedo, Emission};
    pub use crate::output::{DisplayInfo, OutputTransform};
    pub use crate::node::{
        Align, Anchor, Border, Column, Dim, Edges, Id, Justify, Layout, LineCap, Node, NodeId,
        PathCmd, Place, Position, Stroke, Style, Tree,
    };
    pub use crate::semantics::{
        Actions, Control, Extent, Role, Semantics, Travel, KNOB_TRAVEL, WHEEL_STEP,
    };
    pub use crate::material::{Material, MaterialId, MaterialTable};
    pub use crate::relief::{Axis, Carve, Edge, Measure, Profile, Relief};
    pub use crate::scene::Scene;
    pub use crate::text::{
        Available, Face, FixedMetrics, Font, Overflow, Str, TextAlign, TextMeasure, TextSpec, TextValign, Tint,
    };
    pub use crate::{display, layout};
}
