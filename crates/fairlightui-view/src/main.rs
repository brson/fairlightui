//! Look at a fairlightui scene.
//!
//! ```text
//! fairlightui-view panel.fui              open a window on a document
//! fairlightui-view scene.flui             open a window on a scene file
//! fairlightui-view --zoom 3               open it at three times its size
//! fairlightui-view --png out.png          render once, write a PNG, exit
//! ```
//!
//! There is no default scene: the viewer looks at a file. Everything here but
//! the choice of what to open with it lives in the library, so a demo app of
//! your own is the same program with a different [`App`](fairlightui_view::App).
//! See `botdocs/fairlightui-demos.md`.

use fairlightui_view::document::DocumentApp;
use fairlightui_view::{Args, FLAGS, SceneFile};

fn main() {
    let mut args = Args::parse(include_str!("usage.txt"));
    // The viewer is the host the sidebar was built for, so it is on unless
    // asked otherwise. Every other host built on `run_with` leaves it off.
    args.inspector.get_or_insert(true);
    match args.scene.take() {
        // `.fui` is what you write, `.flui` is what the renderer eats. One is
        // a document that is evaluated every frame; the other is an already
        // flattened scene.
        Some(path) if path.ends_with(".fui") => {
            fairlightui_view::run_with(args, DocumentApp::open(&path))
        }
        Some(path) => fairlightui_view::run_with(args, SceneFile::open(&path)),
        None => {
            eprintln!("fairlightui-view: no file to look at\n\n{}\n{FLAGS}", include_str!("usage.txt"));
            std::process::exit(2);
        }
    }
}
