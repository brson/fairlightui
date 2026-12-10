//! Which of the window's scenes a pointer event is for.

use fairlightui_core::window::{LogicalPoint, LogicalRect};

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
mod tests {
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
