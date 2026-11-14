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
    Args::parse_from(list.iter().map(|s| s.to_string()), "")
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
fn a_positional_argument_is_a_scene_path() {
    // `run` rejects it and the viewer consults it; either way it must not be
    // mistaken for a flag's value.
    assert_eq!(args(&["--zoom", "2", "scene.flui"]).scene.as_deref(), Some("scene.flui"));
}

/// A scene with one identifiable rectangle, so two of them can be told apart.
fn scene_of(width: f32) -> fairlightui_io::Scene {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x3f3f3f)), |b| {
        b.leaf(Node::fill(Style::stack().at(0.0, 0.0).size(width, 10.0), Albedo::hex(0x9898a8)));
    });
    let layout = layout::solve(tree, Size::new(100.0, 100.0), &mut FixedMetrics::default());
    fairlightui_io::Scene::new(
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
    fairlightui_io::write(&path, &scene_of(20.0)).unwrap();

    let app = fairlightui_view::SceneFile::open(&path);
    let first = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();

    fairlightui_io::write(&path, &scene_of(60.0)).unwrap();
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
    fairlightui_io::write(&path, &scene_of(20.0)).unwrap();

    let app = fairlightui_view::SceneFile::open(&path);
    let good = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();

    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(app.scene(0.0, &mut FixedMetrics::default()).display.snapshot(), good);

    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(app.scene(0.0, &mut FixedMetrics::default()).display.snapshot(), good);
}
