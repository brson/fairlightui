//! The resources are where `FAIRLIGHTUI_RESOURCES` says, and the checkout's
//! by default in a checkout.
//!
//! `just test` runs the suite in both modes, so this says which one a run is
//! in, and fails if it is not the one asked for.

use std::path::Path;

use fairlightui_lang::files::{self, Resources, PRELUDE, PRELUDE_PATH};

#[test]
fn the_resources_are_where_they_are_said_to_be() {
    let fs = files::standard().unwrap();
    let prelude = Path::new(PRELUDE_PATH);
    assert_eq!(fs.read_to_string(prelude).unwrap(), PRELUDE);
    let stamped = fs.modified(prelude).unwrap();
    match std::env::var("FAIRLIGHTUI_RESOURCES").as_deref() {
        Ok("embedded") => {
            assert_eq!(Resources::from_env(), Resources::Embedded);
            assert_eq!(stamped, None, "an embedded prelude has a time");
        }
        Ok("") | Err(_) => {
            let checkout = fairlightui_uilib::CHECKOUT.expect("the suite is built from a checkout");
            assert_eq!(Resources::from_env(), Resources::Dir(checkout.into()));
            assert!(stamped.is_some(), "the checkout's prelude has no time, so would never reload");
        }
        Ok(dir) => assert_eq!(Resources::from_env(), Resources::Dir(dir.into())),
    }
}

/// A document opened from the host uses its prelude from the resources, so
/// one outside any checkout still has one.
#[test]
fn a_document_anywhere_has_the_prelude() {
    let dir = rmx::tempfile::tempdir().unwrap();
    let path = dir.path().join("lone.fui");
    std::fs::write(&path, "scene { size = (10px, 10px) }").unwrap();
    let doc = fairlightui_lang::Document::open_strict(&path).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc.files().collect::<Vec<_>>(), [path.to_str().unwrap(), PRELUDE_PATH]);
}
