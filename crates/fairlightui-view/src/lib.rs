//! Hosting a fairlightui application: a window, a PNG, or a scene file.
//!
//! An application is an [`App`]: state, a function from that state to a
//! [`Scene`], and a place to apply the [`Action`]s the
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
//! module. That is 250 lines including a drop-order constraint that segfaults
//! when it is got wrong (see `window::State`), and a copy is a copy of that
//! too.

pub mod compressor;
pub mod scenefile;
pub mod inspector;
pub mod picker;
pub mod browser;
pub mod sidebar;

pub use fairlightui_host::{check, document, text, App, NextFrame, Notice, Scene, Scheme};

use crate::inspector::{Inspector, RigFlags};
use fairlightui_core::color::Color;
use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::output::{DisplayInfo, OutputTransform};
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_core::window::{DevicePoint, DeviceRect, DeviceSize, LogicalPoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_gpu::{connect, connect_surface, surface_choice, Frame, Magnify, Renderer, Swapchain, View};


/// Print what `app` has to say, on stderr, because `--png` and `--dump`
/// report on stdout.
fn spill(app: &(impl App + ?Sized)) {
    for n in app.notices() {
        eprint!("{n}");
    }
}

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
    /// `--complete`: `--check` loads with [`fairlightui_lang::Mode::Complete`].
    pub complete: bool,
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
    /// `--view lit|height`: what the scene is drawn as, in the window and in
    /// a PNG. H switches it in the window. The sidebar is always lit.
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
            ui_scale: inspector::DEFAULT_UI_SCALE,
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
    pub fn new(natural: Size, fit: Fit, area: DeviceRect, pixels: bool) -> Placement {
        let fit = Fit { dx: fit.dx.round(), dy: fit.dy.round(), ..fit };
        if pixels {
            let size = (natural.w.ceil().max(1.0) as u32, natural.h.ceil().max(1.0) as u32);
            let magnify = Magnify { scale: fit.scale, origin: (fit.dx as i32, fit.dy as i32) };
            return Placement { fit, drawn: Fit::IDENTITY, size, magnify };
        }
        let extent = DeviceRect::new(
            fit.dx,
            fit.dy,
            (natural.w * fit.scale).ceil().max(1.0),
            (natural.h * fit.scale).ceil().max(1.0),
        );
        let area = DeviceRect::new(area.x.round(), area.y.round(), area.w.floor(), area.h.floor());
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
    prefer_hardware_driver();

    // The rig the flags asked for, read once and before anything renders.
    // Complaints go to stderr rather than stopping the program, which is the
    // judgment `--display` already makes about a flag out of a shell history.
    let (rig_flags, complaints) =
        RigFlags::parse(args.layers.as_deref(), args.rig.as_deref());
    for line in complaints {
        eprintln!("{line}");
    }

    if !(args.check || args.dump.is_some() || args.png.is_some()) {
        // `--zoom` is the opening zoom rather than only an opening size once
        // there is a control for it, and it is both: the window opens big
        // enough to show the scene at the zoom that was asked for.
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
        return window::run(args, make, inspector, rig_flags);
    }

    let mut metrics = fairlightui_text::bundled::shaper();
    let mut app = make();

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

    app.scheme(args.scheme.unwrap_or_default());
    if let Some(window) = args.window() {
        app.window(Some(window));
    }

    if let Some(path) = &args.dump {
        let scene = app.scene(0.0, &mut metrics);
        spill(&app);
        crate::scenefile::write(path, &scene).expect("write scene");
        println!(
            "wrote {path}: {} commands, {} materials",
            scene.display.len(),
            scene.materials.len()
        );
        return;
    }

    let path = args.png.as_deref().expect("a window unless `--check`, `--dump` or `--png`");
    let scene = app.scene(0.0, &mut metrics);
    spill(&app);
    let natural = scene.display.viewport;
    let (w, h) = args.target(natural);
    // Fit before building the atlas: glyph outlines are placed at the size
    // they will be drawn, which is what keeps text sharp under zoom. In
    // pixel mode they are drawn at 1:1, and the enlarging comes after.
    // A file has no display to scale for: its pixels are device pixels.
    let target = DeviceSize::from_whole((w, h));
    let fit = Fit::contain(natural, target);
    let area = DeviceRect::from_size(target);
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
        view: args.view,
    };
    let img = r.render_magnified_to_image(&frame, place.size, place.magnify, w, h);
    write_png(path, &img).expect("write png");
    println!("wrote {path} ({w}x{h}) from a {}x{} scene", natural.w, natural.h);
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
        let scene = crate::scenefile::read(&path).unwrap_or_else(|e| {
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
        if let Ok(fresh) = crate::scenefile::read(&self.path) {
            *self.last.borrow_mut() = fresh;
        }
        self.last.borrow().clone()
    }

    /// A scene file has no clock, so it changes only when it is rewritten.
    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(fairlightui_host::RELOAD_POLL)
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

/// A wgpu instance as wgpu's own environment variables say: `WGPU_BACKEND`
/// to keep to some backends, and its debugging flags.
fn instance_descriptor() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor::new_without_display_handle_from_env()
}

/// What the adapters and, where we can ask, the display report.
fn report_capabilities() {
    let instance = wgpu::Instance::new(instance_descriptor());
    println!("adapters:");
    for a in pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all())) {
        let i = a.get_info();
        println!("  {:?}  {}  ({:?})", i.backend, i.name, i.device_type);
    }
    // Which of them a window would get. Listing alone does not answer that, and
    // the answer is the whole question when one of them is software.
    if let Some(best) = pollster::block_on(connect(instance_descriptor())) {
        let i = best.adapter.get_info();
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
    use fairlightui_core::interact::{Button, Event, EventKind, KeyName, KeyPress, Modifiers, PIXELS_PER_NOTCH, Pointer};
    use fairlightui_host::{Front, Pane};
    use fairlightui_text::Shaper;
    use winit::application::ApplicationHandler;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
    use winit::window::{Window, WindowId};

    struct Host {
        args: Args,
        /// The application, on a thread of its own, and what routes input
        /// to it and draws its scenes here. The sidebar's furniture is beside
        /// it, not in it.
        front: Front,
        /// Where the pointer is, as winit reports it.
        cursor: DevicePoint,
        mods: Modifiers,
        start: web_time::Instant,
        state: Option<State>,
        /// Where the frames' time went since it was last said; see
        /// `Args::timing`.
        stages: Stages,
        drawn: u32,
        /// The control sidebar, when there is one.
        ///
        /// Its absence is the viewer as it was: the whole window is the scene
        /// and resizing rescales it.
        inspector: Option<Inspector>,
        /// The document that draws the sidebar, whenever there is an
        /// inspector for it to show.
        sidebar: Option<crate::sidebar::Sidebar>,
        /// What the sidebar measures its text with. Its own, because the
        /// app's is on the app's thread.
        metrics: Shaper,
        /// The router, animator and glyphs for the sidebar's own scene.
        ///
        /// A second pane rather than a second display list through the
        /// first, because a router's hover and grab belong to one scene and
        /// the two scenes are genuinely separate. The sidebar builds its own
        /// scene, so it is not an editor.
        chrome: Pane,
        /// The browser on the window's left, whenever there is an inspector,
        /// and the router, animator and glyphs for its scene.
        browser: Option<crate::browser::Browser>,
        browse: Pane,
        /// Which scene the pointer was last over, so the one it left can be
        /// told when it crosses.
        over: Target,
        /// Where a middle-button drag started, while one is going on.
        ///
        /// The pan is the canvas's, so it is here rather than in either `Ui`:
        /// no node declared it and no hit test finds it.
        panning: Option<DevicePoint>,
        /// What `--layers` and `--rig` asked for.
        ///
        /// Only read where there is no sidebar: one seeded from these answers
        /// for itself from then on, and has to, or a slider would be fighting
        /// a flag every frame.
        rig_flags: RigFlags,
        /// What the window system last asked for, kept so that choosing
        /// SYSTEM again has something to go back to.
        system: Option<winit::window::Theme>,
        /// How long each step to the first frame took, until it is shown.
        startup: Option<Startup>,
        /// The surface picked on the finish page, and what it was made of.
        picker: crate::picker::Picker,
        /// Whether the app has been asked to say where its finishes were
        /// written, which it is while the finish page is open.
        sources: bool,
        /// Where the scene was last drawn: its display list's units to the
        /// window's physical pixels, for picking.
        scene_fit: Fit,
        /// The cursor last shown, so it is set only when it changes.
        cursor_icon: winit::window::CursorIcon,
        /// The smallest the window was last allowed to be.
        min_window: Option<LogicalSize>,
    }

    /// The window system's shape for a control's cursor.
    fn icon(c: fairlightui_core::semantics::Cursor) -> winit::window::CursorIcon {
        use fairlightui_core::semantics::Cursor;
        use winit::window::CursorIcon;
        match c {
            Cursor::Arrow => CursorIcon::Default,
            Cursor::Pointer => CursorIcon::Pointer,
            Cursor::Text => CursorIcon::Text,
            Cursor::ResizeX => CursorIcon::EwResize,
            Cursor::ResizeY => CursorIcon::NsResize,
        }
    }

    /// The steps from the event loop starting to the first frame presented,
    /// each named by what had just finished, and reported once in one line.
    ///
    /// The window is hidden until the first frame has been tried, so the
    /// steps after `window` are how long it takes to appear.
    struct Startup {
        began: web_time::Instant,
        marks: Vec<(&'static str, web_time::Instant)>,
    }

    impl Startup {
        fn new() -> Self {
            Startup { began: web_time::Instant::now(), marks: Vec::new() }
        }

        fn mark(&mut self, step: &'static str) {
            self.marks.push((step, web_time::Instant::now()));
        }

        fn report(&self) -> String {
            let mut line = String::from("startup:");
            let mut last = self.began;
            for &(step, at) in &self.marks {
                line += &format!(" {step} {:.0}ms,", (at - last).as_secs_f64() * 1e3);
                last = at;
            }
            line += &format!(" total {:.0}ms", (last - self.began).as_secs_f64() * 1e3);
            line
        }
    }

    /// The host's half of where a frame goes, summed; the renderer keeps the
    /// rest. Every stage is per frame drawn except `build`, which is per
    /// scene built, since most frames build nothing.
    struct Stages {
        since: web_time::Instant,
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
                since: web_time::Instant::now(),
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

    /// **Field order is drop order, and it is the whole fix.** Measured: with
    /// `window` declared first this segfaults on exit 40 runs out of 40; with
    /// the surface first, 0 out of 20. The surface is the swapchain's, which
    /// declares it first too.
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
        swapchain: Swapchain,
        renderer: Renderer,
        window: Arc<Window>,
        /// Kept to re-ask the display what it can do. Nothing else needs it.
        adapter: wgpu::Adapter,
        present: Present,
        /// Whether the window has been made visible, which it is once the
        /// first frame has been tried; see `resumed`.
        shown: bool,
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
        /// Returns whether the surface itself changed, which it has then
        /// been reconfigured for. Turning HDR on in Settings while the window is
        /// open moves us from an eight-bit surface to a float one, and that is
        /// a new swapchain rather than a new uniform.
        fn refresh_display(&mut self, force_sdr: bool) -> bool {
            let surface = self.swapchain.surface();
            let caps = surface.get_capabilities(&self.adapter);
            let next = Present::query(surface, &self.adapter, &caps, force_sdr);
            let moved = self.swapchain.present_in(next.format, next.color_space);
            if moved {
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
            view: View,
            (list, materials, glyphs): (
                &fairlightui_core::display::DisplayList,
                &fairlightui_core::material::MaterialTable,
                &mut text::Glyphs,
            ),
            place: &Placement,
            lighting: fairlightui_core::lighting::Lighting,
            overlays: Vec<(&fairlightui_core::display::DisplayList, &Scene, Fit, &mut text::Glyphs)>,
            stages: &mut Stages,
        ) -> bool {
            let acquiring = web_time::Instant::now();
            // Suboptimal still holds a usable texture, and the frame after a
            // resize is routinely suboptimal; drawing it is better than
            // dropping it. Everything else -- timed out, occluded, outdated,
            // lost -- has no texture to draw into.
            let Some(target) = self.swapchain.acquire() else { return false };
            stages.acquire += acquiring.elapsed();
            // Scale to the window, then build the atlas: glyphs are placed at
            // the size they are drawn, so zooming sharpens text rather than
            // magnifying it.
            let fitting = web_time::Instant::now();
            let display = list.fitted(place.drawn);
            let placing = web_time::Instant::now();
            stages.fit += placing - fitting;
            let atlas = glyphs.update(&display);
            stages.atlas += placing.elapsed();
            let frame = Frame {
                display: &display,
                materials,
                lighting: lighting.scaled(place.drawn.scale),
                transform: self.present.transform,
                white_scale: self.present.white_scale,
                gamma,
                glyphs: atlas,
                view,
            };
            self.renderer.render_magnified(&frame, place.size, place.magnify, &target.view, target.format);
            // The panels, over the top.
            for (list, chrome, fit, glyphs) in overlays {
                let fitting = web_time::Instant::now();
                let display = list.fitted(fit);
                let placing = web_time::Instant::now();
                stages.fit += placing - fitting;
                let atlas = glyphs.update(&display);
                stages.atlas += placing.elapsed();
                let frame = Frame {
                    display: &display,
                    materials: &chrome.materials,
                    lighting: chrome.lighting.scaled(fit.scale),
                    transform: self.present.transform,
                    white_scale: self.present.white_scale,
                    gamma,
                    glyphs: atlas,
                    view: fairlightui_gpu::View::Lit,
                };
                let (width, height) = self.swapchain.size();
                self.renderer.render_over(&frame, &target.view, target.format, width, height);
            }
            target.present(&self.renderer.queue);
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
        fn a_pointer_in_a_panel_does_not_reach_the_scene() {
            use super::{route, LogicalPoint, LogicalRect, Target};
            let canvas = LogicalRect::new(200.0, 0.0, 640.0, 420.0);
            assert_eq!(route(canvas, LogicalPoint::new(400.0, 200.0), None, None), Target::Scene);
            assert_eq!(route(canvas, LogicalPoint::new(900.0, 200.0), None, None), Target::Chrome);
            assert_eq!(route(canvas, LogicalPoint::new(100.0, 200.0), None, None), Target::Browser);
            // The boundary belongs to the sidebar, since `Rect::contains`
            // excludes its far edge and the sidebar starts there.
            assert_eq!(route(canvas, LogicalPoint::new(840.0, 200.0), None, None), Target::Chrome);
        }

        #[test]
        fn a_panel_control_over_the_canvas_takes_the_pointer() {
            use super::{route, LogicalPoint, LogicalRect, Target};
            // Collapsed, the canvas is the window and the switch that opens
            // the panel is drawn over it.
            let canvas = LogicalRect::new(0.0, 0.0, 1088.0, 420.0);
            let at = LogicalPoint::new(1060.0, 20.0);
            assert_eq!(route(canvas, at, Some(Target::Chrome), None), Target::Chrome);
            assert_eq!(route(canvas, at, None, None), Target::Scene);
            assert_eq!(route(canvas, LogicalPoint::new(20.0, 20.0), Some(Target::Browser), None), Target::Browser);
            // A drag on the scene that passes over it keeps the scene.
            assert_eq!(route(canvas, at, Some(Target::Chrome), Some(Target::Scene)), Target::Scene);
        }

        #[test]
        fn a_drag_that_leaves_the_sidebar_keeps_the_control_it_started_on() {
            use super::{route, LogicalPoint, LogicalRect, Target};
            let canvas = LogicalRect::new(0.0, 0.0, 840.0, 420.0);
            // Deep in the canvas, but the sidebar holds the grab.
            assert_eq!(route(canvas, LogicalPoint::new(40.0, 40.0), None, Some(Target::Chrome)), Target::Chrome);
            // And the other way: a knob dragged out over the controls.
            assert_eq!(route(canvas, LogicalPoint::new(900.0, 40.0), Some(Target::Chrome), Some(Target::Scene)), Target::Scene);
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

    /// Where to put a window of `size` to centre it on `monitor`.
    ///
    /// Physical, because a monitor's position only exists in physical pixels --
    /// logical coordinates are per-monitor once two displays scale differently,
    /// which on a mixed desktop they invariably do.
    fn centred_on(
        monitor: &winit::monitor::MonitorHandle,
        size: LogicalSize,
    ) -> winit::dpi::PhysicalPosition<i32> {
        let want = size.to_device(ScaleFactor(monitor.scale_factor() as f32));
        let room = monitor.size();
        let at = monitor.position();
        let free = |extent: u32, want: f32| ((extent as f32 - want) / 2.0).max(0.0) as i32;
        winit::dpi::PhysicalPosition::new(at.x + free(room.width, want.w), at.y + free(room.height, want.h))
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

    /// Which of the scenes an event belongs to: the viewed one, the
    /// sidebar's or the browser's.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
    enum Target {
        #[default]
        Scene,
        Chrome,
        Browser,
    }

    /// Which scene an event at `at` is for: `on` is the panel, if any, with
    /// one of its controls under the pointer, and `grab` the scene, if any,
    /// holding one.
    ///
    /// **A grab outranks position.** A drag that starts on a slider and leaves
    /// the sidebar has to keep the slider, which is the property [`Ui`]
    /// already has within one scene and which several routers would otherwise
    /// lose between them. Position only decides when none holds one, and a
    /// panel's control outranks the canvas, since a collapsed panel's switch
    /// is drawn over it. Off the canvas, the left of it is the browser's and
    /// the right the sidebar's.
    fn route(canvas: LogicalRect, at: LogicalPoint, on: Option<Target>, grab: Option<Target>) -> Target {
        if let Some(g) = grab.or(on) {
            g
        } else if canvas.contains(at) {
            Target::Scene
        } else if at.x < canvas.x {
            Target::Browser
        } else {
            Target::Chrome
        }
    }

    /// The window in logical pixels, and how many device pixels each is.
    ///
    /// The space the sidebar is laid out in and the cursor is reasoned about
    /// in. Winit reports the cursor in device pixels, so everything the
    /// sidebar is asked about the pointer has to come back through `unit`.
    fn logical(state: &State) -> (LogicalSize, ScaleFactor) {
        let unit = ScaleFactor(state.window.scale_factor() as f32);
        (DeviceSize::from_whole(state.swapchain.size()).to_logical(unit), unit)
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
            self.front.scheme(scheme);
            if let Some(Err(e)) = self.sidebar.as_mut().map(|s| s.scheme(scheme)) {
                eprintln!("sidebar: will not draw {scheme}\n{e}");
            }
            if let Some(Err(e)) = self.browser.as_mut().map(|b| b.scheme(scheme)) {
                eprintln!("browser: will not draw {scheme}\n{e}");
            }
        }

        /// Give the canvas what the browser leaves of the window's left.
        fn dock(&mut self) {
            if let (Some(insp), Some(b)) = (self.inspector.as_mut(), self.browser.as_ref()) {
                insp.left = b.panel_w(insp.ui);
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
        /// A key for the text field that has the keyboard, and what it
        /// types, and whether either changed anything.
        ///
        /// What a key types is the text winit says it does. With Ctrl held
        /// it is a shortcut and types nothing, whatever a platform reports
        /// for it.
        fn typed(&mut self, event: &winit::event::KeyEvent) -> bool {
            use winit::keyboard::{Key, NamedKey};
            let name = match &event.logical_key {
                Key::Named(NamedKey::Backspace) => Some(KeyName::Backspace),
                Key::Named(NamedKey::Delete) => Some(KeyName::Delete),
                Key::Named(NamedKey::ArrowLeft) => Some(KeyName::Left),
                Key::Named(NamedKey::ArrowRight) => Some(KeyName::Right),
                Key::Named(NamedKey::ArrowUp) => Some(KeyName::Up),
                Key::Named(NamedKey::ArrowDown) => Some(KeyName::Down),
                Key::Named(NamedKey::Home) => Some(KeyName::Home),
                Key::Named(NamedKey::End) => Some(KeyName::End),
                Key::Named(NamedKey::Enter) => Some(KeyName::Enter),
                Key::Named(NamedKey::Escape) => Some(KeyName::Escape),
                Key::Named(NamedKey::Tab) => Some(KeyName::Tab),
                Key::Character(c) => c.chars().next().map(|c| KeyName::Char(c.to_ascii_lowercase())),
                _ => None,
            };
            let mut changed = name.is_some_and(|key| self.front.key(KeyPress { key, mods: self.mods }));
            if !self.mods.ctrl
                && let Some(text) = &event.text
            {
                changed |= self.front.text(text);
            }
            changed
        }

        fn input(&mut self, kind: EventKind) -> bool {
            let before = (self.chrome.pointer(), self.browse.pointer());
            let changed = self.route(kind);
            self.show_cursor();
            changed || (self.chrome.pointer(), self.browse.pointer()) != before
        }

        /// Show the cursor of whatever the pointer was last routed to: a
        /// control's own, or on the finish page a crosshair over the scene,
        /// where a click picks.
        fn show_cursor(&mut self) {
            use fairlightui_core::semantics::Cursor;
            let Some(state) = self.state.as_ref() else { return };
            let picking = self.inspector.as_ref().is_some_and(|i| i.mode == inspector::Mode::Finish && i.open())
                || self.browser.as_ref().is_some_and(|b| b.is_picking());
            let icon = match self.over {
                Target::Scene if picking => winit::window::CursorIcon::Crosshair,
                Target::Scene => icon(self.front.scene().map_or(Cursor::Arrow, |s| self.front.pane.ui.cursor(&s.display))),
                Target::Chrome => {
                    icon(self.sidebar.as_ref().and_then(|s| s.last()).map_or(Cursor::Arrow, |(c, _)| self.chrome.ui.cursor(&c.display)))
                }
                Target::Browser => {
                    icon(self.browser.as_ref().and_then(|b| b.last()).map_or(Cursor::Arrow, |(c, _)| self.browse.ui.cursor(&c.display)))
                }
            };
            if self.cursor_icon != icon {
                self.cursor_icon = icon;
                state.window.set_cursor(icon);
            }
        }

        /// Route one input event, returning whether an intent came of it or
        /// the scene's hover or press moved.
        fn route(&mut self, kind: EventKind) -> bool {
            let Some(state) = self.state.as_ref() else { return false };
            let mut changed = false;
            let ev = Event {
                kind,
                pos: self.cursor,
                mods: self.mods,
                time: self.start.elapsed().as_secs_f64(),
                pointer: Pointer::MOUSE,
            };
            let (logical, unit) = logical(state);

            let over = |last: Option<(&Scene, Fit)>| {
                last.is_some_and(|(c, fit)| fairlightui_core::hit::hit_test(&c.display, fit.unpoint(ev.pos)).is_some())
            };
            let on = if over(self.sidebar.as_ref().and_then(|s| s.last())) {
                Some(Target::Chrome)
            } else if over(self.browser.as_ref().and_then(|b| b.last())) {
                Some(Target::Browser)
            } else {
                None
            };
            let grab = if self.chrome.ui.active().is_some() {
                Some(Target::Chrome)
            } else if self.browse.ui.active().is_some() {
                Some(Target::Browser)
            } else if self.front.pane.ui.active().is_some() {
                Some(Target::Scene)
            } else {
                None
            };
            let to = match self.inspector.as_ref() {
                None => Target::Scene,
                Some(insp) => route(insp.canvas(logical), ev.pos.to_logical(unit), on, grab),
            };

            // Tell the side losing the pointer, or its hover stays lit on a
            // control the pointer left. `Ui::leave` also cancels a grab, which
            // is another reason the grab check comes first: a side holding one
            // is never the side losing the pointer.
            if to != self.over {
                let leave = Event { kind: EventKind::PointerLeave, ..ev };
                match self.over {
                    Target::Scene => changed |= self.front.input(leave).redraw,
                    Target::Chrome => {
                        if let Some((chrome, _)) = self.sidebar.as_ref().and_then(|s| s.last()) {
                            self.chrome.ui.event(leave, &chrome.display);
                        }
                    }
                    Target::Browser => {
                        if let Some((browser, _)) = self.browser.as_ref().and_then(|b| b.last()) {
                            self.browse.ui.event(leave, &browser.display);
                        }
                    }
                }
                self.over = to;
            }

            let finishing = self.inspector.as_ref().is_some_and(|i| i.mode == inspector::Mode::Finish && i.open());
            let browsing = self.browser.as_ref().is_some_and(|b| b.is_picking());
            match to {
                // On the finish page, or with the browser picking, a click on
                // the scene picks what was drawn there, and does not reach the
                // scene's controls.
                Target::Scene if (finishing || browsing) && kind == EventKind::PointerDown(Button::Left) => {
                    if let Some(scene) = self.front.scene() {
                        let at = self.scene_fit.unpoint(ev.pos);
                        if finishing {
                            self.picker.pick(scene, at);
                        }
                        if browsing && let Some(b) = self.browser.as_mut() {
                            b.pick(scene, at);
                        }
                        changed = true;
                    }
                }
                Target::Browser => {
                    let Some((browser, _)) = self.browser.as_ref().and_then(|b| b.last()) else { return changed };
                    let actions = self.browse.ui.event(ev, &browser.display);
                    changed |= !actions.is_empty();
                    let browser = self.browser.as_mut().expect("drawn");
                    for action in actions {
                        browser.apply(action);
                    }
                    self.dock();
                }
                Target::Scene => changed |= self.front.input(ev).redraw,
                Target::Chrome => {
                    let Some((chrome, _)) = self.sidebar.as_ref().and_then(|s| s.last()) else { return changed };
                    let actions = self.chrome.ui.event(ev, &chrome.display);
                    changed |= !actions.is_empty();
                    let natural = natural(&self.front);
                    let (Some(insp), Some(sidebar)) = (self.inspector.as_mut(), self.sidebar.as_ref())
                    else {
                        return changed;
                    };
                    let canvas = insp.canvas(logical);
                    // The sidebar is a document, and a gesture on it is read
                    // back as which control it was; the inspector decides
                    // what that does.
                    for action in actions.into_iter().filter_map(|a| sidebar.intent(a)) {
                        // The finish page's sliders are the picker's.
                        if let Action::SetValue { id, normalized } = action
                            && let Some(i) = crate::picker::slider_of(id)
                        {
                            if let Some(edit) = self.picker.set(i, normalized) {
                                self.front.rewrite(edit);
                            }
                            continue;
                        }
                        if let Some(line) = insp.apply(action, natural, canvas) {
                            print!("{line}");
                        }
                    }
                    self.choose_scheme();
                }
            }
            changed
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
            if !insp.canvas(logical).contains(self.cursor.to_logical(unit)) || dy == 0.0 {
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
            let natural = natural(&self.front);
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
                "b" | "B" => {
                    if let Some(b) = self.browser.as_mut() {
                        b.collapsed = !b.collapsed;
                        insp.left = b.panel_w(insp.ui);
                    }
                }
                "f" | "F" => {
                    insp.mode = match insp.mode {
                        inspector::Mode::Rig => inspector::Mode::Finish,
                        inspector::Mode::Finish => inspector::Mode::Rig,
                    }
                }
                _ => return false,
            }
            self.choose_scheme();
            true
        }
    }

    impl ApplicationHandler<Built> for Host {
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
            let scene = LogicalSize::from_whole(self.args.target(natural(&self.front)));
            let size = match self.inspector.as_ref() {
                Some(insp) => insp.window(scene),
                None => scene,
            };
            let (w, h) = size.whole();
            // Hidden until the first frame is drawn into it, which is the
            // better part of half a second on Windows: an empty window that
            // long reads as a hang. Wayland cannot hide one, and has no need:
            // a window appears there with its first frame anyway.
            let mut attrs = Window::default_attributes()
                .with_visible(false)
                .with_title(self.front.title().to_string())
                .with_inner_size(winit::dpi::LogicalSize::new(w, h));
            if let Some(insp) = self.inspector.as_ref() {
                // Otherwise the sidebar can be dragged into a shape it was not
                // laid out for, and the clip on its body is all that stops the
                // page spilling over the canvas.
                let (mw, mh) = insp.min_window().whole();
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
                        attrs = attrs.with_position(centred_on(m, size));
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
            let mark = |host: &mut Host, step| host.startup.as_mut().expect("starting").mark(step);
            mark(self, "event loop");
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
            self.follow(window.theme());
            mark(self, "window");

            let connection =
                pollster::block_on(connect_surface(super::instance_descriptor(), |i| i.create_surface(window.clone())))
                    .expect("no adapter for this window");
            let (adapter, surface) = (connection.adapter, connection.surface.expect("made for the window"));
            mark(self, "adapter");

            let caps = surface.get_capabilities(&adapter);
            let present = Present::query(&surface, &adapter, &caps, self.args.sdr);
            mark(self, "display");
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
            println!("adapter: {} on {:?}", adapter.get_info().name, adapter.get_info().backend);
            println!("display: {:?}", present.info);
            println!("surface: {:?} in {:?}", present.format, present.color_space);
            println!(
                "output transform: {:?}, diffuse white at {:.2}x",
                present.transform, present.white_scale
            );

            let mut renderer = pollster::block_on(Renderer::with_adapter(&adapter)).expect("device");
            renderer.measure(self.args.timing);
            mark(self, "renderer");
            let swapchain = Swapchain::new(
                surface,
                &adapter,
                &renderer.device,
                (present.format, present.color_space),
                (size.width, size.height),
                wgpu::TextureUsages::empty(),
            );
            mark(self, "swapchain");
            let id = window.id();
            self.state = Some(State { swapchain, renderer, window, adapter, present, shown: false });
            // Drawn now rather than asked for: Windows sends no paint to a
            // window that is not visible, so a redraw requested would wait
            // for a window that waits for it.
            self.window_event(event_loop, id, WindowEvent::RedrawRequested);
        }

        /// A scene built on the app's thread, ready to draw.
        fn user_event(&mut self, _event_loop: &ActiveEventLoop, _built: Built) {
            if let Some(state) = &self.state {
                state.window.request_redraw();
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
                    let to = DevicePoint::new(position.x as f32, position.y as f32);
                    let was = self.cursor;
                    self.cursor = to;
                    // A pan is the canvas moving rather than a control being
                    // driven, so it does not go through a router at all.
                    if let Some(_from) = self.panning {
                        let (logical, unit) = logical(state);
                        let natural = natural(&self.front);
                        if let Some(insp) = self.inspector.as_mut() {
                            let canvas = insp.canvas(logical);
                            insp.pan_by(was.to_logical(unit), to.to_logical(unit), natural, canvas);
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
                        let idle = self.front.pane.ui.active().is_none() && self.chrome.ui.active().is_none();
                        if pressed && idle {
                            let (logical, unit) = logical(state);
                            let at = self.cursor.to_logical(unit);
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
                            (p.x as f32 / PIXELS_PER_NOTCH, p.y as f32 / PIXELS_PER_NOTCH)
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
                    // A field with the keyboard has every key, Escape and Tab
                    // and the viewer's letters included.
                    if self.front.typing() {
                        if self.typed(&event)
                            && let Some(state) = self.state.as_ref()
                        {
                            state.window.request_redraw();
                        }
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
                        // The height view, with or without a sidebar: what the
                        // scene is lit from, which is what to look at when a
                        // profile is not the shape it was meant to be.
                        Key::Character(c) if c.eq_ignore_ascii_case("h") => {
                            self.args.view = match self.args.view {
                                View::Lit => View::Height,
                                View::Height => View::Lit,
                            };
                        }
                        Key::Character(c) => {
                            self.key(c.as_str());
                        }
                        _ => {}
                    }
                }
                WindowEvent::Resized(size) => {
                    state.swapchain.resize(size.width, size.height);
                    state.refresh_display(self.args.sdr);
                }
                // Moving is how the window reaches a different display, and on
                // Windows it is also the only notice a Win32 program gets that
                // the HDR configuration may have changed. Neither event fires
                // for the brightness slider alone -- Microsoft's answer to that
                // is to poll `IDXGIFactory1::IsCurrent` every frame, which wgpu
                // does not expose. The slider moves rarely; the window moving
                // between a laptop panel and an external monitor does not.
                WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    state.refresh_display(self.args.sdr);
                }
                WindowEvent::RedrawRequested => {
                    let t = self.start.elapsed().as_secs_f64();
                    let target = DeviceSize::from_whole(state.swapchain.size());
                    let (logical, unit) = logical(state);
                    if let (Some(insp), Some(b)) = (self.inspector.as_mut(), self.browser.as_ref()) {
                        insp.left = b.panel_w(insp.ui);
                    }

                    // What a scene that fills the window is laid out in: the
                    // canvas between the panels, or the whole window.
                    let area = match self.inspector.as_ref() {
                        Some(insp) => insp.canvas(logical).size(),
                        None => logical,
                    };
                    self.front.window(area.as_scene());

                    // The application's newest scene, built on its own thread,
                    // and the sidebar's, built here if something it can see
                    // has changed.
                    // The finish page needs to know where the scene's finishes
                    // were written, which costs every element built every
                    // frame, so it is asked only while the page is open.
                    let sources = self.inspector.as_ref().is_some_and(|i| i.mode == inspector::Mode::Finish)
                        || self.browser.as_ref().is_some_and(|b| b.is_open());
                    if sources != self.sources {
                        self.sources = sources;
                        self.front.sources(sources);
                    }
                    if let Some(took) = self.front.take() {
                        self.stages.build += took;
                        self.stages.built += 1;
                        if let Some(scene) = self.front.scene() {
                            self.picker.observe(scene);
                            if let Some(b) = self.browser.as_mut() {
                                b.observe(scene);
                            }
                        }
                    }
                    let built_lighting = self.front.scene().expect("waited for before the window opened").lighting;
                    let natural = natural(&self.front);
                    if let Some(insp) = self.inspector.as_mut() {
                        // A wider sidebar needs a wider window to leave a
                        // canvas beside it.
                        let min = insp.min_window();
                        if self.min_window != Some(min) {
                            self.min_window = Some(min);
                            let (w, h) = min.whole();
                            state.window.set_min_inner_size(Some(winit::dpi::LogicalSize::new(w, h)));
                        }
                        insp.unit = unit;
                        insp.observe(built_lighting);
                        // Idempotent, and every frame: a zoom-out or a resize
                        // moves the limit, so clamping only on a drag would
                        // leave a scene flung off an edge it was legal before.
                        let canvas = insp.canvas(logical);
                        insp.clamp_pan(natural, canvas);
                    }
                    // Laid out in logical pixels and drawn at the display's
                    // scale, which is the whole of what a fit is -- so a
                    // 248-pixel sidebar is 248 logical pixels on any display
                    // rather than half that on a 2x one.
                    let sidebar_began = web_time::Instant::now();
                    let chrome = match (self.inspector.as_ref(), self.sidebar.as_mut()) {
                        (Some(insp), Some(sidebar)) => {
                            if let Some(line) = sidebar.refresh() {
                                eprint!("{line}");
                                self.chrome.animator.snap_next();
                            }
                            // So a held switch sinks.
                            let (hover, pressed) = self.chrome.pointer();
                            sidebar.pointer(hover, pressed);
                            let finish = self.picker.view();
                            let (chrome, fit) = sidebar.scene(insp, &finish, logical, unit, &mut self.metrics);
                            self.chrome.ui.set_fit(fit);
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
                    let (scene, pane) = self.front.drawing();
                    let scene = scene.expect("waited for before the window opened");
                    let (fit, area, lighting, pixels) = match self.inspector.as_ref() {
                        Some(insp) => {
                            let canvas = insp.canvas(logical);
                            (insp.fit(natural, canvas, unit), canvas.to_device(unit), insp.lighting(), insp.pixels)
                        }
                        None => {
                            let area = DeviceRect::from_size(target);
                            let fit = Fit::contain(natural, target);
                            (fit, area, self.rig_flags.applied(scene.lighting), self.args.pixels)
                        }
                    };
                    let place = Placement::new(natural, fit, area, pixels);
                    pane.ui.set_fit(place.fit);
                    self.scene_fit = place.fit;

                    // The browser, after the scene is placed, since it marks
                    // where the selected element is drawn.
                    let browser_began = web_time::Instant::now();
                    let browser = match (self.inspector.as_ref(), self.browser.as_mut()) {
                        (Some(insp), Some(b)) => {
                            if let Some(line) = b.refresh() {
                                eprint!("{line}");
                                self.browse.animator.snap_next();
                            }
                            let (hover, pressed) = self.browse.pointer();
                            b.pointer(hover, pressed);
                            let (browser, fit) = b.scene(logical, unit, insp.ui, place.fit, &mut self.metrics);
                            self.browse.ui.set_fit(fit);
                            Some((browser, fit))
                        }
                        _ => None,
                    };
                    self.stages.sidebar += browser_began.elapsed();

                    // Hit-testing reads the list as built, which is where
                    // things are going; this is only where they are drawn.
                    let animating = web_time::Instant::now();
                    let shown = pane.shown(&scene.display, t);
                    let chrome_shown = chrome.map(|(c, fit)| (self.chrome.animator.present(&c.display, t), c, fit));
                    let browser_shown = browser.map(|(b, fit)| (self.browse.animator.present(&b.display, t), b, fit));
                    self.stages.animate += animating.elapsed();
                    let mut overlays = Vec::new();
                    if let Some((list, c, fit)) = chrome_shown.as_ref() {
                        overlays.push((&**list, *c, *fit, &mut self.chrome.glyphs));
                    }
                    if let Some((list, b, fit)) = browser_shown.as_ref() {
                        overlays.push((&**list, *b, *fit, &mut self.browse.glyphs));
                    }
                    let drawn = (&*shown, &scene.materials, &mut pane.glyphs);
                    let composed =
                        state.compose(self.args.gamma, self.args.view, drawn, &place, lighting, overlays, &mut self.stages);
                    // Shown after the first try whether or not it drew: a
                    // swapchain with nothing to hand over would otherwise keep
                    // the window hidden for good.
                    if !state.shown {
                        state.window.set_visible(true);
                        state.shown = true;
                    }
                    if !composed {
                        return;
                    }
                    self.stages.frames += 1;
                    if let Some(mut startup) = self.startup.take() {
                        startup.mark("first frame");
                        println!("{}", startup.report());
                    }
                    if self.args.timing && self.stages.due() {
                        print!("{}", self.stages.report(state.renderer.take_timing()));
                    }
                    self.drawn += 1;
                    if self.args.frames.is_some_and(|n| self.drawn >= n) {
                        event_loop.exit();
                        return;
                    }
                    // `--frames` counts frames, so it draws them back to back
                    // whatever the scene would rather, and builds for each.
                    if self.args.frames.is_some() {
                        self.front.again();
                        state.window.request_redraw();
                    }
                    // A transition on its way draws again without building:
                    // the scene it is moving towards is the one already built.
                    // Anything the app asked for comes from its thread.
                    if self.front.pane.moving() || self.chrome.moving() || self.browse.moving() {
                        state.window.request_redraw();
                    }
                }
                _ => {}
            }
        }
    }

    /// The size the scene is designed at, which every fit is relative to and
    /// the window opens at: the scene's own, as last built, so a document
    /// saved at a new size is fitted at it.
    fn natural(front: &Front) -> Size {
        front.scene().expect("built before the window opened").display.viewport
    }

    /// What the app's thread wakes the event loop with: a scene is ready.
    pub struct Built;

    /// Run the app `make` makes in a window, building its scenes on a thread
    /// of its own.
    pub fn run<A: App + 'static>(
        args: Args,
        make: impl FnOnce() -> A + Send + 'static,
        inspector: Option<Inspector>,
        rig_flags: RigFlags,
    ) {
        let event_loop = EventLoop::<Built>::with_user_event().build().expect("event loop");
        event_loop.set_control_flow(ControlFlow::Wait);
        let proxy = event_loop.create_proxy();
        let start = web_time::Instant::now();
        // A scene that fills the window is laid out in what `--size` asks
        // for until the window opens and says again.
        let window = args.window();
        let mut front = Front::spawn(
            move || {
                let mut app = make();
                if let Some(window) = window {
                    app.window(Some(window));
                }
                app
            },
            start,
            args.scheme.unwrap_or_default(),
            // Closed is the window going, and with it the need for frames.
            move || {
                let _ = proxy.send_event(Built);
            },
            |notice| eprint!("{notice}"),
        );
        // The first scene decides how big the window opens.
        front.wait();
        let mut host = Host {
            args,
            front,
            metrics: fairlightui_text::bundled::shaper(),
            cursor: DevicePoint::ZERO,
            mods: Modifiers::default(),
            start,
            state: None,
            stages: Stages::new(),
            drawn: 0,
            sidebar: inspector.as_ref().map(|_| {
                crate::sidebar::Sidebar::open().unwrap_or_else(|e| {
                    eprintln!("{e}");
                    std::process::exit(1);
                })
            }),
            browser: inspector.as_ref().map(|_| {
                crate::browser::Browser::open().unwrap_or_else(|e| {
                    eprintln!("{e}");
                    std::process::exit(1);
                })
            }),
            inspector,
            chrome: Pane::new(),
            browse: Pane::new(),
            over: Target::default(),
            panning: None,
            rig_flags,
            system: None,
            startup: Some(Startup::new()),
            picker: Default::default(),
            sources: false,
            scene_fit: Fit::IDENTITY,
            cursor_icon: winit::window::CursorIcon::Default,
            min_window: None,
        };
        event_loop.run_app(&mut host).expect("run");
    }
}
