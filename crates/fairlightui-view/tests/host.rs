//! The host around an application: arguments, and the scene-file app.
//!
//! Neither needs a window. What is being checked is the plumbing every demo
//! app inherits from [`fairlightui_view::run`], because a demo that opens at
//! the wrong size or silently shows a stale scene is worse than one that does
//! not open.

use fairlightui_core::geom::Size;
use fairlightui_core::prelude::*;
use fairlightui_view::{App, Args};
use rmx::tempfile;

fn args(list: &[&str]) -> Args {
    try_args(list).unwrap_or_else(|e| panic!("{e}"))
}

fn try_args(list: &[&str]) -> Result<Args, String> {
    Args::parse_from(list.iter().map(|s| s.to_string()), "")
}

#[test]
fn a_flag_without_its_value_is_refused_rather_than_skipped() {
    // `--dump` last, with no file, used to leave the dump unasked for, and the
    // viewer opened a window instead of writing one.
    for flag in ["--png", "--dump", "--layers", "--rig", "--display", "--zoom", "--size", "--frames", "--gamma", "--ui-scale", "--scheme", "--view"] {
        let e = try_args(&["panel.fui", flag]).err().unwrap_or_else(|| panic!("`{flag}` with nothing after it"));
        assert!(e.contains(flag) && e.contains("needs a value"), "{e}");
        // And another flag where its value should be is the same mistake.
        let e = try_args(&[flag, "--caps"]).err().unwrap_or_else(|| panic!("`{flag} --caps`"));
        assert!(e.contains("needs a value"), "{e}");
    }
}

#[test]
fn timing_is_a_flag_and_off_unless_asked() {
    assert!(!args(&["panel.fui"]).timing);
    assert!(args(&["panel.fui", "--timing"]).timing);
    assert!(fairlightui_view::FLAGS.contains("--timing"), "and `--help` says so");
}

#[test]
fn the_view_is_lit_unless_asked_for_the_heights() {
    use fairlightui_gpu::View;
    assert_eq!(args(&["panel.fui"]).view, View::Lit);
    assert_eq!(args(&["panel.fui", "--view", "height"]).view, View::Height);
    assert_eq!(args(&["panel.fui", "--view", "lit"]).view, View::Lit);
    let e = try_args(&["--view", "normals"]).unwrap_err();
    assert!(e.contains("`--view` is `lit` or `height`"), "{e}");
    assert!(fairlightui_view::FLAGS.contains("--view"), "and `--help` says so");
}

#[test]
fn a_value_that_does_not_read_is_refused_and_one_out_of_range_ignored() {
    let e = try_args(&["--zoom", "big"]).expect_err("a zoom that is not a number");
    assert!(e.contains("`big` is not one"), "{e}");
    let e = try_args(&["--size", "100by50"]).expect_err("a size that is not WxH");
    assert!(e.contains("WIDTHxHEIGHT"), "{e}");
    // A negative number is a value, not a flag.
    assert_eq!(args(&["--zoom", "-2"]).zoom, args(&[]).zoom);
}

#[test]
fn an_unknown_flag_is_refused_rather_than_opened_as_a_file() {
    let e = try_args(&["--chek", "panel.fui"]).expect_err("a misspelt flag");
    assert!(e.contains("no flag `--chek`"), "{e}");
    assert!(args(&["--check", "panel.fui"]).check);
}

#[test]
fn check_says_what_is_wrong_with_a_document_and_nothing_about_a_good_one() {
    let check = |p: &std::path::Path| fairlightui_view::document::check(p, fairlightui_lang::Mode::Strict);
    let dir = tempfile::tempdir().expect("a temporary directory");
    let good = dir.path().join("good.fui");
    std::fs::write(&good, "scene { size = (10px, 10px); finish = theme.bg_panel }").unwrap();
    assert_eq!(check(&good), Vec::<String>::new());
    // Found loading it.
    let broken = dir.path().join("broken.fui");
    std::fs::write(&broken, "scene { size = (10px, 10px)").unwrap();
    assert_eq!(check(&broken).len(), 1);
    // Found only by building a frame, which is why `--check` builds one.
    let wrong = dir.path().join("wrong.fui");
    std::fs::write(&wrong, "palette { p = { albedo = #202020 } }\nscene { size = (10px, 10px); stack { size = 4px; finish = p * \"x\" } }").unwrap();
    let said = check(&wrong);
    assert!(!said.is_empty(), "a frame that cannot be built passed");
    assert!(!check(&dir.path().join("missing.fui")).is_empty());
}

/// A host of its own, checked: what it says building a first frame in each
/// scheme, which a frame that fails and a mistake repaired are faults in.
#[test]
fn checking_a_host_fails_on_what_its_frame_said() {
    use fairlightui_view::document::DocumentApp;
    let dir = tempfile::tempdir().expect("a temporary directory");
    let mut metrics = fairlightui_core::text::FixedMetrics::default();
    let good = dir.path().join("good.fui");
    std::fs::write(&good, "scene { size = (10px, 10px); finish = theme.bg_panel }").unwrap();
    let said = fairlightui_view::check(&mut DocumentApp::open(&good).unwrap(), &mut metrics);
    assert!(!said.iter().any(|n| n.is_fault()), "{said:?}");

    let wrong = dir.path().join("wrong.fui");
    std::fs::write(&wrong, "palette { p = { albedo = #202020 } }\nscene { size = (10px, 10px); stack { size = 4px; finish = p * \"x\" } }").unwrap();
    let said = fairlightui_view::check(&mut DocumentApp::open(&wrong).unwrap(), &mut metrics);
    assert!(said.iter().any(|n| n.is_fault()), "a frame that cannot be built passed: {said:?}");
}

#[test]
fn a_scene_opens_at_the_size_it_was_designed_for() {
    // Not a default window size, and not scaled to the display: the scene
    // declares what it was drawn for and that is what opens.
    let natural = Size::new(840.0, 408.0);
    assert_eq!(args(&[]).target(natural), (840, 408));
}

#[test]
fn zoom_multiplies_and_size_overrides_it() {
    let natural = Size::new(840.0, 408.0);
    assert_eq!(args(&["--zoom", "3"]).target(natural), (2520, 1224));
    assert_eq!(args(&["--zoom", "3", "--size", "100x50"]).target(natural), (100, 50));
}

#[test]
fn a_zoom_that_would_collapse_the_window_is_ignored() {
    let natural = Size::new(840.0, 408.0);
    assert_eq!(args(&["--zoom", "0"]).target(natural), (840, 408));
    assert_eq!(args(&["--zoom", "-2"]).target(natural), (840, 408));
}

#[test]
fn the_output_flags_are_read() {
    let a = args(&["--png", "out.png", "--dump", "out.flui", "--frames", "30", "--caps"]);
    assert_eq!(a.png.as_deref(), Some("out.png"));
    assert_eq!(a.dump.as_deref(), Some("out.flui"));
    assert_eq!(a.frames, Some(30));
    assert!(a.caps);
}

#[test]
fn the_sidebar_flags_are_read() {
    let a = args(&["--inspector", "--ui-scale", "1.5", "--layers", "100000", "--rig", "exposure=2"]);
    assert_eq!(a.inspector, Some(true));
    assert_eq!(a.ui_scale, 1.5);
    assert_eq!(a.layers.as_deref(), Some("100000"));
    assert_eq!(a.rig.as_deref(), Some("exposure=2"));
    // Three states, not two: the viewer defaults it on and every other host
    // leaves it off, so "not asked" has to be distinguishable.
    assert_eq!(args(&[]).inspector, None);
    assert_eq!(args(&["--no-inspector"]).inspector, Some(false));
    // A scale that would collapse the sidebar is ignored, like --zoom's.
    assert_eq!(args(&["--ui-scale", "0"]).ui_scale, args(&[]).ui_scale);
    assert_eq!(args(&["--ui-scale", "-2"]).ui_scale, args(&[]).ui_scale);
}

#[test]
fn the_presentation_flags_are_read() {
    let a = args(&["--sdr", "--display", "DISPLAY2"]);
    assert!(a.sdr);
    assert_eq!(a.display.as_deref(), Some("DISPLAY2"));
    // Absent, they are absent: `--display` falls back to the environment, and
    // it must be able to tell "not asked" from "asked for something".
    let a = args(&[]);
    assert!(!a.sdr);
    assert_eq!(a.display, None);
}

#[test]
fn the_scheme_flag_is_read() {
    use fairlightui_view::Scheme;
    assert_eq!(args(&["--scheme", "light"]).scheme, Some(Scheme::Light));
    assert_eq!(args(&["--scheme", "dark"]).scheme, Some(Scheme::Dark));
    // Absent, the window system decides, which is not the same as dark.
    assert_eq!(args(&[]).scheme, None);
    let e = try_args(&["--scheme", "sepia"]).err().expect("no sepia");
    assert!(e.contains("`light` or `dark`"), "{e}");
}

#[test]
fn a_positional_argument_is_a_scene_path() {
    // `run` rejects it and the viewer consults it; either way it must not be
    // mistaken for a flag's value.
    assert_eq!(args(&["--zoom", "2", "scene.flui"]).scene.as_deref(), Some("scene.flui"));
}

/// A scene with one identifiable rectangle, so two of them can be told apart.
fn scene_of(width: f32) -> fairlightui_core::scene::Scene {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x3f3f3f)), |b| {
        b.leaf(Node::fill(Style::stack().at(0.0, 0.0).size(width, 10.0), Albedo::hex(0x9898a8)));
    });
    let layout = layout::solve(tree, Size::new(100.0, 100.0), &mut FixedMetrics::default());
    fairlightui_core::scene::Scene::new(
        display::flatten(tree, &layout),
        fairlightui_core::material::MaterialTable::new(),
        Lighting::STUDIO,
    )
}

#[test]
fn a_scene_file_is_re_read_every_frame() {
    // This is the hot-reload loop: leave the viewer open, rewrite the file.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.flui");
    fairlightui_view::scenefile::write(&path, &scene_of(20.0)).unwrap();

    let app = fairlightui_view::SceneFile::open(&path);
    let first = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();

    fairlightui_view::scenefile::write(&path, &scene_of(60.0)).unwrap();
    let second = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();
    assert_ne!(first, second, "the file changed and the scene did not follow");
}

#[test]
fn a_half_written_file_shows_the_last_good_scene() {
    // A generator rewriting the file is not atomic, so a frame can land on a
    // truncated one. Showing the previous scene is the only answer that is not
    // a lie about what the file contains -- and in particular it must not fall
    // back to some other scene, which is how a dump once rendered as something
    // else entirely.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("scene.flui");
    fairlightui_view::scenefile::write(&path, &scene_of(20.0)).unwrap();

    let app = fairlightui_view::SceneFile::open(&path);
    let good = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();

    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(app.scene(0.0, &mut FixedMetrics::default()).display.snapshot(), good);

    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(app.scene(0.0, &mut FixedMetrics::default()).display.snapshot(), good);
}

#[test]
fn caps_needs_no_file() {
    // It is a question about the machine, and the viewer used to ask for a
    // file before it read the flag, so `fairlightui-view --caps` said "no file
    // to look at" and nothing else.
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_fairlightui-view"))
        .arg("--caps")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .output()
        .expect("the viewer runs");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{}{said}", String::from_utf8_lossy(&out.stderr));
    assert!(said.starts_with("adapters:"), "{said}");
}
