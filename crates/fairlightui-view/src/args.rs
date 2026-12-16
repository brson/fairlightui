//! The flags every host built on [`run`](crate::run) answers.

use fairlightui_core::geom::Size;
use fairlightui_gpu::View;

use crate::Scheme;

/// The flags every host accepts, for a `--help` message.
pub const FLAGS: &str = include_str!("flags.txt");

/// What the flags parsed to.
///
/// Public because a host binary may need to look at [`Args::scene`] before
/// deciding which [`App`](crate::App) to run, which is what the viewer does.
#[derive(Clone, Debug)]
pub struct Args {
    /// A positional path, if one was given.
    ///
    /// [`run`](crate::run) rejects it; a host that wants it consults it and calls
    /// [`run_with`](crate::run_with).
    pub scene: Option<String>,
    pub png: Option<String>,
    pub dump: Option<String>,
    /// `--check`: load the scene, build one frame, say what is wrong with it
    /// and exit, non-zero if anything was. No window and no GPU.
    pub check: bool,
    /// `--complete`: `--check` loads with [`fairlightui_lang::Mode::Complete`].
    pub complete: bool,
    pub caps: bool,
    /// Multiple of the scene's natural size.
    ///
    /// Ignored when `size` is given.
    pub zoom: f32,
    /// An explicit target size, overriding `zoom`.
    pub size: Option<(u32, u32)>,
    /// Exit cleanly after this many frames.
    ///
    /// Exists so the shutdown path can be exercised without a human closing a
    /// window.
    pub frames: Option<u32>,
    /// Which monitor to open on: an index, or part of the monitor's name.
    ///
    /// Windows has no per-application setting for this -- it knows only which
    /// display is primary -- so a window opens where the OS puts it, and on a
    /// mixed SDR/HDR desktop that is usually the wrong one. Defaults to
    /// `FAIRLIGHTUI_DISPLAY`, which is where a machine-specific answer belongs:
    /// set it once in a shell profile and every host built on this obeys it.
    ///
    /// `list` or `?` reports what is available and exits. That has to happen
    /// once the event loop is running, since monitors come from it, so it is a
    /// spec rather than a flag of its own beside `--caps`.
    ///
    /// A spec that matches nothing warns, lists, and opens where the OS wanted.
    /// Not fatal on purpose: the usual source is the environment variable, and
    /// a monitor unplugged for the afternoon should not stop the program.
    /// Ignored on Wayland, where placing your own window is not permitted.
    pub display: Option<String>,
    /// Present in SDR whatever the display offers.
    ///
    /// The only way to compare the two transforms on one panel in one sitting,
    /// and the first thing to try when something looks wrong on an HDR display:
    /// it says whether the colour or the surface is at fault.
    pub sdr: bool,
    /// The OOTF exponent: scene light to display light.
    ///
    /// [`OOTF_UNITY`] is the default and changes nothing, which is what sRGB
    /// assumes and what the rest of the desktop does. Above 1 deepens the
    /// image and expands its tonal ratios at the cost of darkening the
    /// midtones; below 1 lifts and flattens it.
    ///
    /// A flag rather than a document property on purpose. It describes the
    /// room the screen is in, and a `.fui` that carried one author's room to
    /// every other desk would be describing the wrong thing.
    ///
    /// [`OOTF_UNITY`]: fairlightui_core::output::OOTF_UNITY
    pub gamma: f32,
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
    /// `--layers MASK`: one character per shading switch, `0` for off.
    pub layers: Option<String>,
    /// How much bigger than its designed size the sidebar is drawn.
    ///
    /// On top of whatever the display already contributes: the chrome is laid
    /// out in logical pixels and the window's scale factor multiplies them, so
    /// this is not a substitute for system scaling but a preference about how
    /// much room a tool's controls should take. Defaults to
    /// `FAIRLIGHTUI_UI_SCALE`, which is where a machine-specific answer
    /// belongs, the way `FAIRLIGHTUI_DISPLAY` is.
    pub ui_scale: f32,
    /// `--pixels`: draw the scene at 1:1 and enlarge it, nearest-neighbour, rather
    /// than drawing it again at the zoom.
    ///
    /// See [`Placement`](crate::Placement).
    pub pixels: bool,
    /// `--timing`: say where the frames' time goes, every two seconds.
    ///
    /// Waits for the GPU after every frame to measure it, so the frames it
    /// times are not the frames it would draw; see `Renderer::measure`.
    pub timing: bool,
    /// `--rig K=V,...`: rig fields by the names a `lighting` block uses.
    ///
    /// With `--layers`, the reason a look dialled in by hand is reproducible:
    /// PRINT RIG writes the block, these two put it back, and `--png` needs no
    /// display to render it. Applied whether or not there is a sidebar --
    /// which is the point, since the headless path has no window at all.
    pub rig: Option<String>,
    /// `--scheme light|dark`: draw in this one whatever the window system asks
    /// for.
    ///
    /// Without it a window follows the system, and a PNG or a dump, which has
    /// no system to ask, is dark.
    pub scheme: Option<Scheme>,
    /// `--view lit|height`: what the scene is drawn as, in the window and in a
    /// PNG.
    ///
    /// H switches it in the window. The sidebar is always lit.
    pub view: View,
}

/// How much larger than its natural size a scene opens by default.
///
/// 1:1. A scene's declared viewport is the size it was designed for, so that
/// is what it opens at; anything else would show the design at a scale nobody
/// chose. Use `--zoom` to inspect small elements.
const DEFAULT_ZOOM: f32 = 1.0;

impl Default for Args {
    fn default() -> Self {
        Args {
            scene: None,
            png: None,
            dump: None,
            check: false,
            complete: false,
            caps: false,
            zoom: DEFAULT_ZOOM,
            size: None,
            frames: None,
            display: None,
            sdr: false,
            gamma: fairlightui_core::output::OOTF_UNITY,
            inspector: None,
            layers: None,
            rig: None,
            pixels: false,
            timing: false,
            ui_scale: crate::inspector::DEFAULT_UI_SCALE,
            scheme: None,
            view: View::Lit,
        }
    }
}

impl Args {
    /// Parse this process's arguments, printing `prelude` then [`FLAGS`] and
    /// exiting on `--help`, and exiting with what was wrong on a flag that
    /// cannot be read.
    pub fn parse(prelude: &str) -> Args {
        let mut a = Args::parse_from(std::env::args().skip(1), prelude).unwrap_or_else(|e| {
            eprintln!("{e}\n\n{FLAGS}");
            std::process::exit(2);
        });
        // The flag wins; the variable is the standing preference behind it.
        if a.display.is_none() {
            a.display = std::env::var("FAIRLIGHTUI_DISPLAY").ok().filter(|s| !s.is_empty());
        }
        if a.ui_scale == crate::inspector::DEFAULT_UI_SCALE
            && let Ok(v) = std::env::var("FAIRLIGHTUI_UI_SCALE")
            && let Ok(v) = v.parse::<f32>()
            && v > 0.0
        {
            a.ui_scale = v;
        }
        a
    }

    /// Parse `args`, refusing a flag whose value is missing or unreadable.
    ///
    /// Refused rather than skipped, because a skipped flag does something
    /// else instead: `--dump` given last, with no file, used to leave the
    /// dump unasked for, and the viewer opened a window. A value that reads
    /// but is out of range -- a zoom of 0 -- is still ignored, since that is a
    /// window that would collapse rather than an instruction lost.
    pub fn parse_from(args: impl IntoIterator<Item = String>, prelude: &str) -> Result<Args, String> {
        let mut a = Args::default();
        let mut it = args.into_iter();
        // The next argument as `flag`'s value. One that is itself a flag is
        // the value having been left out, not a file named `--caps`.
        fn value(flag: &str, it: &mut impl Iterator<Item = String>) -> Result<String, String> {
            match it.next() {
                Some(v) if !v.starts_with("--") => Ok(v),
                _ => Err(format!("`{flag}` needs a value")),
            }
        }
        fn number<T: std::str::FromStr>(flag: &str, it: &mut impl Iterator<Item = String>) -> Result<T, String> {
            let v = value(flag, it)?;
            v.parse().map_err(|_| format!("`{flag}` takes a number, and `{v}` is not one"))
        }
        while let Some(arg) = it.next() {
            match arg.as_str() {
                "--png" => a.png = Some(value(&arg, &mut it)?),
                "--dump" => a.dump = Some(value(&arg, &mut it)?),
                "--check" => a.check = true,
                "--complete" => a.complete = true,
                "--timing" => a.timing = true,
                "--caps" => a.caps = true,
                "--sdr" => a.sdr = true,
                "--pixels" => a.pixels = true,
                "--inspector" => a.inspector = Some(true),
                "--no-inspector" => a.inspector = Some(false),
                "--ui-scale" => {
                    let v: f32 = number(&arg, &mut it)?;
                    if v > 0.0 {
                        a.ui_scale = v;
                    }
                }
                "--layers" => a.layers = Some(value(&arg, &mut it)?),
                "--rig" => a.rig = Some(value(&arg, &mut it)?),
                "--view" => {
                    let v = value(&arg, &mut it)?;
                    a.view = match v.as_str() {
                        "lit" => View::Lit,
                        "height" => View::Height,
                        _ => return Err(format!("`--view` is `lit` or `height`, and `{v}` is neither")),
                    };
                }
                "--scheme" => {
                    let v = value(&arg, &mut it)?;
                    a.scheme = Some(Scheme::from_name(&v).ok_or_else(|| {
                        format!("`--scheme` is `light` or `dark`, and `{v}` is neither")
                    })?);
                }
                "--gamma" => {
                    let g: f32 = number(&arg, &mut it)?;
                    if g > 0.0 {
                        a.gamma = g;
                    }
                }
                "--display" => a.display = Some(value(&arg, &mut it)?),
                "--frames" => a.frames = Some(number(&arg, &mut it)?),
                "--zoom" => {
                    let z: f32 = number(&arg, &mut it)?;
                    if z > 0.0 {
                        a.zoom = z;
                    }
                }
                "--size" => {
                    let s = value(&arg, &mut it)?;
                    let wh = s.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
                    a.size = Some(wh.ok_or_else(|| format!("`--size` takes WIDTHxHEIGHT, and `{s}` is not that"))?);
                }
                "-h" | "--help" => {
                    if !prelude.is_empty() {
                        println!("{prelude}");
                    }
                    println!("{FLAGS}");
                    std::process::exit(0);
                }
                other if other.starts_with("--") => return Err(format!("no flag `{other}`")),
                other => a.scene = Some(other.to_string()),
            }
        }
        Ok(a)
    }

    /// What a scene that fills the window is laid out in before the window
    /// says, in the scene's pixels: what `--size` asks for, at the zoom.
    pub fn window(&self) -> Option<Size> {
        self.size.map(|(w, h)| Size::new(w as f32 / self.zoom, h as f32 / self.zoom))
    }

    /// The target size for a scene of natural size `natural`: device pixels
    /// for a PNG, which has no display to scale for, and logical pixels for
    /// a window, which the display scales.
    pub fn target(&self, natural: Size) -> (u32, u32) {
        match self.size {
            Some(wh) => wh,
            None => (
                (natural.w * self.zoom).round().max(1.0) as u32,
                (natural.h * self.zoom).round().max(1.0) as u32,
            ),
        }
    }
}
