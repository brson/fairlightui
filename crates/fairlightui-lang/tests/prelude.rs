//! The prelude: what every document starts from, read from `uilib/prelude.fui`.

use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::Document;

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
fn a_document_material_of_a_standard_name_shadows_it_there_only() {
    // A name is resolved where it is written, so the document's
    // `matte_plastic` is what the document names, and the prelude's theme,
    // written in the prelude, keeps the prelude's.
    let d = doc(
        "materials { matte_plastic = { roughness = 0.2, specular = 0.9 } }\n\
         scene { size = (10px, 10px); finish = theme.bg_panel\n\
           stack { w = 4px; h = 4px; finish = { albedo = #808080, material = matte_plastic } } }",
    );
    let standard = doc("scene { size = (10px, 10px) }");
    let prelude = standard.materials().find("matte_plastic").expect("the prelude's");
    let [theme, own] = faces(&d)[..] else { panic!("two faces") };
    assert_eq!(theme.material, prelude, "the theme's surface is the prelude's plastic");
    assert_ne!(own.material, prelude, "the document's names its own");
    let m = d.materials().get(own.material);
    assert_eq!((m.roughness, m.specular), (0.2, 0.9));
    assert_eq!(d.materials().len(), standard.materials().len() + 1, "an entry for each definition");
}

#[test]
fn an_element_with_no_finish_follows_the_documents_theme() {
    // A `text` with no finish is drawn in `theme.text_label`, and that is the
    // theme in force rather than the prelude's: a `theme` block restyles the
    // defaults as well as the components.
    let d = doc(
        "theme { text_label = { albedo = #304050, material = default } }\n\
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
    assert!(e.contains("knob_surface"), "the roles that exist are not listed: {e}");
}
