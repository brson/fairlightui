//! What the generator's properties share: drawing a document and working
//! its controls.

use fairlightui_core::scene::Scene;
use fairlightui_core::semantics::Actions;
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::ui::Action;
use fairlightui_lang::Document;

/// How many rounds a document's controls are worked.
pub const ROUNDS: usize = 3;

/// A frame of `doc` with fixed metrics.
pub fn draw(doc: &Document) -> Result<Scene, String> {
    doc.scene(0.0, &mut FixedMetrics::default())
}

/// A frame of `doc` with the bundled fonts, whose shaping and wrapping the
/// fixed metrics stand in for. A box whose padding is wider than it once
/// offered its text a negative width, which the fixed metrics took and the
/// wrapper looped on.
pub fn draw_shaped(doc: &Document) -> Result<Scene, String> {
    doc.scene(0.0, &mut fairlightui_text::bundled::shaper())
}

/// Work every control in `scene` once, as round `round` of [`ROUNDS`] does:
/// press and right-click what is clicked, drag what is dragged to 0.3, 1 or
/// 0. Says how many controls it worked.
pub fn work(doc: &mut Document, scene: &Scene, round: usize) -> usize {
    let mut worked = 0;
    for e in &scene.display.semantics {
        let (Some(id), actions) = (e.id, e.semantics.actions) else { continue };
        if actions.contains(Actions::ACTIVATE) {
            doc.apply(Action::Activate { id });
            doc.apply(Action::AltActivate { id });
            worked += 1;
        }
        if actions.contains(Actions::SET_VALUE) {
            doc.apply(Action::Begin { id });
            doc.apply(Action::SetValue { id, normalized: [0.3, 1.0, 0.0][round] });
            doc.apply(Action::End { id });
            worked += 1;
        }
    }
    worked
}

/// Draw `doc` and work its controls [`ROUNDS`] times over, drawing after
/// each round, and panic with `about` -- the seed and the document -- if a
/// frame fails or anything is said. Says how many times a control was
/// worked.
pub fn exercise(doc: &mut Document, about: &str) -> usize {
    let fail = |e: &str| -> ! { panic!("{about}\n{e}") };
    draw_shaped(doc).unwrap_or_else(|e| fail(&e));
    let mut worked = 0;
    for round in 0..ROUNDS {
        let scene = draw(doc).unwrap_or_else(|e| fail(&e));
        let said = doc.take_warnings();
        if !said.is_empty() {
            fail(&format!("after {round} rounds:\n{}", said.concat()));
        }
        worked += work(doc, &scene, round);
    }
    let said = doc.take_warnings();
    if !said.is_empty() {
        fail(&format!("working the controls:\n{}", said.concat()));
    }
    worked
}
