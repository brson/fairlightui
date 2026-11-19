//! The finish editor: one finish on every kind of surface, and every field of
//! it on a slider.
//!
//!     cargo run -p fairlightui-view --example finish
//!     cargo run -p fairlightui-view --example finish -- --png /tmp/finish.png
//!     FINISH_PRESET=brushed FINISH_PAGE=1 cargo run -p fairlightui-view --example finish
//!
//! `finish.fui` draws a dome, plates raised, sunk and grooved, a rod, a capped
//! dome, a cylinder and a capsule, a
//! stroked ring, a border band, text and a column series, all wearing
//! `model.finish`, and beside them a sidebar in the viewer's style with a page
//! each for the albedo, the material, the layers over it, its texture and the
//! emission, and one of presets. The viewer's own rig
//! sidebar is on by default, on the other side, so the light a finish is
//! judged under is as adjustable as the finish.
//!
//! This file is the table of fields, [`PARAMS`], and the arithmetic. Before
//! every frame it reads the sliders and switches out of the document's model,
//! writes back the finish they describe, and replaces the `edited` material in
//! the frame's material table: a document's table cannot read its model, so
//! the material half of a finish has to be put in by the host. PRINT FINISH
//! writes the finish as a `materials` entry and a `palette` entry, ready to
//! paste into a `.fui`.
//!
//! The sidebar is part of the scene, so unlike the viewer's it is lit by the
//! rig being edited and moves with the zoom.
//!
//! `FINISH_PAGE` (0 to 5) and `FINISH_PRESET` (a material's name) set the
//! starting state, so `--png` can capture one without a display. The document
//! is reloaded when it is saved, and keeps the settings.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::finish::Finish;
use fairlightui_core::lighting::{METAL_BASE_FLOOR, is_plausible_pairing};
use fairlightui_core::material::{Grain, Material, MaterialId, MaterialTable};
use fairlightui_core::node::Id;
use fairlightui_core::paint_kind::Albedo;
use fairlightui_core::text::{Str, TextMeasure};
use fairlightui_core::texture::{Pattern, Texture};
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Model, Value};

/// The material the sliders edit, as `finish.fui` names it.
const EDITED: &str = "edited";

/// What PRINT FINISH calls the palette entry.
const PRINTED: &str = "edited_finish";

const PAGES: usize = 6;

/// When a slider is on show, beyond being on the page that is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Show {
    Always,
    /// A colour slider of the albedo's first stop, which is the only one a
    /// solid albedo has.
    From,
    /// A colour slider of the gradient's second stop.
    To,
    /// The gradient's angle.
    Gradient,
    /// The grain's direction, which a radial grain does not have.
    LinearGrain,
    /// The coat's roughness, which no coat does not have.
    Coated,
    /// The sheen's roughness, likewise.
    Sheened,
    /// A texture's fields, which no texture does not have.
    Textured,
    /// How far a streak is drawn out, which only streaks have.
    Streaked,
}

/// One field of the finish, as a slider.
struct Param {
    label: &'static str,
    unit: &'static str,
    page: usize,
    show: Show,
    min: f32,
    max: f32,
    /// Where RESET puts it, in the slider's units.
    start: f32,
}

impl Param {
    fn value(&self, normalized: f32) -> f32 {
        self.min + normalized.clamp(0.0, 1.0) * (self.max - self.min)
    }

    fn normalized(&self, value: f32) -> f32 {
        ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }
}

const fn param(label: &'static str, unit: &'static str, page: usize, show: Show, range: (f32, f32), start: f32) -> Param {
    Param { label, unit, page, show, min: range.0, max: range.1, start }
}

const HUE: (f32, f32) = (0.0, 360.0);
const PERCENT: (f32, f32) = (0.0, 100.0);
const UNIT: (f32, f32) = (0.0, 1.0);

/// Every field, in the order `vals` holds them.
///
/// Colours are hue, saturation and value of the sRGB-encoded colour, which is
/// what a hex literal spells, so what PRINT writes is exactly what was drawn.
/// The emission has no value of its own: its colour is at full value and its
/// strength says how bright, in multiples of diffuse white, as `#4fc3f7 * 6`
/// does.
const PARAMS: [Param; 26] = [
    param("HUE", "deg", 0, Show::From, HUE, 210.0),
    param("SATURATION", "%", 0, Show::From, PERCENT, 18.0),
    param("VALUE", "%", 0, Show::From, PERCENT, 66.0),
    param("HUE", "deg", 0, Show::To, HUE, 210.0),
    param("SATURATION", "%", 0, Show::To, PERCENT, 24.0),
    param("VALUE", "%", 0, Show::To, PERCENT, 40.0),
    // CSS's convention, as `linear(angle, from, to)` has: 0 runs up the
    // surface and 180 down it.
    param("ANGLE", "deg", 0, Show::Gradient, HUE, 180.0),
    param("ROUGHNESS", "", 1, Show::Always, UNIT, 0.6),
    param("METALLIC", "", 1, Show::Always, UNIT, 0.0),
    param("SPECULAR", "", 1, Show::Always, UNIT, 0.5),
    param("ANISOTROPY", "", 1, Show::Always, UNIT, 0.0),
    // An orientation, so half a turn is all of them.
    param("GRAIN ANGLE", "deg", 1, Show::LinearGrain, (0.0, 180.0), 0.0),
    // What lies over the surface: a coat, then fibres over that.
    param("CLEARCOAT", "", 2, Show::Always, UNIT, 0.0),
    param("COAT ROUGHNESS", "", 2, Show::Coated, UNIT, fairlightui_core::lighting::CLEARCOAT_ROUGHNESS),
    param("SHEEN", "", 2, Show::Always, UNIT, 0.0),
    param("SHEEN ROUGHNESS", "", 2, Show::Sheened, UNIT, 0.5),
    param("SCALE", "px", 3, Show::Textured, (1.0, 24.0), 4.0),
    param("RELIEF", "px", 3, Show::Textured, (0.0, 2.0), 0.0),
    param("TONE", "", 3, Show::Textured, (0.0, 0.5), 0.0),
    param("GLOSS", "", 3, Show::Textured, (0.0, 0.5), 0.0),
    param("STRETCH", "x", 3, Show::Streaked, (1.0, 64.0), 24.0),
    param("DETAIL", "", 3, Show::Textured, UNIT, 0.5),
    param("SEED", "", 3, Show::Textured, (0.0, 64.0), 0.0),
    param("HUE", "deg", 4, Show::Always, HUE, 195.0),
    param("SATURATION", "%", 4, Show::Always, PERCENT, 70.0),
    param("STRENGTH", "x", 4, Show::Always, (0.0, 16.0), 0.0),
];

const FROM_H: usize = 0;
const TO_H: usize = 3;
const ANGLE: usize = 6;
const ROUGHNESS: usize = 7;
const METALLIC: usize = 8;
const SPECULAR: usize = 9;
const ANISOTROPY: usize = 10;
const GRAIN: usize = 11;
const CLEARCOAT: usize = 12;
const COAT_ROUGHNESS: usize = 13;
const SHEEN: usize = 14;
const SHEEN_ROUGHNESS: usize = 15;
const TEXTURE_SCALE: usize = 16;
const RELIEF: usize = 17;
const TONE: usize = 18;
const GLOSS: usize = 19;
const STRETCH: usize = 20;
const DETAIL: usize = 21;
const SEED: usize = 22;
const EMIT_H: usize = 23;
const EMIT_S: usize = 24;
const STRENGTH: usize = 25;

/// The patterns, in the order `finish.fui`'s switches number them.
const PATTERNS: [Pattern; 5] = [Pattern::None, Pattern::Noise, Pattern::Streaks, Pattern::Dimples, Pattern::Pebbles];

/// Everything the sidebar says, in the units its labels read.
#[derive(Clone, PartialEq, Debug)]
struct Settings {
    vals: [f32; PARAMS.len()],
    gradient: bool,
    radial: bool,
    pattern: Pattern,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { vals: PARAMS.map(|p| p.start), gradient: false, radial: false, pattern: Pattern::None }
    }
}

/// The sRGB literal for a hue in degrees and a saturation and value in
/// percent.
fn hsv_hex(h: f32, s: f32, v: f32) -> u32 {
    let (s, v) = ((s / 100.0).clamp(0.0, 1.0), (v / 100.0).clamp(0.0, 1.0));
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    let q = |u: f32| ((u + m) * 255.0 + 0.5) as u32;
    (q(r) << 16) | (q(g) << 8) | q(b)
}

/// A colour of the albedo, as drawn and as spelled.
struct Stop {
    hex: u32,
    /// The lightest literal of the same hue that is still reflectance, when
    /// the one asked for is not.
    pulled: Option<u32>,
}

impl Stop {
    fn new(h: f32, s: f32, v: f32) -> Stop {
        let hex = hsv_hex(h, s, v);
        Stop { hex, pulled: Albedo::coerced(Color::hex(hex)).1.map(|o| o.nearest) }
    }

    /// The literal that is drawn: the one asked for, or the nearest legal.
    fn drawn(&self) -> u32 {
        self.pulled.unwrap_or(self.hex)
    }

    fn colour(&self) -> Color {
        Color::hex(self.drawn())
    }
}

impl Settings {
    /// Read the sidebar out of `model`.
    fn read(model: &Model) -> Settings {
        let Some(Value::List(xs)) = model.get("vals") else { panic!("`vals` is a list") };
        assert_eq!(xs.len(), PARAMS.len(), "`vals` has one entry per field");
        let vals = std::array::from_fn(|i| {
            PARAMS[i].value(xs[i].as_num().unwrap_or_else(|| panic!("`vals` holds {:?}", xs[i])))
        });
        let pattern = PATTERNS[num(model, "pattern") as usize];
        Settings { vals, gradient: flag(model, "gradient"), radial: flag(model, "radial"), pattern }
    }

    /// Write it back, as the sliders and switches hold it.
    fn write(&self, model: &mut Model) {
        let vals = PARAMS.iter().zip(self.vals).map(|(p, v)| Value::num(p.normalized(v)));
        model.set("vals", list(vals));
        model.set("gradient", Value::Bool(self.gradient));
        model.set("radial", Value::Bool(self.radial));
        let pattern = PATTERNS.iter().position(|p| *p == self.pattern).expect("every pattern is a switch");
        model.set("pattern", Value::num(pattern as f32));
    }

    fn stop(&self, first: usize) -> Stop {
        Stop::new(self.vals[first], self.vals[first + 1], self.vals[first + 2])
    }

    fn stops(&self) -> Vec<Stop> {
        match self.gradient {
            true => vec![self.stop(FROM_H), self.stop(TO_H)],
            false => vec![self.stop(FROM_H)],
        }
    }

    fn albedo(&self) -> Brush {
        match self.stops().as_slice() {
            [a] => Brush::Solid(a.colour()),
            [a, b] => Brush::Linear { angle_deg: self.vals[ANGLE], from: a.colour(), to: b.colour() },
            _ => unreachable!("an albedo has one or two stops"),
        }
    }

    /// The emission's colour at full value, and its strength.
    fn emission(&self) -> (u32, f32) {
        (hsv_hex(self.vals[EMIT_H], self.vals[EMIT_S], 100.0), self.vals[STRENGTH])
    }

    fn material(&self) -> Material {
        Material {
            name: Str::Static(EDITED),
            roughness: self.vals[ROUGHNESS],
            metallic: self.vals[METALLIC],
            specular: self.vals[SPECULAR],
            anisotropy: self.vals[ANISOTROPY],
            grain: match self.radial {
                true => Grain::Radial,
                false => Grain::Linear(self.vals[GRAIN].to_radians()),
            },
            clearcoat: self.vals[CLEARCOAT],
            clearcoat_roughness: self.vals[COAT_ROUGHNESS],
            sheen: self.vals[SHEEN],
            sheen_roughness: self.vals[SHEEN_ROUGHNESS],
            texture: Texture {
                pattern: self.pattern,
                scale: self.vals[TEXTURE_SCALE],
                relief: self.vals[RELIEF],
                tone: self.vals[TONE],
                gloss: self.vals[GLOSS],
                stretch: self.vals[STRETCH],
                detail: self.vals[DETAIL],
                // A whole number, which the slider is not.
                seed: self.vals[SEED].round() as u32,
            },
        }
    }

    /// The finish, wearing the material at `edited`.
    fn finish(&self, edited: MaterialId) -> Finish {
        let (hex, k) = self.emission();
        Finish { albedo: self.albedo(), material: edited, emission: Color::hex(hex).scale(k) }
    }

    /// Take a material's fields, leaving the colours alone.
    fn adopt(&mut self, m: &Material) {
        self.vals[ROUGHNESS] = m.roughness;
        self.vals[METALLIC] = m.metallic;
        self.vals[SPECULAR] = m.specular;
        self.vals[ANISOTROPY] = m.anisotropy;
        self.vals[CLEARCOAT] = m.clearcoat;
        self.vals[COAT_ROUGHNESS] = m.clearcoat_roughness;
        self.vals[SHEEN] = m.sheen;
        self.vals[SHEEN_ROUGHNESS] = m.sheen_roughness;
        self.pattern = m.texture.pattern;
        self.vals[TEXTURE_SCALE] = m.texture.scale;
        self.vals[RELIEF] = m.texture.relief;
        self.vals[TONE] = m.texture.tone;
        self.vals[GLOSS] = m.texture.gloss;
        self.vals[STRETCH] = m.texture.stretch;
        self.vals[DETAIL] = m.texture.detail;
        self.vals[SEED] = m.texture.seed as f32;
        match m.grain {
            Grain::Radial => self.radial = true,
            Grain::Linear(a) => {
                self.radial = false;
                self.vals[GRAIN] = a.to_degrees().rem_euclid(180.0);
            }
        }
    }

    /// Whether each slider is on show, with page `page` open and the
    /// gradient's stop `stop` chosen.
    fn visible(&self, page: usize, stop: usize) -> Vec<bool> {
        PARAMS
            .iter()
            .map(|p| {
                p.page == page
                    && match p.show {
                        Show::Always => true,
                        Show::From => !self.gradient || stop == 0,
                        Show::To => self.gradient && stop == 1,
                        Show::Gradient => self.gradient,
                        Show::LinearGrain => !self.radial,
                        Show::Coated => self.vals[CLEARCOAT] > 0.0,
                        Show::Sheened => self.vals[SHEEN] > 0.0,
                        Show::Textured => self.pattern != Pattern::None,
                        Show::Streaked => self.pattern == Pattern::Streaks,
                    }
            })
            .collect()
    }

    /// The finish as a `.fui` writes it.
    fn spelled(&self) -> String {
        let albedo = match self.stops().as_slice() {
            [a] => format!("#{:06x}", a.drawn()),
            [a, b] => format!("linear({}deg, #{:06x}, #{:06x})", round(self.vals[ANGLE]), a.drawn(), b.drawn()),
            _ => unreachable!("an albedo has one or two stops"),
        };
        let (hex, k) = self.emission();
        let emission = match k > 0.0 {
            true => format!(", emission = #{hex:06x} * {}", round(k)),
            false => String::new(),
        };
        format!("{{ albedo = {albedo}{emission}, material = {EDITED} }}")
    }

    /// The material as a `materials` entry writes it.
    fn spelled_material(&self) -> String {
        let m = self.material();
        let grain = match m.grain {
            Grain::Radial => "radial".to_string(),
            Grain::Linear(_) => format!("linear({}deg)", round(self.vals[GRAIN])),
        };
        // A layer's roughness is written only with the layer, as its slider
        // is shown only with it.
        let coat = match m.clearcoat > 0.0 {
            true => format!(", clearcoat = {}, clearcoat_roughness = {}", round(m.clearcoat), round(m.clearcoat_roughness)),
            false => String::new(),
        };
        let sheen = match m.sheen > 0.0 {
            true => format!(", sheen = {}, sheen_roughness = {}", round(m.sheen), round(m.sheen_roughness)),
            false => String::new(),
        };
        let t = &m.texture;
        let texture = match t.pattern {
            Pattern::None => String::new(),
            _ => {
                let (name, stretch) = match t.pattern {
                    Pattern::Streaks => ("streaks", format!(", texture_stretch = {}", round(t.stretch))),
                    Pattern::Noise => ("noise", String::new()),
                    Pattern::Dimples => ("dimples", String::new()),
                    Pattern::Pebbles => ("pebbles", String::new()),
                    Pattern::None => unreachable!("matched above"),
                };
                format!(
                    ", texture = {name}, texture_scale = {}px, texture_relief = {}px, texture_tone = {}, \
                     texture_gloss = {}{stretch}, texture_detail = {}, texture_seed = {}",
                    round(t.scale),
                    round(t.relief),
                    round(t.tone),
                    round(t.gloss),
                    round(t.detail),
                    t.seed,
                )
            }
        };
        format!(
            "{{ roughness = {}, metallic = {}, specular = {}, anisotropy = {}, grain = {grain}{coat}{sheen}{texture} }}",
            round(m.roughness),
            round(m.metallic),
            round(m.specular),
            round(m.anisotropy),
        )
    }

    /// What PRINT FINISH writes: both halves, ready to paste.
    fn print(&self) -> String {
        format!(
            "materials {{\n  {EDITED} = {}\n}}\n\npalette {{\n  {PRINTED} = {}\n}}\n",
            self.spelled_material(),
            self.spelled(),
        )
    }

    /// What is wrong with the finish, one line each.
    fn complaints(&self) -> Vec<String> {
        let mut said = Vec::new();
        let m = self.material();
        for s in self.stops() {
            if let Some(n) = s.pulled {
                said.push(format!(
                    "#{:06x} returns more light than any paint, and is drawn as #{n:06x}",
                    s.hex
                ));
            } else if !is_plausible_pairing(s.colour(), &m) {
                said.push(format!(
                    "#{:06x} is darker than any metal: none reflects less than {METAL_BASE_FLOOR}",
                    s.hex
                ));
            }
        }
        if m.metallic > 0.0 && m.metallic < 1.0 {
            said.push("a real surface is a metal or is not: metallic is 0 or 1".into());
        }
        said
    }
}

/// Three decimals, without the trailing zeros.
fn round(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-0" { "0".into() } else { s.into() }
}

fn flag(model: &Model, name: &str) -> bool {
    model.get(name).and_then(Value::as_bool).unwrap_or_else(|| panic!("`{name}` is a boolean"))
}

fn num(model: &Model, name: &str) -> f32 {
    model.get(name).and_then(Value::as_num).unwrap_or_else(|| panic!("`{name}` is a number"))
}

fn list(xs: impl Iterator<Item = Value>) -> Value {
    Value::List(xs.collect::<Arc<[Value]>>())
}

fn record(fields: &[(&str, Value)]) -> Value {
    Value::Record(fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
}

/// The materials offered as presets: every one in the table but the edited
/// one, so a line in `finish.fui`'s `materials` block is a new button.
fn presets(table: &MaterialTable) -> Vec<Material> {
    table.iter().filter(|m| m.name.as_str() != EDITED).cloned().collect()
}

fn edited(doc: &Document) -> MaterialId {
    doc.materials().find(EDITED).unwrap_or_else(|| panic!("`finish.fui` defines no `{EDITED}` material"))
}

/// The finish document, with the editor behind it.
struct Editor {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When each file the document was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
    /// The last frame's error, so a broken edit is said once rather than
    /// every frame.
    reported: RefCell<Option<String>>,
}

impl Editor {
    fn new(path: PathBuf) -> Editor {
        let mut doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        seed(&mut doc);
        Settings::default().write(&mut doc.model);
        let stamp = RefCell::new(doc.stamp());
        Editor { path, hosted: RefCell::new(Hosted::new(doc)), stamp, reported: RefCell::new(None) }
    }

    /// Open on the page and preset `FINISH_PAGE` and `FINISH_PRESET` name.
    fn from_env(path: PathBuf) -> Editor {
        let mut e = Editor::new(path);
        if let Ok(p) = std::env::var("FINISH_PAGE") {
            let page: usize = p.parse().unwrap_or_else(|_| panic!("FINISH_PAGE is 0 to {}, not {p:?}", PAGES - 1));
            assert!(page < PAGES, "FINISH_PAGE is 0 to {}, not {page}", PAGES - 1);
            e.model_mut().set("page", Value::num(page as f32));
        }
        if let Ok(name) = std::env::var("FINISH_PRESET") {
            let table = e.hosted.borrow().doc.materials().clone();
            let i = presets(&table).iter().position(|m| m.name.as_str() == name).unwrap_or_else(|| {
                let names: Vec<String> = presets(&table).iter().map(|m| m.name.as_str().to_string()).collect();
                panic!("FINISH_PRESET: no preset {name:?}; there are {}", names.join(" "))
            });
            e.model_mut().set("preset", Value::num(i as f32));
            e.react();
        }
        e
    }

    fn model_mut(&mut self) -> std::cell::RefMut<'_, Model> {
        std::cell::RefMut::map(self.hosted.borrow_mut(), |h| &mut h.doc.model)
    }

    /// Reparse if the document was saved, keeping the settings.
    fn reload_if_changed(&self) {
        let now = self.hosted.borrow().doc.stamp();
        if now == *self.stamp.borrow() {
            return;
        }
        *self.stamp.borrow_mut() = now;
        match Document::open(&self.path) {
            Ok(mut doc) => {
                *self.stamp.borrow_mut() = doc.stamp();
                let mut hosted = self.hosted.borrow_mut();
                let old = &hosted.doc.model;
                for name in old.names() {
                    if doc.model.get(name).is_some() {
                        doc.model.set(name, old.get(name).expect("named by the model").clone());
                    }
                }
                // After the copy, since the table of presets is the new
                // document's.
                seed(&mut doc);
                match hosted.reload(doc) {
                    Ok(()) => eprintln!("{}: reloaded", self.path.display()),
                    Err(e) => eprintln!("{}: changed, and will not draw in this scheme\n{e}", self.path.display()),
                }
            }
            Err(e) => eprintln!("{}: changed, and will not parse\n{e}", self.path.display()),
        }
    }

    /// Answer a momentary switch the last intent pressed, if it did.
    fn react(&mut self) {
        let mut hosted = self.hosted.borrow_mut();
        let preset = num(&hosted.doc.model, "preset");
        if preset >= 0.0 {
            let m = presets(hosted.doc.materials()).swap_remove(preset as usize);
            let mut s = Settings::read(&hosted.doc.model);
            s.adopt(&m);
            s.write(&mut hosted.doc.model);
            hosted.doc.model.set("preset", Value::num(-1.0));
        }
        let act = match hosted.doc.model.get("act") {
            Some(Value::Str(s)) => s.as_str().to_string(),
            other => panic!("`act` is a string, not {other:?}"),
        };
        match act.as_str() {
            "" => {}
            "reset" => Settings::default().write(&mut hosted.doc.model),
            "print" => print!("{}", Settings::read(&hosted.doc.model).print()),
            other => panic!("`finish.fui` names a momentary switch `{other}` that nothing answers"),
        }
        hosted.doc.model.set("act", Value::Str(Str::from("")));
    }
}

/// Write what the host contributes and the sidebar never changes: the table
/// of fields, the presets and the series' samples.
fn seed(doc: &mut Document) {
    let params = PARAMS.iter().map(|p| {
        record(&[
            ("label", Value::Str(Str::from(p.label))),
            ("unit", Value::Str(Str::from(p.unit))),
            ("lo", Value::num(p.min)),
            ("hi", Value::num(p.max)),
            ("page", Value::num(p.page as f32)),
        ])
    });
    doc.model.set("params", list(params));
    let presets = presets(doc.materials()).into_iter().map(|m| {
        let name = m.name.as_str().to_string();
        record(&[
            ("label", Value::Str(Str::from(name.replace('_', " ").to_uppercase()))),
            ("name", Value::Str(Str::from(name))),
        ])
    });
    doc.model.set("presets", list(presets));
    // A rising, beating swell, so the columns are of every height.
    let wave = (0..48).map(|i| {
        let x = i as f32 / 47.0;
        Value::num((x * 19.0).sin() * (0.25 + 0.7 * x))
    });
    doc.model.set("wave", list(wave));
}

impl fairlightui_view::App for Editor {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        let id = edited(&hosted.doc);
        let s = Settings::read(&hosted.doc.model);
        let (page, stop) = (num(&hosted.doc.model, "page") as usize, num(&hosted.doc.model, "stop") as usize);
        let m = &mut hosted.doc.model;
        m.set("finish", Value::Finish(s.finish(id)));
        m.set("visible", list(s.visible(page, stop).into_iter().map(Value::Bool)));
        m.set("spelled", Value::Str(Str::from(s.spelled())));
        let said = s.complaints();
        let caption = if said.is_empty() { "a surface that could exist".to_string() } else { said.join("\n") };
        m.set("caption", Value::Str(Str::from(caption)));

        let mut scene = hosted.frame(t, metrics);
        scene.materials.set(id, s.material());
        for w in hosted.doc.take_warnings() {
            eprint!("{w}");
        }
        let error = hosted.error();
        if *self.reported.borrow() != error {
            if let Some(e) = &error {
                eprint!("{e}");
            }
            *self.reported.borrow_mut() = error;
        }
        scene
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action);
        self.react();
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: Option<Id>) {
        self.hosted.borrow().doc.pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: fairlightui_view::Scheme) {
        if let Err(e) = self.hosted.borrow_mut().doc.set_scheme(scheme) {
            eprintln!("{}: will not draw {scheme}\n{e}", self.path.display());
        }
    }

    fn title(&self) -> &str {
        "fairlightui - finish"
    }

    /// Nothing moves on its own, so a frame is wanted only for input, which
    /// the host draws regardless, and for a save of the document.
    fn next_frame(&self, _t: f32) -> fairlightui_view::NextFrame {
        fairlightui_view::NextFrame::After(std::time::Duration::from_millis(250))
    }

    fn wake(&self) -> bool {
        self.hosted.borrow().doc.stamp() != *self.stamp.borrow()
    }
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/finish/finish.fui"))
}

const USAGE: &str = "finish -- one finish on every kind of surface, and every field of it on a slider

  cargo run -p fairlightui-view --example finish

The rig sidebar is on unless --no-inspector says otherwise. PRINT FINISH
writes the finish as a `materials` and a `palette` entry. FINISH_PAGE (0
to 5) and FINISH_PRESET (a material's name) set the starting state.
";

fn main() {
    let mut args = fairlightui_view::Args::parse(USAGE);
    if let Some(path) = &args.scene {
        eprintln!("unexpected argument: {path}");
        std::process::exit(2);
    }
    // The light a finish is judged under is half of how it looks, so the
    // viewer's rig controls are on, as they are for the viewer itself.
    args.inspector.get_or_insert(true);
    fairlightui_view::run_with(args, Editor::from_env(path()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::display::Cmd;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_view::App as _;

    /// The page of presets, which has no sliders: where `finish.fui` puts the
    /// switches `presets` lists.
    const PRESETS_PAGE: usize = 5;

    fn frame(e: &Editor) -> fairlightui_io::Scene {
        e.scene(0.0, &mut FixedMetrics::default())
    }

    fn settings(e: &Editor) -> Settings {
        Settings::read(&e.hosted.borrow().doc.model)
    }

    /// A control's binding is read off the last frame, so each of these
    /// draws one first, as the host does.
    fn slide(e: &mut Editor, i: usize, to: f32) {
        frame(e);
        e.apply(Action::SetValue { id: Id::new(&format!("param[{i}]/hit")), normalized: to });
    }

    fn press(e: &mut Editor, id: &str) {
        frame(e);
        e.apply(Action::Activate { id: Id::new(&format!("{id}/hit")) });
    }

    /// Every finish the frame draws with, borders and strokes included.
    fn finishes(scene: &fairlightui_io::Scene) -> Vec<Finish> {
        let mut out = Vec::new();
        for c in scene.display.cmds.iter() {
            match c {
                Cmd::Rect { finish, border, .. } => {
                    out.push(*finish);
                    out.extend(border.as_ref().map(|b| b.finish));
                }
                Cmd::Text { finish, .. } | Cmd::Columns { finish, .. } => out.push(*finish),
                Cmd::Path { fill, stroke, .. } => {
                    out.extend(*fill);
                    out.extend(stroke.as_ref().map(|s| s.finish));
                }
                Cmd::PushClip(_) | Cmd::PopClip => {}
            }
        }
        out
    }

    #[test]
    fn the_document_loads_without_a_word() {
        let e = Editor::new(path());
        frame(&e);
        let h = e.hosted.borrow();
        assert_eq!(h.error(), None);
        assert!(h.doc.take_warnings().is_empty());
    }

    #[test]
    fn every_kind_of_surface_wears_the_edited_finish() {
        let e = Editor::new(path());
        let scene = frame(&e);
        let id = edited(&e.hosted.borrow().doc);
        let want = settings(&e).finish(id);
        let n = finishes(&scene).iter().filter(|f| **f == want).count();
        // The dome, twelve cells, and the border's band beside its plate.
        assert_eq!(n, 13, "{n} surfaces wear the finish");
    }

    #[test]
    fn a_slider_moves_the_material_in_the_frames_table() {
        // The table is the document's and cannot read the model, so this is
        // the host's half: the material drawn is the sliders', not the one
        // `finish.fui` declares.
        let mut e = Editor::new(path());
        press(&mut e, "page[1]");
        slide(&mut e, ROUGHNESS, 0.2);
        slide(&mut e, METALLIC, 1.0);
        let scene = frame(&e);
        let m = scene.materials.get(edited(&e.hosted.borrow().doc));
        assert!((m.roughness - 0.2).abs() < 1e-6);
        assert_eq!(m.metallic, 1.0);
        // And the document's own entry is untouched, which is what makes a
        // reload start from the sliders rather than from it.
        let declared = e.hosted.borrow().doc.materials().get(edited(&e.hosted.borrow().doc)).clone();
        assert_eq!(declared.roughness, 0.6);
    }

    #[test]
    fn a_preset_takes_the_material_and_leaves_the_colour() {
        let mut e = Editor::new(path());
        let table = e.hosted.borrow().doc.materials().clone();
        let names: Vec<String> = presets(&table).iter().map(|m| m.name.as_str().to_string()).collect();
        press(&mut e, &format!("page[{PRESETS_PAGE}]"));
        let before = settings(&e);
        for want in ["matte_plastic", "lens", "brushed", "turned", "lacquered", "coated_metal"] {
            let i = names.iter().position(|n| n == want).unwrap_or_else(|| panic!("no {want} in {names:?}"));
            press(&mut e, &format!("preset[{i}]"));
            let after = settings(&e);
            let got = after.material();
            let m = table.get(table.find(want).expect("in the table"));
            assert!((got.roughness - m.roughness).abs() < 1e-5, "{want}");
            assert_eq!(
                (got.metallic, got.specular, got.anisotropy, got.clearcoat),
                (m.metallic, m.specular, m.anisotropy, m.clearcoat),
                "{want}"
            );
            match (got.grain, m.grain) {
                (Grain::Radial, Grain::Radial) => {}
                (Grain::Linear(a), Grain::Linear(b)) => assert!((a - b).abs() < 1e-5, "{want}"),
                (a, b) => panic!("{want}: {a:?} is not {b:?}"),
            }
            assert_eq!(after.vals[..ANGLE + 1], before.vals[..ANGLE + 1], "{want} moved the albedo");
            assert_eq!(num(&e.hosted.borrow().doc.model, "preset"), -1.0, "the switch is momentary");
        }
    }

    #[test]
    fn every_material_in_the_table_but_the_edited_one_is_a_preset() {
        let e = Editor::new(path());
        let table = e.hosted.borrow().doc.materials().clone();
        let names: Vec<&str> = table.iter().map(|m| m.name.as_str()).collect();
        let offered = presets(&table);
        assert_eq!(offered.len(), names.len() - 1, "{names:?}");
        for prelude in ["default", "matte_plastic", "anodised_aluminium", "lens"] {
            assert!(offered.iter().any(|m| m.name.as_str() == prelude), "{prelude} is not offered");
        }
    }

    #[test]
    fn reset_puts_every_field_back() {
        let mut e = Editor::new(path());
        press(&mut e, "gradient");
        press(&mut e, "page[1]");
        slide(&mut e, ROUGHNESS, 0.0);
        press(&mut e, "radial");
        assert_ne!(settings(&e), Settings::default());
        press(&mut e, "reset");
        let s = settings(&e);
        for (i, p) in PARAMS.iter().enumerate() {
            assert!((s.vals[i] - p.start).abs() < 1e-4, "{} {} is {}", p.label, i, s.vals[i]);
        }
        assert!(!s.gradient && !s.radial);
        assert_eq!(s.pattern, Pattern::None);
    }

    #[test]
    fn a_solid_albedo_shows_one_colour_and_a_gradient_either_stop() {
        let s = Settings::default();
        let shown = |s: &Settings, stop| -> Vec<usize> {
            s.visible(0, stop).iter().enumerate().filter(|(_, v)| **v).map(|(i, _)| i).collect()
        };
        assert_eq!(shown(&s, 0), [0, 1, 2]);
        assert_eq!(shown(&s, 1), [0, 1, 2], "a solid colour has only the one stop");
        let g = Settings { gradient: true, ..Settings::default() };
        assert_eq!(shown(&g, 0), [0, 1, 2, ANGLE]);
        assert_eq!(shown(&g, 1), [3, 4, 5, ANGLE]);
        let r = Settings { radial: true, ..Settings::default() };
        assert!(!r.visible(1, 0)[GRAIN], "a radial grain has no direction");
        assert!(s.visible(1, 0)[GRAIN]);
        // A layer's roughness shows with the layer.
        assert!(!s.visible(2, 0)[COAT_ROUGHNESS] && !s.visible(2, 0)[SHEEN_ROUGHNESS]);
        let mut l = Settings::default();
        l.vals[CLEARCOAT] = 0.5;
        l.vals[SHEEN] = 0.5;
        assert!(l.visible(2, 0)[COAT_ROUGHNESS] && l.visible(2, 0)[SHEEN_ROUGHNESS]);
        // A texture's fields show with a texture, and the stretch with streaks.
        assert!(!s.visible(3, 0)[TEXTURE_SCALE]);
        let n = Settings { pattern: Pattern::Noise, ..Settings::default() };
        assert!(n.visible(3, 0)[TEXTURE_SCALE] && !n.visible(3, 0)[STRETCH]);
        let t = Settings { pattern: Pattern::Streaks, ..Settings::default() };
        assert!(t.visible(3, 0)[STRETCH]);
    }

    #[test]
    fn every_param_is_on_a_page_and_no_page_is_empty() {
        for page in 0..PAGES {
            let any = PARAMS.iter().any(|p| p.page == page);
            assert_eq!(any, page != PRESETS_PAGE, "page {page} has sliders, or has none and should");
        }
        for p in &PARAMS {
            assert!(p.page < PAGES);
            assert!((p.min..=p.max).contains(&p.start), "{} starts off its slider", p.label);
        }
    }

    #[test]
    fn hsv_lands_on_the_literals_it_should() {
        assert_eq!(hsv_hex(0.0, 0.0, 0.0), 0x000000);
        assert_eq!(hsv_hex(0.0, 0.0, 100.0), 0xffffff);
        assert_eq!(hsv_hex(0.0, 100.0, 100.0), 0xff0000);
        assert_eq!(hsv_hex(120.0, 100.0, 100.0), 0x00ff00);
        assert_eq!(hsv_hex(240.0, 100.0, 100.0), 0x0000ff);
        assert_eq!(hsv_hex(360.0, 100.0, 100.0), 0xff0000);
        assert_eq!(hsv_hex(60.0, 50.0, 50.0), 0x808040);
    }

    #[test]
    fn what_cannot_exist_is_said_and_what_can_is_not() {
        assert!(Settings::default().complaints().is_empty());

        // White paint is brighter than any paint is.
        let mut s = Settings::default();
        s.vals[FROM_H + 1] = 0.0;
        s.vals[FROM_H + 2] = 100.0;
        let said = s.complaints();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("#ffffff returns more light"), "{said:?}");
        assert!(crate::Stop::new(0.0, 0.0, 100.0).colour().r <= fairlightui_core::lighting::ALBEDO_CEILING);

        // A dark metal, and a half-metal.
        let mut s = Settings::default();
        s.vals[FROM_H + 2] = 30.0;
        s.vals[METALLIC] = 1.0;
        assert!(s.complaints()[0].contains("darker than any metal"), "{:?}", s.complaints());
        s.vals[METALLIC] = 0.5;
        assert!(s.complaints()[0].contains("metal or is not"), "{:?}", s.complaints());
    }

    /// Every finish a document can be given by printing the editor.
    fn printed(s: &Settings) -> (Material, Finish) {
        let src = format!(
            "{}\nscene {{ size = (10px, 10px)\n  stack {{ pin = 0px; finish = {PRINTED} }}\n}}\n",
            s.print()
        );
        let doc = Document::parse_strict("printed.fui", src.as_str())
            .unwrap_or_else(|e| panic!("{e}\n--- printed ---\n{src}"));
        let mut hosted = Hosted::new(doc);
        let scene = hosted.frame(0.0, &mut FixedMetrics::default());
        assert_eq!(hosted.error(), None, "{src}");
        let warned = hosted.doc.take_warnings();
        assert!(warned.is_empty(), "{warned:?}\n{src}");
        let id = hosted.doc.materials().find(EDITED).expect("the printed material");
        let f = *finishes(&scene).last().expect("the printed stack");
        assert_eq!(f.material, id);
        (scene.materials.get(id).clone(), f)
    }

    fn close(a: Color, b: Color) -> bool {
        [(a.r, b.r), (a.g, b.g), (a.b, b.b)].iter().all(|(x, y)| (x - y).abs() <= 1e-3 * x.abs().max(1.0))
    }

    #[test]
    fn what_print_writes_parses_back_as_the_finish_it_printed() {
        // The reason PRINT exists: what it writes can be pasted into a
        // document. Through the real parser and a real frame, so a spelling
        // the language does not take fails here rather than in an editor.
        let mut s = Settings::default();
        s.vals[ROUGHNESS] = 0.35;
        s.vals[METALLIC] = 1.0;
        // Both stops light enough for a metal.
        s.vals[FROM_H + 2] = 85.0;
        s.vals[TO_H + 2] = 75.0;
        s.vals[ANISOTROPY] = 0.7;
        s.vals[GRAIN] = 30.0;
        s.vals[STRENGTH] = 2.5;
        s.vals[CLEARCOAT] = 0.6;
        s.vals[COAT_ROUGHNESS] = 0.3;
        s.vals[SHEEN] = 0.4;
        s.vals[SHEEN_ROUGHNESS] = 0.7;
        s.vals[TEXTURE_SCALE] = 5.5;
        s.vals[RELIEF] = 0.3;
        s.vals[TONE] = 0.1;
        s.vals[GLOSS] = 0.05;
        s.vals[STRETCH] = 30.0;
        s.vals[DETAIL] = 0.6;
        s.vals[SEED] = 12.0;
        for (gradient, radial, pattern) in [
            (false, false, Pattern::None),
            (true, false, Pattern::Noise),
            (false, true, Pattern::Streaks),
            (true, true, Pattern::Dimples),
            (false, false, Pattern::Pebbles),
        ] {
            {
                let s = Settings { gradient, radial, pattern, ..s.clone() };
                let (m, f) = printed(&s);
                let want = s.material();
                assert!((m.roughness - want.roughness).abs() < 1e-3);
                assert!((m.clearcoat - want.clearcoat).abs() < 1e-3);
                assert!((m.clearcoat_roughness - want.clearcoat_roughness).abs() < 1e-3);
                assert!((m.sheen - want.sheen).abs() < 1e-3);
                assert!((m.sheen_roughness - want.sheen_roughness).abs() < 1e-3);
                assert_eq!((m.metallic, m.specular), (want.metallic, want.specular));
                assert!((m.anisotropy - want.anisotropy).abs() < 1e-3);
                match pattern {
                    // Untextured, the fields are not written and read back
                    // as their defaults.
                    Pattern::None => assert_eq!(m.texture.pattern, Pattern::None),
                    _ => {
                        let (a, b) = (m.texture, want.texture);
                        assert_eq!((a.pattern, a.seed), (b.pattern, b.seed));
                        for (x, y) in [(a.scale, b.scale), (a.relief, b.relief), (a.tone, b.tone), (a.gloss, b.gloss), (a.detail, b.detail)] {
                            assert!((x - y).abs() < 1e-3, "{a:?} {b:?}");
                        }
                        if pattern == Pattern::Streaks {
                            assert!((a.stretch - b.stretch).abs() < 1e-3);
                        }
                    }
                }
                match (m.grain, want.grain) {
                    (Grain::Radial, Grain::Radial) => {}
                    (Grain::Linear(a), Grain::Linear(b)) => assert!((a - b).abs() < 1e-3),
                    (a, b) => panic!("{a:?} is not {b:?}"),
                }
                let ours = s.finish(f.material);
                match (f.albedo, ours.albedo) {
                    (Brush::Solid(a), Brush::Solid(b)) => assert!(close(a, b), "{a:?} {b:?}"),
                    (Brush::Linear { angle_deg: a, from: fa, to: ta }, Brush::Linear { angle_deg: b, from: fb, to: tb }) => {
                        assert!((a - b).abs() < 1e-3);
                        assert!(close(fa, fb) && close(ta, tb));
                    }
                    (a, b) => panic!("{a:?} is not {b:?}"),
                }
                assert!(close(f.emission, ours.emission), "{:?} {:?}", f.emission, ours.emission);
            }
        }
    }

    #[test]
    fn a_finish_with_no_light_prints_none() {
        let s = Settings::default();
        assert!(!s.spelled().contains("emission"), "{}", s.spelled());
        let (_, f) = printed(&s);
        assert!(!f.emits());
    }
}
