//! The prelude: what every document starts from, read from `uilib/prelude.fui`.
//!
//! See `botdocs/proposal-everything-in-fui.md`.

use std::path::PathBuf;

use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::Document;
use rmx::tempfile::tempdir;

fn doc(src: &str) -> Document {
    Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}"))
}

/// The finish of every box a frame draws, in order.
fn faces(d: &Document) -> Vec<Finish> {
    let mut m = FixedMetrics::default();
    let s = d.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}"));
    s.display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { finish, .. } => Some(*finish),
            _ => None,
        })
        .collect()
}

#[test]
fn the_prelude_rig_is_what_a_document_with_none_is_lit_by() {
    // And held to `Lighting::STUDIO`, which is the same rig written out for
    // code with no document to read it from: the renderer's tests, mostly.
    // Change one and this says to change the other.
    let d = doc("scene { size = (10px, 10px) }");
    assert_eq!(*d.lighting(), Lighting::STUDIO);
    // And a document's block overrides it field by field.
    let d = doc("lighting { ambient = 0.3 }\nscene { size = (10px, 10px) }");
    assert_eq!(*d.lighting(), Lighting { ambient: 0.3, ..Lighting::STUDIO });
}

#[test]
fn a_document_material_of_a_standard_name_replaces_it() {
    // It used to be accepted and never used: lookup took the first entry of a
    // name, which was the standard one. It is replaced where it stands now,
    // so every finish naming it, the theme's included, is the document's.
    let d = doc(
        "materials { matte_plastic = { roughness = 0.2, specular = 0.9 } }\n\
         scene { size = (10px, 10px); finish = theme.bg_panel }",
    );
    let standard = doc("scene { size = (10px, 10px) }");
    let id = d.materials().find("matte_plastic").expect("still named");
    assert_eq!(
        Some(id),
        standard.materials().find("matte_plastic"),
        "it moved, and the theme's finishes with it would point elsewhere"
    );
    let m = d.materials().get(id);
    assert_eq!((m.roughness, m.specular), (0.2, 0.9));
    assert_eq!(d.materials().len(), standard.materials().len(), "it was added rather than replaced");
    // And the theme's surface made of it is the replacement.
    assert_eq!(faces(&d)[0].material, id);
}

#[test]
fn the_prelude_palette_is_in_every_files_scope_beneath_its_own() {
    let dir = tempdir().expect("a temporary directory");
    std::fs::write(
        dir.path().join("plate.fui"),
        "scene { size = (10px, 10px); stack { size = 10px; finish = steel } }",
    )
    .unwrap();
    let main: PathBuf = dir.path().join("main.fui");
    std::fs::write(
        &main,
        "use \"plate.fui\" as plate\n\
         palette { gold = { albedo = #102030 } }\n\
         scene { size = (30px, 10px)\n row {\n\
           stack { size = 10px; finish = gold }\n\
           stack { size = 10px; finish = copper }\n\
           plate { }\n } }",
    )
    .unwrap();
    let d = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    let drawn = faces(&d);
    let prelude = doc(
        "scene { size = (20px, 10px); row { stack { size = 10px; finish = copper }\n\
         stack { size = 10px; finish = steel } } }",
    );
    let want = faces(&prelude);
    // The document's own `gold` shadows the prelude's.
    assert_eq!(drawn[0].solid(), fairlightui_core::color::Color::hex(0x102030));
    // The prelude's `copper` in the document, and its `steel` in a component.
    assert_eq!(drawn[1], want[0]);
    assert_eq!(drawn[2], want[1]);
}

#[test]
fn an_element_with_no_finish_follows_the_documents_theme() {
    // A `text` with no finish is drawn in `theme.text_label`, and that is the
    // theme in force rather than the prelude's: a `theme` block restyles the
    // defaults as well as the components.
    let d = doc(
        "theme { text_label = { albedo = #304050, material = satin_paint } }\n\
         scene { size = (40px, 10px); text { content = \"A\" } }",
    );
    let mut m = FixedMetrics::default();
    let s = d.scene(0.0, &mut m).unwrap();
    let finish = s
        .display
        .cmds
        .iter()
        .find_map(|c| match c {
            Cmd::Text { finish, .. } => Some(*finish),
            _ => None,
        })
        .expect("a text");
    assert_eq!(finish.solid(), fairlightui_core::color::Color::hex(0x304050));
}

#[test]
fn a_theme_block_restyles_roles_and_adds_none() {
    let e = Document::parse_strict(
        "t.fui",
        "theme { bg_danger = { albedo = #400000 } }\nscene { size = (10px, 10px) }",
    )
    .err()
    .expect("a role the prelude does not declare");
    assert!(e.contains("the theme has no `bg_danger`"), "{e}");
    assert!(e.contains("accent_input"), "the roles that exist are not listed: {e}");
}
