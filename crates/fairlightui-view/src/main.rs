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
use fairlightui_view::{Args, SceneFile};

/// `--check` on a file: say what is wrong with it, or that nothing is, and
/// return the exit status. Neither kind of file needs a window or a GPU.
fn check(path: &str, complete: bool) -> i32 {
    let said = if path.ends_with(".fui") {
        let mode = if complete { fairlightui_lang::Mode::Complete } else { fairlightui_lang::Mode::Lax };
        fairlightui_view::document::check(std::path::Path::new(path), mode)
    } else {
        fairlightui_view::scenefile::read(path).err().map(|e| format!("{path}: {e}\n")).into_iter().collect()
    };
    for s in &said {
        eprint!("{s}");
    }
    if said.is_empty() {
        println!("{path}: fine");
        0
    } else {
        1
    }
}

fn main() {
    let mut args = Args::parse(include_str!("usage.txt"));
    // The viewer is the host the sidebar was built for, so it is on unless
    // asked otherwise. Every other host built on `run_with` leaves it off.
    args.inspector.get_or_insert(true);
    // Asked of the machine rather than of a file, so it needs none.
    if args.caps {
        fairlightui_view::caps();
        return;
    }
    if args.check
        && let Some(path) = &args.scene
    {
        std::process::exit(check(path, args.complete));
    }
    match args.host.scene.take() {
        // `.fui` is what you write, `.flui` is what the renderer eats. One is
        // a document that is evaluated every frame; the other is an already
        // flattened scene.
        Some(path) if path.ends_with(".fui") => fairlightui_view::run_with(args, move |_| {
            DocumentApp::open(&path).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1);
            })
        }),
        Some(path) => fairlightui_view::run_with(args, move |_| SceneFile::open(&path)),
        None => {
            eprintln!("fairlightui-view: no file to look at\n\n{}\n{}", include_str!("usage.txt"), fairlightui_view::help());
            std::process::exit(2);
        }
    }
}
