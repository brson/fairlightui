//! Where each scene goes in a window that shows several.
//!
//! Each is an [`App`](crate::App) on a [`Front`](crate::Front) of its own,
//! and says with each scene, by [`App::anchor`](crate::App::anchor), how it
//! asks to be placed: against an edge of the window, at the width its scene
//! was laid out across, or over the canvas in the units of the scene the
//! canvas shows. The window places every layer from that each frame, at its
//! size that frame, so a layer moves with the window in the frame the window
//! changes, and its content and its place always agree: a layer whose
//! content changes size is placed at the new size when the new content
//! comes, not before.

use fairlightui_core::fit::Fit;
use fairlightui_core::window::{LogicalPoint, LogicalRect, LogicalSize, ScaleFactor};

/// Which edge of the window a docked layer is against.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Edge {
    Left,
    Right,
}

/// A layer against an edge of the window, as it was built.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dock {
    pub edge: Edge,
    /// Logical pixels per unit of its scene.
    pub scale: f32,
    /// How far from the edge its scene is laid out across, in logical
    /// pixels.
    pub across: f32,
    /// How much of the window's width it takes from the canvas, in logical
    /// pixels: less than `across`, down to none, where it floats over the
    /// canvas, as a folded panel's switch does.
    pub takes: f32,
}

impl Dock {
    /// Where it is drawn in a `window` this big at `unit` device pixels per
    /// logical one: from its units to the window's device pixels.
    ///
    /// Two docks on one edge are not stacked: each is at the edge itself.
    pub fn fit(&self, window: LogicalSize, unit: ScaleFactor) -> Fit {
        let x = match self.edge {
            Edge::Left => 0.0,
            Edge::Right => window.w - self.across,
        };
        let at = LogicalPoint::new(x, 0.0).to_device(unit);
        Fit { scale: self.scale * unit.get(), dx: at.x, dy: at.y }
    }
}

/// Where a layer goes in the window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Anchor {
    /// Against an edge.
    Dock(Dock),
    /// Over the canvas, in the units of the scene the canvas shows, so it is
    /// drawn wherever and however large that scene is this frame: panned
    /// and zoomed in the frame the scene is, without whoever built it having
    /// to be told.
    Canvas,
}

impl Anchor {
    /// The fit it is drawn at in a `window` this big, at `unit` device
    /// pixels per logical one, with the canvas drawn at `canvas`.
    pub fn fit(self, window: LogicalSize, unit: ScaleFactor, canvas: Fit) -> Fit {
        match self {
            Anchor::Dock(dock) => dock.fit(window, unit),
            Anchor::Canvas => canvas,
        }
    }
}

/// What of a `window` the `docks` leave to the canvas.
pub fn canvas(window: LogicalSize, docks: impl IntoIterator<Item = Dock>) -> LogicalRect {
    let (mut left, mut right) = (0.0, 0.0);
    for dock in docks {
        match dock.edge {
            Edge::Left => left += dock.takes,
            Edge::Right => right += dock.takes,
        }
    }
    LogicalRect::new(left, 0.0, (window.w - left - right).max(0.0), window.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dock_is_placed_at_its_edge_by_the_width_it_was_built_at() {
        let window = LogicalSize::new(1000.0, 600.0);
        let unit = ScaleFactor(2.0);
        let right = Dock { edge: Edge::Right, scale: 1.5, across: 300.0, takes: 300.0 };
        assert_eq!(right.fit(window, unit), Fit { scale: 3.0, dx: 1400.0, dy: 0.0 });
        let left = Dock { edge: Edge::Left, scale: 1.5, across: 200.0, takes: 0.0 };
        assert_eq!(left.fit(window, unit), Fit { scale: 3.0, dx: 0.0, dy: 0.0 });
        // The left one floats, so the canvas runs under it.
        assert_eq!(canvas(window, [right, left]), LogicalRect::new(0.0, 0.0, 700.0, 600.0));
    }
}
