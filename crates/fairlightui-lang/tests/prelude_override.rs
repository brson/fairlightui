//! A prelude given by `FAIRLIGHTUI_PRELUDE`, and the ones that are refused.
//!
//! A file of its own because it sets a variable the whole process reads, and
//! the tests of one file run on threads of one process. One test, so the
//! cases run in order.

use fairlightui_lang::Document;
use rmx::tempfile::tempdir;

const SCENE: &str = "scene { size = (10px, 10px) }";

#[test]
fn the_prelude_is_found_where_it_is_said_to_be_and_must_be_whole() {
    let dir = tempdir().expect("a temporary directory");
    let standard = std::fs::read_to_string(fairlightui_lang::doc::prelude_path()).expect("the prelude");
    let path = dir.path().join("prelude.fui");
    let with = |text: &str| {
        std::fs::write(&path, text).unwrap();
        // SAFETY: the one test in this process, and nothing else reads the
        // environment while it runs.
        unsafe { std::env::set_var("FAIRLIGHTUI_PRELUDE", &path) };
        Document::parse("t.fui", SCENE)
    };

    // Found there, and used: the rig is this one's.
    let d = with(&standard.replace("ambient = 0.14", "ambient = 0.33")).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.lighting().ambient, 0.33);
    assert!(d.files().any(|f| f.ends_with("prelude.fui")), "the prelude is not watched for edits");

    // Every field of the rig, or no document opens.
    let e = with(&standard.replace("  ao_radius = 2.3px\n", "")).err().expect("a missing rig field");
    assert!(e.contains("must give every field of the rig") && e.contains("ao_radius"), "{e}");

    // The four blocks and nothing else.
    let e = with(&format!("{standard}\nmodel {{ x = 1 }}")).err().expect("a prelude with a model");
    assert!(e.contains("and this one has `model`"), "{e}");

    // A mistake in it is said against its own file.
    let e = with(&standard.replace("albedo = #27272d", "albedo = 12px")).err().expect("a bad theme entry");
    assert!(e.contains("prelude.fui"), "{e}");
}
