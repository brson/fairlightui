//! Embed the inspector's documents, its sidebar, browser and mark, named as they
//! are from the repository's root, so that their `use`s of `../../../uilib/`
//! find the library among the embedded resources as they do in a checkout.

use std::path::Path;

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    fairlightui_vio::embed::write_table(&src, "crates/fairlightui-inspector/src", "fui", "panels.rs");
}
