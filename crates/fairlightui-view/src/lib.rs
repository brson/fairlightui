//! Hosting a fairlightui application: a window, a PNG, or a scene file.
//!
//! An application is an [`App`]: state, a function from that state to a
//! [`Scene`](fairlightui_io::Scene), and a place to apply the [`Action`]s the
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
//!     fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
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
//! fairlightui_view::run(Mine { gain: 0.5 });
//! ```
//!
//! Every host built this way answers the same flags, so `--png` and `--frames`
//! make any demo runnable in CI without a display server, and `--zoom` works
//! on all of them.
//!
//! This exists as a library because the alternative was copying the window
//! module. That is 250 lines including a drop-order constraint that segfaults
//! when it is got wrong (see [`window::State`]), and a copy is a copy of that
//! too.

pub mod compressor;
pub mod document;
pub mod inspector;
pub mod sidebar;
pub mod text;

use crate::inspector::{Inspector, RigFlags};
use fairlightui_core::color::Color;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::output::{DisplayInfo, OutputTransform};
use fairlightui_core::node::Id;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::geom::{Point, Rect};
use fairlightui_gpu::{best_adapter, surface_choice, Frame, Magnify, Renderer};

pub use fairlightui_core::ui::NextFrame;
pub use fairlightui_io::Scene;
pub use fairlightui_lang::{Notice, Scheme};

/// An application the viewer can host.
///
/// [`scene`](App::scene) takes `&self`: a frame is a pure function of the
/// application's state, and the toolkit has no reactive graph that would let
/// it be anything else. Mutation happens in [`apply`](App::apply), from the
/// intents the user's gestures produced, and nowhere else.
///
/// Because it is pure, the host builds it only when something it can see has
/// changed: an intent applied, the pointer's hover or press, the scheme, or a
/// frame asked for by [`next_frame`](App::next_frame). Every other frame -- a
/// resize, a pan or a zoom, the sidebar relighting the scene -- draws the
/// scene already built. State that changes behind the host's back, such as a
/// model an audio thread writes, has to ask for its frames there.
pub trait App {
    /// Build the frame for time `t`, in seconds since the host started.
    ///
    /// Measure with `metrics` rather than a shaper of your own: layout is
    /// computed from font metrics, so measuring with one font and drawing with
    /// another puts the text somewhere other than the box reserved for it.
    /// The host passes the same face it will render with.
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene;

    /// Apply one intent. The toolkit never touches application state itself.
    ///
    /// The default ignores them, which is what a scene with no controls wants.
    fn apply(&mut self, action: Action) {
        let _ = action;
    }

    /// Where the pointer is and what it holds down, before each scene built.
    ///
    /// For drawing a control as hovered or pressed, which is the router's
    /// knowledge and not the application's state: nothing writes it, nothing
    /// undoes it. The default ignores it.
    fn pointer(&mut self, hover: Option<Id>, pressed: Option<Id>) {
        let _ = (hover, pressed);
    }

    /// Draw in `scheme` from the next frame on: what the window system asked
    /// for, unless `--scheme` or the sidebar said otherwise.
    ///
    /// Told once before the first frame and again whenever it changes. No
    /// default, because one that ignored it is how six document hosts came to
    /// stay dark whatever the sidebar said: an application with a single look
    /// says so.
    fn scheme(&mut self, scheme: Scheme);

    /// The window title.
    fn title(&self) -> &str {
        "fairlightui"
    }

    /// When the application next needs a frame that no input will ask for.
    ///
    /// Asked after every frame drawn, at the time it was drawn for, and a
    /// frame asked for here builds the scene again. An answer never puts off
    /// an earlier one: a transition drawing every refresh does not keep
    /// pushing an `After` back. Input that applies an intent or moves the
    /// hover is drawn regardless. The default is
    /// [`NextFrame::Now`], a frame at every refresh, which is correct for
    /// anything and wasteful for a scene that is standing still.
    fn next_frame(&self, t: f64) -> NextFrame {
        let _ = t;
        NextFrame::Now
    }

    /// How many times the application has started over, asked after each
    /// scene is built.
    ///
    /// A scene from a new generation is drawn as it is, with nothing
    /// arriving and nothing leaving: a document reloaded may have moved every
    /// key, and the frame after a save is not every element appearing at
    /// once. The default never starts over.
    fn generation(&self) -> u64 {
        0
    }

    /// Whether a frame asked for by [`NextFrame::After`] has anything new to
    /// show, asked when its time comes.
    ///
    /// `false` skips it and asks again after the same wait, which is how a
    /// host watching a file for edits costs a file's timestamp rather than a
    /// frame. The default is `true`.
    fn wake(&self) -> bool {
        true
    }

    /// What the application has to say since it was last asked, taken after
    /// each scene is built and each change of scheme.
    ///
    /// The host prints them, and `--check` fails if any is a fault, so a
    /// document host hands over its [`Hosted::take_notices`] here rather
    /// than printing them itself. The default has nothing to say.
    ///
    /// [`Hosted::take_notices`]: fairlightui_lang::Hosted::take_notices
    fn notices(&self) -> Vec<Notice> {
        Vec::new()
    }
}

/// Print what `app` has to say, on stderr, because `--png` and `--dump`
/// report on stdout.
fn spill(app: &(impl App + ?Sized)) {
    for n in app.notices() {
        eprint!("{n}");
    }
}

/// What `--check` says about a host's own scene: everything `app` said
/// building a first frame in each scheme. A host's scene has nothing to load,
/// so this is the whole of checking it, as building a first frame in each
/// scheme is for a `.fui`; `--check` fails if any of it is a fault.
pub fn check(app: &mut (impl App + ?Sized), metrics: &mut dyn TextMeasure) -> Vec<Notice> {
    let mut said = Vec::new();
    for scheme in Scheme::ALL {
        app.scheme(scheme);
        app.scene(0.0, metrics);
        said.extend(app.notices());
    }
    said
}

/// How often a host whose scene is standing still looks at the file it came
/// from, so an edit is drawn without anything else waking the window.
pub(crate) const RELOAD_POLL: std::time::Duration = std::time::Duration::from_millis(250);

/// The flags every host accepts, for a `--help` message.
pub const FLAGS: &str = include_str!("flags.txt");

/// What the flags parsed to.
///
/// Public because a host binary may need to look at [`Args::scene`] before
/// deciding which [`App`] to run, which is what the viewer does.
#[derive(Clone, Debug)]
pub struct Args {
    /// A positional path, if one was given. [`run`] rejects it; a host that
    /// wants it consults it and calls [`run_with`].
    pub scene: Option<String>,
    pub png: Option<String>,
    pub dump: Option<String>,
    /// `--check`: load the scene, build one frame, say what is wrong with it
    /// and exit, non-zero if anything was. No window and no GPU.
    pub check: bool,
    pub caps: bool,
    /// Multiple of the scene's natural size. Ignored when `size` is given.
    pub zoom: f32,
    /// An explicit target size, overriding `zoom`.
    pub size: Option<(u32, u32)>,
    /// Exit cleanly after this many frames. Exists so the shutdown path can be
    /// exercised without a human closing a window.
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
    /// `--pixels`: draw the scene at 1:1 and enlarge it, nearest-neighbour,
    /// rather than drawing it again at the zoom. See [`Placement`].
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
    /// `--scheme light|dark`: draw in this one whatever the window system
    /// asks for. Without it a window follows the system, and a PNG or a
    /// dump, which has no system to ask, is dark.
    pub scheme: Option<Scheme>,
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
            ui_scale: inspector::DEFAULT_UI_SCALE,
            scheme: None,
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
        if a.ui_scale == inspector::DEFAULT_UI_SCALE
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

    /// The target size for a scene of natural size `natural`.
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

/// How a scene is drawn and where the result lands.
///
/// **The scene is never drawn into the window directly.** What the renderer
/// makes of a frame depends on the target it is drawn into and where in it:
/// bloom halves the target into a mip chain, so its size and the frame's
/// offset in it change every glow, and the occlusion and relief filters see
/// the target's edge. Drawn into the window, the same scene came out
/// differently at every window size and every pan, and pixel mode -- which
/// draws into a texture of the scene's own size -- disagreed with 1:1.
///
/// So the scene is drawn into a texture of its own extent, at a whole-pixel
/// offset, and copied into place: what it looks like is a property of the
/// scene and the zoom, not of the window. Only when the scene runs past the
/// canvas -- zoomed in, or panned partly away -- is the texture the canvas
/// instead, since the scene's whole extent can then be many times the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    /// Where the picture lands in the target, which is what the router
    /// hit-tests against. Its offset is whole pixels.
    pub fit: Fit,
    /// The fit the display list is drawn at, into a texture of `size`.
    pub drawn: Fit,
    pub size: (u32, u32),
    /// How that texture is copied into the target.
    pub magnify: Magnify,
}

impl Placement {
    /// Place a scene of size `natural` at `fit` in a canvas `area`, all in
    /// target pixels.
    ///
    /// Pixel mode takes the same `fit` and lands in the same place: the scene
    /// is drawn at one of its pixels to one texel, and the copy does all of
    /// the scaling, the zoom and the display's together. A scale that is not
    /// whole gives blocks of uneven width, which is what nearest-neighbour at
    /// that scale is.
    pub fn new(natural: Size, fit: Fit, area: Rect, pixels: bool) -> Placement {
        let fit = Fit { dx: fit.dx.round(), dy: fit.dy.round(), ..fit };
        if pixels {
            let size = (natural.w.ceil().max(1.0) as u32, natural.h.ceil().max(1.0) as u32);
            let magnify = Magnify { scale: fit.scale, origin: (fit.dx as i32, fit.dy as i32) };
            return Placement { fit, drawn: Fit::IDENTITY, size, magnify };
        }
        let extent = Rect::new(
            fit.dx,
            fit.dy,
            (natural.w * fit.scale).ceil().max(1.0),
            (natural.h * fit.scale).ceil().max(1.0),
        );
        let area = Rect::new(area.x.round(), area.y.round(), area.w.floor(), area.h.floor());
        let inside = extent.x >= area.x
            && extent.y >= area.y
            && extent.max_x() <= area.max_x()
            && extent.max_y() <= area.max_y();
        let region = if inside { extent } else { area };
        Placement {
            fit,
            drawn: Fit { scale: fit.scale, dx: fit.dx - region.x, dy: fit.dy - region.y },
            size: (region.w.max(1.0) as u32, region.h.max(1.0) as u32),
            magnify: Magnify { scale: 1.0, origin: (region.x as i32, region.y as i32) },
        }
    }
}

/// Host `app`, parsing this process's arguments.
///
/// The whole of a demo app's `main`.
pub fn run(app: impl App + 'static) {
    let args = Args::parse("");
    if let Some(path) = &args.scene {
        eprintln!("unexpected argument: {path}");
        eprintln!("this program hosts its own scene; `fairlightui-view` is what opens a file");
        std::process::exit(2);
    }
    run_with(args, app);
}

/// Host `app` with arguments already parsed.
///
/// Call this from `main` before starting a thread of your own: on WSL it sets
/// an environment variable to reach the GPU, and that is only sound while the
/// program is still single-threaded.
pub fn run_with(args: Args, mut app: impl App + 'static) {
    if args.caps {
        caps();
        return;
    }
    prefer_hardware_driver();

    // One shaper for the life of the host: it caches measurements, and nearly
    // all of the win is within a frame but some of it is across frames.
    let mut metrics = fairlightui_text::bundled::shaper();

    // The rig the flags asked for, read once and before anything renders.
    // Complaints go to stderr rather than stopping the program, which is the
    // judgment `--display` already makes about a flag out of a shell history.
    let (rig_flags, complaints) =
        RigFlags::parse(args.layers.as_deref(), args.rig.as_deref());
    for line in complaints {
        eprintln!("{line}");
    }

    if args.check {
        let said = check(&mut app, &mut metrics);
        for n in &said {
            eprint!("{n}");
        }
        if said.iter().any(Notice::is_fault) {
            std::process::exit(1);
        }
        println!("{}: fine", app.title());
        return;
    }

    // A window asks the system once it has one; nothing else can.
    app.scheme(args.scheme.unwrap_or_default());

    if let Some(path) = &args.dump {
        let scene = app.scene(0.0, &mut metrics);
        spill(&app);
        fairlightui_io::write(path, &scene).expect("write scene");
        println!(
            "wrote {path}: {} commands, {} materials",
            scene.display.len(),
            scene.materials.len()
        );
        return;
    }

    if let Some(path) = &args.png {
        let scene = app.scene(0.0, &mut metrics);
        spill(&app);
        let natural = scene.display.viewport;
        let (w, h) = args.target(natural);
        // Fit before building the atlas: glyph outlines are placed at the size
        // they will be drawn, which is what keeps text sharp under zoom. In
        // pixel mode they are drawn at 1:1, and the enlarging comes after.
        let area = Rect::new(0.0, 0.0, w as f32, h as f32);
        let fit = Fit::contain(natural, Size::new(w as f32, h as f32));
        let place = Placement::new(natural, fit, area, args.pixels);
        let display = scene.display.fitted(place.drawn);
        let atlas = text::atlas_for(&display);
        let mut r = pollster::block_on(Renderer::new()).expect("no graphics adapter");
        let frame = Frame {
            display: &display,
            materials: &scene.materials,
            // The chrome is a live instrument and has no business in a picture
            // of a panel, so a PNG is the scene alone -- at the rig the flags
            // describe, which is what makes a look reproducible without a
            // display to dial it in on.
            lighting: rig_flags.applied(scene.lighting).scaled(place.drawn.scale),
            // A file is not a display, so there is no headroom to spend and
            // nothing to anchor to.
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: args.gamma,
            glyphs: &atlas,
        };
        let img = r.render_magnified_to_image(&frame, place.size, place.magnify, w, h);
        write_png(path, &img).expect("write png");
        println!("wrote {path} ({w}x{h}) from a {}x{} scene", natural.w, natural.h);
        return;
    }

    // Build once up front for the natural size, which decides how big the
    // window opens. The loop rebuilds per frame so the scene can animate.
    let natural = app.scene(0.0, &mut metrics).display.viewport;
    spill(&app);
    // `--zoom` is the opening zoom rather than only an opening size once there
    // is a control for it, and it is both: the window opens big enough to show
    // the scene at the zoom that was asked for.
    let inspector = args.inspector.unwrap_or(false).then(|| {
        let mut insp = Inspector {
            zoom: args.zoom,
            pixels: args.pixels,
            ui: args.ui_scale,
            scheme: args.scheme,
            ..Inspector::default()
        };
        rig_flags.seed(&mut insp);
        insp
    });
    window::run(args, Box::new(app), metrics, natural, inspector, rig_flags);
}

/// An [`App`] that is a `.flui` file on disk, re-read every frame.
///
/// A picture, not a program: the router still hit-tests it, but there is no
/// model for an intent to land in. Re-reading is what makes hot reload a file
/// watch -- leave the viewer open and rewrite the file.
pub struct SceneFile {
    path: std::path::PathBuf,
    /// The last scene that parsed. A generator rewriting the file is not
    /// atomic, so a frame can land on a half-written one; showing the previous
    /// scene for that frame is the only answer that is not a lie about what
    /// the file contains.
    last: std::cell::RefCell<Scene>,
    /// When the file was last written, as of the last time it was read.
    stamp: std::cell::Cell<Option<std::time::SystemTime>>,
}

impl SceneFile {
    /// Read `path` now, so a bad path fails before a window opens.
    pub fn open(path: impl AsRef<std::path::Path>) -> SceneFile {
        let path = path.as_ref().to_path_buf();
        let scene = fairlightui_io::read(&path).unwrap_or_else(|e| {
            eprintln!("{}: {e}", path.display());
            std::process::exit(1);
        });
        let stamp = std::cell::Cell::new(modified(&path));
        SceneFile { path, last: std::cell::RefCell::new(scene), stamp }
    }
}

/// When `path` was last written, if that can be said.
fn modified(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl App for SceneFile {
    /// A scene file is a picture with its paint already decided, so it has
    /// one look whatever is asked.
    fn scheme(&mut self, _scheme: Scheme) {}

    fn scene(&self, _t: f64, _metrics: &mut dyn TextMeasure) -> Scene {
        self.stamp.set(modified(&self.path));
        if let Ok(fresh) = fairlightui_io::read(&self.path) {
            *self.last.borrow_mut() = fresh;
        }
        self.last.borrow().clone()
    }

    /// A scene file has no clock, so it changes only when it is rewritten.
    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(RELOAD_POLL)
    }

    fn wake(&self) -> bool {
        modified(&self.path) != self.stamp.get()
    }
}

/// Select Mesa's d3d12 driver on WSL, where nothing else will.
///
/// WSL puts the GPU behind `/dev/dxg` rather than a DRM node, so Mesa's loader
/// finds no device, falls through zink, and lands on llvmpipe -- a working
/// adapter that is entirely software. The d3d12 driver is what reaches the real
/// GPU there, and this variable is the only thing that selects it. Mesa reads
/// it as it loads, which is why this runs before any instance exists.
///
/// Which GPU it reaches stays the user's call. `dxcore` may enumerate an
/// integrated part ahead of a discrete one, and `MESA_D3D12_DEFAULT_ADAPTER_NAME`
/// chooses between them; wgpu cannot, because d3d12 exposes one adapter and
/// that choice is already made by the time wgpu asks.
#[cfg(target_os = "linux")]
fn prefer_hardware_driver() {
    if !std::path::Path::new("/dev/dxg").exists() || std::env::var_os("GALLIUM_DRIVER").is_some() {
        return;
    }
    // SAFETY: `run_with` is documented to be called before the host starts a
    // thread, and this is the first thing it does.
    unsafe { std::env::set_var("GALLIUM_DRIVER", "d3d12") };
}

#[cfg(not(target_os = "linux"))]
fn prefer_hardware_driver() {}

/// Print what `--caps` prints: the adapters, which one a window would get,
/// and what the display reports where it can be asked.
///
/// For a host with no [`App`] to hand [`run_with`], which is the viewer
/// before it has a file to open. The same rule as `run_with` applies: call it
/// before starting a thread of your own.
pub fn caps() {
    prefer_hardware_driver();
    report_capabilities();
}

/// What the adapters and, where we can ask, the display report.
fn report_capabilities() {
    let instance = wgpu::Instance::default();
    println!("adapters:");
    for a in pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all())) {
        let i = a.get_info();
        println!("  {:?}  {}  ({:?})", i.backend, i.name, i.device_type);
    }
    // Which of them a window would get. Listing alone does not answer that, and
    // the answer is the whole question when one of them is software.
    if let Some(best) = pollster::block_on(best_adapter(&instance, None)) {
        let i = best.get_info();
        println!("chosen (no surface): {:?}  {}  ({:?})", i.backend, i.name, i.device_type);
    }
    println!();
    println!("display: this build cannot query headroom without a surface.");
    println!("         Open a window and it will report what the surface offers.");
    let t = OutputTransform::select(&DisplayInfo::Sdr);
    println!("         With no headroom the transform is {t:?}.");
}

/// The border a fitted scene sits on. Black rather than the scene's own
/// backdrop, so it reads as "outside the UI" and not as part of it.
const LETTERBOX: [u8; 3] = [0, 0, 0];

fn write_png(path: &str, img: &fairlightui_gpu::Image) -> std::io::Result<()> {
    let file = std::fs::File::create(path)?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width, img.height);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header()?;
    w.write_image_data(&composited(&img.pixels))?;
    Ok(())
}

/// Flatten the renderer's coverage alpha onto the letterbox colour.
///
/// The renderer leaves alpha at zero where nothing was drawn, which is the
/// border left over when a scene is fitted to a window of another shape. A
/// file has nothing to composite against, so it is resolved here: without
/// this, the border takes on whatever colour the image viewer happens to use,
/// which is white in most of them and misleading in all of them.
///
/// Two things it used to get wrong, which are the same two the GPU's
/// [`Compose::Over`](fairlightui_gpu::Compose) had to answer, so they agree
/// here by construction:
///
/// - **The colour is already premultiplied**, so the source term is the pixel
///   itself and not the pixel times its coverage. `deferred_fs` applies
///   coverage to the radiance once, at the end, and `output_fs` carries that
///   alpha through untouched. Multiplying again drew a fitted scene's outline
///   at coverage squared -- a half-covered edge at a quarter strength.
/// - **The readback is sRGB-encoded**, so the two terms have to meet in linear
///   light rather than in the bytes. Adding encoded values is adding in the
///   wrong space.
///
/// Both were invisible because [`LETTERBOX`] is black, which makes the
/// background term zero and the first error an outline a shade too dark. They
/// are fixed rather than documented as harmless because the constant is a
/// constant and not a law.
fn composited(pixels: &[u8]) -> Vec<u8> {
    let linear = |c: [u8; 3]| {
        Color::hex(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32)
    };
    let bg = linear(LETTERBOX);
    let mut out = pixels.to_vec();
    for px in out.chunks_exact_mut(4) {
        let src = linear([px[0], px[1], px[2]]);
        let k = 1.0 - px[3] as f32 / 255.0;
        let c = Color::linear(src.r + bg.r * k, src.g + bg.g * k, src.b + bg.b * k, 1.0);
        px.copy_from_slice(&c.to_srgb8());
    }
    out
}

#[cfg(test)]
mod composite_tests {
    use super::*;

    fn one(px: [u8; 4]) -> [u8; 4] {
        composited(&px).try_into().expect("four channels back")
    }

    #[test]
    fn a_covered_pixel_comes_through_untouched() {
        assert_eq!(one([0x9f, 0x40, 0x20, 255]), [0x9f, 0x40, 0x20, 255]);
    }

    #[test]
    fn a_partly_covered_pixel_is_not_attenuated_a_second_time() {
        // The colour arrives premultiplied, so compositing it onto a black
        // letterbox is the identity. Multiplying by coverage here as well is
        // what drew an outline at coverage squared.
        assert_eq!(one([0x9f, 0x40, 0x20, 128])[..3], [0x9f, 0x40, 0x20]);
    }

    #[test]
    fn an_uncovered_pixel_is_the_letterbox() {
        assert_eq!(one([0, 0, 0, 0])[..3], LETTERBOX);
    }

    #[test]
    fn nothing_leaves_here_transparent() {
        // A PNG with a hole in it is at the mercy of whatever opens it, which
        // is white in most viewers and misleading in all of them.
        for a in [0u8, 1, 128, 254, 255] {
            assert_eq!(one([0x30, 0x30, 0x30, a])[3], 255);
        }
    }
}

mod window {
    use super::*;
    use std::sync::Arc;
    use fairlightui_core::interact::{Button, Event, EventKind, Modifiers};
    use fairlightui_core::ui::Ui;
    use fairlightui_text::Shaper;
    use winit::application::ApplicationHandler;
    use winit::event::{StartCause, WindowEvent};
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    struct Host {
        args: Args,
        app: Box<dyn App>,
        metrics: Shaper,
        ui: Ui,
        cursor: Point,
        mods: Modifiers,
        /// The size the scene was designed for. Every fit is relative to it,
        /// and the window opens at it.
        natural: Size,
        start: std::time::Instant,
        state: Option<State>,
        /// The scene as it was last built, and whether it still stands.
        built: Built,
        /// What draws the built scene on its way to being, on the compose
        /// side: a transition moves without the document being built again.
        animator: fairlightui_core::motion::Animator,
        /// The same, for the sidebar, whose switches spring as a scene's do.
        chrome_animator: fairlightui_core::motion::Animator,
        /// Where the frames' time went since it was last said; see
        /// `Args::timing`.
        stages: Stages,
        drawn: u32,
        /// The wait the application last asked for, for a timed wake that
        /// found nothing new and has to be put back.
        wait: Option<std::time::Duration>,
        /// The control sidebar, when there is one.
        ///
        /// Its absence is the viewer as it was: the whole window is the scene
        /// and resizing rescales it.
        inspector: Option<Inspector>,
        /// The document that draws the sidebar, whenever there is an
        /// inspector for it to show.
        sidebar: Option<crate::sidebar::Sidebar>,
        /// The router for the sidebar's own scene.
        ///
        /// A second `Ui` rather than a second display list through the first,
        /// because a router's hover and grab belong to one scene and the two
        /// scenes are genuinely separate.
        chrome_ui: Ui,
        /// Which scene the pointer was last over, so the other can be told
        /// when it crosses.
        over: Target,
        /// Where a middle-button drag started, while one is going on.
        ///
        /// The pan is the canvas's, so it is here rather than in either `Ui`:
        /// no node declared it and no hit test finds it.
        panning: Option<Point>,
        /// What `--layers` and `--rig` asked for.
        ///
        /// Only read where there is no sidebar: one seeded from these answers
        /// for itself from then on, and has to, or a slider would be fighting
        /// a flag every frame.
        rig_flags: RigFlags,
        /// What the window system last asked for, kept so that choosing
        /// SYSTEM again has something to go back to.
        system: Option<winit::window::Theme>,
    }

    /// The host's half of where a frame goes, summed; the renderer keeps the
    /// rest. Every stage is per frame drawn except `build`, which is per
    /// scene built, since most frames build nothing.
    struct Stages {
        since: std::time::Instant,
        frames: u32,
        built: u32,
        build: std::time::Duration,
        sidebar: std::time::Duration,
        animate: std::time::Duration,
        fit: std::time::Duration,
        atlas: std::time::Duration,
        /// Waiting for the swapchain to hand over an image, which is where
        /// vsync shows up.
        acquire: std::time::Duration,
    }

    impl Stages {
        fn new() -> Self {
            Stages {
                since: std::time::Instant::now(),
                frames: 0,
                built: 0,
                build: Default::default(),
                sidebar: Default::default(),
                animate: Default::default(),
                fit: Default::default(),
                atlas: Default::default(),
                acquire: Default::default(),
            }
        }

        /// Whether two seconds of frames are in.
        fn due(&self) -> bool {
            self.frames > 0 && self.since.elapsed().as_secs_f64() >= 2.0
        }

        /// What the frames since the last report cost, stage by stage, and
        /// start again.
        fn report(&mut self, gpu: Option<fairlightui_gpu::Timing>) -> String {
            let secs = self.since.elapsed().as_secs_f64();
            let ms = |d: std::time::Duration, n: u32| d.as_secs_f64() * 1000.0 / f64::from(n.max(1));
            let n = self.frames;
            let mut out = format!(
                "timing: {n} frames in {secs:.1}s, {} built, ms per frame\n  build     {:7.3}  per scene built\n",
                self.built,
                ms(self.build, self.built),
            );
            for (name, d) in [
                ("sidebar", self.sidebar),
                ("animate", self.animate),
                ("fit", self.fit),
                ("atlas", self.atlas),
            ] {
                out.push_str(&format!("  {name:<9} {:7.3}\n", ms(d, n)));
            }
            if let Some(g) = gpu {
                for (name, d) in [("instances", g.instances), ("geometry", g.geometry), ("encode", g.encode), ("submit", g.submit)] {
                    out.push_str(&format!("  {name:<9} {:7.3}\n", ms(d, n)));
                }
                out.push_str(&format!("  gpu       {:7.3}  waited for, over {} renders\n", ms(g.gpu, n), g.frames));
                for (label, d) in &g.passes {
                    out.push_str(&format!("    {label:<9} {:7.3}  on the GPU, by timestamp\n", ms(*d, n)));
                }
            }
            out.push_str(&format!("  acquire   {:7.3}  waiting for an image to draw into\n", ms(self.acquire, n)));
            *self = Stages::new();
            out
        }
    }

    /// The build side of the canvas: the application's last scene, and
    /// whether it is still what the application would build now.
    ///
    /// A scene is built from the application's state, the clock, the
    /// pointer and the scheme, and from nothing else. Everything after it --
    /// the fit, the pan and the zoom, the rig the sidebar overrides, the
    /// window's size -- is the compositor's, and changing any of it draws
    /// this scene again rather than building another.
    #[derive(Default)]
    struct Built {
        scene: Option<Scene>,
        /// Something the application can see has changed since `scene` was
        /// built: an intent applied, a scheme, or the time it asked to be
        /// drawn at.
        stale: bool,
        /// The pointer as the application was last told it.
        pointer: (Option<Id>, Option<Id>),
        /// The scheme as the application was last told it.
        scheme: Option<Scheme>,
        /// The application's generation when `scene` was built.
        generation: u64,
        /// The earliest time the application asked for a scene to be built
        /// at, until a scene is built at or after it.
        ///
        /// The application is asked after every frame drawn, and a transition,
        /// a pan or a pointer moving draws frames of their own. Were each
        /// answer of `After` measured afresh from the frame that asked, those
        /// frames would put it off for as long as they kept coming.
        asked: Option<std::time::Instant>,
    }

    impl Built {
        /// Whether the scene has to be built before it is drawn, with the
        /// pointer now at `pointer`.
        fn due(&self, pointer: (Option<Id>, Option<Id>)) -> bool {
            self.scene.is_none() || self.stale || pointer != self.pointer
        }

        /// Ask for a scene to be built at `at`, and say when the earliest
        /// asked for is: a later request never puts off an earlier one.
        fn ask(&mut self, at: std::time::Instant) -> std::time::Instant {
            let at = self.asked.map_or(at, |asked| asked.min(at));
            self.asked = Some(at);
            at
        }

        /// A scene was built at `now`, which answers what was asked for by
        /// then.
        fn answered(&mut self, now: std::time::Instant) {
            if self.asked.is_some_and(|asked| asked <= now) {
                self.asked = None;
            }
        }
    }

    /// **Field order is drop order, and it is the whole fix.** Measured: with
    /// `window` declared first this segfaults on exit 40 runs out of 40; with
    /// `surface` first, 0 out of 20.
    ///
    /// The surface holds its own `Arc<Window>`, so declaring `window` first
    /// drops only our handle - and then the *surface* teardown drops the last
    /// reference, destroying the window and its Wayland objects part-way
    /// through EGL's own shutdown. `eglTerminate` marshals onto a connection
    /// being dismantled underneath it and the process dies inside
    /// libwayland-client.
    ///
    /// wgpu makes this reachable at all because its instance brings up *every*
    /// backend, so a GLES/EGL instance exists and must be terminated on Linux
    /// even when the Vulkan adapter is the one in use.
    ///
    /// Neither Rust nor wgpu can express the constraint: it runs through two C
    /// libraries with no type connecting them.
    pub struct State {
        surface: wgpu::Surface<'static>,
        renderer: Renderer,
        /// The glyphs of the scene and of the sidebar, kept from frame to
        /// frame so text drawn again is only placed.
        glyphs: text::Glyphs,
        chrome_glyphs: text::Glyphs,
        window: Arc<Window>,
        config: wgpu::SurfaceConfiguration,
        /// Kept to re-ask the display what it can do. Nothing else needs it.
        adapter: wgpu::Adapter,
        present: Present,
    }

    /// Everything about presentation that depends on which display we are on.
    ///
    /// Held rather than recomputed per frame: asking costs a DXGI enumeration
    /// and a `QueryDisplayConfig`, and the answer changes when the window moves
    /// or the user touches a slider, not sixty times a second.
    pub struct Present {
        info: DisplayInfo,
        format: wgpu::TextureFormat,
        color_space: wgpu::SurfaceColorSpace,
        transform: OutputTransform,
        white_scale: f32,
    }

    impl State {
        /// Re-ask the display and adopt the answer.
        ///
        /// Returns whether the surface itself changed, which is the caller's
        /// cue to reconfigure. Turning HDR on in Settings while the window is
        /// open moves us from an eight-bit surface to a float one, and that is
        /// a new swapchain rather than a new uniform.
        fn refresh_display(&mut self, force_sdr: bool) -> bool {
            let caps = self.surface.get_capabilities(&self.adapter);
            let next = Present::query(&self.surface, &self.adapter, &caps, force_sdr);
            let moved = next.format != self.config.format
                || next.color_space != self.config.color_space;
            if moved {
                self.config.format = next.format;
                self.config.color_space = next.color_space;
                println!("surface: {:?} in {:?}", next.format, next.color_space);
            }
            if next.transform != self.present.transform || next.white_scale != self.present.white_scale
            {
                println!(
                    "output transform: {:?}, diffuse white at {:.2}x",
                    next.transform, next.white_scale
                );
            }
            self.present = next;
            moved
        }

        /// The compositor's half of a frame: draw scenes already built, where
        /// the host placed them, and present.
        ///
        /// Nothing is evaluated or laid out here, so a frame that only moves,
        /// zooms or relights the canvas costs this and no more. Returns
        /// whether a frame was presented, which it is not when the surface
        /// has no texture to give.
        fn compose(
            &mut self,
            gamma: f32,
            (list, materials): (&fairlightui_core::display::DisplayList, &fairlightui_core::material::MaterialTable),
            place: &Placement,
            lighting: fairlightui_core::lighting::Lighting,
            chrome: Option<(&fairlightui_core::display::DisplayList, &Scene, Fit)>,
            stages: &mut Stages,
        ) -> bool {
            let acquiring = std::time::Instant::now();
            // Suboptimal still holds a usable texture, and the frame after a
            // resize is routinely suboptimal; drawing it is better than
            // dropping it. Everything else -- timed out, occluded, outdated,
            // lost -- has no texture to draw into.
            use wgpu::CurrentSurfaceTexture::{Success, Suboptimal};
            let (Success(surface_tex) | Suboptimal(surface_tex)) = self.surface.get_current_texture()
            else {
                return false;
            };
            stages.acquire += acquiring.elapsed();
            let view = surface_tex.texture.create_view(&Default::default());
            // Scale to the window, then build the atlas: glyphs are placed at
            // the size they are drawn, so zooming sharpens text rather than
            // magnifying it.
            let fitting = std::time::Instant::now();
            let display = list.fitted(place.drawn);
            let placing = std::time::Instant::now();
            stages.fit += placing - fitting;
            let atlas = self.glyphs.update(&display);
            stages.atlas += placing.elapsed();
            let frame = Frame {
                display: &display,
                materials,
                lighting: lighting.scaled(place.drawn.scale),
                transform: self.present.transform,
                white_scale: self.present.white_scale,
                gamma,
                glyphs: atlas,
            };
            self.renderer.render_magnified(&frame, place.size, place.magnify, &view, self.config.format);
            // The sidebar, over the top.
            if let Some((list, chrome, fit)) = chrome {
                let fitting = std::time::Instant::now();
                let display = list.fitted(fit);
                let placing = std::time::Instant::now();
                stages.fit += placing - fitting;
                let atlas = self.chrome_glyphs.update(&display);
                stages.atlas += placing.elapsed();
                let frame = Frame {
                    display: &display,
                    materials: &chrome.materials,
                    lighting: chrome.lighting.scaled(fit.scale),
                    transform: self.present.transform,
                    white_scale: self.present.white_scale,
                    gamma,
                    glyphs: atlas,
                };
                self.renderer.render_over(&frame, &view, self.config.format, self.config.width, self.config.height);
            }
            self.renderer.queue.present(surface_tex);
            true
        }
    }

    impl Present {
        /// Ask the display, then decide the surface and the transform together.
        ///
        /// They are one decision. The anchor only applies on an extended-linear
        /// surface -- an `*Srgb` one already calls 1.0 the display's white and
        /// the OS lifts SDR content itself, so applying it there would correct
        /// twice -- and whether we take that surface depends on there being
        /// headroom worth its bandwidth.
        fn query(
            surface: &wgpu::Surface<'static>,
            adapter: &wgpu::Adapter,
            caps: &wgpu::SurfaceCapabilities,
            force_sdr: bool,
        ) -> Present {
            let info = if force_sdr {
                DisplayInfo::Sdr
            } else {
                display_info(&surface.display_hdr_info(adapter))
            };
            let (format, color_space) =
                surface_choice(&caps.format_capabilities, info.is_hdr_capable())
                    .expect("no presentable surface format");
            let white_scale = match color_space {
                wgpu::SurfaceColorSpace::ExtendedSrgbLinear => info.scrgb_white_scale(),
                _ => 1.0,
            };
            Present {
                info,
                format,
                color_space,
                transform: OutputTransform::select(&info),
                white_scale,
            }
        }
    }

    /// Whether a `--display` spec is asking what displays exist.
    ///
    /// `list` as well as `?` because `?` is a glob character: a shell that
    /// finds a one-character filename next to you will substitute it, and one
    /// that finds none will still make you quote it.
    fn is_display_query(spec: &str) -> bool {
        matches!(spec, "?" | "list")
    }

    /// Which monitor a `--display` spec names, by index or by part of its name.
    ///
    /// Names are matched case-insensitively and on a substring, because what
    /// the OS calls a monitor is long, punctuated, and not worth typing: on
    /// Windows it is the adapter and output rather than anything on the bezel.
    /// Index is offered as well because a monitor may report no name at all.
    fn monitor_for(spec: &str, names: &[Option<String>]) -> Option<usize> {
        if let Ok(i) = spec.parse::<usize>() {
            return (i < names.len()).then_some(i);
        }
        let want = spec.to_lowercase();
        names
            .iter()
            .position(|n| n.as_deref().is_some_and(|n| n.to_lowercase().contains(&want)))
    }

    #[cfg(test)]
    mod tests {
        use super::monitor_for;

        fn names() -> Vec<Option<String>> {
            vec![
                Some(r"\\.\DISPLAY1".into()),
                Some(r"\\.\DISPLAY2".into()),
                None,
            ]
        }

        #[test]
        fn a_display_is_named_by_index_or_by_part_of_its_name() {
            assert_eq!(monitor_for("1", &names()), Some(1));
            assert_eq!(monitor_for("display2", &names()), Some(1));
            assert_eq!(monitor_for("DISPLAY1", &names()), Some(0));
        }

        #[test]
        fn an_index_past_the_end_matches_nothing() {
            // Rather than the last display, which would silently open somewhere
            // the caller did not ask for after a monitor was unplugged.
            assert_eq!(monitor_for("9", &names()), None);
        }

        #[test]
        fn an_unnamed_display_is_reachable_by_index_only() {
            assert_eq!(monitor_for("2", &names()), Some(2));
            assert_eq!(monitor_for("unnamed", &names()), None);
        }

        #[test]
        fn a_pointer_in_the_sidebar_does_not_reach_the_scene() {
            use super::{route, Point, Rect, Target};
            let canvas = Rect::new(0.0, 0.0, 840.0, 420.0);
            assert_eq!(route(canvas, Point::new(400.0, 200.0), false, false), Target::Scene);
            assert_eq!(route(canvas, Point::new(900.0, 200.0), false, false), Target::Chrome);
            // The boundary belongs to the sidebar, since `Rect::contains`
            // excludes its far edge and the sidebar starts there.
            assert_eq!(route(canvas, Point::new(840.0, 200.0), false, false), Target::Chrome);
        }

        #[test]
        fn a_drag_that_leaves_the_sidebar_keeps_the_control_it_started_on() {
            use super::{route, Point, Rect, Target};
            let canvas = Rect::new(0.0, 0.0, 840.0, 420.0);
            // Deep in the canvas, but the sidebar holds the grab.
            assert_eq!(route(canvas, Point::new(40.0, 40.0), false, true), Target::Chrome);
            // And the other way: a knob dragged out over the controls.
            assert_eq!(route(canvas, Point::new(900.0, 40.0), true, false), Target::Scene);
        }

        #[test]
        fn a_scene_is_built_again_only_for_what_the_application_can_see() {
            use super::{Built, Id};
            let mut b = Built::default();
            assert!(b.due((None, None)), "nothing has been built");
            b.scene = Some(super::Scene::new(Default::default(), Default::default(), Default::default()));
            assert!(!b.due((None, None)), "nothing changed");
            let knob = Some(Id::new("knob"));
            assert!(b.due((knob, None)), "the pointer moved onto a control");
            b.pointer = (knob, None);
            assert!(!b.due((knob, None)));
            b.stale = true;
            assert!(b.due((knob, None)), "an intent was applied, or time passed");
        }

        #[test]
        fn a_frame_asked_for_is_not_put_off_by_the_frames_before_it() {
            use std::time::{Duration, Instant};
            let mut b = super::Built::default();
            let t0 = Instant::now();
            let second = Duration::from_secs(1);
            assert_eq!(b.ask(t0 + second), t0 + second);
            // A transition's frames, each answered `After` a second again.
            for ms in [16, 33, 50, 500, 900] {
                let now = t0 + Duration::from_millis(ms);
                assert_eq!(b.ask(now + second), t0 + second, "put off by the frame at {ms}ms");
                b.answered(now);
                assert_eq!(b.asked, Some(t0 + second), "answered early, at {ms}ms");
            }
            // Something sooner is taken.
            assert_eq!(b.ask(t0 + Duration::from_millis(950)), t0 + Duration::from_millis(950));
            b.answered(t0 + Duration::from_millis(950));
            assert_eq!(b.asked, None);
        }

        #[test]
        fn asking_what_exists_is_not_a_display_name() {
            use super::is_display_query;
            assert!(is_display_query("?"));
            assert!(is_display_query("list"));
            // Substring matching would otherwise make these creep: a monitor
            // named "...LISTED..." must not be a query, and a query must not
            // be a monitor.
            assert!(!is_display_query("listed"));
            assert!(!is_display_query("DISPLAY1"));
            assert_eq!(monitor_for("?", &names()), None);
        }
    }

    /// Where to put a `w` by `h` logical window to centre it on `monitor`.
    ///
    /// Physical, because a monitor's position only exists in physical pixels --
    /// logical coordinates are per-monitor once two displays scale differently,
    /// which on a mixed desktop they invariably do.
    fn centred_on(
        monitor: &winit::monitor::MonitorHandle,
        w: u32,
        h: u32,
    ) -> winit::dpi::PhysicalPosition<i32> {
        let scale = monitor.scale_factor();
        let size = monitor.size();
        let at = monitor.position();
        let free = |extent: u32, want: f64| ((extent as f64 - want) / 2.0).max(0.0) as i32;
        winit::dpi::PhysicalPosition::new(
            at.x + free(size.width, f64::from(w) * scale),
            at.y + free(size.height, f64::from(h) * scale),
        )
    }

    /// What wgpu reports about the display, in the shape the toolkit decides on.
    ///
    /// The three shapes are disjoint because the platforms are. Apple reports
    /// relative multipliers and no nits; Windows reports nits and no
    /// multiplier; everything else -- Linux through either WSI, and the web --
    /// reports nothing at all, which is not the same as reporting an SDR
    /// display but leads to the same place.
    fn display_info(hdr: &wgpu::DisplayHdrInfo) -> DisplayInfo {
        if let Some(h) = hdr.headroom
            && let (Some(potential), Some(current)) = (h.potential, h.current)
        {
            return DisplayInfo::Edr { potential, current };
        }
        if let Some(l) = hdr.luminance
            && let (Some(max_nits), Some(max_full_frame_nits), Some(sdr_white_nits)) =
                (l.max_nits, l.max_full_frame_nits, l.sdr_white_nits)
        {
            return DisplayInfo::Windows {
                max_nits,
                max_full_frame_nits,
                sdr_white_nits,
                // Windows derives this from the output's current colour space,
                // so it is the live mode and not merely what the panel could do.
                hdr_active: hdr.coarse.and_then(|c| c.high_dynamic_range).unwrap_or(false),
            };
        }
        DisplayInfo::Sdr
    }

    /// Which of the two scenes an event belongs to.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    enum Target {
        #[default]
        Scene,
        Chrome,
    }

    /// Which scene an event at `at` is for, in logical pixels.
    ///
    /// **A grab outranks position.** A drag that starts on a slider and leaves
    /// the sidebar has to keep the slider, which is the property [`Ui`]
    /// already has within one scene and which two routers would otherwise
    /// lose between them. Position only decides when neither holds one.
    fn route(canvas: Rect, at: Point, scene_grab: bool, chrome_grab: bool) -> Target {
        if chrome_grab {
            Target::Chrome
        } else if scene_grab || canvas.contains(at) {
            Target::Scene
        } else {
            Target::Chrome
        }
    }

    /// The window in logical pixels, and how many physical ones each is.
    ///
    /// The space the sidebar is laid out in and the cursor is reasoned about
    /// in. Winit reports the cursor in physical pixels, so everything the
    /// sidebar is asked about the pointer has to come back through `unit`.
    fn logical(state: &State) -> (Size, f32) {
        let unit = state.window.scale_factor() as f32;
        (
            Size::new(state.config.width as f32 / unit, state.config.height as f32 / unit),
            unit,
        )
    }

    impl Host {
        /// Take note of what the window system asks for, and draw in it
        /// unless something said otherwise.
        fn follow(&mut self, theme: Option<winit::window::Theme>) {
            self.system = theme;
            self.choose_scheme();
        }

        /// Tell the scene and the sidebar which scheme is in force: the
        /// sidebar's choice where there is one, which `--scheme` seeded, and
        /// otherwise the flag; failing both, the window system's. A system
        /// that says nothing gets the default.
        ///
        /// Called after anything that may have changed it. Saying the same
        /// scheme again costs nothing, since a document that is already in it
        /// does nothing.
        fn choose_scheme(&mut self) {
            let chosen = match self.inspector.as_ref() {
                Some(insp) => insp.scheme,
                None => self.args.scheme,
            };
            let scheme = chosen.unwrap_or(match self.system {
                Some(winit::window::Theme::Light) => Scheme::Light,
                Some(winit::window::Theme::Dark) => Scheme::Dark,
                None => Scheme::default(),
            });
            if self.built.scheme != Some(scheme) {
                self.built.scheme = Some(scheme);
                self.built.stale = true;
                self.app.scheme(scheme);
            }
            if let Some(Err(e)) = self.sidebar.as_mut().map(|s| s.scheme(scheme)) {
                eprintln!("sidebar: will not draw {scheme}\n{e}");
            }
        }

        /// One input event: route it, then apply whatever the user asked for.
        ///
        /// This is the whole loop. The toolkit decides *what was asked*; the
        /// application decides *what that means*. A plugin swaps the body of
        /// `App::apply` for parameter writes bracketed as host gestures and
        /// changes nothing else.
        ///
        /// With a sidebar there are two of everything -- two scenes, two
        /// routers -- and the only new decision is which one an event is for.
        ///
        /// Returns whether it changed anything either scene is built from: an
        /// intent applied, or what is hovered or held. A pointer that moves
        /// over a control it was already over changes neither.
        fn input(&mut self, kind: EventKind) -> bool {
            let pointers = |h: &Host| (h.ui.hover(), h.ui.pressed(), h.chrome_ui.hover(), h.chrome_ui.pressed());
            let before = pointers(self);
            let acted = self.route(kind);
            acted || pointers(self) != before
        }

        /// Route one input event, returning whether any intent came of it.
        fn route(&mut self, kind: EventKind) -> bool {
            let Some(state) = self.state.as_ref() else { return false };
            let mut acted = false;
            let ev = Event {
                kind,
                pos: self.cursor,
                mods: self.mods,
                time: self.start.elapsed().as_secs_f64(),
            };
            let (logical, unit) = logical(state);

            let to = match self.inspector.as_ref() {
                None => Target::Scene,
                Some(insp) => route(
                    insp.canvas(logical),
                    Point::new(ev.pos.x / unit, ev.pos.y / unit),
                    self.ui.active().is_some(),
                    self.chrome_ui.active().is_some(),
                ),
            };

            // Tell the side losing the pointer, or its hover stays lit on a
            // control the pointer left. `Ui::leave` also cancels a grab, which
            // is another reason the grab check comes first: a side holding one
            // is never the side losing the pointer.
            if to != self.over {
                let leave = Event { kind: EventKind::PointerLeave, ..ev };
                match self.over {
                    Target::Scene => {
                        if let Some(scene) = self.built.scene.as_ref() {
                            for action in self.ui.event(leave, &scene.display) {
                                self.app.apply(action);
                                acted = true;
                            }
                        }
                    }
                    Target::Chrome => {
                        if let Some((chrome, _)) = self.sidebar.as_ref().and_then(|s| s.last()) {
                            self.chrome_ui.event(leave, &chrome.display);
                        }
                    }
                }
                self.over = to;
            }

            match to {
                Target::Scene => {
                    let Some(scene) = self.built.scene.as_ref() else { return acted };
                    for action in self.ui.event(ev, &scene.display) {
                        self.app.apply(action);
                        acted = true;
                    }
                }
                Target::Chrome => {
                    let Some((chrome, _)) = self.sidebar.as_ref().and_then(|s| s.last()) else { return acted };
                    let actions = self.chrome_ui.event(ev, &chrome.display);
                    acted |= !actions.is_empty();
                    let (Some(insp), Some(sidebar)) = (self.inspector.as_mut(), self.sidebar.as_ref())
                    else {
                        return acted;
                    };
                    let canvas = insp.canvas(logical);
                    // The sidebar is a document, and a gesture on it is read
                    // back as which control it was; the inspector decides
                    // what that does.
                    for action in actions.into_iter().filter_map(|a| sidebar.intent(a)) {
                        if let Some(line) = insp.apply(action, self.natural, canvas) {
                            print!("{line}");
                        }
                    }
                    self.choose_scheme();
                }
            }
            if acted {
                self.built.stale = true;
            }
            acted
        }

        /// A wheel notch over the canvas with ctrl held: zoom, not nudge.
        ///
        /// Ctrl because it is the convention everywhere else and because it
        /// steals nothing -- the router passes modifiers through and no
        /// control reads ctrl. Returns whether the notch was spent here.
        fn zoom_gesture(&mut self, dy: f32) -> bool {
            let Some(state) = self.state.as_ref() else { return false };
            let (logical, unit) = logical(state);
            let Some(insp) = self.inspector.as_mut() else { return false };
            let at = Point::new(self.cursor.x / unit, self.cursor.y / unit);
            if !insp.canvas(logical).contains(at) || dy == 0.0 {
                return false;
            }
            insp.zoom_step(dy > 0.0);
            true
        }

        /// One of the sidebar's controls, reached from the keyboard.
        ///
        /// Returns whether the key was spent, so an unknown one still falls
        /// through to whatever the host does with it.
        fn key(&mut self, key: &str) -> bool {
            let Some(state) = self.state.as_ref() else { return false };
            let (logical, _) = logical(state);
            let natural = self.natural;
            let Some(insp) = self.inspector.as_mut() else { return false };
            let canvas = insp.canvas(logical);
            let act = |insp: &mut Inspector, id| {
                if let Some(line) = insp.apply(Action::Activate { id }, natural, canvas) {
                    print!("{line}");
                }
            };
            match key {
                "-" | "_" => insp.zoom_step(false),
                "=" | "+" => insp.zoom_step(true),
                "0" => act(insp, inspector::ZOOM_FIT),
                "1" => act(insp, inspector::ZOOM_ONE),
                "n" | "N" => act(insp, inspector::PIXELS),
                "p" | "P" => act(insp, inspector::PRINT_RIG),
                "t" | "T" => act(insp, inspector::SCHEME_NEXT),
                // Hiding the sidebar gives the whole window to the scene,
                // which is what a screenshot of the design wants.
                "s" | "S" => insp.shown = !insp.shown,
                _ => return false,
            }
            self.choose_scheme();
            true
        }
    }

    impl ApplicationHandler for Host {
        /// Release the graphics stack while winit's connection is still live.
        ///
        /// Belt and braces, not the fix: [`State`]'s field order is what stops
        /// the crash, and this was measured to be neither necessary nor
        /// sufficient on its own. Kept because it makes the teardown point
        /// explicit rather than incidental to where `run` returns.
        fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
            self.state = None;
        }

        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.state.is_some() {
                return;
            }
            // The scene decides its own half and the sidebar adds its
            // furniture, so a scene still opens at the size it was designed
            // for whether or not there are controls beside it.
            let (w, h) = match self.inspector.as_ref() {
                Some(insp) => insp.window(self.args.target(self.natural)),
                None => self.args.target(self.natural),
            };
            let mut attrs = Window::default_attributes()
                .with_title(self.app.title().to_string())
                .with_inner_size(winit::dpi::LogicalSize::new(w, h));
            if let Some(insp) = self.inspector.as_ref() {
                // Otherwise the sidebar can be dragged into a shape it was not
                // laid out for, and the clip on its body is all that stops the
                // page spilling over the canvas.
                let (mw, mh) = insp.min_window();
                attrs = attrs.with_min_inner_size(winit::dpi::LogicalSize::new(mw, mh));
            }
            if let Some(spec) = self.args.display.as_deref() {
                let monitors: Vec<_> = event_loop.available_monitors().collect();
                let names: Vec<_> = monitors.iter().map(|m| m.name()).collect();
                let list = |to_stderr: bool| {
                    for (i, name) in names.iter().enumerate() {
                        let line = format!("  {i}: {}", name.as_deref().unwrap_or("(unnamed)"));
                        if to_stderr {
                            eprintln!("{line}");
                        } else {
                            println!("{line}");
                        }
                    }
                };
                // Asking what there is, which cannot be answered before the
                // event loop is running: monitors come from `ActiveEventLoop`.
                // Hence a query that reports and exits from in here, rather
                // than a flag handled beside `--caps`.
                if is_display_query(spec) {
                    println!("displays:");
                    list(false);
                    event_loop.exit();
                    return;
                }
                match monitor_for(spec, &names) {
                    Some(i) => {
                        let m = &monitors[i];
                        println!("opening on display {i}: {}", names[i].as_deref().unwrap_or("?"));
                        attrs = attrs.with_position(centred_on(m, w, h));
                    }
                    // Not fatal, deliberately. The usual source of a spec is
                    // `FAIRLIGHTUI_DISPLAY`, and a monitor that is unplugged
                    // for the afternoon should not stop the program starting.
                    None => {
                        eprintln!("no display matches {spec:?}; opening where the system puts it");
                        list(true);
                    }
                }
            }
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
            self.follow(window.theme());

            let instance = wgpu::Instance::default();
            let surface = instance.create_surface(window.clone()).expect("create surface");
            let adapter = pollster::block_on(best_adapter(&instance, Some(&surface)))
                .expect("no adapter for this surface");

            let caps = surface.get_capabilities(&adapter);
            let present = Present::query(&surface, &adapter, &caps, self.args.sdr);
            let size = window.inner_size();
            // The scale factor, because how big the chrome comes out depends
            // on it and it is otherwise invisible: a compositor reporting 1 on
            // a HiDPI panel and one reporting 2 are indistinguishable from a
            // screenshot of the result.
            println!(
                "window: {}x{} physical at {:.2}x",
                size.width,
                size.height,
                window.scale_factor()
            );
            println!("adapter: {}", adapter.get_info().name);
            println!("display: {:?}", present.info);
            println!("surface: {:?} in {:?}", present.format, present.color_space);
            println!(
                "output transform: {:?}, diffuse white at {:.2}x",
                present.transform, present.white_scale
            );

            let mut renderer = pollster::block_on(Renderer::with_adapter(&adapter)).expect("device");
            renderer.measure(self.args.timing);
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format: present.format,
                color_space: present.color_space,
                width: size.width.max(1),
                height: size.height.max(1),
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                // Opaque where offered. The renderer leaves alpha at zero on
                // uncovered pixels, so a compositing alpha mode would let the
                // desktop show through the letterbox instead of a border.
                alpha_mode: caps
                    .alpha_modes
                    .iter()
                    .copied()
                    .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                    .unwrap_or(caps.alpha_modes[0]),
                view_formats: vec![],
            };
            surface.configure(&renderer.device, &config);
            self.state = Some(State {
                surface,
                renderer,
                glyphs: text::Glyphs::new(),
                chrome_glyphs: text::Glyphs::new(),
                window,
                config,
                adapter,
                present,
            });
            if let Some(state) = &self.state {
                state.window.request_redraw();
            }
        }

        /// A frame the application asked for by time, which nothing else
        /// will have asked for.
        fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) {
            let (StartCause::ResumeTimeReached { .. }, Some(state)) = (cause, &self.state) else { return };
            match (self.app.wake(), self.wait) {
                (false, Some(wait)) => {
                    let at = std::time::Instant::now() + wait;
                    self.built.asked = Some(at);
                    event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                }
                _ => {
                    self.built.stale = true;
                    state.window.request_redraw();
                }
            }
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
            let Some(state) = self.state.as_mut() else { return };
            // What may change what the window shows: a press, a wheel, a key,
            // a resize, a display or a scheme. The frame is drawn once however
            // many of them arrive before it. A pointer moving is not here: it
            // is the commonest event and usually changes nothing, so it asks
            // for itself below. Nor is the rest -- raw axis motion, focus, IME
            // -- which X11 sends alongside every movement of the pointer.
            if matches!(
                event,
                WindowEvent::MouseInput { .. }
                    | WindowEvent::MouseWheel { .. }
                    | WindowEvent::CursorLeft { .. }
                    | WindowEvent::KeyboardInput { .. }
                    | WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::Moved(_)
                    | WindowEvent::ThemeChanged(_)
            ) {
                state.window.request_redraw();
            }
            match event {
                WindowEvent::CloseRequested => event_loop.exit(),
                WindowEvent::ThemeChanged(theme) => self.follow(Some(theme)),
                WindowEvent::CursorMoved { position, .. } => {
                    let to = Point::new(position.x as f32, position.y as f32);
                    let was = self.cursor;
                    self.cursor = to;
                    // A pan is the canvas moving rather than a control being
                    // driven, so it does not go through a router at all.
                    if let Some(_from) = self.panning {
                        let unit = state.window.scale_factor() as f32;
                        let (logical, _) = logical(state);
                        let natural = self.natural;
                        if let Some(insp) = self.inspector.as_mut() {
                            let canvas = insp.canvas(logical);
                            let d = Point::new((to.x - was.x) / unit, (to.y - was.y) / unit);
                            insp.pan_by(d, natural, canvas);
                        }
                        state.window.request_redraw();
                        return;
                    }
                    if self.input(EventKind::PointerMove)
                        && let Some(state) = self.state.as_ref()
                    {
                        state.window.request_redraw();
                    }
                }
                WindowEvent::MouseInput { state: btn_state, button, .. } => {
                    let button = match button {
                        winit::event::MouseButton::Left => Button::Left,
                        winit::event::MouseButton::Right => Button::Right,
                        _ => Button::Middle,
                    };
                    let pressed = btn_state == winit::event::ElementState::Pressed;
                    // The middle button pans the canvas -- but only when there
                    // is nothing to cancel, since abandoning a drag with
                    // another button is the convention `Ui` implements and the
                    // one a user reaches for to get out of a gesture.
                    if button == Button::Middle && self.inspector.is_some() {
                        let idle = self.ui.active().is_none() && self.chrome_ui.active().is_none();
                        if pressed && idle {
                            let (logical, unit) = logical(state);
                            let at = Point::new(self.cursor.x / unit, self.cursor.y / unit);
                            let over_canvas = self
                                .inspector
                                .as_ref()
                                .is_some_and(|i| i.canvas(logical).contains(at));
                            if over_canvas {
                                self.panning = Some(self.cursor);
                                return;
                            }
                        }
                        if !pressed && self.panning.take().is_some() {
                            return;
                        }
                    }
                    self.input(if pressed {
                        EventKind::PointerDown(button)
                    } else {
                        EventKind::PointerUp(button)
                    });
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    let (dx, dy) = match delta {
                        winit::event::MouseScrollDelta::LineDelta(x, y) => (x, y),
                        // A pixel delta is far finer than a notch, so scale it
                        // down or one flick sweeps the whole range.
                        winit::event::MouseScrollDelta::PixelDelta(p) => {
                            (p.x as f32 / 50.0, p.y as f32 / 50.0)
                        }
                    };
                    if self.mods.ctrl && self.zoom_gesture(dy) {
                        return;
                    }
                    self.input(EventKind::Scroll { dx, dy });
                }
                WindowEvent::CursorLeft { .. } => {
                    self.input(EventKind::PointerLeave);
                }
                WindowEvent::ModifiersChanged(m) => {
                    let st = m.state();
                    self.mods = Modifiers {
                        shift: st.shift_key(),
                        ctrl: st.control_key(),
                        alt: st.alt_key(),
                    };
                }
                WindowEvent::KeyboardInput { event, .. } => {
                    use winit::keyboard::{Key, NamedKey};
                    if !event.state.is_pressed() {
                        return;
                    }
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => event_loop.exit(),
                        Key::Named(NamedKey::Tab) => {
                            if let Some(insp) = self.inspector.as_mut() {
                                let next = (inspector::Tab::ALL
                                    .iter()
                                    .position(|t| *t == insp.tab)
                                    .unwrap_or(0)
                                    + 1)
                                    % inspector::Tab::ALL.len();
                                insp.tab = inspector::Tab::ALL[next];
                            }
                        }
                        Key::Character(c) => {
                            self.key(c.as_str());
                        }
                        _ => {}
                    }
                }
                WindowEvent::Resized(size) => {
                    state.config.width = size.width.max(1);
                    state.config.height = size.height.max(1);
                    state.refresh_display(self.args.sdr);
                    state.surface.configure(&state.renderer.device, &state.config);
                }
                // Moving is how the window reaches a different display, and on
                // Windows it is also the only notice a Win32 program gets that
                // the HDR configuration may have changed. Neither event fires
                // for the brightness slider alone -- Microsoft's answer to that
                // is to poll `IDXGIFactory1::IsCurrent` every frame, which wgpu
                // does not expose. The slider moves rarely; the window moving
                // between a laptop panel and an external monitor does not.
                WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    if state.refresh_display(self.args.sdr) {
                        state.surface.configure(&state.renderer.device, &state.config);
                    }
                }
                WindowEvent::RedrawRequested => {
                    let t = self.start.elapsed().as_secs_f64();
                    let target = Size::new(state.config.width as f32, state.config.height as f32);
                    let unit = state.window.scale_factor() as f32;
                    let (logical, _) = logical(state);

                    // Build: the application's scene only if something it can
                    // see has changed, and the sidebar's likewise.
                    let pointer = (self.ui.hover(), self.ui.pressed());
                    if self.built.due(pointer) {
                        self.app.pointer(pointer.0, pointer.1);
                        self.built.pointer = pointer;
                        let building = std::time::Instant::now();
                        self.built.scene = Some(self.app.scene(t, &mut self.metrics));
                        spill(self.app.as_ref());
                        self.stages.build += building.elapsed();
                        self.stages.built += 1;
                        self.built.stale = false;
                        self.built.answered(std::time::Instant::now());
                        let generation = self.app.generation();
                        if generation != self.built.generation {
                            self.built.generation = generation;
                            self.animator.snap_next();
                        }
                    }
                    let scene = self.built.scene.as_ref().expect("just built");
                    if let Some(insp) = self.inspector.as_mut() {
                        insp.unit = unit;
                        insp.observe(scene.lighting);
                        // Idempotent, and every frame: a zoom-out or a resize
                        // moves the limit, so clamping only on a drag would
                        // leave a scene flung off an edge it was legal before.
                        let canvas = insp.canvas(logical);
                        insp.clamp_pan(self.natural, canvas);
                    }
                    // Laid out in logical pixels and drawn at the display's
                    // scale, which is the whole of what a fit is -- so a
                    // 248-pixel sidebar is 248 logical pixels on any display
                    // rather than half that on a 2x one.
                    let sidebar_began = std::time::Instant::now();
                    let chrome = match (self.inspector.as_ref(), self.sidebar.as_mut()) {
                        (Some(insp), Some(sidebar)) => {
                            if let Some(line) = sidebar.refresh() {
                                eprint!("{line}");
                                self.chrome_animator.snap_next();
                            }
                            // So a held switch sinks.
                            sidebar.pointer(self.chrome_ui.hover(), self.chrome_ui.pressed());
                            let (chrome, place) = sidebar.scene(insp, logical, &mut self.metrics);
                            // Where the sidebar sits in the window's logical
                            // pixels, then those drawn at the display's scale.
                            let fit = Fit { scale: place.scale * unit, dx: place.dx * unit, dy: place.dy * unit };
                            self.chrome_ui.set_fit(fit);
                            Some((chrome, fit))
                        }
                        _ => None,
                    };

                    self.stages.sidebar += sidebar_began.elapsed();
                    // Place: where the scene lands is the sidebar's business
                    // when there is one: it holds the zoom and the pan, and
                    // knows how much of the window is canvas. Without one this
                    // is the fit the viewer always had, window-sized and
                    // centred.
                    let (fit, area, lighting, pixels) = match self.inspector.as_ref() {
                        Some(insp) => {
                            let canvas = insp.canvas(logical);
                            let area = Rect::new(canvas.x * unit, canvas.y * unit, canvas.w * unit, canvas.h * unit);
                            (insp.fit(self.natural, canvas, unit), area, insp.lighting(), insp.pixels)
                        }
                        None => {
                            let area = Rect::new(0.0, 0.0, target.w, target.h);
                            let fit = Fit::contain(self.natural, target);
                            (fit, area, self.rig_flags.applied(scene.lighting), self.args.pixels)
                        }
                    };
                    let place = Placement::new(self.natural, fit, area, pixels);
                    self.ui.set_fit(place.fit);

                    // Hit-testing reads the list as built, which is where
                    // things are going; this is only where they are drawn.
                    let animating = std::time::Instant::now();
                    let shown = self.animator.present(&scene.display, t);
                    let chrome_shown = chrome.map(|(c, fit)| (self.chrome_animator.present(&c.display, t), c, fit));
                    self.stages.animate += animating.elapsed();
                    let chrome = chrome_shown.as_ref().map(|(list, c, fit)| (&**list, *c, *fit));
                    if !state.compose(self.args.gamma, (&shown, &scene.materials), &place, lighting, chrome, &mut self.stages) {
                        return;
                    }
                    self.stages.frames += 1;
                    if self.args.timing && self.stages.due() {
                        print!("{}", self.stages.report(state.renderer.take_timing()));
                    }
                    self.drawn += 1;
                    if self.args.frames.is_some_and(|n| self.drawn >= n) {
                        event_loop.exit();
                        return;
                    }
                    // `--frames` counts frames, so it draws them back to back
                    // whatever the scene would rather.
                    let next = match self.args.frames {
                        Some(_) => NextFrame::Now,
                        None => self.app.next_frame(t),
                    };
                    match next {
                        NextFrame::Now => {
                            self.built.stale = true;
                            event_loop.set_control_flow(ControlFlow::Wait);
                            state.window.request_redraw();
                        }
                        NextFrame::After(wait) => {
                            self.wait = Some(wait);
                            let at = self.built.ask(std::time::Instant::now() + wait);
                            event_loop.set_control_flow(ControlFlow::WaitUntil(at));
                        }
                        // What was asked for before still stands.
                        NextFrame::Idle => event_loop.set_control_flow(match self.built.asked {
                            Some(at) => ControlFlow::WaitUntil(at),
                            None => ControlFlow::Wait,
                        }),
                    }
                    // A transition on its way draws again without building:
                    // the scene it is moving towards is the one already built.
                    if self.animator.moving() || self.chrome_animator.moving() {
                        state.window.request_redraw();
                    }
                }
                _ => {}
            }
        }
    }

    pub fn run(
        args: Args,
        app: Box<dyn App>,
        metrics: Shaper,
        natural: Size,
        inspector: Option<Inspector>,
        rig_flags: RigFlags,
    ) {
        let event_loop = EventLoop::new().expect("event loop");
        event_loop.set_control_flow(ControlFlow::Wait);
        let mut host = Host {
            args,
            app,
            metrics,
            ui: Ui::new(),
            cursor: Point::new(0.0, 0.0),
            mods: Modifiers::default(),
            natural,
            start: std::time::Instant::now(),
            state: None,
            built: Built::default(),
            animator: fairlightui_core::motion::Animator::new(),
            chrome_animator: fairlightui_core::motion::Animator::new(),
            stages: Stages::new(),
            drawn: 0,
            wait: None,
            sidebar: inspector.as_ref().map(|_| {
                crate::sidebar::Sidebar::open().unwrap_or_else(|e| {
                    eprintln!("{e}");
                    std::process::exit(1);
                })
            }),
            inspector,
            chrome_ui: Ui::new(),
            over: Target::default(),
            panning: None,
            rig_flags,
            system: None,
        };
        event_loop.run_app(&mut host).expect("run");
    }
}
