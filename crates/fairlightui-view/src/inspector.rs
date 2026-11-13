//! The viewer's own control surface: the rig, the shading, and the zoom.
//!
//! A scene of its own, laid out at the window's logical size, lit by its own
//! rig and composited over the scene being viewed. The canvas is not drawn at
//! all -- the renderer leaves alpha at zero where nothing was drawn, so the
//! hole is the absence of geometry and needs no clip and no mask.
//!
//! Two rigs is the point rather than an implementation detail. Switch every
//! layer of the scene's shading off and the sidebar is still lit well enough
//! to switch them back on, because it was never lit by the rig being edited.
//!
//! See `botdocs/proposal-viewer-inspector.md` for the design and what was
//! rejected on the way.

use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;
use fairlightui_io::Scene;
use fairlightui_widgets::{theme, Build, StackedSlider};

/// The narrowest canvas worth calling one, for the minimum inner width.
const MIN_CANVAS_W: f32 = 160.0;

/// Every size in the sidebar, at a given [`Inspector::ui`] scale.
///
/// Named once and scaled once. The first version of this sidebar was built out
/// of `fairlightui-widgets`' own numbers -- 7-pixel labels on 20-pixel rows --
/// and those are the compressor's: a plugin panel packed to fit in a plugin
/// window, where the information is the meters and the chrome should get out of
/// the way. A tool's controls are the *subject*, and want reading.
///
/// These are logical pixels, so the display's own scale multiplies them again:
/// at the 1.5x this was tuned on, an 11-pixel label is 16 physical pixels.
#[derive(Clone, Copy, Debug)]
struct Metrics {
    /// Sidebar width.
    w: f32,
    /// Inside the sidebar's edge, and inside a panel's.
    pad: f32,
    inner: f32,
    /// Between the sidebar's sections, and between buttons in a row.
    gap: f32,
    tight: f32,
    /// A button's height.
    row: f32,
    /// A label's font size.
    label: f32,
    /// The `scale` a widget is built at.
    ///
    /// Both `switch` and `stacked_slider` are written against a seven-pixel
    /// font, so this is one number for both and it is `label` expressed as a
    /// multiple of that. Getting it wrong is silent: the button grows and its
    /// text does not.
    scale: f32,
}

impl Metrics {
    fn at(ui: f32) -> Metrics {
        Metrics {
            w: 320.0 * ui,
            pad: 12.0 * ui,
            inner: 10.0 * ui,
            gap: 10.0 * ui,
            tight: 5.0 * ui,
            row: 26.0 * ui,
            label: 10.0 * ui,
            scale: ui * 10.0 / 7.0,
        }
    }

    /// How tall one [`stacked_slider`] comes out: its name line, a gap, and
    /// its track row.
    ///
    /// [`stacked_slider`]: fairlightui_widgets::stacked_slider
    fn slider_h(&self) -> f32 {
        (9.0 + 2.0 + 12.0) * self.scale
    }

    /// The height of the tab bar, which a stack will not work out for itself.
    fn tabs_h(&self) -> f32 {
        2.0 * self.row + 3.0 * self.tight
    }

    /// The shortest sidebar that holds its own contents.
    ///
    /// Derived rather than declared, so a row added to the footer cannot
    /// quietly start being clipped. The tallest page is the occlusion one, at
    /// five sliders.
    fn min_h(&self) -> f32 {
        let page = 5.0 * self.slider_h() + 4.0 * self.gap + 2.0 * self.inner;
        let footer = 3.0 * self.row + 2.0 * self.tight;
        2.0 * self.pad + self.row + self.tabs_h() + footer + page + 3.0 * self.gap
    }
}

/// How much bigger than its designed size the sidebar is drawn.
///
/// A taste knob, on top of whatever the display already contributes -- the
/// chrome is laid out in logical pixels and the window's scale factor
/// multiplies them, so this is not a substitute for system scaling but a
/// preference about how much room a tool's controls should take.
///
/// 1.0 is the size these were tuned at. `FAIRLIGHTUI_UI_SCALE` is where a
/// machine-specific answer belongs, the way `FAIRLIGHTUI_DISPLAY` is: set it
/// once in a shell profile and every host built on this obeys it.
pub const DEFAULT_UI_SCALE: f32 = 1.0;

/// Which page of controls the sidebar is showing.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    /// The six switches: what each layer of the chain is contributing.
    #[default]
    Shading,
    Key,
    FillTone,
    Occlusion,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Shading, Tab::Key, Tab::FillTone, Tab::Occlusion];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Shading => "SHADING",
            Tab::Key => "KEY",
            Tab::FillTone => "FILL & TONE",
            Tab::Occlusion => "OCCLUSION & BLOOM",
        }
    }
}

/// Where the rig being drawn comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Source {
    /// The scene's own, whatever it is this frame. The sidebar shows it and
    /// tracks it, so a document that animates its rig moves the sliders.
    #[default]
    Scene,
    /// The sidebar's stored rig, which the scene's no longer overwrites.
    Viewer,
}

/// The layers of the shading chain, each switchable on its own.
///
/// Every one of them is a field of the rig rather than something invented
/// here, so this is a control surface for the renderer and not a set of hooks
/// put in for a screenshot. Zeroing is all a switch does, because every one of
/// them is already a magnitude.
///
/// Note what happens with all six off: the frame goes dark rather than flat,
/// because with no key and no ambient there is no light to return and only the
/// things that make their own are left.
pub const LAYERS: [(&str, &str); 6] = [
    ("KEY", "the directional light"),
    ("AMB", "the fill that stops a face going black"),
    ("SPEC", "the sheen every dielectric has"),
    ("RELIEF", "normals from the elevation field"),
    ("AO", "occlusion in the creases"),
    ("BLOOM", "glow past diffuse white"),
];

/// One numeric field of the rig, as a control and as a name.
///
/// The table is the only declaration. The sidebar's sliders, the tab each one
/// appears on, `--rig`'s spelling and what PRINT writes all read it, so a
/// field cannot be adjustable and unnameable, or named two ways.
pub struct Param {
    /// As the `.fui` `lighting` block spells it, so what PRINT writes can be
    /// pasted into a document unedited. A test holds this to
    /// `fairlightui_lang::schema::LIGHTING`.
    pub name: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub tab: Tab,
    /// The ends of the slider. Deliberately wider than the plausible range in
    /// both directions: a rig control that cannot be pushed past what is
    /// sensible cannot show what sensible was protecting against.
    pub min: f32,
    pub max: f32,
    pub get: fn(&Lighting) -> f32,
    pub set: fn(&mut Lighting, f32),
}

/// Every numeric field of [`Lighting`], in the language's order.
pub const PARAMS: [Param; 12] = [
    Param {
        name: "key_azimuth",
        label: "AZIMUTH",
        unit: "deg",
        tab: Tab::Key,
        // The whole circle. An azimuth near zero throws every shadow straight
        // down the screen and reads as a uniform darkening rather than as
        // relief, which is what the studio rig's -25 is off-axis to avoid.
        min: -180.0,
        max: 180.0,
        get: |l| l.key_azimuth_deg,
        set: |l, v| l.key_azimuth_deg = v,
    },
    Param {
        name: "key_elevation",
        label: "ELEVATION",
        unit: "deg",
        tab: Tab::Key,
        // 90 is head-on, which flattens every bevel and casts no shadow at
        // all -- a thing worth being able to see rather than a range to guard.
        min: 0.0,
        max: 90.0,
        get: |l| l.key_elevation_deg,
        set: |l, v| l.key_elevation_deg = v,
    },
    Param {
        name: "key_intensity",
        label: "INTENSITY",
        unit: "x",
        tab: Tab::Key,
        min: 0.0,
        max: 4.0,
        get: |l| l.key_intensity,
        set: |l, v| l.key_intensity = v,
    },
    Param {
        name: "ambient",
        label: "AMBIENT",
        unit: "x",
        tab: Tab::FillTone,
        // Past 1 the fill exceeds the key and nothing reads as lit from
        // anywhere.
        min: 0.0,
        max: 1.0,
        get: |l| l.ambient,
        set: |l, v| l.ambient = v,
    },
    Param {
        name: "exposure",
        label: "EXPOSURE",
        unit: "x",
        tab: Tab::FillTone,
        min: 0.0,
        max: 4.0,
        get: |l| l.exposure,
        set: |l, v| l.exposure = v,
    },
    Param {
        name: "specular",
        label: "SPECULAR",
        unit: "x",
        tab: Tab::FillTone,
        // 1 is the material's own response; above it is a diagnostic rather
        // than a look.
        min: 0.0,
        max: 2.0,
        get: |l| l.specular,
        set: |l, v| l.specular = v,
    },
    Param {
        name: "relief",
        label: "RELIEF",
        unit: "x",
        tab: Tab::FillTone,
        // 0 is the toolkit's central claim switched off: every normal faces
        // front and what is left is what a painted UI would have had.
        min: 0.0,
        max: 2.0,
        get: |l| l.relief,
        set: |l, v| l.relief = v,
    },
    Param {
        name: "ao_strength",
        label: "AO STRENGTH",
        unit: "x",
        tab: Tab::Occlusion,
        min: 0.0,
        max: 2.0,
        get: |l| l.ao_strength,
        set: |l, v| l.ao_strength = v,
    },
    Param {
        name: "ao_radius",
        label: "AO RADIUS",
        unit: "px",
        tab: Tab::Occlusion,
        min: 0.0,
        max: 12.0,
        get: |l| l.ao_radius,
        set: |l, v| l.ao_radius = v,
    },
    Param {
        name: "bloom_strength",
        label: "BLOOM",
        unit: "x",
        tab: Tab::Occlusion,
        min: 0.0,
        max: 1.0,
        get: |l| l.bloom_strength,
        set: |l, v| l.bloom_strength = v,
    },
    Param {
        name: "bloom_threshold",
        label: "THRESHOLD",
        unit: "x",
        tab: Tab::Occlusion,
        // 1 is where no ordinary albedo can reach, so only emitters and
        // glints bloom. Below it, paint does.
        min: 0.0,
        max: 4.0,
        get: |l| l.bloom_threshold,
        set: |l, v| l.bloom_threshold = v,
    },
    Param {
        name: "bloom_radius",
        label: "BLOOM RADIUS",
        unit: "px",
        tab: Tab::Occlusion,
        min: 0.0,
        max: 64.0,
        get: |l| l.bloom_radius,
        set: |l, v| l.bloom_radius = v,
    },
];

impl Param {
    /// Where this field sits on its slider, 0 to 1.
    pub fn normalized(&self, rig: &Lighting) -> f32 {
        ((self.get)(rig) - self.min) / (self.max - self.min)
    }

    /// Write the value a normalized position names.
    pub fn apply(&self, rig: &mut Lighting, normalized: f32) {
        (self.set)(rig, self.min + normalized.clamp(0.0, 1.0) * (self.max - self.min));
    }
}

/// `rig` with the layers marked off in `layers` zeroed.
///
/// Zero rather than a flag beside it, because every one of these is already a
/// magnitude -- there is nothing to add to the renderer to make them
/// switchable, which is the point. Zeroing what is in force rather than what
/// the studio rig holds is what lets a switch work without adopting the rig at
/// all: AO off on a document asking for 0.3 is zero, and on again is 0.3.
pub fn switched(layers: &[bool; LAYERS.len()], rig: Lighting) -> Lighting {
    let on = |i: usize, v: f32| if layers[i] { v } else { 0.0 };
    Lighting {
        key_intensity: on(0, rig.key_intensity),
        ambient: on(1, rig.ambient),
        specular: on(2, rig.specular),
        relief: on(3, rig.relief),
        ao_strength: on(4, rig.ao_strength),
        bloom_strength: on(5, rig.bloom_strength),
        ..rig
    }
}

/// What `--layers` and `--rig` asked for: a transform on whatever rig a scene
/// declares.
///
/// Separate from [`Inspector`] because it has to work where there is no
/// sidebar. That is the whole point of the flags: `--png` has no window to put
/// controls in, so a look dialled in by hand is only reproducible in CI if the
/// rig can be stated on a command line. The sidebar is seeded from one of
/// these and then owns the answer itself.
#[derive(Clone, Debug, Default)]
pub struct RigFlags {
    layers: Option<[bool; LAYERS.len()]>,
    /// An index into [`PARAMS`] and the value asked for, in order given, so a
    /// field named twice takes the last spelling as a shell would.
    fields: Vec<(usize, f32)>,
}

impl RigFlags {
    /// Read `--layers MASK` and `--rig K=V,...`.
    ///
    /// Returns what could not be understood, as lines for the host to print.
    /// Warnings rather than errors, which is the judgment `--display` already
    /// makes: the usual source of a long flag is a shell history, and a field
    /// renamed last week should not stop the program opening.
    pub fn parse(layers: Option<&str>, rig: Option<&str>) -> (RigFlags, Vec<String>) {
        let mut out = RigFlags::default();
        let mut say = Vec::new();
        if let Some(mask) = layers {
            // One character per switch, so a state can be captured without a
            // display: `--layers 100000` is the key light and nothing else.
            let mut flags = [true; LAYERS.len()];
            if mask.chars().count() != LAYERS.len() {
                say.push(format!(
                    "--layers wants {} characters, one per switch ({}); got {mask:?}",
                    LAYERS.len(),
                    LAYERS.map(|l| l.0).join(" "),
                ));
            }
            for (flag, c) in flags.iter_mut().zip(mask.chars()) {
                *flag = c != '0';
            }
            out.layers = Some(flags);
        }
        for pair in rig.unwrap_or("").split(',').filter(|s| !s.trim().is_empty()) {
            let Some((name, value)) = pair.split_once('=') else {
                say.push(format!("--rig wants name=value pairs; got {pair:?}"));
                continue;
            };
            let name = name.trim();
            let Some(i) = PARAMS.iter().position(|p| p.name == name) else {
                say.push(format!("--rig: no rig field named {name:?}"));
                continue;
            };
            // A trailing unit is accepted because PRINT writes one, and what
            // PRINT writes has to be something a person can paste back.
            let value = value.trim();
            let digits = value
                .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
                .unwrap_or(value.len());
            let (number, unit) = value.split_at(digits);
            let Ok(v) = number.parse::<f32>() else {
                say.push(format!("--rig: {name} wants a number; got {value:?}"));
                continue;
            };
            if !unit.is_empty() && unit != PARAMS[i].unit {
                say.push(format!(
                    "--rig: {name} is in {}, not {unit:?}; taking {v}",
                    PARAMS[i].unit
                ));
            }
            out.fields.push((i, v));
        }
        (out, say)
    }

    pub fn is_empty(&self) -> bool {
        self.layers.is_none() && self.fields.is_empty()
    }

    /// `rig` with the named fields written and the switched layers zeroed.
    pub fn applied(&self, rig: Lighting) -> Lighting {
        let mut out = rig;
        for (i, v) in &self.fields {
            (PARAMS[*i].set)(&mut out, *v);
        }
        match self.layers {
            Some(layers) => switched(&layers, out),
            None => out,
        }
    }

    /// Seed a sidebar: what the flags said is where its controls start.
    ///
    /// A named field means the viewer's rig is in force, since that is what
    /// the flag is asking for -- otherwise the first frame would overwrite it
    /// with the scene's and the flag would do nothing.
    pub fn seed(&self, insp: &mut Inspector) {
        if let Some(layers) = self.layers {
            insp.layers = layers;
        }
        if !self.fields.is_empty() {
            insp.source = Source::Viewer;
            insp.rig = self.applied(insp.rig);
        }
    }
}

/// The nearest whole number to `x`, at least 1, a half going down.
///
/// Down because a tie is a choice between two sizes neither of which was
/// asked for, and the smaller keeps more of the scene in the canvas. Every
/// pixel-mode rounding goes through here, so it is made once: two roundings in
/// a row both going up is how 250% became 333% on a 1.5x display.
fn whole(x: f32) -> u32 {
    (x - 0.5).ceil().max(1.0) as u32
}

/// The zooms the `-` and `+` buttons step between.
///
/// A ladder rather than a slider, because the zooms that matter are exact: 1:1
/// is the size the scene was authored at, and 2 and 4 are where a glyph's
/// outline and a bevel's ramp can be counted in pixels. A slider reaches 0.98
/// and says nothing about it.
pub const ZOOMS: [f32; 11] = [0.25, 0.33, 0.5, 0.67, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];

pub fn tab_id(i: usize) -> Id {
    Id::new("fl.tab").indexed(i)
}

pub fn layer_id(i: usize) -> Id {
    Id::new("fl.layer").indexed(i)
}

pub fn param_id(i: usize) -> Id {
    Id::new("fl.param").indexed(i)
}

pub const SOURCE_SCENE: Id = Id::new("fl.source.scene");
pub const SOURCE_VIEWER: Id = Id::new("fl.source.viewer");
pub const ALL_ON: Id = Id::new("fl.layers.on");
pub const ALL_OFF: Id = Id::new("fl.layers.off");
pub const NORMALIZE: Id = Id::new("fl.normalize");
pub const ZOOM_OUT: Id = Id::new("fl.zoom.out");
pub const ZOOM_IN: Id = Id::new("fl.zoom.in");
pub const ZOOM_FIT: Id = Id::new("fl.zoom.fit");
pub const ZOOM_ONE: Id = Id::new("fl.zoom.one");
pub const PIXELS: Id = Id::new("fl.zoom.pixels");
pub const RESET_RIG: Id = Id::new("fl.rig.reset");
pub const PRINT_RIG: Id = Id::new("fl.rig.print");

/// The sidebar's state: everything the viewer knows that the scene does not.
pub struct Inspector {
    pub tab: Tab,
    pub source: Source,
    /// The rig the sliders show. While [`Source::Scene`] it is overwritten
    /// from the scene every frame, which is what makes adopting it seamless:
    /// flipping to [`Source::Viewer`] starts exactly where the scene was.
    pub rig: Lighting,
    /// One flag per entry in [`LAYERS`].
    pub layers: [bool; LAYERS.len()],
    /// Scene pixels per logical pixel. Not a fit: the window no longer
    /// decides this.
    pub zoom: f32,
    /// How far the canvas has been dragged from centred, in logical pixels.
    pub pan: Point,
    /// Pixel mode: the scene is drawn at 1:1 and enlarged by whole pixels,
    /// nearest-neighbour, rather than drawn again at the zoom.
    ///
    /// For counting what one pixel at the authored size holds. While it is
    /// on, the zoom times [`Inspector::unit`] is a whole number of at least 1:
    /// whole *physical* pixels, which on a 1.5x display is a zoom of 66.7%,
    /// 133%, 200% and so on.
    pub pixels: bool,
    /// Physical pixels per logical one, which the host sets every frame
    /// through [`Inspector::set_unit`]. Pixel mode's zooms are whole in it.
    pub unit: f32,
    /// Whether the sidebar is drawn at all. Hidden, the canvas is the window.
    pub shown: bool,
    /// How much bigger than its designed size the sidebar is drawn. See
    /// [`DEFAULT_UI_SCALE`].
    pub ui: f32,
    /// The sidebar control the pointer is holding down, which the host sets
    /// from the sidebar's router before drawing it, so a held switch sinks.
    pub pressed: Option<Id>,
}

impl Default for Inspector {
    fn default() -> Self {
        Inspector {
            tab: Tab::default(),
            source: Source::default(),
            rig: Lighting::STUDIO,
            layers: [true; LAYERS.len()],
            zoom: 1.0,
            pan: Point::new(0.0, 0.0),
            pixels: false,
            unit: 1.0,
            shown: true,
            ui: DEFAULT_UI_SCALE,
            pressed: None,
        }
    }
}

impl Inspector {
    /// Take note of the rig the scene just asked for.
    ///
    /// The one line that makes the two sources work: while following, the
    /// stored rig is the scene's, so the sliders show what is actually being
    /// drawn and a drag on one starts from it. While overriding, the scene's
    /// is ignored entirely.
    pub fn observe(&mut self, scene: Lighting) {
        if self.source == Source::Scene {
            self.rig = scene;
        }
    }

    /// The rig to draw the scene with: the one in force, switched.
    pub fn lighting(&self) -> Lighting {
        self.switched(self.rig)
    }

    /// `rig` with this sidebar's switched-off layers zeroed. See [`switched`].
    pub fn switched(&self, rig: Lighting) -> Lighting {
        switched(&self.layers, rig)
    }

    /// The sizes the sidebar is drawn at.
    fn metrics(&self) -> Metrics {
        Metrics::at(self.ui.max(0.1))
    }

    /// Logical pixels of sidebar, which is none when it is hidden.
    pub fn sidebar_w(&self) -> f32 {
        if self.shown { self.metrics().w } else { 0.0 }
    }

    /// The shortest window the sidebar's contents fit in, so it cannot be
    /// dragged into a shape it was not laid out for.
    pub fn min_h(&self) -> f32 {
        if self.shown { self.metrics().min_h() } else { 0.0 }
    }

    /// What is left of a `window` for the scene, in the same units.
    pub fn canvas(&self, window: Size) -> Rect {
        Rect::new(0.0, 0.0, (window.w - self.sidebar_w()).max(0.0), window.h)
    }

    /// Where the scene lands, given the canvas in the units being drawn in.
    ///
    /// `unit` is physical pixels per logical one, so a fit at zoom 1 puts one
    /// scene pixel on one *logical* pixel and the scene is the same size on
    /// any display. Inspecting physical pixels is what a zoom of 4 is for.
    pub fn fit(&self, natural: Size, canvas: Rect, unit: f32) -> Fit {
        let area = Rect::new(
            canvas.x * unit,
            canvas.y * unit,
            canvas.w * unit,
            canvas.h * unit,
        );
        let pan = Point::new(self.pan.x * unit, self.pan.y * unit);
        if self.pixels {
            return crate::pixel_fit(natural, area, whole(self.zoom * unit), pan);
        }
        let f = Fit::within(natural, area, self.zoom * unit);
        Fit { dx: f.dx + pan.x, dy: f.dy + pan.y, ..f }
    }

    /// The window that holds a scene of this size and the controls beside it.
    ///
    /// The scene still decides its own half: `Args::target` answers how big
    /// the scene is and this adds the furniture, so a scene opens at the size
    /// it was designed for whether or not there is a sidebar.
    pub fn window(&self, scene: (u32, u32)) -> (u32, u32) {
        (scene.0 + self.sidebar_w() as u32, scene.1.max(self.min_h() as u32))
    }

    /// The smallest window the sidebar can be drawn in.
    pub fn min_window(&self) -> (u32, u32) {
        ((self.sidebar_w() + MIN_CANVAS_W) as u32, self.min_h().max(1.0) as u32)
    }

    /// Apply one intent from the sidebar's own scene.
    ///
    /// Returns anything the host should print, which only PRINT RIG produces:
    /// whether a thing is worth saying is known here, and saying it is the
    /// host's business. It also makes the button testable without a window.
    ///
    /// `natural` and `canvas` are only for FIT, which is the one control whose
    /// answer depends on how big the window currently is.
    #[must_use]
    pub fn apply(&mut self, action: Action, natural: Size, canvas: Rect) -> Option<String> {
        match action {
            Action::Activate { id } => return self.activate(id, natural, canvas),
            // Touching a slider adopts the rig, and that is the whole
            // interaction: while following, the value the widget declared was
            // the scene's, so the drag starts from exactly what was on screen.
            Action::SetValue { id, normalized } => {
                if let Some(i) = (0..PARAMS.len()).find(|i| param_id(*i) == id) {
                    self.source = Source::Viewer;
                    PARAMS[i].apply(&mut self.rig, normalized);
                }
            }
            _ => {}
        }
        None
    }

    fn activate(&mut self, id: Id, natural: Size, canvas: Rect) -> Option<String> {
        if let Some(i) = (0..Tab::ALL.len()).find(|i| tab_id(*i) == id) {
            self.tab = Tab::ALL[i];
            return None;
        }
        if let Some(i) = (0..LAYERS.len()).find(|i| layer_id(*i) == id) {
            self.layers[i] = !self.layers[i];
            return None;
        }
        match id {
            SOURCE_SCENE => self.source = Source::Scene,
            SOURCE_VIEWER => self.source = Source::Viewer,
            ALL_ON => self.layers = [true; LAYERS.len()],
            ALL_OFF => self.layers = [false; LAYERS.len()],
            // A one-shot rather than a state, which is what the language's
            // `normalize` is too: it rebalances the key and the fill so a flat
            // front-facing surface returns its albedo unchanged.
            NORMALIZE => {
                self.source = Source::Viewer;
                self.rig = self.rig.normalized();
            }
            ZOOM_OUT => self.zoom_step(false),
            ZOOM_IN => self.zoom_step(true),
            ZOOM_FIT => {
                let scale = Fit::contain(natural, Size::new(canvas.w, canvas.h)).scale;
                self.zoom = if self.pixels {
                    (scale * self.unit).floor().max(1.0) / self.unit
                } else {
                    scale
                };
                self.pan = Point::new(0.0, 0.0);
            }
            ZOOM_ONE => {
                self.zoom = 1.0;
                self.pan = Point::new(0.0, 0.0);
            }
            PIXELS => {
                self.pixels = !self.pixels;
                self.snap();
            }
            RESET_RIG => self.source = Source::Scene,
            PRINT_RIG => return Some(self.print()),
            _ => {}
        }
        None
    }

    /// Adopt the display's scale, which moves when the window does.
    pub fn set_unit(&mut self, unit: f32) {
        self.unit = unit;
        self.snap();
    }

    /// In pixel mode, move the zoom to the nearest whole number of physical
    /// pixels. Idempotent, and a no-op otherwise.
    fn snap(&mut self) {
        if self.pixels {
            self.zoom = whole(self.zoom * self.unit) as f32 / self.unit;
        }
    }

    /// One rung up or down [`ZOOMS`].
    ///
    /// A zoom that is not on the ladder -- which is what FIT leaves -- steps
    /// to the next rung past it rather than to the nearest, so a press always
    /// moves in the direction it was pressed. In pixel mode the ladder is
    /// one physical pixel a rung instead, up to as far as [`ZOOMS`] goes.
    pub fn zoom_step(&mut self, up: bool) {
        if self.pixels {
            let top = whole(ZOOMS[ZOOMS.len() - 1] * self.unit);
            let k = whole(self.zoom * self.unit);
            let k = if up { (k + 1).min(top) } else { k.saturating_sub(1).max(1) };
            self.zoom = k as f32 / self.unit;
            return;
        }
        let next = if up {
            ZOOMS.iter().copied().find(|z| *z > self.zoom * 1.001)
        } else {
            ZOOMS.iter().rev().copied().find(|z| *z < self.zoom * 0.999)
        };
        if let Some(z) = next {
            self.zoom = z;
        }
    }

    /// Move the canvas by `delta` logical pixels, clamped.
    pub fn pan_by(&mut self, delta: Point, natural: Size, canvas: Rect) {
        self.pan = Point::new(self.pan.x + delta.x, self.pan.y + delta.y);
        self.clamp_pan(natural, canvas);
    }

    /// Keep the scene and the canvas overlapping.
    ///
    /// Idempotent, and called every frame: the zoom and the window both move
    /// the limit, so clamping only on a drag would leave a scene flung off the
    /// edge by a zoom-out it was legal before.
    ///
    /// A quarter of whichever is smaller has to stay in view, which is enough
    /// to grab and drag back.
    pub fn clamp_pan(&mut self, natural: Size, canvas: Rect) {
        let limit = |content: f32, extent: f32| {
            let keep = 0.25 * content.min(extent);
            ((content + extent) / 2.0 - keep).max(0.0)
        };
        let lx = limit(natural.w * self.zoom, canvas.w);
        let ly = limit(natural.h * self.zoom, canvas.h);
        self.pan = Point::new(self.pan.x.clamp(-lx, lx), self.pan.y.clamp(-ly, ly));
    }

    /// The rig as a `lighting` block, ready to paste into a `.fui`.
    pub fn print(&self) -> String {
        let mut s = String::from("lighting {\n");
        for p in &PARAMS {
            let v = (p.get)(&self.rig);
            let unit = match p.unit {
                "deg" => "deg",
                "px" => "px",
                _ => "",
            };
            s.push_str(&format!("    {} = {}{}\n", p.name, round(v), unit));
        }
        s.push_str("}\n");
        s
    }
}

/// Three decimals, without the trailing zeros that make a block unreadable.
fn round(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" { "0".to_string() } else { s.to_string() }
}

// --- the scene the sidebar is ----------------------------------------------

impl Inspector {
    /// Build the chrome for a window of `window` logical pixels.
    ///
    /// Everything but the sidebar is left undrawn, which is the canvas.
    pub fn chrome(&self, window: Size, metrics: &mut dyn TextMeasure) -> Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill().align(Align::Stretch)), |b| {
            // The canvas: a box that reserves the space and paints nothing.
            // The layout engine sizes the sidebar against it, and the
            // renderer leaves alpha at zero over it.
            b.leaf(Node::new(Style::stack().grow(1.0)));
            if self.shown {
                self.sidebar(b);
            }
        });
        let l = layout::solve(tree, window, metrics);
        // The studio rig, always. The whole reason the chrome is a second
        // scene is that it stays legible when the rig being edited does not.
        Scene::new(display::flatten(tree, &l), theme::standard_materials(), Lighting::STUDIO)
    }

    fn sidebar(&self, b: Build<'_>) {
        let m = self.metrics();
        b.child(
            Node::fill(Style::stack().w(m.w), theme::BG_BACKDROP)
                .material(theme::material::PLASTIC),
            |b| {
                b.child(Node::new(Style::column().pin(m.pad).gap(m.gap)), |b| {
                    self.source_row(b, m);
                    self.tab_bar(b, m);
                    // Clipped: a window shorter than the sidebar was laid out
                    // for truncates the page rather than spilling sliders over
                    // the canvas.
                    fairlightui_widgets::panel_with(
                        b,
                        Style::stack().grow(1.0).clip(),
                        true,
                        |b| {
                            b.child(
                                Node::new(Style::column().pin(m.inner).gap(m.gap)),
                                |b| match self.tab {
                                    Tab::Shading => self.shading_page(b, m),
                                    _ => self.rig_page(b, m),
                                },
                            );
                        },
                    );
                    self.footer(b, m);
                });
            },
        );
    }

    fn source_row(&self, b: Build<'_>, m: Metrics) {
        b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
            label(b, "RIG", m.label, true);
            b.leaf(Node::new(Style::stack().grow(1.0)));
            let pair = Style::stack().w(m.w * 0.25);
            switch(b, self.pressed, SOURCE_SCENE, "SCENE", self.source == Source::Scene, pair.clone(), m.scale);
            switch(b, self.pressed, SOURCE_VIEWER, "VIEWER", self.source == Source::Viewer, pair, m.scale);
        });
    }

    fn tab_bar(&self, b: Build<'_>, m: Metrics) {
        // The height is stated rather than derived from the children: a stack
        // does not size to what is inside it, so a panel without a height is a
        // panel of no height and its children draw over what came after it.
        fairlightui_widgets::panel_with(b, Style::stack().h(m.tabs_h()), false, |b| {
            b.child(Node::new(Style::column().pin(m.tight).gap(m.tight)), |b| {
                for pair in Tab::ALL.chunks(2) {
                    b.child(
                        Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)),
                        |b| {
                            for tab in pair {
                                let i =
                                    Tab::ALL.iter().position(|t| t == tab).expect("a tab");
                                switch(
                                    b,
                                    self.pressed,
                                    tab_id(i),
                                    tab.name(),
                                    *tab == self.tab,
                                    Style::stack().grow(1.0),
                                    m.scale,
                                );
                            }
                        },
                    );
                }
            });
        });
    }

    /// The six switches, and what is left when they are off.
    fn shading_page(&self, b: Build<'_>, m: Metrics) {
        for row in 0..2 {
            b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
                for col in 0..3 {
                    let i = row * 3 + col;
                    switch(b, self.pressed, layer_id(i), LAYERS[i].0, self.layers[i], Style::stack().grow(1.0), m.scale);
                }
            });
        }
        b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
            switch(b, self.pressed, ALL_ON, "ALL", false, Style::stack().grow(1.0), m.scale);
            switch(b, self.pressed, ALL_OFF, "NONE", false, Style::stack().grow(1.0), m.scale);
        });
        // Says what is missing, from the descriptions the table already
        // carries. All off is not flat paint: with no key and no ambient there
        // is no light at all, and what is left is only what makes its own.
        let off: Vec<usize> = (0..LAYERS.len()).filter(|i| !self.layers[*i]).collect();
        let caption: Str = match off.as_slice() {
            [] => "switch a layer off to see what it was doing".into(),
            [i] => format!("without {}", LAYERS[*i].1).into(),
            _ if off.len() == LAYERS.len() => "no light at all; only what makes its own".into(),
            _ => format!("{} layers off", off.len()).into(),
        };
        b.leaf(Node::text(
            Style::stack().grow(1.0),
            TextSpec {
                text: caption,
                font: theme::label_font(m.label * 0.9),
                ..Default::default()
            },
            theme::TEXT_LABEL,
        ));
    }

    /// Every [`Param`] belonging to the open tab, in the table's order.
    fn rig_page(&self, b: Build<'_>, m: Metrics) {
        for (i, p) in PARAMS.iter().enumerate() {
            if p.tab != self.tab {
                continue;
            }
            fairlightui_widgets::stacked_slider(
                b,
                StackedSlider {
                    id: param_id(i),
                    label: p.label.into(),
                    unit: p.unit.into(),
                    value: p.normalized(&self.rig),
                    min: p.min,
                    max: p.max,
                    scale: m.scale,
                },
            );
        }
        if self.tab == Tab::FillTone {
            b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
                switch(b, self.pressed, NORMALIZE, "NORMALIZE", false, Style::stack().grow(1.0), m.scale);
            });
        }
        b.leaf(Node::new(Style::stack().grow(1.0)));
    }

    fn footer(&self, b: Build<'_>, m: Metrics) {
        b.child(Node::new(Style::column().gap(m.tight)), |b| {
            b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
                label(b, "ZOOM", m.label, true);
                b.leaf(Node::new(Style::stack().grow(1.0)));
                switch(b, self.pressed, ZOOM_OUT, "-", false, Style::stack().w(m.row), m.scale);
                b.leaf(Node::text(
                    Style::stack().w(m.w * 0.22),
                    TextSpec {
                        text: format!("{:.0}%", self.zoom * 100.0).into(),
                        font: theme::label_font(m.label * 1.1).weight(700),
                        align: TextAlign::Center,
                        valign: TextValign::Center,
                        ..Default::default()
                    },
                    theme::TEXT_LABEL,
                ));
                switch(b, self.pressed, ZOOM_IN, "+", false, Style::stack().w(m.row), m.scale);
            });
            b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
                switch(b, self.pressed, ZOOM_FIT, "FIT", false, Style::stack().grow(1.0), m.scale);
                switch(b, self.pressed, ZOOM_ONE, "1:1", false, Style::stack().grow(1.0), m.scale);
                switch(b, self.pressed, PIXELS, "PIXELS", self.pixels, Style::stack().grow(1.0), m.scale);
            });
            b.child(Node::new(Style::row().h(m.row).gap(m.tight).align(Align::Stretch)), |b| {
                switch(b, self.pressed, RESET_RIG, "RESET RIG", false, Style::stack().grow(1.0), m.scale);
                switch(b, self.pressed, PRINT_RIG, "PRINT RIG", false, Style::stack().grow(1.0), m.scale);
            });
        });
    }
}

/// A momentary button, or a latched one. Both are [`switch`], because what
/// differs between them is what the caller does with the click and not what
/// the control looks like or says about itself.
///
/// [`switch`]: fairlightui_widgets::switch
///
/// `pressed` is the sidebar control being held, if any.
fn switch(b: Build<'_>, pressed: Option<Id>, id: Id, text: &'static str, on: bool, style: Style, scale: f32) {
    fairlightui_widgets::switch(
        b,
        fairlightui_widgets::Switch { id, text: text.into(), on, pressed: pressed == Some(id), style, scale },
    );
}

fn label(b: Build<'_>, text: &'static str, size: f32, bold: bool) {
    let font = if bold {
        theme::label_font(size).weight(700).tracking(0.8)
    } else {
        theme::label_font(size)
    };
    b.leaf(Node::text(
        Style::stack(),
        TextSpec { text: text.into(), font, valign: TextValign::Center, ..Default::default() },
        theme::TEXT_LABEL,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_lang::schema;

    #[test]
    fn every_field_of_the_rig_is_reachable_and_spelled_as_the_language_spells_it() {
        // A field added to `Lighting` and to the language and forgotten here
        // fails, and so does one renamed in either place. That is the property
        // worth having: the sidebar cannot drift from the rig it is a control
        // surface for.
        let ours: Vec<&str> = PARAMS.iter().map(|p| p.name).collect();
        let theirs: Vec<&str> = schema::LIGHTING
            .iter()
            .map(|p| p.name.name())
            // Not a field of the rig: a one-shot rebalance, and a button.
            .filter(|n| *n != "normalize")
            .collect();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn every_param_is_on_a_tab_and_no_tab_is_empty() {
        for tab in Tab::ALL {
            let n = PARAMS.iter().filter(|p| p.tab == tab).count();
            match tab {
                // The switches live there instead.
                Tab::Shading => assert_eq!(n, 0),
                _ => assert!(n > 0, "{} has no controls", tab.name()),
            }
        }
    }

    #[test]
    fn a_param_round_trips_through_its_slider() {
        let mut rig = Lighting::STUDIO;
        for p in &PARAMS {
            let was = p.normalized(&rig);
            assert!((0.0..=1.0).contains(&was), "{} sits at {was} on its slider", p.name);
            p.apply(&mut rig, was);
            assert!(
                (p.normalized(&rig) - was).abs() < 1e-5,
                "{} did not survive the trip",
                p.name
            );
        }
    }

    #[test]
    fn a_layer_switch_zeroes_the_scenes_own_value_rather_than_the_studio_one() {
        // The property that lets a switch work without adopting the rig: it
        // multiplies what is in force rather than setting what STUDIO holds.
        let scene = Lighting { ao_strength: 0.3, ambient: 0.5, ..Lighting::STUDIO };
        let mut i = Inspector::default();
        i.observe(scene);
        assert_eq!(i.lighting().ao_strength, 0.3);
        i.layers[4] = false;
        assert_eq!(i.lighting().ao_strength, 0.0);
        i.layers[4] = true;
        assert_eq!(i.lighting().ao_strength, 0.3, "switching back invented a value");
        assert_eq!(i.lighting().ambient, 0.5);
    }

    #[test]
    fn the_stored_rig_follows_the_scene_until_the_source_is_the_viewer() {
        let mut i = Inspector::default();
        i.observe(Lighting { exposure: 2.0, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
        // Adopting starts exactly where the scene was, so nothing jumps.
        i.source = Source::Viewer;
        i.observe(Lighting { exposure: 3.0, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
        assert_eq!(i.lighting().exposure, 2.0);
    }

    /// Every font size the sidebar draws, at a given scale.
    fn font_sizes(ui: f32) -> Vec<f32> {
        let i = Inspector { ui, tab: Tab::Occlusion, ..Inspector::default() };
        let (w, h) = i.window((400, 200));
        let chrome = i.chrome(Size::new(w as f32, h as f32), &mut FixedMetrics::default());
        let mut out: Vec<f32> = chrome
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Text { spec, .. } => Some(spec.font.size),
                _ => None,
            })
            .collect();
        out.sort_by(f32::total_cmp);
        out.dedup();
        out
    }

    #[test]
    fn a_ui_scale_moves_every_size_in_the_sidebar_together() {
        // Including the text, which is the half that goes wrong silently:
        // `switch` and `stacked_slider` are written against a seven-pixel font
        // and take the multiple as a parameter, so a sidebar that scaled its
        // boxes and not its `scale` grows buttons with the same small labels
        // in them. It did, and this is what caught it.
        let one = Inspector { ui: 1.0, ..Inspector::default() };
        let two = Inspector { ui: 2.0, ..Inspector::default() };
        assert_eq!(two.sidebar_w(), 2.0 * one.sidebar_w());
        assert_eq!(two.min_h(), 2.0 * one.min_h());

        let (small, large) = (font_sizes(1.0), font_sizes(2.0));
        assert!(small.len() >= 3, "only {small:?} in the sidebar");
        assert_eq!(small.len(), large.len(), "{small:?} against {large:?}");
        for (a, b) in small.iter().zip(&large) {
            assert!((b - a * 2.0).abs() < 1e-3, "{a} did not double: {small:?} {large:?}");
        }
    }

    #[test]
    fn nothing_in_the_sidebar_is_too_small_to_read() {
        // The complaint that produced the scale in the first place. Seven
        // logical pixels is the compressor's caption size, and a plugin panel
        // packed to fit can afford it where a tool's controls cannot.
        for size in font_sizes(1.0) {
            assert!(size >= 9.0, "a {size}px label is chrome nobody can read");
        }
    }

    #[test]
    fn the_canvas_is_the_window_less_the_sidebar_and_all_of_it_when_hidden() {
        let mut i = Inspector::default();
        let w = Size::new(1088.0, 420.0);
        assert_eq!(i.canvas(w), Rect::new(0.0, 0.0, 1088.0 - i.sidebar_w(), 420.0));
        i.shown = false;
        assert_eq!(i.canvas(w), Rect::new(0.0, 0.0, 1088.0, 420.0));
    }

    #[test]
    fn the_window_opens_wide_enough_for_the_sidebar_and_the_scene() {
        let i = Inspector::default();
        let w = 840 + i.sidebar_w() as u32;
        assert_eq!(i.window((840, 408)), (w, i.min_h() as u32));
        // A tall scene is not cropped to make room for controls that fit.
        assert_eq!(i.window((840, 900)), (w, 900));
    }

    #[test]
    fn a_scene_at_one_to_one_sits_at_the_canvass_origin_not_the_windows() {
        // The bug `Fit::within` exists to prevent: a fit that ignored the
        // canvas would place the scene under the controls.
        let i = Inspector::default();
        let natural = Size::new(400.0, 200.0);
        // A window sized so the canvas is exactly the scene, which is what
        // `window` computes and the viewer opens at.
        let canvas = i.canvas(Size::new(natural.w + i.sidebar_w(), 420.0));
        assert_eq!(canvas.w, natural.w);
        let f = i.fit(natural, canvas, 1.0);
        let c = f.content(natural);
        assert_eq!(c.w, 400.0);
        assert_eq!(c.x, 0.0, "a scene the width of its canvas is flush with it");
        assert_eq!(c.y, 110.0);
    }

    #[test]
    fn a_zoom_of_one_means_one_logical_pixel_whatever_the_display_scale() {
        // Today's viewer is accidentally right about this -- it fits to the
        // physical size, so a 2x display draws the scene at 2x and it looks
        // correct. Once the scale is a number rather than an accident, it has
        // to keep meaning the same thing.
        let i = Inspector::default();
        let natural = Size::new(400.0, 200.0);
        let canvas = i.canvas(Size::new(natural.w + i.sidebar_w(), 420.0));
        assert_eq!(i.fit(natural, canvas, 1.0).scale, 1.0);
        assert_eq!(i.fit(natural, canvas, 2.0).scale, 2.0);
    }

    #[test]
    fn what_print_writes_is_a_lighting_block_naming_every_field() {
        let i = Inspector::default();
        let text = i.print();
        assert!(text.starts_with("lighting {\n"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        for p in &PARAMS {
            assert!(text.contains(&format!("    {} = ", p.name)), "{} missing:\n{text}", p.name);
        }
        // The units are the ones the language writes, or none at all.
        assert!(text.contains("key_azimuth = -25deg"), "{text}");
        assert!(text.contains("bloom_radius = 16px"), "{text}");
        assert!(text.contains("exposure = 1\n"), "{text}");
    }

    /// The canvas the demo opens with, for the controls that need one.
    fn canvas() -> Rect {
        let i = Inspector::default();
        let (w, h) = i.window((natural().w as u32, natural().h as u32));
        i.canvas(Size::new(w as f32, h as f32))
    }

    fn natural() -> Size {
        Size::new(840.0, 408.0)
    }

    /// Press a button, and say what it asked to be printed.
    fn press(i: &mut Inspector, id: Id) -> Option<String> {
        i.apply(Action::Activate { id }, natural(), canvas())
    }

    fn drag(i: &mut Inspector, id: Id, to: f32) {
        assert!(i.apply(Action::SetValue { id, normalized: to }, natural(), canvas()).is_none());
    }

    #[test]
    fn touching_a_slider_adopts_the_rig() {
        // The whole of the interaction: no button has to be pressed first, and
        // the drag starts from the value the widget was showing, which while
        // following was the scene's.
        let mut i = Inspector::default();
        i.observe(Lighting { exposure: 2.0, ..Lighting::STUDIO });
        assert_eq!(i.source, Source::Scene);
        let e = PARAMS.iter().position(|p| p.name == "exposure").expect("exposure");
        drag(&mut i, param_id(e), 0.25);
        assert_eq!(i.source, Source::Viewer);
        assert_eq!(i.rig.exposure, 1.0);
        // And the scene no longer overwrites it.
        i.observe(Lighting { exposure: 3.0, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 1.0);
    }

    #[test]
    fn going_back_to_the_scenes_rig_keeps_the_edits_for_the_way_back() {
        // The pair of buttons is an A/B between the authored look and yours,
        // so switching away must not throw the edits out. RESET is the only
        // thing that does.
        let mut i = Inspector::default();
        i.observe(Lighting { exposure: 2.0, ..Lighting::STUDIO });
        let e = PARAMS.iter().position(|p| p.name == "exposure").expect("exposure");
        drag(&mut i, param_id(e), 0.0);
        assert_eq!(i.rig.exposure, 0.0);

        press(&mut i, SOURCE_SCENE);
        i.observe(Lighting { exposure: 2.0, ..Lighting::STUDIO });
        assert_eq!(i.lighting().exposure, 2.0, "the scene's rig is not in force again");

        press(&mut i, SOURCE_VIEWER);
        assert_eq!(i.rig.exposure, 2.0, "the edit should have survived the round trip");
    }

    #[test]
    fn resetting_the_rig_is_the_one_thing_that_discards_an_edit() {
        let mut i = Inspector::default();
        let e = PARAMS.iter().position(|p| p.name == "exposure").expect("exposure");
        drag(&mut i, param_id(e), 0.0);
        press(&mut i, RESET_RIG);
        i.observe(Lighting { exposure: 2.0, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
    }

    #[test]
    fn the_buttons_do_what_they_say() {
        let mut i = Inspector::default();
        press(&mut i, tab_id(2));
        assert_eq!(i.tab, Tab::FillTone);
        press(&mut i, layer_id(0));
        assert!(!i.layers[0]);
        press(&mut i, layer_id(0));
        assert!(i.layers[0]);
        press(&mut i, ALL_OFF);
        assert_eq!(i.layers, [false; LAYERS.len()]);
        press(&mut i, ALL_ON);
        assert_eq!(i.layers, [true; LAYERS.len()]);
    }

    #[test]
    fn normalizing_rebalances_the_key_and_the_fill_and_adopts_the_rig() {
        let mut i = Inspector::default();
        i.observe(Lighting { key_intensity: 4.0, ambient: 1.0, ..Lighting::STUDIO });
        press(&mut i, NORMALIZE);
        assert_eq!(i.source, Source::Viewer);
        assert!(
            (i.rig.flat_irradiance() - 1.0).abs() < 1e-4,
            "a flat surface returns {} of what fell on it",
            i.rig.flat_irradiance()
        );
    }

    #[test]
    fn pixel_mode_zooms_by_whole_physical_pixels() {
        // On a 1.5x display. Turning it on moves to the nearest whole number
        // of physical pixels, rounded once: 250% is 3.75, so 4, and not 2.5
        // rounded to 3 and then 4.5 to 5.
        let mut i = Inspector { zoom: 2.5, ..Inspector::default() };
        i.set_unit(1.5);
        assert_eq!(i.zoom, 2.5);
        press(&mut i, PIXELS);
        assert_eq!(i.zoom * 1.5, 4.0);
        // Where it already is whole, it stays.
        press(&mut i, PIXELS);
        i.zoom = 2.0;
        press(&mut i, PIXELS);
        assert_eq!(i.zoom, 2.0);
        // A half goes down rather than up.
        i.zoom = 1.0;
        i.set_unit(1.5);
        assert_eq!(i.zoom * 1.5, 1.0);
        // One physical pixel a rung, and nothing below one.
        press(&mut i, ZOOM_IN);
        assert_eq!(i.zoom * 1.5, 2.0);
        press(&mut i, ZOOM_OUT);
        press(&mut i, ZOOM_OUT);
        assert_eq!(i.zoom * 1.5, 1.0);
        press(&mut i, ZOOM_FIT);
        assert_eq!(i.zoom * 1.5, (canvas().w / natural().w * 1.5).floor().max(1.0));
        // And the fit draws what the zoom says.
        let fit = i.fit(natural(), canvas(), 1.5);
        assert_eq!(fit.scale, i.zoom * 1.5);
    }

    #[test]
    fn a_pixel_fit_lands_whole_pixels_on_whole_pixels() {
        let i = Inspector { pixels: true, pan: Point::new(0.3, 0.0), ..Inspector::default() };
        let natural = Size::new(401.0, 200.0);
        let fit = i.fit(natural, i.canvas(Size::new(900.0, 421.0)), 1.5);
        assert_eq!(fit.scale, 1.0);
        assert_eq!((fit.dx.fract(), fit.dy.fract()), (0.0, 0.0), "{fit:?}");
    }

    #[test]
    fn the_zoom_buttons_step_the_ladder_and_fit_leaves_it() {
        let mut i = Inspector::default();
        press(&mut i, ZOOM_IN);
        assert_eq!(i.zoom, 1.5);
        press(&mut i, ZOOM_OUT);
        assert_eq!(i.zoom, 1.0);
        // The ends hold rather than wrapping.
        for _ in 0..20 {
            press(&mut i, ZOOM_IN);
        }
        assert_eq!(i.zoom, *ZOOMS.last().expect("a ladder"));

        // FIT is not on the ladder: it lands where the window puts it, and a
        // step from there goes to the next rung past it.
        press(&mut i, ZOOM_FIT);
        assert_eq!(i.zoom, canvas().w / natural().w);
        press(&mut i, ZOOM_ONE);
        assert_eq!(i.zoom, 1.0);
    }

    #[test]
    fn fitting_or_going_to_one_to_one_recentres_the_scene() {
        let mut i = Inspector { zoom: 4.0, ..Inspector::default() };
        i.pan_by(Point::new(-300.0, 40.0), natural(), canvas());
        assert_ne!(i.pan.x, 0.0);
        press(&mut i, ZOOM_FIT);
        assert_eq!(i.pan, Point::new(0.0, 0.0));
    }

    #[test]
    fn panning_cannot_push_the_scene_out_of_the_canvas() {
        let mut i = Inspector { zoom: 2.0, ..Inspector::default() };
        let (n, c) = (natural(), canvas());
        i.pan_by(Point::new(-100000.0, -100000.0), n, c);
        let content = Rect::new(0.0, 0.0, n.w * i.zoom, n.h * i.zoom);
        let shown = i.fit(n, c, 1.0).content(n);
        let overlap = |a: f32, b: f32, x: f32, w: f32| (a.min(x + w) - b.max(x)).max(0.0);
        let ox = overlap(c.max_x(), c.x, shown.x, shown.w);
        let oy = overlap(c.max_y(), c.y, shown.y, shown.h);
        assert!(ox >= 0.25 * c.w.min(content.w) - 0.01, "only {ox}px of it left in view");
        assert!(oy >= 0.25 * c.h.min(content.h) - 0.01, "only {oy}px of it left in view");
    }

    #[test]
    fn printing_is_the_hosts_business_and_nothing_else_asks_for_it() {
        let mut i = Inspector::default();
        assert!(press(&mut i, PRINT_RIG).is_some_and(|s| s.starts_with("lighting {")));
        for id in [ZOOM_IN, ZOOM_FIT, ALL_OFF, NORMALIZE, RESET_RIG, tab_id(1), layer_id(3)] {
            assert!(press(&mut i, id).is_none(), "something else wanted to print");
        }
    }

    #[test]
    fn what_print_writes_parses_back_as_the_rig_it_printed() {
        // The strongest claim here, and the reason PRINT exists at all: what
        // it writes can be pasted into a document. Through the real parser, so
        // a spelling the language does not accept fails here rather than in a
        // text editor.
        let i = Inspector {
            rig: Lighting {
                key_azimuth_deg: -62.5,
                key_elevation_deg: 18.0,
                ambient: 0.33,
                bloom_radius: 40.0,
                ao_radius: 4.25,
                ..Lighting::STUDIO
            },
            ..Inspector::default()
        };
        let src = format!(
            "scene {{ size = (10px, 10px) }}\n{}",
            i.print()
        );
        let doc = fairlightui_lang::Document::parse_strict("printed.fui", src.as_str())
            .unwrap_or_else(|e| panic!("{e}\n--- the block ---\n{src}"));
        let back = doc.lighting();
        for p in &PARAMS {
            let (want, got) = ((p.get)(&i.rig), (p.get)(back));
            assert!(
                (want - got).abs() < 1e-3,
                "{} came back as {got} rather than {want}",
                p.name
            );
        }
    }

    #[test]
    fn the_rig_flag_reads_back_what_print_wrote() {
        // The other direction, and the reason the two share `PARAMS`: a block
        // pasted into `--rig` as name=value pairs is the same rig.
        let i = Inspector {
            rig: Lighting { key_elevation_deg: 12.0, bloom_strength: 0.4, ..Lighting::STUDIO },
            ..Inspector::default()
        };
        let pairs: Vec<String> = i
            .print()
            .lines()
            .filter_map(|l| l.trim().split_once(" = ").map(|(k, v)| format!("{k}={v}")))
            .collect();
        let (flags, say) = RigFlags::parse(None, Some(&pairs.join(",")));
        assert!(say.is_empty(), "{say:?}");
        let back = flags.applied(Lighting::STUDIO);
        for p in &PARAMS {
            let (want, got) = ((p.get)(&i.rig), (p.get)(&back));
            assert!((want - got).abs() < 1e-3, "{} came back as {got}", p.name);
        }
    }

    #[test]
    fn the_layers_flag_is_one_character_per_switch() {
        let (flags, say) = RigFlags::parse(Some("100000"), None);
        assert!(say.is_empty(), "{say:?}");
        let rig = flags.applied(Lighting::STUDIO);
        assert_eq!(rig.key_intensity, Lighting::STUDIO.key_intensity);
        assert_eq!(rig.ambient, 0.0);
        assert_eq!(rig.bloom_strength, 0.0);
        // A mask of the wrong length says so and takes what it can, rather
        // than refusing to open at all.
        let (flags, say) = RigFlags::parse(Some("10"), None);
        assert_eq!(say.len(), 1, "{say:?}");
        let rig = flags.applied(Lighting::STUDIO);
        assert_eq!(rig.ambient, 0.0);
        assert_eq!(rig.bloom_strength, Lighting::STUDIO.bloom_strength);
    }

    #[test]
    fn a_rig_flag_takes_a_unit_because_print_writes_one() {
        let (flags, say) = RigFlags::parse(None, Some("ao_radius=9px, key_elevation = -12deg"));
        assert!(say.is_empty(), "{say:?}");
        let rig = flags.applied(Lighting::STUDIO);
        assert_eq!(rig.ao_radius, 9.0);
        assert_eq!(rig.key_elevation_deg, -12.0);
        // A unit that disagrees is a warning and the number is still taken:
        // the value is what was meant and the suffix is a typo.
        let (flags, say) = RigFlags::parse(None, Some("ao_radius=9deg"));
        assert_eq!(say.len(), 1, "{say:?}");
        assert_eq!(flags.applied(Lighting::STUDIO).ao_radius, 9.0);
    }

    #[test]
    fn a_seeded_sidebar_holds_the_rig_the_flags_asked_for() {
        // Otherwise the first frame overwrites it with the scene's and the
        // flag does nothing at all.
        let (flags, _) = RigFlags::parse(Some("011111"), Some("exposure=2"));
        let mut i = Inspector::default();
        flags.seed(&mut i);
        assert_eq!(i.source, Source::Viewer);
        i.observe(Lighting { exposure: 0.5, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
        assert_eq!(i.lighting().key_intensity, 0.0);
        // And a seeded sidebar says the same thing the headless path does.
        assert_eq!(i.lighting().exposure, flags.applied(Lighting::STUDIO).exposure);
        assert_eq!(i.lighting().key_intensity, flags.applied(Lighting::STUDIO).key_intensity);
    }

    #[test]
    fn no_flags_is_no_change() {
        let (flags, say) = RigFlags::parse(None, None);
        assert!(flags.is_empty() && say.is_empty());
        assert_eq!(flags.applied(Lighting::STUDIO), Lighting::STUDIO);
        let mut i = Inspector::default();
        flags.seed(&mut i);
        assert_eq!(i.source, Source::Scene);
    }

    #[test]
    fn the_zoom_ladder_lands_exactly_on_one_to_one() {
        assert!(ZOOMS.contains(&1.0));
        assert!(ZOOMS.contains(&2.0));
        assert!(ZOOMS.contains(&4.0));
        assert!(ZOOMS.windows(2).all(|w| w[0] < w[1]), "the ladder is not sorted");
    }
}
