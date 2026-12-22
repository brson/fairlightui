//! What the generator's properties share: drawing a document and working
//! its controls.

use fairlightui_core::scene::Scene;
use fairlightui_core::semantics::Actions;
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::geom::Size;
use fairlightui_core::ui::{Action, Scheme};
use fairlightui_lang::{Document, Reuse};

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
/// 0, and type into a field nothing, a word or a line. Says how many
/// controls it worked.
pub fn work(doc: &mut Document, scene: &Scene, round: usize) -> usize {
    let mut worked = 0;
    for e in &scene.display.semantics {
        let (Some(id), actions) = (e.id, e.semantics.actions) else { continue };
        if actions.contains(Actions::ACTIVATE) {
            doc.apply(Action::Activate { id });
            doc.apply(Action::AltActivate { id });
            worked += 1;
        }
        if actions.contains(Actions::EDIT_TEXT) {
            let text = ["", "typed", "a longer line of typed words"][round];
            doc.apply(Action::SetText { id, text: text.into() });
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

/// Draw `doc`, loaded from `src`, and work its controls [`ROUNDS`] times
/// over, drawing after each round, and panic with `about` -- the seed and
/// the document -- if a frame fails or anything is said. Says how many times
/// a control was worked.
///
/// The frame after is held to the first frame of the document loaded again
/// with what the controls wrote: a frame laid out from what the last ones
/// kept is laid out as one from nothing.
///
/// Every frame is checked under [`Reuse::Verify`], so an element that read
/// what it read the frame before must build what it built, and, as every
/// frame says where everything was written, say what it said: between rounds
/// the pointer moves over the controls, the scheme and the window change,
/// and one frame is drawn again with nothing changed.
pub fn exercise(doc: &mut Document, src: &str, about: &str) -> usize {
    let fail = |e: &str| -> ! { panic!("{about}\n{e}") };
    doc.set_reuse(Reuse::Verify);
    doc.set_sources(true);
    draw_shaped(doc).unwrap_or_else(|e| fail(&e));
    let mut worked = 0;
    for round in 0..ROUNDS {
        let scene = draw(doc).unwrap_or_else(|e| fail(&e));
        if round == 0 {
            draw(doc).unwrap_or_else(|e| fail(&e));
        }
        let said = doc.take_warnings();
        if !said.is_empty() {
            fail(&format!("after {round} rounds:\n{}", said.concat()));
        }
        worked += work(doc, &scene, round);
        let ids: Vec<_> = scene.display.semantics.iter().filter_map(|e| e.id).collect();
        let at = |k: usize| (!ids.is_empty()).then(|| ids[(round * 7 + k) % ids.len()]);
        doc.pointer(at(0), &at(3).into_iter().collect::<Vec<_>>());
        // The scheme and the window change and change back.
        let scheme = [Scheme::Light, Scheme::Dark, Scheme::Dark][round];
        doc.set_scheme(scheme).unwrap_or_else(|e| fail(&e));
        doc.set_window([Some(Size::new(900.0, 700.0)), Some(Size::new(500.0, 400.0)), None][round]);
    }
    // A fresh document has nothing under the pointer.
    doc.pointer(None, &[]);
    let said = doc.take_warnings();
    if !said.is_empty() {
        fail(&format!("working the controls:\n{}", said.concat()));
    }
    let mut fresh = Document::parse("gen.fui", src).unwrap_or_else(|e| fail(&e));
    fresh.model = doc.model.clone();
    let kept = draw(doc).unwrap_or_else(|e| fail(&e));
    let anew = draw(&fresh).unwrap_or_else(|e| fail(&e));
    if let Some(i) = (0..kept.display.cmds.len().max(anew.display.cmds.len()))
        .find(|&i| kept.display.cmds.get(i) != anew.display.cmds.get(i))
    {
        fail(&format!(
            "drawn from what was kept, command {i} is\n{:?}\nand drawn anew it is\n{:?}",
            kept.display.cmds.get(i),
            anew.display.cmds.get(i)
        ));
    }
    worked
}
