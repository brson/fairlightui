//! A prelude given by `FAIRLIGHTUI_PRELUDE`, and the ones that are refused.
//!
//! A file of its own because it sets a variable the whole process reads, and
//! the tests of one file run on threads of one process. One test, so the
//! cases run in order.

use fairlightui_core::color::Color;
use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::Document;
use rmx::tempfile::tempdir;

const SCENE: &str = "scene { size = (10px, 10px) }";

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

#[test]
fn the_prelude_is_found_where_it_is_said_to_be_and_must_be_whole() {
    let dir = tempdir().expect("a temporary directory");
    let standard = std::fs::read_to_string(fairlightui_lang::files::prelude_path()).expect("the prelude");
    let path = dir.path().join("prelude.fui");
    let with = |text: &str| {
        std::fs::write(&path, text).unwrap();
        // SAFETY: the one test in this process, and nothing else reads the
        // environment while it runs.
        unsafe { std::env::set_var("FAIRLIGHTUI_PRELUDE", &path) };
        Document::parse("t.fui", SCENE)
    };

    // Found there, and used: the rig is this one's. The lines edited are
    // checked to be there, so a change to the prelude cannot make an edit
    // silently do nothing.
    let (ambient, ao_radius) = ("  ambient = 0.14\n", "  ao_radius = 5.0px\n");
    assert!(standard.contains(ambient) && standard.contains(ao_radius), "the prelude's rig changed");
    let d = with(&standard.replace(ambient, "  ambient = 0.33\n")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.lighting().ambient, 0.33);
    assert!(d.files().any(|f| f.ends_with("prelude.fui")), "the prelude is not watched for edits");

    // Every field of the rig, or no document opens.
    let e = with(&standard.replace(ao_radius, "")).err().expect("a missing rig field");
    assert!(e.contains("must give every field of the rig") && e.contains("ao_radius"), "{e}");

    // The four blocks and nothing else.
    let e = with(&format!("{standard}\nmodel {{ x: number = 1 }}")).err().expect("a prelude with a model");
    assert!(e.contains("and this one has `model`"), "{e}");

    // A palette in it is in every file's scope, beneath that file's own:
    // shadowed in the document that declares the name, and seen in a
    // component that does not.
    let palette = "palette {\n  steel = { albedo = #c8c8c8, material = anodised_aluminium }\n  \
                   gold = { albedo = #d8b45a }\n}\n";
    std::fs::write(&path, format!("{standard}\n{palette}")).unwrap();
    std::fs::write(dir.path().join("plate.fui"), "scene { size = (10px, 10px); stack { size = 10px; finish = steel } }")
        .unwrap();
    let main = dir.path().join("main.fui");
    std::fs::write(
        &main,
        "use \"plate.fui\" as plate\n\
         palette { gold = { albedo = #102030 } }\n\
         scene { size = (30px, 10px)\n row {\n\
           stack { size = 10px; finish = gold }\n\
           plate { }\n } }",
    )
    .unwrap();
    let d = Document::open_strict(&main).unwrap_or_else(|e| panic!("{e}"));
    let drawn = faces(&d);
    assert_eq!(drawn[0].solid(), Color::hex(0x102030), "the document's own `gold` does not shadow the prelude's");
    assert_eq!(drawn[1].solid(), Color::hex(0xc8c8c8), "the prelude's `steel` is not seen in a component");
    assert_eq!(Some(drawn[1].material), d.materials().find("anodised_aluminium"));

    // A mistake in it is said against its own file.
    let e = with(&standard.replace("albedo = #27272d", "albedo = 12px")).err().expect("a bad theme entry");
    assert!(e.contains("prelude.fui"), "{e}");

    // A role is a role in every scheme, or a component asking for it would
    // get nothing in the one that left it out.
    let e = with(&format!("{standard}\ntheme dark {{ glow = {{ albedo = #808080 }} }}\n")).err().expect("a dark-only role");
    assert!(e.contains("`glow` is given for dark and not light"), "{e}");

    // And the rig is whole in every scheme.
    let e = with(&format!("{}\nlighting dark {{ ao_radius = 5px }}\n", standard.replace(ao_radius, "")))
        .err()
        .expect("a rig whole only in the dark");
    assert!(e.contains("under light is missing ao_radius"), "{e}");
}
