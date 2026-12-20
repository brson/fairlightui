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
//! # Why it needs a window, and why you do not see one
//!
//! A *hidden* window is no use: an unmapped surface never reaches the faulting
//! path, so a test using one would pass whether or not the bug was there. What
//! is wanted is a real window that is mapped and drawn to, and that nobody has
//! to look at — which is a virtual display server rather than a hidden window.
//! These run under `xvfb-run`, so they belong to the ordinary suite instead of
//! being `#[ignore]`d out of it and forgotten.
//!
//! **The backend caveat, which is the whole reason this file exists.** Xvfb is
//! X11, and the bug above was Wayland's. Under Xvfb these cover the X11
//! teardown; the Wayland one needs a Wayland session, which is what
//! `just test-window` is for — it sets `FAIRLIGHTUI_TEST_SESSION_DISPLAY` and
//! these then use the display you are sitting in front of, window and all.
//!
//! On macOS there is no Xvfb, and no variable that says a display is there:
//! a logged-in Mac always has its window server, CI's runners included, so
//! these open their windows on it.
//!
//! Where there is no virtual server and no session, they skip rather than
//! fail: a machine without a display server has nothing to say about this.

use std::ffi::OsStr;
use std::process::Command;

/// How the viewer is given something to open a window on.
enum Display {
    /// A virtual X server of our own, which nobody sees.
    Virtual,
    /// Whatever the person running the tests is looking at.
    Session,
    None,
}

impl Display {
    fn name(&self) -> &'static str {
        match self {
            Display::Virtual => "a virtual X server",
            Display::Session => "the session display",
            Display::None => "nothing",
        }
    }
}

fn display() -> Display {
    // Asking for the session is deliberate, and is the only way to reach the
    // Wayland teardown these were written for.
    if std::env::var_os("FAIRLIGHTUI_TEST_SESSION_DISPLAY").is_some() {
        return match has_session() {
            true => Display::Session,
            false => Display::None,
        };
    }
    match which("xvfb-run") {
        true => Display::Virtual,
        // No virtual server: fall back to the session rather than skipping, so
        // that a developer without Xvfb still gets the coverage.
        false if has_session() => Display::Session,
        false => Display::None,
    }
}

fn has_session() -> bool {
    cfg!(target_os = "macos") || std::env::var_os("WAYLAND_DISPLAY").is_some() || std::env::var_os("DISPLAY").is_some()
}

fn which(program: &str) -> bool {
    Command::new(program)
        .arg("--help")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// Run the viewer, and hand back what it exited with and what it said.
///
/// `windowed` is false for the invocations that never open one -- `--dump`
/// writes a file and returns -- so they do not pay for a display they do not
/// use.
fn viewer(args: &[&str], windowed: bool) -> Option<std::process::Output> {
    let bin = env!("CARGO_BIN_EXE_fairlightui-view");
    if windowed {
        // Which of the three it took, so that `--nocapture` says whether this
        // run covered the X11 teardown or the Wayland one. A test that quietly
        // changes what it covers is worse than one that skips.
        eprintln!("shutdown: opening a window on {}", display().name());
    }
    let mut cmd = match (windowed, display()) {
        (false, _) => Command::new(bin),
        (true, Display::Virtual) => {
            let mut c = Command::new("xvfb-run");
            // `-a` takes the first free display number, so two of these can
            // run at once without agreeing on one.
            c.args(["-a", "--", bin]);
            // Winit prefers Wayland wherever `WAYLAND_DISPLAY` is set, and
            // would open on the desktop despite the X server we just made.
            c.env_remove("WAYLAND_DISPLAY");
            c
        }
        (true, Display::Session) => Command::new(bin),
        (true, Display::None) => {
            eprintln!("no display server and no xvfb-run; skipping");
            return None;
        }
    };
    cmd.args(args.iter().map(OsStr::new));
    Some(cmd.output().expect("spawn the viewer"))
}

/// A document to open, since the viewer has no scene of its own.
const COMPRESSOR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../fairlightui-lang/examples/compressor.fui");

fn assert_clean(out: &std::process::Output, what: &str) {
    assert!(
        out.status.success(),
        "the viewer exited with {:?} for {what}\nstderr:\n{}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn the_viewer_exits_without_a_segfault() {
    for args in [vec![COMPRESSOR, "--frames", "10"], vec![COMPRESSOR, "--frames", "10", "--size", "320x200"]] {
        let Some(out) = viewer(&args, true) else { return };
        assert_clean(&out, &format!("{args:?}"));
    }
}

#[test]
fn the_viewer_exits_cleanly_after_loading_a_scene_file() {
    let dir = rmx::tempfile::tempdir().expect("a temporary directory");
    let scene = dir.path().join("scene.flui");
    let path = scene.to_str().expect("a utf-8 path");

    // The dump opens no window, so it needs no display.
    let dumped = viewer(&[COMPRESSOR, "--dump", path], false).expect("the dump needs no display");
    assert_clean(&dumped, "--dump");

    let Some(out) = viewer(&[path, "--frames", "10"], true) else { return };
    assert_clean(&out, "loading a dumped scene");
}

#[test]
fn the_viewer_given_nothing_to_look_at_says_how_to_use_it() {
    let out = viewer(&[], false).expect("this opens no window");
    assert_eq!(out.status.code(), Some(2), "no file is a usage error");
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("no file to look at") && said.contains("--png"), "{said}");
}
