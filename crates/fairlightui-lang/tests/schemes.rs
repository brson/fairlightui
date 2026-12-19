//! Light and dark: blocks given for one scheme, and the host choosing which.

use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Scheme};

fn doc(src: &str) -> Document {
    Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}"))
}

fn doc_in(scheme: Scheme, src: &str) -> Document {
    let mut d = doc(src);
    d.set_scheme(scheme).unwrap_or_else(|e| panic!("{e}"));
    d
}

/// The finish of every box a frame draws, in order.
fn faces(d: &Document) -> Vec<Finish> {
    let s = d.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    s.display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { finish, .. } => Some(*finish),
            _ => None,
        })
        .collect()
}

const PANEL: &str = "scene { size = (10px, 10px); finish = theme.bg_panel }";

#[test]
fn a_document_opens_dark_and_a_scheme_block_counts_only_in_its_scheme() {
    let src = format!("theme light {{ bg_panel = {{ albedo = #c8c8cc }} }}\n{PANEL}");
    let plain = doc(PANEL);
    let d = doc(&src);
    assert_eq!(d.scheme(), Scheme::Dark);
    assert_eq!(faces(&d), faces(&plain), "the light block reached the dark scheme");

    let light = doc_in(Scheme::Light, &src);
    let want = doc(&format!("theme {{ bg_panel = {{ albedo = #c8c8cc }} }}\n{PANEL}"));
    assert_eq!(faces(&light), faces(&want));

    // And back.
    let mut d = light;
    d.set_scheme(Scheme::Dark).unwrap();
    assert_eq!(faces(&d), faces(&plain));
}

#[test]
fn a_scheme_entry_is_put_where_the_shared_one_stands() {
    // `edge` reads `face`, so it follows the light `face` rather than having
    // been worked out from the shared one before the light block applied.
    let src = "palette {\n  face = { albedo = #202020 }\n  edge = { albedo = face.albedo * 2 }\n}\n\
               palette light { face = { albedo = #606060 } }\n\
               scene { size = (10px, 10px)\n column { stack { size = 1px; finish = face }\n stack { size = 1px; finish = edge } } }";
    let want = "palette {\n  face = { albedo = #606060 }\n  edge = { albedo = face.albedo * 2 }\n}\n\
                scene { size = (10px, 10px)\n column { stack { size = 1px; finish = face }\n stack { size = 1px; finish = edge } } }";
    assert_eq!(faces(&doc_in(Scheme::Light, src)), faces(&doc(want)));
}

#[test]
fn the_rig_follows_the_scheme_and_so_does_the_seed() {
    let src = format!("lighting {{ ambient = 0.2 }}\nlighting light {{ ambient = 0.5 }}\n{PANEL}");
    let mut d = doc(&src);
    assert_eq!(d.lighting().ambient, 0.2);
    let s = d.scene(0.0, &mut FixedMetrics::default()).unwrap();
    assert_eq!(s.lighting.ambient, 0.2);

    d.set_scheme(Scheme::Light).unwrap();
    assert_eq!(d.lighting().ambient, 0.5, "the seed is still the dark one");
    let s = d.scene(0.0, &mut FixedMetrics::default()).unwrap();
    assert_eq!(s.lighting.ambient, 0.5);
}

#[test]
fn the_scheme_not_in_force_is_checked_at_load() {
    let e = Document::parse_strict("t.fui", format!("lighting light {{ ambeint = 0.5 }}\n{PANEL}"))
        .err()
        .expect("a misspelt field in the light rig");
    assert!(e.contains("ambeint"), "{e}");

    let e = Document::parse_strict("t.fui", format!("theme light {{ bg_pannel = {{ albedo = #808080 }} }}\n{PANEL}"))
        .err()
        .expect("a role that does not exist");
    assert!(e.contains("bg_pannel"), "{e}");
}

#[test]
fn a_palette_name_only_one_scheme_gives_is_refused() {
    let e = Document::parse_strict(
        "t.fui",
        "palette light { glow = { albedo = #808080 } }\nscene { size = (10px, 10px) }",
    )
    .err()
    .expect("a name the dark scheme does not have");
    assert!(e.contains("under dark there is no `glow`"), "{e}");

    // Given by both, it is a name every scheme has.
    let d = doc(
        "palette light { glow = { albedo = #808080 } }\npalette dark { glow = { albedo = #202020 } }\n\
         scene { size = (10px, 10px); finish = glow }",
    );
    let dark = faces(&d);
    let light = faces(&doc_in(Scheme::Light, "palette light { glow = { albedo = #808080 } }\npalette dark { glow = { albedo = #202020 } }\n\
         scene { size = (10px, 10px); finish = glow }"));
    assert_ne!(dark, light);
}

#[test]
fn only_three_blocks_take_a_scheme_and_only_two_schemes_exist() {
    let e = Document::parse_strict("t.fui", format!("theme sepia {{ }}\n{PANEL}")).err().expect("no sepia");
    assert!(e.contains("`sepia` is not a scheme"), "{e}");

    let e = Document::parse_strict("t.fui", format!("model light {{ x = 1 }}\n{PANEL}")).err().expect("a schemed model");
    assert!(e.contains("`model` is the same in every scheme"), "{e}");

    let e = Document::parse_strict("t.fui", "scene { size = (10px, 10px)\n stack light { } }")
        .err()
        .expect("a scheme inside the scene");
    assert!(e.contains("goes at the top level"), "{e}");
}

#[test]
fn a_reload_keeps_the_scheme_the_host_asked_for() {
    // Every host reloads through `Hosted`, so it is what carries the scheme
    // over, and no host has to remember to.
    let mut h = fairlightui_lang::Hosted::new(doc_in(Scheme::Light, PANEL));
    h.reload(doc(PANEL)).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.doc.scheme(), Scheme::Light, "the reloaded document went back to dark");
}

/// A document whose own scope will not evaluate costs its frames, not its
/// load, as it would had the mistake been made after it opened: the scheme
/// not in force says so at load, the one in force says so in each frame and
/// is lit by the prelude until one draws, and a reload of it is taken.
/// Strictly, it is refused.
#[test]
fn a_scope_that_will_not_evaluate_costs_the_frame_not_the_load() {
    // Endless, which only evaluating it finds.
    let broken = format!("palette light {{ face = {{ albedo = #808080 * (1 / 0) }} }}\npalette dark {{ face = {{ albedo = #202020 }} }}\n{PANEL}");
    let e = Document::parse_strict("t.fui", broken.clone()).err().expect("refused strictly");
    assert!(e.contains("finite"), "{e}");

    let mut d = Document::parse("t.fui", broken.clone()).unwrap_or_else(|e| panic!("{e}"));
    let said = d.take_warnings().concat();
    assert!(said.contains("finite") && said.contains("under light"), "{said}");
    assert!(d.scene(0.0, &mut FixedMetrics::default()).is_ok(), "the dark scheme draws");
    d.set_scheme(Scheme::Light).unwrap_or_else(|e| panic!("{e}"));
    let e = d.scene(0.0, &mut FixedMetrics::default()).err().expect("the light scheme does not");
    assert!(e.contains("finite"), "{e}");

    // A reload into the scheme that will not draw is taken: it is the fix
    // being tried, and its frames say what is wrong with it.
    let mut h = fairlightui_lang::Hosted::new(doc_in(Scheme::Light, PANEL));
    let generation = h.generation();
    h.reload(Document::parse("t.fui", broken).unwrap()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(h.generation(), generation + 1);
    h.frame(0.0, &mut FixedMetrics::default());
    assert!(h.error().is_some_and(|e| e.contains("finite")), "{:?}", h.error());
}
