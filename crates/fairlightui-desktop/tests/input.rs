//! The whole loop, with no window and no GPU.
//!
//! `fairlightui-core` proves the router in isolation, against a hand-built
//! list. What is left to check is that it closes against the *real* controls:
//! that the ids the compressor document builds are the ids it applies, that
//! the normalized value a control declares is the one the model holds, and
//! that a gesture therefore changes what the next frame draws.
//!
//! That chain is where an interaction layer actually breaks. Every link is a
//! separate file, and nothing in a unit test crosses them.

use fairlightui_core::window::DevicePoint;
use fairlightui_core::interact::{Event, Modifiers};
use fairlightui_core::semantics::KNOB_TRAVEL;
use fairlightui_core::ui::{Action, Ui, FINE_RATIO};

use fairlightui_core::node::Id;
use fairlightui_lang::{Document, Value};
// Each user takes what it needs of the fixture.
#[allow(dead_code)]
#[path = "common/compressor.rs"]
mod compressor;

/// The compressor's controls, by the ids its library components give them.
fn input() -> Id {
    Id::new("input/hit")
}

fn cfg(i: usize) -> Id {
    Id::new(&format!("cfg[{i}]/hit"))
}

fn resp() -> Id {
    Id::new("resp/hit")
}

fn btn(i: usize) -> Id {
    Id::new(&format!("btn[{i}]/hit"))
}

/// A frame of the document at time `t`.
fn frame(doc: &Document, t: f64) -> fairlightui_core::scene::Scene {
    compressor::scene_with(doc, t, &mut fairlightui_text::bundled::shaper())
}

/// What a slot of the document's model holds.
fn slot(doc: &Document, name: &str) -> f32 {
    doc.model.get(name).and_then(Value::as_num).unwrap_or_else(|| panic!("`{name}` is not a number"))
}

/// Where `id` is drawn, in the window's pixels, which with no fit are the
/// scene's: found rather than hardcoded, so a test does not quietly stop
/// testing a control when the layout moves.
fn centre_of(id: Id, m: &Document) -> DevicePoint {
    let scene = frame(m, 0.0);
    let e = scene
        .display
        .semantics
        .iter()
        .find(|e| e.id == Some(id))
        .unwrap_or_else(|| panic!("{id:?} is not in the compressor"));
    DevicePoint::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
}

/// Run a gesture against a live model, rebuilding the scene each event as the
/// viewer does.
fn gesture(m: &mut Document, ui: &mut Ui, events: &[Event]) -> Vec<Action> {
    let mut all = Vec::new();
    for ev in events {
        let scene = frame(m, 0.0);
        let actions = ui.event(*ev, &scene.display);
        for a in &actions {
            m.apply(a.clone());
        }
        all.extend(actions);
    }
    all
}

#[test]
fn dragging_the_knob_changes_the_model_and_the_next_frame() {
    let mut m = compressor::document();
    let mut ui = Ui::new();
    let p = centre_of(input(), &m);
    let before = slot(&m, "input");

    let up = DevicePoint::new(p.x, p.y - KNOB_TRAVEL / 10.0);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);

    assert!((slot(&m, "input") - (before + 0.1)).abs() < 1e-5, "{before} -> {}", slot(&m, "input"));

    // And the picture actually moved, which is the point.
    let a = frame(&compressor::document(), 0.0);
    let b = frame(&m, 0.0);
    assert_ne!(a.display.snapshot(), b.display.snapshot(), "the scene did not follow the model");
}

#[test]
fn the_value_a_widget_declares_is_the_one_the_model_holds() {
    // If these ever disagree, a drag would start from the wrong origin and the
    // control would jump on grab. Nothing else checks that they agree.
    let mut m = compressor::document();
    m.model.set("input", Value::num(0.37));
    let scene = frame(&m, 0.0);
    let e = scene.display.semantics.iter().find(|e| e.id == Some(input())).unwrap();
    let declared = e.semantics.value.as_ref().expect("the knob declares a value");
    assert!((declared.normalized - 0.37).abs() < 1e-6, "declared {}", declared.normalized);
}

#[test]
fn a_second_drag_starts_from_where_the_first_left_off() {
    // The model round trip: the origin for gesture two comes from the scene
    // rebuilt after gesture one.
    let mut m = compressor::document();
    let mut ui = Ui::new();
    let p = centre_of(input(), &m);
    let step = KNOB_TRAVEL / 20.0;

    for _ in 0..3 {
        let to = DevicePoint::new(p.x, p.y - step);
        gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    }
    assert!((slot(&m, "input") - (0.5 + 3.0 * 0.05)).abs() < 1e-4, "{}", slot(&m, "input"));
}

#[test]
fn cancelling_restores_the_value_the_gesture_started_from() {
    // The reason Cancel is a separate intent rather than an early End.
    let mut m = compressor::document();
    let mut ui = Ui::new();
    let p = centre_of(input(), &m);
    let before = slot(&m, "input");

    let up = DevicePoint::new(p.x, p.y - 50.0);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(up, 0.1)]);
    assert_ne!(slot(&m, "input"), before, "the drag should have moved it first");

    gesture(
        &mut m,
        &mut ui,
        &[Event::new(fairlightui_core::interact::EventKind::PointerLeave, up, 0.2)],
    );
    assert_eq!(slot(&m, "input"), before, "cancel did not restore");
}

#[test]
fn a_config_slider_drags_along_its_track() {
    let mut m = compressor::document();
    let mut ui = Ui::new();
    let id = cfg(0);
    let p = centre_of(id, &m);
    let before = slot(&m, "attack");

    let to = DevicePoint::new(p.x + 20.0, p.y);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    assert!(slot(&m, "attack") > before, "{before} -> {}", slot(&m, "attack"));
    assert!(slot(&m, "attack") <= 1.0);
}

/// The semantics entry a control declared, so a test can ask how big the
/// thing the router measures actually is.
fn entry_of(id: Id, m: &Document) -> fairlightui_core::display::SemanticEntry {
    frame(m, 0.0)
        .display
        .semantics
        .iter()
        .find(|e| e.id == Some(id))
        .unwrap_or_else(|| panic!("{id:?} is not in the compressor"))
        .clone()
}

#[test]
fn a_sliders_thumb_tracks_the_pointer_one_to_one() {
    // The property that makes a slider feel like a slider: move the mouse a
    // third of the way along the track and the value moves a third.
    //
    // This regressed badly once. The semantics were declared on the *thumb*,
    // a 10px dot, and input infers travel from the rect that declared it -- so
    // ten pixels of mouse swept the entire parameter. Declaring on the travel
    // box instead makes the mapping correct by construction.
    let mut m = compressor::document();
    let id = cfg(0);
    let track = entry_of(id, &m).rect;
    m.model.set("attack", Value::num(0.0));

    let mut ui = Ui::new();
    let start = DevicePoint::new(track.x, track.y + track.h / 2.0);
    let third = DevicePoint::new(track.x + track.w / 3.0, start.y);
    gesture(&mut m, &mut ui, &[Event::down(start, 0.0), Event::moved(third, 0.1)]);
    assert!((slot(&m, "attack") - 1.0 / 3.0).abs() < 0.01, "a third along gave {}", slot(&m, "attack"));

    // And the full width is the full range, no more and no less.
    let mut m = compressor::document();
    m.model.set("attack", Value::num(0.0));
    let mut ui = Ui::new();
    let end = DevicePoint::new(track.x + track.w, start.y);
    gesture(&mut m, &mut ui, &[Event::down(start, 0.0), Event::moved(end, 0.1)]);
    assert!((slot(&m, "attack") - 1.0).abs() < 1e-4, "the full track gave {}", slot(&m, "attack"));
}

#[test]
fn a_slider_declares_its_track_rather_than_its_thumb() {
    // Guards the same bug from the other side, and cheaply: whatever the
    // layout does, the rect a slider declares must be a track-shaped thing and
    // not a dot.
    let m = compressor::document();
    for id in [cfg(0), cfg(3), resp()] {
        let r = entry_of(id, &m).rect;
        assert!(r.w > 40.0, "{id:?} declares a {}px travel; that is a thumb", r.w);
        assert!(r.w > r.h * 3.0, "{id:?} is {}x{}, not a horizontal track", r.w, r.h);
    }
}

#[test]
fn a_slider_can_be_grabbed_anywhere_on_its_track() {
    // Not just on the thumb. Clicking the track at rest must start a gesture.
    let mut m = compressor::document();
    let id = cfg(1);
    let track = entry_of(id, &m).rect;
    let mut ui = Ui::new();
    // Far from the thumb, which sits at 0.12 of the way along.
    let far = DevicePoint::new(track.x + track.w * 0.9, track.y + track.h / 2.0);
    let out = gesture(&mut m, &mut ui, &[Event::down(far, 0.0)]);
    assert_eq!(out, vec![Action::Begin { id }], "the track is not grabbable");
}

#[test]
fn grabbing_the_track_does_not_jump_the_value() {
    // Grab-relative, so pressing at the far end of the track must not snap the
    // value there. It moves from where it was.
    let mut m = compressor::document();
    let id = cfg(1);
    let before = slot(&m, "release");
    let track = entry_of(id, &m).rect;
    let mut ui = Ui::new();
    let far = DevicePoint::new(track.x + track.w * 0.9, track.y + track.h / 2.0);
    gesture(&mut m, &mut ui, &[Event::down(far, 0.0)]);
    assert_eq!(slot(&m, "release"), before, "pressing the track jumped the value");
}

#[test]
fn clicking_a_tab_selects_it() {
    let mut m = compressor::document();
    let mut ui = Ui::new();
    assert_eq!(slot(&m, "tab"), 0.0);
    let p = centre_of(btn(1), &m);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    assert_eq!(slot(&m, "tab"), 1.0, "CONFIG did not become the selected tab");
}

#[test]
fn shift_drags_finer_on_a_real_widget() {
    let run = |shift: bool| {
        let mut m = compressor::document();
        let mut ui = Ui::new();
        let p = centre_of(input(), &m);
        let mods = Modifiers { shift, ..Default::default() };
        let to = DevicePoint::new(p.x, p.y - 40.0);
        gesture(
            &mut m,
            &mut ui,
            &[Event::down(p, 0.0).with_mods(mods), Event::moved(to, 0.1).with_mods(mods)],
        );
        slot(&m, "input") - 0.5
    };
    let coarse = run(false);
    let fine = run(true);
    assert!((coarse / fine - FINE_RATIO).abs() < 0.01, "coarse {coarse} fine {fine}");
}

#[test]
fn the_meters_still_animate_while_the_controls_hold_still() {
    // Outputs move with the clock, controls do not. Conflating them is how a
    // knob ends up drifting on its own.
    let m = compressor::document();
    let a = frame(&m, 0.0);
    let b = frame(&m, 1.0);
    assert_ne!(a.display.snapshot(), b.display.snapshot(), "nothing animates");

    let knob_of = |s: &fairlightui_core::scene::Scene| {
        s.display
            .semantics
            .iter()
            .find(|e| e.id == Some(input()))
            .and_then(|e| e.semantics.value.as_ref().map(|v| v.normalized))
    };
    assert_eq!(knob_of(&a), knob_of(&b), "the knob moved without being touched");
}

#[test]
fn clicking_empty_space_changes_nothing() {
    let mut m = compressor::document();
    let mut ui = Ui::new();
    let before = format!("{:?}", m.model);
    let p = DevicePoint::new(compressor::WIDTH - 2.0, 2.0);
    gesture(&mut m, &mut ui, &[Event::down(p, 0.0), Event::moved(p, 0.1), Event::up(p, 0.2)]);
    assert_eq!(before, format!("{:?}", m.model));
}

#[test]
fn the_compressor_is_the_size_it_declares_and_draws_without_a_complaint() {
    let s = compressor::scene(0.0);
    assert_eq!((s.display.viewport.w, s.display.viewport.h), (compressor::WIDTH, compressor::HEIGHT));
    let doc = compressor::document();
    compressor::scene_with(&doc, 0.0, &mut fairlightui_text::bundled::shaper());
    assert!(doc.take_warnings().is_empty());
}
