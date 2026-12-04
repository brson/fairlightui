//! Which of the window's scenes a pointer event is for.

use fairlightui_core::window::{LogicalPoint, LogicalRect};

/// One of the scenes in the window: the viewed one, or a panel's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Target {
    #[default]
    Scene,
    Sidebar,
    Browser,
}

/// The panels, in the order a pointer over both is given to them.
pub const PANELS: [Target; 2] = [Target::Sidebar, Target::Browser];

/// Which scene an event at `at` is for: `on` is the panel, if any, with one
/// of its controls under the pointer, and `grab` the scene, if any, holding
/// one.
///
/// **A grab outranks position.** A drag that starts on a slider and leaves
/// the sidebar has to keep the slider, which is the property [`Ui`] already
/// has within one scene and which several routers would otherwise lose
/// between them. Position only decides when none holds one, and a panel's
/// control outranks the canvas, since a collapsed panel's switch is drawn
/// over it. Off the canvas, the left of it is the browser's and the right
/// the sidebar's.
///
/// [`Ui`]: fairlightui_core::ui::Ui
pub fn route(canvas: LogicalRect, at: LogicalPoint, on: Option<Target>, grab: Option<Target>) -> Target {
    if let Some(g) = grab.or(on) {
        g
    } else if canvas.contains(at) {
        Target::Scene
    } else if at.x < canvas.x {
        Target::Browser
    } else {
        Target::Sidebar
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_in_a_panel_does_not_reach_the_scene() {
        let canvas = LogicalRect::new(200.0, 0.0, 640.0, 420.0);
        assert_eq!(route(canvas, LogicalPoint::new(400.0, 200.0), None, None), Target::Scene);
        assert_eq!(route(canvas, LogicalPoint::new(900.0, 200.0), None, None), Target::Sidebar);
        assert_eq!(route(canvas, LogicalPoint::new(100.0, 200.0), None, None), Target::Browser);
        // The boundary belongs to the sidebar, since `Rect::contains`
        // excludes its far edge and the sidebar starts there.
        assert_eq!(route(canvas, LogicalPoint::new(840.0, 200.0), None, None), Target::Sidebar);
    }

    #[test]
    fn a_panel_control_over_the_canvas_takes_the_pointer() {
        // Collapsed, the canvas is the window and the switch that opens the
        // panel is drawn over it.
        let canvas = LogicalRect::new(0.0, 0.0, 1088.0, 420.0);
        let at = LogicalPoint::new(1060.0, 20.0);
        assert_eq!(route(canvas, at, Some(Target::Sidebar), None), Target::Sidebar);
        assert_eq!(route(canvas, at, None, None), Target::Scene);
        assert_eq!(route(canvas, LogicalPoint::new(20.0, 20.0), Some(Target::Browser), None), Target::Browser);
        // A drag on the scene that passes over it keeps the scene.
        assert_eq!(route(canvas, at, Some(Target::Sidebar), Some(Target::Scene)), Target::Scene);
    }

    #[test]
    fn a_drag_that_leaves_the_sidebar_keeps_the_control_it_started_on() {
        let canvas = LogicalRect::new(0.0, 0.0, 840.0, 420.0);
        // Deep in the canvas, but the sidebar holds the grab.
        assert_eq!(route(canvas, LogicalPoint::new(40.0, 40.0), None, Some(Target::Sidebar)), Target::Sidebar);
        // And the other way: a knob dragged out over the controls.
        assert_eq!(
            route(canvas, LogicalPoint::new(900.0, 40.0), Some(Target::Sidebar), Some(Target::Scene)),
            Target::Scene
        );
    }
}
