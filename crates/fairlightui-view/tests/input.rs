//! The whole loop, with no window and no GPU.
//!
//! `fairlightui-core` proves the router in isolation, against a hand-built
//! list. What is left to check is that it closes against the *real* widgets:
//! that the ids the demo builds are the ids it applies, that the normalized
//! value a widget declares is the one the model holds, and that a gesture
//! therefore changes what the next frame draws.
//!
//! That chain is where an interaction layer actually breaks. Every link is a
//! separate file, and nothing in a unit test crosses them.

use fairlightui_core::geom::Point;
use fairlightui_core::interact::{Event, Modifiers};
use fairlightui_core::ui::{Action, Ui, FINE_RATIO, KNOB_TRAVEL};

#[path = "../src/demo.rs"]
mod demo;

use demo::Model;

/// Where the knob sits in the demo, found rather than hardcoded so this does
/// not quietly stop testing the knob when the layout moves.
fn centre_of(id: fairlightui_core::node::Id, m: &Model) -> Point {
    let scene = demo::scene(m, 0.0);
    let e = scene
        .display
        .semantics
        .iter()
        .find(|e| e.id == Some(id))
        .unwrap_or_else(|| panic!("{id:?} is not in the demo"));
    Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
}

/// Run a gesture against a live model, rebuilding the scene each event as the
/// viewer does.
fn gesture(m: &mut Model, ui: &mut Ui, events: &[Event]) -> Vec<Action> {
    let mut all = Vec::new();
    for ev in events {
        let scene = demo::scene(m, 0.0);
        let actions = ui.event(*ev, &scene.display);
        for a in &actions {
            m.apply(*a);
        }
        all.extend(actions);
    }
    all
}

#[test]
fn dragging_the_knob_changes_the_model_and_the_next_frame() {
    let mut m = Model::default();
    let mut ui = Ui::new();
    let p = centre_of(demo::ID_INPUT, &m);
    let before = m.input;

    let up = Point::new(p.x, p.y - KNOB_TRAVEL / 10.0);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);

    assert!((m.input - (before + 0.1)).abs() < 1e-5, "{before} -> {}", m.input);

    // And the picture actually moved, which is the point.
    let a = demo::scene(&Model::default(), 0.0);
    let b = demo::scene(&m, 0.0);
    assert_ne!(a.display.snapshot(), b.display.snapshot(), "the scene did not follow the model");
}

#[test]
fn the_value_a_widget_declares_is_the_one_the_model_holds() {
    // If these ever disagree, a drag would start from the wrong origin and the
    // control would jump on grab. Nothing else checks that they agree.
    let mut m = Model::default();
    m.input = 0.37;
    let scene = demo::scene(&m, 0.0);
    let e = scene.display.semantics.iter().find(|e| e.id == Some(demo::ID_INPUT)).unwrap();
    let declared = e.semantics.value.as_ref().expect("the knob declares a value");
    assert!((declared.normalized - 0.37).abs() < 1e-6, "declared {}", declared.normalized);
}

#[test]
fn a_second_drag_starts_from_where_the_first_left_off() {
    // The model round trip: the origin for gesture two comes from the scene
    // rebuilt after gesture one.
    let mut m = Model::default();
    let mut ui = Ui::new();
    let p = centre_of(demo::ID_INPUT, &m);
    let step = KNOB_TRAVEL / 20.0;

    for _ in 0..3 {
        let to = Point::new(p.x, p.y - step);
        gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    }
    assert!((m.input - (0.5 + 3.0 * 0.05)).abs() < 1e-4, "{}", m.input);
}

#[test]
fn cancelling_restores_the_value_the_gesture_started_from() {
    // The reason Cancel is a separate intent rather than an early End.
    let mut m = Model::default();
    let mut ui = Ui::new();
    let p = centre_of(demo::ID_INPUT, &m);
    let before = m.input;

    let up = Point::new(p.x, p.y - 50.0);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1)]);
    assert_ne!(m.input, before, "the drag should have moved it first");

    gesture(
        &mut m,
        &mut ui,
        &[Event {
            kind: fairlightui_core::interact::EventKind::PointerLeave,
            pos: up,
            mods: Modifiers::default(),
            time: 0.2,
        }],
    );
    assert_eq!(m.input, before, "cancel did not restore");
}

#[test]
fn a_config_slider_drags_along_its_track() {
    let mut m = Model::default();
    let mut ui = Ui::new();
    let id = demo::ID_CFG.indexed(0);
    let p = centre_of(id, &m);
    let before = m.attack;

    let to = Point::new(p.x + 20.0, p.y);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    assert!(m.attack > before, "{before} -> {}", m.attack);
    assert!(m.attack <= 1.0);
}

#[test]
fn clicking_a_tab_selects_it() {
    let mut m = Model::default();
    let mut ui = Ui::new();
    assert_eq!(m.tab, 0);
    let p = centre_of(demo::ID_BTN.indexed(1), &m);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(m.tab, 1, "CONFIG did not become the selected tab");
}

#[test]
fn shift_drags_finer_on_a_real_widget() {
    let run = |shift: bool| {
        let mut m = Model::default();
        let mut ui = Ui::new();
        let p = centre_of(demo::ID_INPUT, &m);
        let mods = Modifiers { shift, ..Default::default() };
        let to = Point::new(p.x, p.y - 40.0);
        gesture(
            &mut m,
            &mut ui,
            &[Event::down(p, 0.0).with_mods(mods), Event::moved(to, 0.1).with_mods(mods)],
        );
        m.input - 0.5
    };
    let coarse = run(false);
    let fine = run(true);
    assert!((coarse / fine - FINE_RATIO).abs() < 0.01, "coarse {coarse} fine {fine}");
}

#[test]
fn the_meters_still_animate_while_the_controls_hold_still() {
    // Outputs move with the clock, controls do not. Conflating them is how a
    // knob ends up drifting on its own.
    let m = Model::default();
    let a = demo::scene(&m, 0.0);
    let b = demo::scene(&m, 1.0);
    assert_ne!(a.display.snapshot(), b.display.snapshot(), "nothing animates");

    let knob_of = |s: &fairlightui_io::Scene| {
        s.display
            .semantics
            .iter()
            .find(|e| e.id == Some(demo::ID_INPUT))
            .and_then(|e| e.semantics.value.as_ref().map(|v| v.normalized))
    };
    assert_eq!(knob_of(&a), knob_of(&b), "the knob moved without being touched");
}

#[test]
fn clicking_empty_space_changes_nothing() {
    let mut m = Model::default();
    let mut ui = Ui::new();
    let before = format!("{m:?}");
    let p = Point::new(demo::WIDTH - 2.0, 2.0);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(p, 0.1), Event::up(p, 0.2)]);
    assert_eq!(before, format!("{m:?}"));
}
