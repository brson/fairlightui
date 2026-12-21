//! Apps drawn over the one a window shows, each on a [`Front`] of its own,
//! in the order they are drawn, and which of the window's scenes a pointer
//! event is for.
//!
//! Nothing here knows what any of them is. Each is placed by the anchor its
//! scene asks for (see [`layout`]) and hit-tested from the top down. A host
//! adds them; what they show and what they say to each other is theirs. The
//! app the window shows is the canvas's, and its host's: a host that has one
//! keeps it apart, as the target [`Target::Scene`].

use std::borrow::Cow;

use fairlightui_core::display::DisplayList;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::hit::control_at;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::material::MaterialTable;
use fairlightui_core::window::{DevicePoint, LogicalPoint, LogicalRect, LogicalSize, ScaleFactor};

use crate::Front;
use crate::layout::{self, Anchor, Dock, Edge, Taken};
use crate::text::Glyphs;

/// One scene as it is drawn this frame.
pub struct Drawing<'a> {
    /// The list as drawn at this moment of its transitions, in its own units.
    pub list: Cow<'a, DisplayList>,
    pub materials: &'a MaterialTable,
    /// The rig it is lit by, in its own units.
    pub lighting: Lighting,
    /// Where it is drawn: its units to the target's pixels.
    pub fit: Fit,
    pub glyphs: &'a mut Glyphs,
}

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
}

impl Layers {
    pub fn new() -> Layers {
        Layers {
            list: Vec::new(),
            window: (LogicalSize::new(0.0, 0.0), ScaleFactor::ONE),
            canvas: Fit::IDENTITY,
        }
    }

    /// Add a layer over the others, and say which it is.
    pub fn push(&mut self, layer: Layer) -> usize {
        self.list.push(layer);
        self.list.len() - 1
    }

    pub fn front(&self, i: usize) -> &Front {
        &self.list[i].front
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
    ///
    /// Taken again once all are settled, since an app of several views may
    /// have built a newer scene for one settled earlier while the next
    /// settled.
    pub fn settle(&mut self) {
        for front in self.fronts() {
            front.settle();
        }
        for front in self.fronts() {
            front.take();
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
        let taken = self.taken();
        for front in self.fronts() {
            let fit = front.anchor().fit(window, unit, taken, canvas);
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

    /// The width the layers docked against `edge` take from the canvas, or
    /// against the top the height.
    pub fn takes(&self, edge: Edge) -> f32 {
        self.docks().filter(|(_, d)| d.edge == edge).map(|(_, d)| d.takes).sum()
    }

    fn taken(&self) -> Taken {
        Taken::of(self.docks().map(|(_, dock)| dock))
    }

    /// The topmost layer taking the pointer with a control under `pos`, in
    /// the window's pixels: one turned off too, which takes nothing but
    /// keeps the pointer from the layers below.
    pub fn hit(&self, pos: DevicePoint) -> Option<usize> {
        let (window, unit) = self.window;
        let taken = self.taken();
        (0..self.list.len()).rev().filter(|&i| self.list[i].input).find(|&i| {
            let front = &self.list[i].front;
            let Some(scene) = front.scene() else { return false };
            let fit = front.anchor().fit(window, unit, taken, self.canvas);
            control_at(&scene.display, fit.unpoint(pos)).is_some()
        })
    }

    /// The topmost layer taking the pointer whose strip of the window, what
    /// it takes from the canvas against its edge, holds `at`.
    pub fn strip(&self, at: LogicalPoint) -> Option<usize> {
        let (window, _) = self.window;
        let taken = self.taken();
        let mut strips: Vec<_> = self.docks().filter(|&(i, _)| self.list[i].input).collect();
        strips.reverse();
        strips.into_iter().find_map(|(i, dock)| dock.strip(window, taken).contains(at).then_some(i))
    }

    /// The layer holding a control the pointer grabbed.
    pub fn grab(&self) -> Option<usize> {
        (0..self.list.len()).rev().find(|&i| self.list[i].front.pane.ui.active().is_some())
    }

    /// The layer with the keyboard, a text field or a control that takes
    /// the keys itself, if any has it.
    pub fn typing(&self) -> Option<usize> {
        (0..self.list.len()).rev().find(|&i| self.list[i].front.typing())
    }

    /// Each layer's front, with which it is.
    pub fn fronts_mut(&mut self) -> impl Iterator<Item = (usize, &mut Front)> {
        self.list.iter_mut().map(|l| &mut l.front).enumerate()
    }

    pub fn moving(&self) -> bool {
        self.list.iter().any(|l| l.front.pane.moving())
    }

    /// Each layer's scene as it is drawn at `t`, bottom first, over the
    /// viewed app's.
    pub fn drawings(&mut self, t: f64) -> Vec<Drawing<'_>> {
        let (window, unit) = self.window;
        let canvas = self.canvas;
        let taken = self.taken();
        self.fronts()
            .filter_map(|front| {
                let fit = front.anchor().fit(window, unit, taken, canvas);
                let (scene, pane) = front.drawing();
                let scene = scene?;
                // On its way, and scrolled where its router scrolled it, as
                // the viewed app's is.
                let list = pane.shown(&scene.display, t);
                Some(Drawing {
                    list,
                    materials: &scene.materials,
                    lighting: scene.lighting,
                    fit,
                    glyphs: &mut pane.glyphs,
                })
            })
            .collect()
    }
}

/// One of the scenes in the window: the viewed one, or a layer over it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Target {
    #[default]
    Scene,
    Layer(usize),
}

/// Which scene an event at `at` is for, if any: `grab` is the scene, if
/// any, holding a control; `on` the topmost layer with one of its controls
/// under the pointer; and `strip` the layer, if any, whose strip of the
/// window against its edge holds the pointer.
///
/// **A grab outranks position.** A drag that starts on a slider and leaves
/// the sidebar has to keep the slider, which is the property [`Ui`] already
/// has within one scene and which several routers would otherwise lose
/// between them. Position only decides when none holds one, and a layer's
/// control outranks the canvas, since a collapsed panel's switch is drawn
/// over it. Off the canvas, a point is the layer's whose strip it is in; off
/// both, nobody's.
///
/// [`Ui`]: fairlightui_core::ui::Ui
pub fn route(
    canvas: LogicalRect,
    at: LogicalPoint,
    on: Option<usize>,
    grab: Option<Target>,
    strip: Option<usize>,
) -> Option<Target> {
    if let Some(g) = grab.or(on.map(Target::Layer)) {
        Some(g)
    } else if canvas.contains(at) {
        Some(Target::Scene)
    } else {
        strip.map(Target::Layer)
    }
}

#[cfg(test)]
mod route_tests {
    use super::*;

    const SIDEBAR: usize = 1;
    const BROWSER: usize = 2;

    #[test]
    fn a_pointer_in_a_layer_strip_does_not_reach_the_scene() {
        let canvas = LogicalRect::new(200.0, 0.0, 640.0, 420.0);
        let at = |x| LogicalPoint::new(x, 200.0);
        assert_eq!(route(canvas, at(400.0), None, None, None), Some(Target::Scene));
        assert_eq!(route(canvas, at(900.0), None, None, Some(SIDEBAR)), Some(Target::Layer(SIDEBAR)));
        assert_eq!(route(canvas, at(100.0), None, None, Some(BROWSER)), Some(Target::Layer(BROWSER)));
        // Off the canvas and every strip, as a drag's end outside the window
        // can be, is nobody's.
        assert_eq!(route(canvas, at(2000.0), None, None, None), None);
    }

    #[test]
    fn a_layer_control_over_the_canvas_takes_the_pointer() {
        // Collapsed, the canvas is the window and the switch that opens the
        // panel is drawn over it.
        let canvas = LogicalRect::new(0.0, 0.0, 1088.0, 420.0);
        let at = LogicalPoint::new(1060.0, 20.0);
        assert_eq!(route(canvas, at, Some(SIDEBAR), None, None), Some(Target::Layer(SIDEBAR)));
        assert_eq!(route(canvas, at, None, None, None), Some(Target::Scene));
        // A drag on the scene that passes over it keeps the scene.
        assert_eq!(route(canvas, at, Some(SIDEBAR), Some(Target::Scene), None), Some(Target::Scene));
    }

    #[test]
    fn a_drag_that_leaves_a_layer_keeps_the_control_it_started_on() {
        let canvas = LogicalRect::new(0.0, 0.0, 840.0, 420.0);
        // Deep in the canvas, but the sidebar holds the grab.
        let grab = Some(Target::Layer(SIDEBAR));
        assert_eq!(route(canvas, LogicalPoint::new(40.0, 40.0), None, grab, None), Some(Target::Layer(SIDEBAR)));
        // And the other way: a knob dragged out over the controls.
        let over = LogicalPoint::new(900.0, 40.0);
        assert_eq!(route(canvas, over, Some(SIDEBAR), Some(Target::Scene), Some(SIDEBAR)), Some(Target::Scene));
    }
}
