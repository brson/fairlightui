//! Write every swatch and `uilib/` file into `$OUT_DIR/files.rs`, for the
//! demo's bundle: an app has no checkout to read them from.

use std::fmt::Write as _;
use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = String::from("pub const FILES: &[(&str, &str)] = &[\n");
    for dir in ["swatches", "uilib"] {
        let dir_path = root.join(dir);
        println!("cargo:rerun-if-changed={}", dir_path.display());
        let mut names: Vec<_> = std::fs::read_dir(&dir_path)
            .expect("read a bundled directory")
            .map(|e| e.expect("a directory entry").file_name().into_string().expect("a UTF-8 file name"))
            .filter(|n| n.ends_with(".fui"))
            .collect();
        names.sort();
        for name in names {
            let full = dir_path.join(&name).canonicalize().expect("a bundled file");
            writeln!(out, "    ({:?}, include_str!({:?})),", format!("{dir}/{name}"), full.display().to_string())
                .expect("write to a string");
        }
    }
    out.push_str("];\n");
    let dest = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("files.rs");
    std::fs::write(dest, out).expect("write files.rs");
}
