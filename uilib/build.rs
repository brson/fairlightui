//! Embed the library's `.fui` files, and say whether this is a checkout.
//!
//! The library is this crate's own directory, so the files are named
//! `uilib/<name>`, as they are from the repository's root.
//!
//! A checkout is the repository this crate's directory is in, when it is in
//! one: its parent holds `.git`. A crate unpacked from the registry, or by
//! `cargo package` to verify it, has no `.git` above it. A build for another
//! target than the host's -- Windows from WSL, Android, the web -- runs where
//! the checkout's path means nothing, so it is told of no checkout either.

use std::path::Path;

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    fairlightui_vio::embed::write_table(dir, "uilib", "fui", "files.rs");

    let root = dir.parent().expect("a crate is in a directory");
    let native = std::env::var("TARGET").expect("TARGET") == std::env::var("HOST").expect("HOST");
    if native && root.join(".git").exists() {
        println!("cargo:rustc-env=FAIRLIGHTUI_CHECKOUT={}", root.display());
    }
}
