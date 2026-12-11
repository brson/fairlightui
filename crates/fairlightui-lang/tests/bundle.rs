//! Documents read from a `Bundle`, as a host with no file system reads them.

use std::path::Path;

use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Bundle, Document, Hosted};

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");

/// `uilib/`, `swatches/palette/` and the swatch `name`, at the paths they have
/// in the checkout.
fn bundle_with_swatch(name: &str) -> Bundle {
    let mut b = Bundle::new();
    for dir in ["uilib", "swatches/palette"] {
        for entry in std::fs::read_dir(Path::new(ROOT).join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "fui") {
                continue;
            }
            let name = path.file_name().unwrap().to_str().unwrap().to_string();
            b.insert(format!("{dir}/{name}"), std::fs::read_to_string(&path).unwrap());
        }
    }
    let swatch = Path::new(ROOT).join("swatches").join(name);
    b.insert(format!("swatches/{name}"), std::fs::read_to_string(swatch).unwrap());
    b
}

/// The same document draws the same picture from a bundle as from disk, its
/// `use`s found by their paths relative to it.
#[test]
fn a_bundled_document_draws_what_the_file_does() {
    for name in ["controls.fui", "library.fui", "emissives.fui"] {
        let disk = Document::open_strict(Path::new(ROOT).join("swatches").join(name)).unwrap_or_else(|e| panic!("{e}"));
        let bundled = Document::open_in(bundle_with_swatch(name).fs(), format!("swatches/{name}"))
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(bundled.files().count() > 2, "{name} used nothing");
        assert_eq!(disk.files().count(), bundled.files().count(), "{name}");
        let scene = |d: &Document| {
            let s = d.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
            format!("{:?}", s.display)
        };
        assert_eq!(scene(&disk), scene(&bundled), "{name}");
    }
}

/// A `use` of a file that is not in the bundle says which, and where.
#[test]
fn a_file_not_in_the_bundle_is_named() {
    let mut b = Bundle::new();
    b.insert("demo.fui", "use \"lib/knob.fui\" as knob\nscene { size = (10px, 10px) }");
    let e = Document::open_in(b.fs(), "demo.fui").err().expect("a missing component");
    assert!(e.contains("cannot read `lib/knob.fui`") && e.contains("no such file") && e.contains("demo.fui:1"), "{e}");
}

/// A bundle starts from the prelude embedded in the crate, and nothing in it
/// changes, so a host never reloads it.
#[test]
fn a_bundle_has_the_prelude_and_never_reloads() {
    let doc = Document::parse_in(Bundle::new().fs(), "demo.fui", "scene { size = (10px, 10px) }")
        .unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(doc.files().collect::<Vec<_>>(), ["demo.fui", Bundle::PRELUDE_PATH]);
    let hosted = Hosted::new(doc);
    assert!(!hosted.changed());
}

/// A material's name is resolved in the file it is written in: a component
/// in a file of its own cannot name its user's material, and is handed it
/// as a value instead.
#[test]
fn a_component_file_names_only_its_own_materials_and_the_preludes() {
    let doc = |bar: &str, arg: &str| {
        let mut b = Bundle::new();
        b.insert("lib/bar.fui", bar.to_string());
        let main = format!(
            "use \"lib/bar.fui\" as bar\nmaterials {{ felt = {{ roughness = 0.95 }} }}\nscene {{ size = (40px, 40px); bar {{ {arg} }} }}"
        );
        let d = Document::parse_in(b.fs(), "demo.fui", main).unwrap_or_else(|e| panic!("{e}"));
        d.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
        d.take_warnings().concat()
    };
    let naming = "scene { size = (20px, 20px); stack { w = 4px; h = 4px; finish = { albedo = #808080, material = felt } } }";
    let said = doc(naming, "");
    assert!(said.contains("no material named `felt`"), "{said}");
    let handed = "props { m: material = lens }\nscene { size = (20px, 20px); stack { w = 4px; h = 4px; finish = { albedo = #808080, material = m } } }";
    assert_eq!(doc(handed, "m = felt"), "");
}
