//! Hosting a fairlightui application: a window, a PNG, or a scene file.
//!
//! An application is an [`App`]: state, a function from that state to a
//! [`Scene`], and a place to apply the
//! [`Action`](fairlightui_core::ui::Action)s the
//! toolkit emits. [`run`] supplies everything around it -- argument parsing,
//! the window, the swapchain, the fit, the glyph atlas, the event routing --
//! so a demo is the two functions that are actually about the UI:
//!
//! ```no_run
//! use fairlightui_core::prelude::*;
//! use fairlightui_core::text::TextMeasure;
//!
//! struct Mine { gain: f32 }
//!
//! impl fairlightui_view::App for Mine {
//!     fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
//!         # unimplemented!()
//!         // build, layout::solve, display::flatten, Scene::new
//!     }
//!     fn apply(&mut self, action: Action) {
//!         if let Action::SetValue { normalized, .. } = action { self.gain = normalized }
//!     }
//!     // One look, light or dark.
//!     fn scheme(&mut self, _scheme: fairlightui_view::Scheme) {}
//! }
//!
//! fairlightui_view::run(|| Mine { gain: 0.5 });
//! ```
//!
//! The app is made by a closure rather than handed over made, because it
//! lives on a thread of its own: its scenes are built there, and the
//! window's thread routes input to it and draws what it last built, so a
//! transition or a scroll does not wait for a build. A document is not
//! `Send`, so it has to be made where it lives.
//!
//! Every host built this way answers the same flags, so `--png` and `--frames`
//! make any demo runnable in CI without a display server, and `--zoom` works
//! on all of them.
//!
//! This exists as a library because the alternative was copying the window
//! module, which includes a drop-order constraint that segfaults when it is
//! got wrong (see `window::present::State`), and a copy is a copy of that too.
//!
//! # Layout
//!
//! - [`args`]: the flags every host answers.
//! - `window`: the window host -- routing input between the scene and the
//!   panels, placing the scene, and composing the frame.
//! - `headless`: `--check`, `--dump` and `--png`, which need no window.
//! - [`placement`]: where a scene is drawn and how it reaches the target.
//! - [`gpu`]: reaching the GPU, and `--caps`.
//! - [`scenefile`]: the `.flui` format, and [`SceneFile`], an app that is one.
//!
//! - [`compressor`]: the compressor, a fixture the tests and benchmarks draw.
//!
//! The viewer's panels, which the window host draws beside the scene when
//! there is an inspector. Each is a document with Rust behind it, hosted as
//! an app's is:
//!
//! - [`inspector`]: the viewer's own state -- the rig, the zoom, the
//!   sidebar's page -- which the window keeps, and the
//!   [`Command`](inspector::Command)s that change it.
//! - [`rig`]: the tables of the rig's fields and layers, `--rig`, `--layers`
//!   and PRINT RIG.
//! - [`sidebar`]: `inspector.fui` and its pages, and the controllers behind
//!   them, which show the inspector, the finish page and the lighting page
//!   and say what a gesture on them asks for.
//! - [`picker`]: the finish page's state: a surface picked in the scene, and
//!   edits to where its finish was written.
//! - [`lighting_page`]: the lighting page's state: the document's own rig,
//!   and edits to where each field is written.
//! - [`literals`]: what those two share: the tree of what a value was made
//!   of, and the edits of the literal chosen in it.
//! - [`browser`]: the scene's elements as a tree, `browser.fui`, and the
//!   controller behind it.
//! - [`scroll_list`]: the controller behind `scroll_list.fui`, the browser's
//!   lists, of which only the lines in view are drawn.
//! - [`mark`]: the browser's selection, outlined over the scene.
//! - [`panel`]: what the panels share: where their documents are and the
//!   scale they are drawn at.
//! - `overlay`: the app that draws the sidebar, the browser and the mark
//!   beside the viewed one, passes what one shows of another, and says what
//!   they ask of the window; and `Panels`, the window's hold on it.

pub mod args;
pub mod browser;
pub mod compressor;
pub mod gpu;
mod headless;
pub mod inspector;
pub mod lighting_page;
pub mod literals;
pub mod mark;
mod overlay;
pub mod panel;
pub mod picker;
pub mod placement;
pub mod rig;
pub mod scenefile;
pub mod scroll_list;
pub mod sidebar;
mod window;

pub use fairlightui_host::{App, NextFrame, Notice, Scene, Scheme, check, document, layout, text};

pub use args::{Args, FLAGS};
pub use gpu::caps;
pub use placement::Placement;
pub use scenefile::SceneFile;

use inspector::Inspector;
use rig::RigFlags;

/// Host the app `make` makes, parsing this process's arguments.
///
/// The whole of a demo app's `main`.
pub fn run<A: App + 'static>(make: impl FnOnce() -> A + Send + 'static) {
    let args = Args::parse("");
    if let Some(path) = &args.scene {
        eprintln!("unexpected argument: {path}");
        eprintln!("this program hosts its own scene; `fairlightui-view` is what opens a file");
        std::process::exit(2);
    }
    run_with(args, make);
}

/// Host the app `make` makes, with arguments already parsed.
///
/// `make` is called once: on this thread for `--check`, `--dump` and
/// `--png`, which need no window, and otherwise on the thread the app's
/// scenes are built on, which is not this one.
///
/// Call this from `main` before starting a thread of your own: on WSL it sets
/// an environment variable to reach the GPU, and that is only sound while the
/// program is still single-threaded.
pub fn run_with<A: App + 'static>(args: Args, make: impl FnOnce() -> A + Send + 'static) {
    if args.caps {
        caps();
        return;
    }
    gpu::prefer_hardware_driver();

    // The rig the flags asked for, read once and before anything renders.
    // Complaints go to stderr rather than stopping the program, which is the
    // judgment `--display` already makes about a flag out of a shell history.
    let (rig_flags, complaints) = RigFlags::parse(args.layers.as_deref(), args.rig.as_deref());
    for line in complaints {
        eprintln!("{line}");
    }

    if args.check || args.dump.is_some() || args.png.is_some() {
        return headless::run(&args, &rig_flags, make());
    }

    // `--zoom` is the opening zoom rather than only an opening size once
    // there is a control for it, and it is both: the window opens big enough
    // to show the scene at the zoom that was asked for.
    let inspector = args.inspector.unwrap_or(false).then(|| {
        let mut insp = Inspector {
            zoom: args.zoom,
            pixels: args.pixels,
            ui: args.ui_scale,
            scheme: args.scheme,
            ..Inspector::default()
        };
        insp.seed(&rig_flags);
        insp
    });
    window::run(args, make, inspector, rig_flags);
}
