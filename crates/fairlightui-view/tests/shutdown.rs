//! The viewer must exit cleanly.
//!
//! It did not. wgpu brings up every backend, so on Linux it holds a GLES/EGL
//! instance even when Vulkan was chosen, and dropping that calls
//! `eglTerminate`, which talks to the Wayland connection. Winit had already
//! closed it, so the process died in libwayland-client on the way out — a
//! use-after-free across two C libraries that neither Rust nor wgpu can see.
//!
//! Nothing in a normal test suite touches a shutdown path, so this spawns the
//! real binary, renders a few frames and insists on a zero exit status.
//!
//! **These open real windows, so they are `#[ignore]`d.** Run them with
//! `just test-window`, or `cargo test -p fairlightui-view -- --ignored`. A
//! hidden window is not an option: an unmapped surface does not reach the
//! faulting path, so a test using one would pass whether or not the bug was
//! present. They skip where there is no display server rather than failing.

use std::process::Command;

fn has_display() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
}

#[test]
#[ignore = "opens a window; run with --ignored or `just test-window`"]
fn the_viewer_exits_without_a_segfault() {
    if !has_display() {
        eprintln!("no display server; skipping");
        return;
    }
    for args in [vec!["--frames", "10"], vec!["--frames", "10", "--size", "320x200"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_fairlightui-view"))
            .args(&args)
            .output()
            .expect("spawn the viewer");
        assert!(
            out.status.success(),
            "viewer exited with {:?} for {args:?}\nstderr:\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
#[ignore = "opens a window; run with --ignored or `just test-window`"]
fn the_viewer_exits_cleanly_after_loading_a_scene_file() {
    if !has_display() {
        eprintln!("no display server; skipping");
        return;
    }
    let dir = std::env::temp_dir().join("fairlightui-shutdown-test");
    std::fs::create_dir_all(&dir).unwrap();
    let scene = dir.join("scene.flui");

    let dumped = Command::new(env!("CARGO_BIN_EXE_fairlightui-view"))
        .args(["--dump", scene.to_str().unwrap()])
        .output()
        .expect("spawn");
    assert!(dumped.status.success(), "dump failed");

    let out = Command::new(env!("CARGO_BIN_EXE_fairlightui-view"))
        .args([scene.to_str().unwrap(), "--frames", "10"])
        .output()
        .expect("spawn");
    assert!(
        out.status.success(),
        "viewer exited with {:?}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let _ = std::fs::remove_file(&scene);
}
