//! Hosting a fairlightui application on the desktop: a window, a PNG, or a
//! scene file.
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
//! impl fairlightui_desktop::App for Mine {
//!     fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
//!         # unimplemented!()
//!         // build, layout::solve, display::flatten, Scene::new
//!     }
//!     fn apply(&mut self, action: Action) {
//!         if let Action::SetValue { normalized, .. } = action { self.gain = normalized }
//!     }
//!     // One look, light or dark.
//!     fn scheme(&mut self, _scheme: fairlightui_desktop::Scheme) {}
//!     fn text_scale(&mut self, _scale: f32) {}
//! }
//!
//! fairlightui_desktop::run(|_| Mine { gain: 0.5 });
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
//! A host may be dressed with [`Chrome`]
//! around the app's scene -- a viewer's panels -- which it draws, routes to
//! and places the scene by, knowing it only by that trait: see [`Dress`] and
//! [`run_dressed`]. `fairlightui-view` is the host dressed with the
//! inspector.
//!
//! # Layout
//!
//! - [`args`]: the flags every host answers.
//! - `window`: the window host -- routing input between the scene and the
//!   chrome, placing the scene, and composing the frame.
//! - `headless`: `--check`, `--dump` and `--png`, which need no window.
//! - [`placement`]: where a scene is drawn and how it reaches the target.
//! - [`gpu`]: reaching the GPU, and `--caps`.
//! - [`scenefile`]: the `.flui` format, and [`SceneFile`], an app that is one.

pub mod args;
pub mod gpu;
mod headless;
pub mod placement;
pub mod scenefile;
mod system;
mod window;

pub use fairlightui_host::{App, Link, Message, NextFrame, Notice, Scene, Scheme, check, document, layout, text};

pub use args::{Args, FLAGS};
pub use gpu::caps;
pub use placement::Placement;
pub use scenefile::SceneFile;

use fairlightui_core::lighting::Lighting;
use fairlightui_host::Front;
use fairlightui_host::chrome::Chrome;
use web_time::Instant;

/// What the chrome is made from: the app's front, which it may watch,
/// capture the clicks of and rewrite the source of; when its time counts
/// from; the scheme the host starts in; and a wake, which its threads call
/// whenever there is something to take, and which asks the window system
/// for a frame.
pub struct Dressing<'a> {
    pub viewed: &'a mut Front,
    pub start: Instant,
    pub scheme: Scheme,
    pub text_scale: f32,
    pub wake: Box<dyn Fn() + Send>,
}

/// What makes the chrome, once the app is running.
pub type MakeChrome = Box<dyn FnOnce(Dressing<'_>) -> Box<dyn Chrome>>;

/// What a host is dressed with beyond the app.
#[derive(Default)]
pub struct Dress {
    /// The chrome around the app's scene.
    pub chrome: Option<MakeChrome>,
    /// The lighting the scene is drawn under, from its own, where there is
    /// no chrome to say: in a window without one, and in a PNG.
    pub relight: Option<Box<dyn Fn(Lighting) -> Lighting>>,
}

impl Dress {
    fn relit(&self, lighting: Lighting) -> Lighting {
        self.relight.as_ref().map_or(lighting, |f| f(lighting))
    }
}

/// Host the app `make` makes, parsing this process's arguments.
///
/// The whole of a demo app's `main`.
pub fn run<A: App + 'static>(make: impl FnOnce(Link) -> A + Send + 'static) {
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
/// scenes are built on, which is not this one. It is given a [`Link`] to
/// that thread, for the app's other threads to send it what they have for
/// it; for a picture of one frame, [`Link::unheard`].
///
/// Call this from `main` before starting a thread of your own: on WSL it sets
/// an environment variable to reach the GPU, and that is only sound while the
/// program is still single-threaded.
pub fn run_with<A: App + 'static>(args: Args, make: impl FnOnce(Link) -> A + Send + 'static) {
    run_dressed(args, make, Dress::default());
}

/// Host the app `make` makes, with arguments already parsed, dressed with
/// `dress`; as [`run_with`] otherwise.
///
/// The chrome is made only for a window: `--check`, `--dump` and `--png`
/// show the scene alone.
pub fn run_dressed<A: App + 'static>(args: Args, make: impl FnOnce(Link) -> A + Send + 'static, dress: Dress) {
    if args.caps {
        caps();
        return;
    }
    gpu::prefer_hardware_driver();
    if args.check || args.dump.is_some() || args.png.is_some() {
        return headless::run(&args, &dress, make(Link::unheard()));
    }
    window::run(args, make, dress);
}
