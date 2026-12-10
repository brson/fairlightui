//! The apps drawn over the viewed one, each on a [`Front`] of its own, in
//! the order they are drawn.
//!
//! Nothing here knows what any of them is. Each is placed by the anchor its
//! scene asks for (see [`fairlightui_host::layout`]), hit-tested from the
//! top down, and held for by the fences in what it was sent. A host adds
//! them; what they show and what they say to each other is theirs.

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::hit::hit_test;
use fairlightui_core::semantics::Cursor;
use fairlightui_core::window::{DevicePoint, LogicalPoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_host::layout::{self, Anchor, Dock, Edge};
use fairlightui_host::{Fence, Front};

use super::present::Drawing;

/// One app over the viewed one.
pub struct Layer {
    pub front: Front,
    /// Whether it takes the pointer: over its controls anywhere, and over
    /// the strip of the window it docks across. One that does not is drawn
    /// and nothing more, and a click goes through it.
    pub input: bool,
    /// Whether it is told the window's size, in logical pixels.
    pub sized: bool,
}

/// The layers, bottom first.
pub struct Layers {
    list: Vec<Layer>,
    /// The window they were last placed in, in logical pixels, and device
    /// pixels to each.
    window: (LogicalSize, ScaleFactor),
    /// Where the canvas draws the viewed app's scene, which a layer anchored
    /// to the canvas is drawn with.
    canvas: Fit,
    /// What a frame is held for: a fence in what was sent to a layer, by
    /// the host or another app, that the frame should show the answer to.
    fences: Vec<(usize, Fence)>,
}

impl Layers {
    pub fn new() -> Layers {
        Layers {
            list: Vec::new(),
            window: (LogicalSize::new(0.0, 0.0), ScaleFactor::ONE),
            canvas: Fit::IDENTITY,
            fences: Vec::new(),
        }
    }

    /// Add a layer over the others, and say which it is.
    pub fn push(&mut self, layer: Layer) -> usize {
        self.list.push(layer);
        self.list.len() - 1
    }

    pub fn front_mut(&mut self, i: usize) -> &mut Front {
        &mut self.list[i].front
    }

    fn fronts(&mut self) -> impl Iterator<Item = &mut Front> {
        self.list.iter_mut().map(|l| &mut l.front)
    }

    /// Take each layer's newest scene, and place them.
    pub fn take(&mut self) {
        for front in self.fronts() {
            front.take();
        }
        self.place();
    }

    /// Wait for each layer's scene built from everything it has been told,
    /// and take them.
    pub fn settle(&mut self) {
        for front in self.fronts() {
            front.settle();
        }
        self.place();
    }

    /// Place the layers in a `window` this big, at `unit` device pixels per
    /// logical one, and tell those that are sized its size.
    pub fn lay_out(&mut self, window: LogicalSize, unit: ScaleFactor) {
        self.window = (window, unit);
        for layer in self.list.iter_mut().filter(|l| l.sized) {
            layer.front.window(Size::new(window.w, window.h));
        }
        self.place();
    }

    /// Draw the layers anchored to the canvas where the canvas draws the
    /// viewed app's scene: at `canvas`.
    pub fn follow(&mut self, canvas: Fit) {
        self.canvas = canvas;
        self.place();
    }

    /// Give each layer's router where its scene is.
    fn place(&mut self) {
        let (window, unit) = self.window;
        let canvas = self.canvas;
        for front in self.fronts() {
            let fit = front.anchor().fit(window, unit, canvas);
            front.pane.ui.set_fit(fit);
        }
    }

    fn docks(&self) -> impl Iterator<Item = (usize, Dock)> + '_ {
        self.list.iter().enumerate().filter_map(|(i, l)| match (l.front.scene(), l.front.anchor()) {
            (Some(_), Anchor::Dock(dock)) => Some((i, dock)),
            _ => None,
        })
    }

    /// What of a `window` this big the docked layers leave to the canvas, as
    /// they are drawn: by the scenes they last published.
    pub fn canvas(&self, window: LogicalSize) -> LogicalRect {
        layout::canvas(window, self.docks().map(|(_, dock)| dock))
    }

    /// The width the layers docked against `edge` take from the canvas.
    pub fn takes(&self, edge: Edge) -> f32 {
        self.docks().filter(|(_, d)| d.edge == edge).map(|(_, d)| d.takes).sum()
    }

    /// The topmost layer taking the pointer with a control under `pos`, in
    /// the window's pixels.
    pub fn hit(&self, pos: DevicePoint) -> Option<usize> {
        let (window, unit) = self.window;
        (0..self.list.len()).rev().filter(|&i| self.list[i].input).find(|&i| {
            let front = &self.list[i].front;
            let Some(scene) = front.scene() else { return false };
            let fit = front.anchor().fit(window, unit, self.canvas);
            hit_test(&scene.display, fit.unpoint(pos)).is_some()
        })
    }

    /// The topmost layer taking the pointer whose strip of the window, what
    /// it takes from the canvas against its edge, holds `at`.
    pub fn strip(&self, at: LogicalPoint) -> Option<usize> {
        let (window, _) = self.window;
        let mut strips: Vec<_> = self.docks().filter(|&(i, _)| self.list[i].input).collect();
        strips.reverse();
        strips.into_iter().find_map(|(i, dock)| {
            let x = match dock.edge {
                Edge::Left => 0.0,
                Edge::Right => window.w - dock.takes,
            };
            LogicalRect::new(x, 0.0, dock.takes, window.h).contains(at).then_some(i)
        })
    }

    /// The layer holding a control the pointer grabbed.
    pub fn grab(&self) -> Option<usize> {
        (0..self.list.len()).rev().find(|&i| self.list[i].front.pane.ui.active().is_some())
    }

    /// The cursor of the control under the pointer in layer `i`.
    pub fn cursor(&self, i: usize) -> Cursor {
        let front = &self.list[i].front;
        front.scene().map_or(Cursor::Arrow, |scene| front.pane.ui.cursor(&scene.display))
    }

    /// Hold the frame until layer `i` has answered everything it was sent.
    pub fn fence(&mut self, i: usize) {
        let fence = self.list[i].front.fence();
        self.fences.push((i, fence));
    }

    /// Whether a frame drawn now would show a layer before it answered
    /// something it was asked to: by the host, or by another app with
    /// [`Link::ask`](fairlightui_host::Link::ask).
    pub fn unanswered(&mut self) -> bool {
        for (i, layer) in self.list.iter_mut().enumerate() {
            self.fences.extend(layer.front.asked().map(|fence| (i, fence)));
        }
        let list = &self.list;
        self.fences.retain(|&(i, fence)| !list[i].front.reached(fence));
        !self.fences.is_empty()
    }

    /// Give up on what [`unanswered`](Self::unanswered) was waiting for.
    pub fn release(&mut self) {
        self.fences.clear();
    }

    pub fn moving(&self) -> bool {
        self.list.iter().any(|l| l.front.pane.moving())
    }

    /// Each layer's scene as it is drawn at `t`, bottom first, over the
    /// viewed app's.
    pub fn drawings(&mut self, t: f64) -> Vec<Drawing<'_>> {
        let (window, unit) = self.window;
        let canvas = self.canvas;
        self.fronts()
            .filter_map(|front| {
                let fit = front.anchor().fit(window, unit, canvas);
                let (scene, pane) = front.drawing();
                let scene = scene?;
                Some(Drawing {
                    list: pane.animator.present(&scene.display, t),
                    materials: &scene.materials,
                    lighting: scene.lighting,
                    fit,
                    glyphs: &mut pane.glyphs,
                })
            })
            .collect()
    }
}
