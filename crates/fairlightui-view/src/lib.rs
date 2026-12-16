//! The fairlightui viewer: the desktop host, `fairlightui-desktop`, dressed
//! with the inspector, `fairlightui-inspector`.
//!
//! Neither knows the other. The desktop host draws whatever
//! [`Chrome`] it is dressed with around the
//! app it shows, and the inspector is chrome, written against
//! `fairlightui-host` alone; this is where the two meet. It adds the
//! inspector's flags to the host's -- `--inspector`, `--ui-scale`, `--rig`
//! and `--layers` -- and [`run`] and [`run_with`], which host an app as
//! `fairlightui_desktop`'s do, with the inspector beside it when asked for.
//!
//! A demo app's `main` is `fairlightui_view::run(|| MyApp::new())`; see
//! `fairlightui_desktop` for what an app is and what the host does with it.
//!
//! - [`compressor`]: the compressor, a fixture the tests and benchmarks draw.

pub mod compressor;

pub use fairlightui_desktop::{App, NextFrame, Notice, Placement, Scene, SceneFile, Scheme, caps, check, document, layout, placement, scenefile, text};

use fairlightui_desktop::{Dress, Dressing};
use fairlightui_host::chrome::Chrome;
use fairlightui_inspector::Panels;
use fairlightui_inspector::inspector::{DEFAULT_UI_SCALE, Inspector};
use fairlightui_inspector::rig::RigFlags;

/// The flags the viewer adds to the host's, for a `--help` message; see
/// [`help`] for both.
pub const FLAGS: &str = include_str!("flags.txt");

/// Every flag the viewer answers: its own, then the host's.
pub fn help() -> String {
    format!("{FLAGS}{}", fairlightui_desktop::FLAGS)
}

/// What the flags parsed to: the host's, and the inspector's.
///
/// Derefs to the host's, which is most of them.
#[derive(Clone, Debug)]
pub struct Args {
    pub host: fairlightui_desktop::Args,
    /// Open with the control sidebar: the rig, the shading and the zoom.
    ///
    /// Three states rather than two. `None` is "not asked", which is what lets
    /// the viewer binary default it on while `run` leaves it off for every
    /// other host -- a demo that grew a second SHADING row without being asked
    /// would be a surprise, and the showcase already has one.
    ///
    /// With the sidebar the window no longer rescales the scene as it is
    /// resized: the zoom is a control, and resizing changes how much of the
    /// scene you can see. `--no-inspector` is the viewer as it was.
    pub inspector: Option<bool>,
    /// How much bigger than its designed size the sidebar is drawn.
    ///
    /// On top of whatever the display already contributes: the chrome is laid
    /// out in logical pixels and the window's scale factor multiplies them, so
    /// this is not a substitute for system scaling but a preference about how
    /// much room a tool's controls should take. Defaults to
    /// `FAIRLIGHTUI_UI_SCALE`, which is where a machine-specific answer
    /// belongs, the way `FAIRLIGHTUI_DISPLAY` is.
    pub ui_scale: f32,
    /// `--layers MASK`: one character per shading switch, `0` for off.
    pub layers: Option<String>,
    /// `--rig K=V,...`: rig fields by the names a `lighting` block uses.
    ///
    /// With `--layers`, the reason a look dialled in by hand is reproducible:
    /// PRINT RIG writes the block, these two put it back, and `--png` needs no
    /// display to render it. Applied whether or not there is a sidebar --
    /// which is the point, since the headless path has no window at all.
    pub rig: Option<String>,
}

impl std::ops::Deref for Args {
    type Target = fairlightui_desktop::Args;

    fn deref(&self) -> &Self::Target {
        &self.host
    }
}

impl std::ops::DerefMut for Args {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.host
    }
}

impl Args {
    /// Parse this process's arguments, printing `prelude` then every flag
    /// and exiting on `--help`, and exiting with what was wrong on a flag
    /// that cannot be read.
    pub fn parse(prelude: &str) -> Args {
        let a = Args::parse_from(std::env::args().skip(1), prelude).unwrap_or_else(|e| {
            eprintln!("{e}\n\n{}", help());
            std::process::exit(2);
        });
        a.from_environment()
    }

    /// Take what the flags left unsaid from the environment: the standing
    /// preferences behind them, which a flag given wins over.
    pub fn from_environment(mut self) -> Args {
        self.host = self.host.from_environment();
        if self.ui_scale == DEFAULT_UI_SCALE
            && let Ok(v) = std::env::var("FAIRLIGHTUI_UI_SCALE")
            && let Ok(v) = v.parse::<f32>()
            && v > 0.0
        {
            self.ui_scale = v;
        }
        self
    }

    /// Parse `args`, refusing a flag whose value is missing or unreadable:
    /// the inspector's here, and the rest as
    /// [`fairlightui_desktop::Args::parse_from`] does.
    pub fn parse_from(args: impl IntoIterator<Item = String>, prelude: &str) -> Result<Args, String> {
        let (mut inspector, mut ui_scale, mut layers, mut rig) = (None, DEFAULT_UI_SCALE, None, None);
        let mut rest = Vec::new();
        let mut it = args.into_iter();
        // The next argument as `flag`'s value. One that is itself a flag is
        // the value having been left out, not a file named `--caps`.
        fn value(flag: &str, it: &mut impl Iterator<Item = String>) -> Result<String, String> {
            match it.next() {
                Some(v) if !v.starts_with("--") => Ok(v),
                _ => Err(format!("`{flag}` needs a value")),
            }
        }
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--inspector" => inspector = Some(true),
                "--no-inspector" => inspector = Some(false),
                "--ui-scale" => {
                    let v = value(&arg, &mut it)?;
                    let v: f32 = v.parse().map_err(|_| format!("`{arg}` takes a number, and `{v}` is not one"))?;
                    if v > 0.0 {
                        ui_scale = v;
                    }
                }
                "--layers" => layers = Some(value(&arg, &mut it)?),
                "--rig" => rig = Some(value(&arg, &mut it)?),
                _ => rest.push(arg),
            }
        }
        let prelude = if prelude.is_empty() { FLAGS.to_string() } else { format!("{prelude}\n{FLAGS}") };
        let host = fairlightui_desktop::Args::parse_from(rest, &prelude)?;
        Ok(Args { host, inspector, ui_scale, layers, rig })
    }
}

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

/// Host the app `make` makes, with arguments already parsed, with the
/// inspector beside it if `--inspector` asked for it; as
/// [`fairlightui_desktop::run_with`] otherwise.
///
/// The rig `--rig` and `--layers` describe lights the scene where there is
/// no inspector, in a window and in a PNG, and seeds the inspector where
/// there is one, which answers for itself from then on.
pub fn run_with<A: App + 'static>(args: Args, make: impl FnOnce() -> A + Send + 'static) {
    // Complaints go to stderr rather than stopping the program, which is the
    // judgment `--display` already makes about a flag out of a shell history.
    let (rig_flags, complaints) = RigFlags::parse(args.layers.as_deref(), args.rig.as_deref());
    for line in complaints {
        eprintln!("{line}");
    }
    let mut dress = Dress::default();
    // `--zoom` is the opening zoom rather than only an opening size once
    // there is a control for it, and it is both: the window opens big enough
    // to show the scene at the zoom that was asked for.
    if args.inspector.unwrap_or(false) {
        let mut insp = Inspector {
            zoom: args.zoom,
            pixels: args.pixels,
            ui: args.ui_scale,
            scheme: args.scheme,
            ..Inspector::default()
        };
        insp.seed(&rig_flags);
        dress.chrome = Some(Box::new(move |d: Dressing<'_>| -> Box<dyn Chrome> {
            // The viewer is not itself without its panels.
            let panels = Panels::spawn(insp, d.viewed, d.start, d.scheme, d.wake).unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1);
            });
            Box::new(panels)
        }));
    }
    dress.relight = Some(Box::new(move |lighting| rig_flags.applied(lighting)));
    fairlightui_desktop::run_dressed(args.host, make, dress);
}

#[cfg(test)]
mod tests {
    use fairlightui_core::interact::{KeyName, KeyPress, Modifiers};
    use fairlightui_inspector::overlay::keyed;

    #[test]
    fn every_inspector_key_the_help_lists_is_one() {
        // `usage.txt` lists the keys in a table, two to a line, and then B, F
        // and H on lines of their own. H is the host's, the height view.
        let usage = include_str!("usage.txt");
        for key in ["0", "1", "S", "B", "F", "N", "P", "T", "H"] {
            let listed = usage.lines().any(|l| l.split_whitespace().any(|w| w == key));
            assert!(listed, "{key} is not in the help");
        }
        for key in ['0', '1', 'S', 'B', 'F', 'N', 'P', 'T', '-', '='] {
            let press = KeyPress { key: KeyName::Char(key), mods: Modifiers::default() };
            assert!(keyed(press).is_some(), "the help lists {key}, which the inspector does not answer");
        }
    }
}
