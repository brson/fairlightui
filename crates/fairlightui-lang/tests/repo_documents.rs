//! Every document in the repository loads strictly and draws a frame with
//! nothing said.
//!
//! The examples, the swatches and the library are what the language is used
//! for, and a change that tightens a rule can break one that no other test
//! opens: the nonogram board counted `0 .. model.n / 5`, which stopped being
//! a count when a number with no unit stopped being whole.

use std::path::{Path, PathBuf};

use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::Document;

/// Where the documents are, from the repository's root.
const PLACES: &[&str] = &["swatches", "uilib", "crates"];

/// Every `.fui` file under `dir`, but in `target`.
fn documents(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
        .map(|e| e.expect("a directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() && path.file_name().is_some_and(|n| n != "target") {
            documents(&path, out);
        } else if path.extension().is_some_and(|x| x == "fui") {
            out.push(path);
        }
    }
}

/// What loading `path` strictly and drawing a frame of it said, or nothing.
fn said(path: &Path) -> String {
    let doc = match Document::open_strict(path) {
        Ok(doc) => doc,
        Err(e) => return e,
    };
    let frame = doc.scene(0.0, &mut FixedMetrics::default()).err().unwrap_or_default();
    format!("{frame}{}", doc.take_warnings().concat())
}

#[test]
fn every_document_in_the_repository_draws_with_nothing_said() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = Vec::new();
    for place in PLACES {
        documents(&root.join(place), &mut paths);
    }
    let mut drawn = 0;
    let mut failures = Vec::new();
    for path in &paths {
        let src = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
        // Definitions and the prelude draw nothing, and are read by the
        // documents that use them.
        let ast = fairlightui_lang::parse::parse(&src).unwrap_or_else(|d| panic!("{}", d.render(&path.display().to_string(), &src)));
        if ast.scene.is_none() {
            continue;
        }
        drawn += 1;
        let said = said(path);
        if !said.is_empty() {
            failures.push(format!("{}:\n{said}", path.display()));
        }
    }
    println!("{drawn} documents drawn");
    assert!(drawn >= 30, "only {drawn} documents found under {}", root.display());
    assert!(failures.is_empty(), "{} of {drawn} said something:\n{}", failures.len(), failures.join("\n"));
}
