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

use fairlightui_core::prelude::*;

use crate::sidebar;
use fairlightui_core::window::{LogicalPoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_lang::Scheme;

/// The zoom, logical pixels per scene pixel, at which a scene of size
/// `natural` just fits in `room`: what FIT sets.
pub fn contain_zoom(natural: Size, room: LogicalSize) -> f32 {
    if natural.w <= 0.0 || natural.h <= 0.0 {
        return 1.0;
    }
    (room.w / natural.w).min(room.h / natural.h)
}

/// The narrowest canvas worth calling one, for the minimum inner width.
const MIN_CANVAS_W: f32 = 160.0;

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
    /// The key's hue and saturation: [`TINT`].
    KeyColour,
    FillTone,
    Occlusion,
    /// What every surface reflects besides the key.
    Studio,
}

impl Tab {
    pub const ALL: [Tab; 6] =
        [Tab::Shading, Tab::Key, Tab::KeyColour, Tab::FillTone, Tab::Occlusion, Tab::Studio];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Shading => "SHADING",
            Tab::Key => "KEY",
            Tab::KeyColour => "KEY COLOUR",
            Tab::FillTone => "FILL & TONE",
            Tab::Occlusion => "OCCLUSION & BLOOM",
            Tab::Studio => "STUDIO",
        }
    }
}

/// What the sidebar is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// The rig, its layers and its tabs.
    #[default]
    Rig,
    /// The finish of a surface picked in the scene, changed where it is
    /// written; see [`crate::picker`].
    Finish,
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
    ("AO", "occlusion in the creases, and the key's shadows"),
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
pub const PARAMS: [Param; 18] = [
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
        name: "key_softness",
        label: "SOFTNESS",
        unit: "deg",
        tab: Tab::Key,
        // The sun is half a degree; a softbox close to the subject is tens.
        min: 0.0,
        max: 30.0,
        get: |l| l.key_softness_deg,
        set: |l, v| l.key_softness_deg = v,
    },
    Param {
        name: "shadow_strength",
        label: "SHADOW",
        unit: "x",
        tab: Tab::Key,
        min: 0.0,
        max: 1.0,
        get: |l| l.shadow_strength,
        set: |l, v| l.shadow_strength = v,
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
    Param {
        name: "studio_sweep",
        label: "SWEEP",
        unit: "x",
        tab: Tab::Studio,
        // Multiples of the ambient. Past about 8 a glossy surface's
        // reflection of the room rivals the key's own highlight.
        min: 0.0,
        max: 8.0,
        get: |l| l.studio_sweep,
        set: |l, v| l.studio_sweep = v,
    },
    Param {
        name: "studio_floor",
        label: "FLOOR",
        unit: "x",
        tab: Tab::Studio,
        min: 0.0,
        max: 4.0,
        get: |l| l.studio_floor,
        set: |l, v| l.studio_floor = v,
    },
    Param {
        name: "studio_card",
        label: "CARD",
        unit: "x",
        tab: Tab::Studio,
        // 0 is a black flag behind the camera, and a polished flat face
        // goes black with it.
        min: 0.0,
        max: 4.0,
        get: |l| l.studio_card,
        set: |l, v| l.studio_card = v,
    },
    Param {
        name: "studio_horizon",
        label: "HORIZON",
        unit: "deg",
        tab: Tab::Studio,
        // Negative brings the sweep over the camera, and every flat face
        // into it.
        min: -45.0,
        max: 45.0,
        get: |l| l.studio_horizon_deg,
        set: |l, v| l.studio_horizon_deg = v,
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

/// The sliders on the key's colour, which is one field of the rig and two
/// controls: its hue in degrees and its saturation, 0 to 1, on a page of
/// their own with a swatch of the light they make.
///
/// Hue and saturation rather than a temperature, because a temperature
/// cannot say every colour a document can, and a slider that rewrote a
/// scene's key to the nearest one it could would lose it.
pub const TINT: [(&str, &str, f32); 2] = [("HUE", "deg", 360.0), ("SAT", "", 1.0)];

/// The hue the sidebar starts from: what a white key turns as its saturation
/// is raised, before any hue has been dialled. Warm, as a key usually is.
pub const DEFAULT_HUE: f32 = 30.0;

/// A colour's hue in degrees, or `None` if it is grey, and its saturation.
///
/// HSV at full value, taken in linear light so that [`from_hue_sat`] is its
/// exact inverse. The brightness is dropped, which the renderer does too.
pub fn hue_sat(c: Color) -> (Option<f32>, f32) {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    let sat = if max > 0.0 { 1.0 - min / max } else { 0.0 };
    if sat < 1e-4 {
        return (None, sat);
    }
    let d = max - min;
    let h = if max == c.r {
        ((c.g - c.b) / d).rem_euclid(6.0)
    } else if max == c.g {
        (c.b - c.r) / d + 2.0
    } else {
        (c.r - c.g) / d + 4.0
    };
    (Some(h * 60.0), sat)
}

/// The colour at `hue` degrees and saturation `sat`, at full value.
pub fn from_hue_sat(hue: f32, sat: f32) -> Color {
    let h = hue.rem_euclid(360.0) / 60.0;
    let x = 1.0 - (h % 2.0 - 1.0).abs();
    let (r, g, b) = match h as u32 {
        0 => (1.0, x, 0.0),
        1 => (x, 1.0, 0.0),
        2 => (0.0, 1.0, x),
        3 => (0.0, x, 1.0),
        4 => (x, 0.0, 1.0),
        _ => (1.0, 0.0, x),
    };
    let sat = sat.clamp(0.0, 1.0);
    let ch = |p: f32| 1.0 - sat * (1.0 - p);
    Color::linear(ch(r), ch(g), ch(b), 1.0)
}

/// The key's hue as the HUE slider shows it: the colour's own, or for a grey
/// key, which has none, `remembered`.
pub fn key_hue(rig: &Lighting, remembered: f32) -> f32 {
    hue_sat(rig.key_color).0.unwrap_or(remembered)
}

/// Where [`TINT`]'s slider `i` sits, 0 to 1.
pub fn tint_normalized(i: usize, rig: &Lighting, remembered: f32) -> f32 {
    match i {
        0 => key_hue(rig, remembered) / TINT[0].2,
        1 => hue_sat(rig.key_color).1,
        _ => unreachable!("there are two tint sliders"),
    }
}

/// The key's colour at its brightest channel's full scale, which is the same
/// light, since only its hue is read, and always fits in a hex literal.
pub fn key_color_shown(rig: &Lighting) -> Color {
    let c = rig.key_color;
    c.scale(1.0 / c.r.max(c.g).max(c.b))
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
        shadow_strength: on(4, rig.shadow_strength),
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
    /// The key's colour, which is not one of [`PARAMS`] because it is not a
    /// number.
    key_color: Option<Color>,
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
            if name == "key_color" {
                let hex = value.trim().strip_prefix('#').filter(|h| h.len() == 6);
                match hex.and_then(|h| u32::from_str_radix(h, 16).ok()) {
                    Some(0) => say.push("--rig: key_color #000000 is no light; ignoring it".to_string()),
                    Some(v) => out.key_color = Some(Color::hex(v)),
                    None => say.push(format!("--rig: key_color wants #rrggbb; got {:?}", value.trim())),
                }
                continue;
            }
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
        self.layers.is_none() && self.fields.is_empty() && self.key_color.is_none()
    }

    /// `rig` with the named fields written and the switched layers zeroed.
    pub fn applied(&self, rig: Lighting) -> Lighting {
        let mut out = rig;
        if let Some(c) = self.key_color {
            out.key_color = c;
        }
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

pub fn tint_id(i: usize) -> Id {
    Id::new("fl.tint").indexed(i)
}

/// The finish page's slider `i`, which the picker answers rather than the
/// inspector.
pub fn finish_id(i: usize) -> Id {
    Id::new("fl.finish").indexed(i)
}

/// The sidebar's left edge, dragged to resize it.
pub const EDGE: Id = Id::new("fl.edge");

/// How much wider than its narrowest the sidebar can be dragged.
pub const WIDEST: f32 = 2.5;

/// Folds the sidebar away to one switch over the scene, and back.
pub const COLLAPSE: Id = Id::new("fl.collapse");

pub const MODE_RIG: Id = Id::new("fl.mode.rig");
pub const MODE_FINISH: Id = Id::new("fl.mode.finish");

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
pub const SCHEME_SYSTEM: Id = Id::new("fl.scheme.system");
pub const SCHEME_LIGHT: Id = Id::new("fl.scheme.light");
pub const SCHEME_DARK: Id = Id::new("fl.scheme.dark");
/// Steps system, light, dark and round again: the key's answer to the three
/// switches.
pub const SCHEME_NEXT: Id = Id::new("fl.scheme.next");

/// The sidebar's state: everything the viewer knows that the scene does not.
pub struct Inspector {
    pub mode: Mode,
    pub tab: Tab,
    pub source: Source,
    /// The rig the sliders show. While [`Source::Scene`] it is overwritten
    /// from the scene every frame, which is what makes adopting it seamless:
    /// flipping to [`Source::Viewer`] starts exactly where the scene was.
    pub rig: Lighting,
    /// One flag per entry in [`LAYERS`].
    pub layers: [bool; LAYERS.len()],
    /// The last hue dialled, which is what HUE shows and SAT turns while the
    /// key is grey and has none of its own. See [`key_hue`].
    pub hue: f32,
    /// Logical pixels per scene pixel, or in pixel mode device pixels per
    /// scene pixel. Not a fit: the window no longer decides this.
    pub zoom: f32,
    /// How far the scene has been dragged from centred in its canvas.
    pub pan: LogicalPoint,
    /// Pixel mode: the scene is drawn at 1:1 and enlarged, nearest-neighbour,
    /// rather than drawn again at the zoom.
    ///
    /// For counting what one pixel at the authored size holds, so the zoom
    /// counts physical pixels and the display's scaling is left out: at 100%
    /// one scene pixel is one pixel of the screen, and on a desktop scaled
    /// past 100% the scene is smaller than it is without.
    pub pixels: bool,
    /// Device pixels per logical one, which the host sets every frame.
    ///
    /// Only pixel mode needs it outside [`Inspector::fit`], which is handed
    /// it: there the zoom is in device pixels, and FIT and the pan limits
    /// work in logical ones.
    pub unit: ScaleFactor,
    /// Whether the sidebar is drawn at all. Hidden, the canvas is the window.
    pub shown: bool,
    /// Whether the sidebar is folded away to the switch that opens it. The
    /// canvas is the window, as when hidden, and the switch is drawn over
    /// it.
    pub collapsed: bool,
    /// Logical pixels the browser takes from the window's left, which the
    /// host keeps up to date: the canvas starts after it.
    pub left: f32,
    /// How wide the sidebar is, in `inspector.fui`'s units: from its
    /// designed width, which is the narrowest, to [`WIDEST`] times that.
    pub width: f32,
    /// How much bigger than its designed size the sidebar is drawn. See
    /// [`DEFAULT_UI_SCALE`].
    pub ui: f32,
    /// Light or dark, for the scene and the sidebar both, or `None` for
    /// whatever the window system asks for.
    pub scheme: Option<Scheme>,
}

impl Default for Inspector {
    fn default() -> Self {
        Inspector {
            mode: Mode::default(),
            tab: Tab::default(),
            source: Source::default(),
            rig: Lighting::STUDIO,
            layers: [true; LAYERS.len()],
            hue: DEFAULT_HUE,
            zoom: 1.0,
            pan: LogicalPoint::ZERO,
            pixels: false,
            unit: ScaleFactor::ONE,
            shown: true,
            collapsed: false,
            left: 0.0,
            width: sidebar::design().w,
            ui: DEFAULT_UI_SCALE,
            scheme: None,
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

    /// Logical pixels per unit of `inspector.fui`.
    fn sidebar_scale(&self) -> f32 {
        sidebar::SCALE * self.ui.max(0.1)
    }

    /// Whether the whole sidebar is drawn: shown, and not collapsed.
    pub fn open(&self) -> bool {
        self.shown && !self.collapsed
    }

    /// Logical pixels of sidebar, which is none when it is hidden or
    /// collapsed.
    pub fn sidebar_w(&self) -> f32 {
        if self.open() { self.panel_w() } else { 0.0 }
    }

    /// Logical pixels the sidebar's document is placed across, collapsed or
    /// not, so the switch that opens it stays where the one that closed it
    /// was.
    pub fn panel_w(&self) -> f32 {
        self.width * self.sidebar_scale()
    }

    /// The narrowest and widest the sidebar is, in `inspector.fui`'s units.
    pub fn widths() -> (f32, f32) {
        let narrowest = sidebar::design().w;
        (narrowest, narrowest * WIDEST)
    }

    /// Where the left edge's sash is for a sidebar `width` wide, 0 to 1: 0
    /// at the widest and 1 at the narrowest, so dragging it right narrows
    /// the sidebar.
    pub fn edge(width: f32) -> f32 {
        let (lo, hi) = Inspector::widths();
        ((hi - width) / (hi - lo)).clamp(0.0, 1.0)
    }

    /// The shortest window the sidebar's contents fit in, so it cannot be
    /// dragged into a shape it was not laid out for.
    pub fn min_h(&self) -> f32 {
        if self.open() { sidebar::design().h * self.sidebar_scale() } else { 0.0 }
    }

    /// What is left of a `window` for the scene.
    pub fn canvas(&self, window: LogicalSize) -> LogicalRect {
        LogicalRect::new(self.left, 0.0, (window.w - self.left - self.sidebar_w()).max(0.0), window.h)
    }

    /// Where a scene of size `natural` lands in a window whose canvas is
    /// `canvas`, at `unit` device pixels per logical one.
    ///
    /// A fit at zoom 1 puts one scene pixel on one *logical* pixel, so the
    /// scene is the same size on any display. Inspecting device pixels is
    /// what a zoom of 4 is for -- or pixel mode, where the zoom is device
    /// pixels and `unit` only places the canvas.
    pub fn fit(&self, natural: Size, canvas: LogicalRect, unit: ScaleFactor) -> Fit {
        let f = Fit::within(natural, canvas.to_device(unit), self.scale(unit));
        let pan = self.pan.to_device(unit);
        Fit { dx: f.dx + pan.x, dy: f.dy + pan.y, ..f }
    }

    /// Device pixels per scene pixel.
    fn scale(&self, unit: ScaleFactor) -> f32 {
        if self.pixels { self.zoom } else { self.zoom * unit.get() }
    }

    /// The window that holds a scene of this size and the controls beside it.
    ///
    /// The scene still decides its own half: `Args::target` answers how big
    /// the scene is and this adds the furniture, so a scene opens at the size
    /// it was designed for whether or not there is a sidebar.
    pub fn window(&self, scene: LogicalSize) -> LogicalSize {
        // Up, not down: a window a fraction short of the sidebar cuts its
        // last row.
        LogicalSize::new((scene.w + self.left + self.sidebar_w()).ceil(), scene.h.max(self.min_h()).ceil())
    }

    /// The smallest window the sidebar can be drawn in.
    pub fn min_window(&self) -> LogicalSize {
        LogicalSize::new((self.left + self.sidebar_w() + MIN_CANVAS_W).ceil(), self.min_h().max(1.0).ceil())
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
    pub fn apply(&mut self, action: Action, natural: Size, canvas: LogicalRect) -> Option<String> {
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
                if let Some(i) = (0..TINT.len()).find(|i| tint_id(*i) == id) {
                    self.source = Source::Viewer;
                    self.set_tint(i, normalized);
                }
                if id == EDGE {
                    let (lo, hi) = Inspector::widths();
                    self.width = hi - normalized.clamp(0.0, 1.0) * (hi - lo);
                }
            }
            _ => {}
        }
        None
    }

    /// Write [`TINT`]'s slider `i` at a normalized position.
    ///
    /// The hue is remembered either way, so taking the saturation to zero and
    /// back finds the colour it left.
    fn set_tint(&mut self, i: usize, normalized: f32) {
        let normalized = normalized.clamp(0.0, 1.0);
        let (hue, sat) = match i {
            0 => (normalized * TINT[0].2, hue_sat(self.rig.key_color).1),
            1 => (key_hue(&self.rig, self.hue), normalized),
            _ => unreachable!("there are two tint sliders"),
        };
        self.hue = hue;
        self.rig.key_color = from_hue_sat(hue, sat);
    }

    fn activate(&mut self, id: Id, natural: Size, canvas: LogicalRect) -> Option<String> {
        if let Some(i) = (0..Tab::ALL.len()).find(|i| tab_id(*i) == id) {
            self.tab = Tab::ALL[i];
            return None;
        }
        if let Some(i) = (0..LAYERS.len()).find(|i| layer_id(*i) == id) {
            self.layers[i] = !self.layers[i];
            return None;
        }
        match id {
            COLLAPSE => self.collapsed = !self.collapsed,
            MODE_RIG => self.mode = Mode::Rig,
            MODE_FINISH => self.mode = Mode::Finish,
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
                let fit = contain_zoom(natural, canvas.size());
                self.zoom = if self.pixels { fit * self.unit.get() } else { fit };
                self.pan = LogicalPoint::ZERO;
            }
            ZOOM_ONE => {
                self.zoom = 1.0;
                self.pan = LogicalPoint::ZERO;
            }
            PIXELS => self.pixels = !self.pixels,
            RESET_RIG => self.source = Source::Scene,
            PRINT_RIG => return Some(self.print()),
            SCHEME_SYSTEM => self.scheme = None,
            SCHEME_LIGHT => self.scheme = Some(Scheme::Light),
            SCHEME_DARK => self.scheme = Some(Scheme::Dark),
            SCHEME_NEXT => {
                self.scheme = match self.scheme {
                    None => Some(Scheme::Light),
                    Some(Scheme::Light) => Some(Scheme::Dark),
                    Some(Scheme::Dark) => None,
                }
            }
            _ => {}
        }
        None
    }

    /// One rung up or down [`ZOOMS`].
    ///
    /// A zoom that is not on the ladder -- which is what FIT leaves -- steps
    /// to the next rung past it rather than to the nearest, so a press always
    /// moves in the direction it was pressed.
    pub fn zoom_step(&mut self, up: bool) {
        let next = if up {
            ZOOMS.iter().copied().find(|z| *z > self.zoom * 1.001)
        } else {
            ZOOMS.iter().rev().copied().find(|z| *z < self.zoom * 0.999)
        };
        if let Some(z) = next {
            self.zoom = z;
        }
    }

    /// Move the scene as far as the pointer moved `from` one place `to`
    /// another, clamped.
    pub fn pan_by(&mut self, from: LogicalPoint, to: LogicalPoint, natural: Size, canvas: LogicalRect) {
        let (dx, dy) = to.since(from);
        self.pan = self.pan.offset(dx, dy);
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
    pub fn clamp_pan(&mut self, natural: Size, canvas: LogicalRect) {
        let limit = |content: f32, extent: f32| {
            let keep = 0.25 * content.min(extent);
            ((content + extent) / 2.0 - keep).max(0.0)
        };
        // The scene's size on screen, in the canvas's logical pixels.
        let shown = self.scale(self.unit) / self.unit.get();
        let lx = limit(natural.w * shown, canvas.w);
        let ly = limit(natural.h * shown, canvas.h);
        self.pan = LogicalPoint::new(self.pan.x.clamp(-lx, lx), self.pan.y.clamp(-ly, ly));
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
        // Two sliders rather than one, so written after the table.
        let [r, g, b, _] = key_color_shown(&self.rig).to_srgb8();
        s.push_str(&format!("    key_color = #{r:02x}{g:02x}{b:02x}\n"));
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
            // Not a number, so not one slider: it is `TINT`'s two.
            .filter(|n| *n != "key_color")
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
                // `TINT`'s sliders do.
                Tab::KeyColour => assert_eq!(n, 0),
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
        let window = i.window(LogicalSize::new(400.0, 200.0));
        let mut sidebar = crate::sidebar::Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
        let (chrome, fit) = sidebar.scene(&i, &Default::default(), window, ScaleFactor::ONE, &mut FixedMetrics::default());
        let chrome = chrome.display.fitted(fit);
        let mut out: Vec<f32> = chrome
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
        // Including the text, which is the half that goes wrong silently: a
        // sidebar that scaled its boxes and not its type grows buttons with
        // the same small labels in them. It did once, when the sidebar was
        // Rust, and this is what caught it; the document is fitted whole now,
        // which cannot do that, and this says so.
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
        let w = LogicalSize::new(1088.0, 420.0);
        assert_eq!(i.canvas(w), LogicalRect::new(0.0, 0.0, 1088.0 - i.sidebar_w(), 420.0));
        i.shown = false;
        assert_eq!(i.canvas(w), LogicalRect::new(0.0, 0.0, 1088.0, 420.0));
    }

    #[test]
    fn the_window_opens_wide_enough_for_the_sidebar_and_the_scene() {
        let i = Inspector::default();
        let w = (840.0 + i.sidebar_w()).ceil();
        let h = i.window(LogicalSize::new(840.0, 408.0)).h;
        assert_eq!(i.window(LogicalSize::new(840.0, 408.0)), LogicalSize::new(w, h));
        // All of the sidebar, its last fraction of a pixel included.
        assert!(h >= i.min_h() && h < i.min_h() + 1.0, "{h} for a sidebar {} tall", i.min_h());
        // A tall scene is not cropped to make room for controls that fit.
        assert_eq!(i.window(LogicalSize::new(840.0, 900.0)), LogicalSize::new(w, 900.0));
    }

    #[test]
    fn a_scene_at_one_to_one_sits_at_the_canvass_origin_not_the_windows() {
        // The bug `Fit::within` exists to prevent: a fit that ignored the
        // canvas would place the scene under the controls.
        let i = Inspector::default();
        let natural = Size::new(400.0, 200.0);
        // A window sized so the canvas is exactly the scene, which is what
        // `window` computes and the viewer opens at.
        let canvas = i.canvas(LogicalSize::new(natural.w + i.sidebar_w(), 420.0));
        assert_eq!(canvas.w, natural.w);
        let f = i.fit(natural, canvas, ScaleFactor::ONE);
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
        let canvas = i.canvas(LogicalSize::new(natural.w + i.sidebar_w(), 420.0));
        assert_eq!(i.fit(natural, canvas, ScaleFactor::ONE).scale, 1.0);
        assert_eq!(i.fit(natural, canvas, ScaleFactor(2.0)).scale, 2.0);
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
        assert!(text.contains("key_azimuth = -15deg"), "{text}");
        assert!(text.contains("bloom_radius = 4px"), "{text}");
        assert!(text.contains("exposure = 1\n"), "{text}");
        assert!(text.contains("key_color = #ffffff\n"), "{text}");
    }

    #[test]
    fn hue_and_saturation_are_a_colours_exact_inverse() {
        for (h, sat) in [(0.0, 1.0), (30.0, 0.25), (130.0, 0.6), (210.0, 0.05), (300.0, 0.9), (359.0, 0.5)] {
            let (back_h, back_sat) = hue_sat(from_hue_sat(h, sat));
            assert!((back_h.expect("a hue") - h).abs() < 1e-3, "{h} came back as {back_h:?}");
            assert!((back_sat - sat).abs() < 1e-5, "{sat} came back as {back_sat}");
        }
        assert_eq!(hue_sat(Color::WHITE), (None, 0.0));
        // The brightness is not a coordinate.
        let c = from_hue_sat(200.0, 0.4);
        assert_eq!(hue_sat(c.scale(3.0)).1, hue_sat(c).1);
    }

    #[test]
    fn saturating_a_white_key_warms_it_and_the_hue_survives_going_grey() {
        let mut i = Inspector::default();
        let set = |i: &mut Inspector, k: usize, v: f32| {
            let _ = i.apply(Action::SetValue { id: tint_id(k), normalized: v }, Size::new(1.0, 1.0), LogicalRect::new(0.0, 0.0, 1.0, 1.0));
        };
        set(&mut i, 1, 0.3);
        assert_eq!(i.source, Source::Viewer, "a tint slider adopts the rig as any slider does");
        let c = i.rig.key_color;
        assert!(c.r > c.g && c.g > c.b, "a white key saturated was not warm: {c:?}");

        set(&mut i, 0, 200.0 / 360.0);
        set(&mut i, 1, 0.0);
        assert_eq!(i.rig.key_color, Color::WHITE);
        assert!((tint_normalized(0, &i.rig, i.hue) - 200.0 / 360.0).abs() < 1e-5, "HUE snapped back on a grey key");
        set(&mut i, 1, 0.5);
        let (h, _) = hue_sat(i.rig.key_color);
        assert!((h.expect("a hue") - 200.0).abs() < 1e-2, "{h:?}");
    }

    #[test]
    fn a_printed_key_colour_is_the_same_light() {
        let mut i = Inspector::default();
        let warm = Color::hex(0xffc890);
        i.observe(Lighting { key_color: warm.scale(3.0), ..Lighting::STUDIO });
        assert!(i.print().contains("key_color = #ffc890\n"), "{}", i.print());
    }

    /// The canvas the demo opens with, for the controls that need one.
    fn canvas() -> LogicalRect {
        let i = Inspector::default();
        i.canvas(i.window(LogicalSize::new(natural().w, natural().h)))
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
        press(&mut i, tab_id(Tab::ALL.iter().position(|t| *t == Tab::FillTone).expect("a tab")));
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
    fn the_scheme_is_system_light_or_dark_and_the_key_steps_through_them() {
        let mut i = Inspector::default();
        assert_eq!(i.scheme, None, "a sidebar opens following the system");
        press(&mut i, SCHEME_LIGHT);
        assert_eq!(i.scheme, Some(Scheme::Light));
        press(&mut i, SCHEME_DARK);
        assert_eq!(i.scheme, Some(Scheme::Dark));
        press(&mut i, SCHEME_SYSTEM);
        assert_eq!(i.scheme, None);

        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut i, SCHEME_NEXT);
            seen.push(i.scheme);
        }
        assert_eq!(seen, [Some(Scheme::Light), Some(Scheme::Dark), None]);
    }

    #[test]
    fn pixel_mode_zooms_in_physical_pixels() {
        // On a 1.5x display. Without pixel mode a zoom of 1 is a logical
        // pixel, which is one and a half physical ones; with it, one.
        let unit = ScaleFactor(1.5);
        let mut i = Inspector { zoom: 2.0, unit, ..Inspector::default() };
        assert_eq!(i.fit(natural(), canvas(), unit).scale, 3.0);
        press(&mut i, PIXELS);
        assert_eq!(i.zoom, 2.0);
        assert_eq!(i.fit(natural(), canvas(), unit).scale, 2.0);
        // FIT still fills the canvas, which is in logical pixels.
        press(&mut i, ZOOM_FIT);
        let want = contain_zoom(natural(), canvas().size()) * 1.5;
        assert_eq!(i.zoom, want);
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
        i.pan_by(LogicalPoint::ZERO, LogicalPoint::new(-300.0, 40.0), natural(), canvas());
        assert_ne!(i.pan.x, 0.0);
        press(&mut i, ZOOM_FIT);
        assert_eq!(i.pan, LogicalPoint::ZERO);
    }

    #[test]
    fn panning_cannot_push_the_scene_out_of_the_canvas() {
        let mut i = Inspector { zoom: 2.0, ..Inspector::default() };
        let (n, c) = (natural(), canvas());
        i.pan_by(LogicalPoint::ZERO, LogicalPoint::new(-100000.0, -100000.0), n, c);
        let content = Rect::new(0.0, 0.0, n.w * i.zoom, n.h * i.zoom);
        // At one device pixel per logical one, so the two compare directly.
        let shown = i.fit(n, c, ScaleFactor::ONE).content(n).to_logical(ScaleFactor::ONE);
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
            rig: Lighting {
                key_elevation_deg: 12.0,
                bloom_strength: 0.4,
                key_color: Color::hex(0xffc890),
                ..Lighting::STUDIO
            },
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
        assert_eq!(back.key_color, i.rig.key_color);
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
