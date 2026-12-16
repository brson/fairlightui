//! The scene-file app: a `.flui` file re-read every frame, which is the
//! hot-reload loop, and the last good scene kept over a half-written one.

use fairlightui_core::geom::Size;
use fairlightui_core::prelude::*;
use fairlightui_desktop::App;
use rmx::tempfile;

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
    fairlightui_desktop::scenefile::write(&path, &scene_of(20.0)).unwrap();

    let app = fairlightui_desktop::SceneFile::open(&path);
    let first = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();

    fairlightui_desktop::scenefile::write(&path, &scene_of(60.0)).unwrap();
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
    fairlightui_desktop::scenefile::write(&path, &scene_of(20.0)).unwrap();

    let app = fairlightui_desktop::SceneFile::open(&path);
    let good = app.scene(0.0, &mut FixedMetrics::default()).display.snapshot();

    let bytes = std::fs::read(&path).unwrap();
    std::fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
    assert_eq!(app.scene(0.0, &mut FixedMetrics::default()).display.snapshot(), good);

    std::fs::write(&path, &bytes).unwrap();
    assert_eq!(app.scene(0.0, &mut FixedMetrics::default()).display.snapshot(), good);
}
