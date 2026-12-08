//! Embed the viewer's own documents, its sidebar and browser, named as they
//! are from the repository's root, so that their `use`s of `../../../uilib/`
//! find the library among the embedded resources as they do in a checkout.

use std::path::Path;

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fairlightui_vio::embed::write_table(&src, "crates/fairlightui-view/src", "fui", "panels.rs");
}
