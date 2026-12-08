//! The embedded library must be the directory it was built from.

use std::path::Path;

#[test]
fn the_embedded_library_is_the_tree() {
    let said = fairlightui_vio::embed::differences(fairlightui_uilib::FILES, Path::new(env!("CARGO_MANIFEST_DIR")), "uilib", "fui");
    assert!(said.is_empty(), "{}", said.join("\n"));
    assert!(fairlightui_uilib::FILES.iter().any(|(n, _)| *n == "uilib/prelude.fui"));
}
