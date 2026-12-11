//! The finish page: pick a surface in the scene, and change what it is made
//! of where it was written.
//!
//! A click on the canvas finds the topmost thing drawn there and holds it by
//! its node's [`Key`], which a reload keeps. The scene says where that
//! node's `finish` was written ([`Sources`](fairlightui_core::source::Sources)): the literal its albedo was,
//! through however many names, and its material's definition. A slider moved
//! on the page is turned into a [`SourceEdit`] of one of those literals,
//! which the app makes in the file and reloads, and the next scene shows.
//!
//! Until that scene arrives the page holds what it sent: the literals it
//! rewrote, moved by its own edits, and the values it asked for. A scene
//! built before the last edit says nothing new and is not read for the pick.
//!
//! The edits are drafts: the app draws them at once and writes them only
//! when the page's COMMIT asks it to. Its UNDO, REDO and REVERT are
//! revisions the app makes too, and the page reads what they did from the
//! scene after them; see [`Revision`].

use std::sync::Arc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::display::Cmd;
use fairlightui_core::finish::Finish;
use fairlightui_core::geom::Point;
use fairlightui_core::hit::drawn_at;
use fairlightui_core::material::Material;
use fairlightui_core::node::Key;
use fairlightui_core::paint_kind::Albedo;
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Drafted, MaterialSource, Revision, Site, SourceEdit};

/// A material field the page can move, as the `materials` block names it.
pub struct Field {
    pub name: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub lo: f32,
    pub hi: f32,
    /// Written as a whole number.
    pub whole: bool,
}

const fn field(name: &'static str, label: &'static str, unit: &'static str, lo: f32, hi: f32) -> Field {
    Field { name, label, unit, lo, hi, whole: false }
}

/// Every numeric material field, with the ranges the finish editor gives
/// them.
pub const FIELDS: [Field; 15] = [
    field("roughness", "ROUGHNESS", "", 0.0, 1.0),
    field("metallic", "METALLIC", "", 0.0, 1.0),
    field("specular", "SPECULAR", "", 0.0, 1.0),
    field("anisotropy", "ANISOTROPY", "", 0.0, 1.0),
    field("clearcoat", "CLEARCOAT", "", 0.0, 1.0),
    field("clearcoat_roughness", "COAT ROUGHNESS", "", 0.0, 1.0),
    field("sheen", "SHEEN", "", 0.0, 1.0),
    field("sheen_roughness", "SHEEN ROUGHNESS", "", 0.0, 1.0),
    field("texture_scale", "TEXTURE SCALE", "px", 1.0, 24.0),
    field("texture_relief", "TEXTURE RELIEF", "px", 0.0, 2.0),
    field("texture_tone", "TEXTURE TONE", "", 0.0, 0.5),
    field("texture_gloss", "TEXTURE GLOSS", "", 0.0, 0.5),
    field("texture_stretch", "TEXTURE STRETCH", "x", 1.0, 64.0),
    field("texture_detail", "TEXTURE DETAIL", "", 0.0, 1.0),
    Field { name: "texture_seed", label: "TEXTURE SEED", unit: "", lo: 0.0, hi: 64.0, whole: true },
];

/// The albedo's three sliders: CIE L*, C* and h, D65.
pub const LCH: [(&str, &str, f32); 3] = [("L*", "", 100.0), ("C*", "", 150.0), ("HUE", "deg", 360.0)];

/// What the page shows, all of it, so two equal ones draw the same.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct View {
    /// What was picked and where it is written, or what to do.
    pub title: String,
    pub picked: bool,
    /// The albedo as drawn, to show as a light.
    pub colour: Color,
    pub hex: String,
    /// Where the albedo is written, or why it cannot be changed.
    pub albedo: String,
    /// The albedo's L*, C* and h.
    pub lch: String,
    /// Its eight-bit sRGB and its linear value.
    pub readout: String,
    pub emission: String,
    pub material: String,
    /// How many edits are drafted and not yet written.
    pub drafted: String,
    /// The albedo's sliders, if it has a literal, then the material's.
    pub sliders: Vec<Slider>,
}

/// One of the finish page's sliders.
#[derive(Clone, PartialEq, Debug)]
pub struct Slider {
    pub label: String,
    pub unit: &'static str,
    pub lo: f32,
    pub hi: f32,
    /// Whether it is one of the albedo's, rather than a material field.
    pub albedo: bool,
    /// Where it is, 0 to 1.
    pub at: f32,
}

#[derive(Clone, Debug)]
struct Pick {
    element: Arc<str>,
    at: Site,
    /// As drawn by the scene, then as the page last asked for.
    finish: Finish,
    albedo: Option<Site>,
    emission: Option<Site>,
    material: Option<(MaterialSource, Material)>,
}

impl Pick {
    /// Every literal held, moved by `edit`.
    fn after(&mut self, edit: &SourceEdit) {
        self.at = self.at.after(edit);
        for s in [&mut self.albedo, &mut self.emission].into_iter().flatten() {
            *s = s.after(edit);
        }
        if let Some((m, _)) = &mut self.material {
            m.at = m.at.after(edit);
            for (_, _, s) in &mut m.fields {
                *s = s.after(edit);
            }
        }
    }

    /// The material fields the page can move, each with its index in the
    /// source's fields and its place in [`FIELDS`].
    fn fields(&self) -> Vec<(usize, &'static Field)> {
        let Some((m, _)) = &self.material else { return Vec::new() };
        m.fields
            .iter()
            .enumerate()
            .filter_map(|(i, (name, ..))| FIELDS.iter().find(|f| f.name == &**name).map(|f| (i, f)))
            .collect()
    }
}

#[derive(Default)]
pub struct Picker {
    key: Option<Key>,
    pick: Option<Pick>,
    /// Where the albedo sliders are, which the colour is made from, kept so
    /// a grey keeps the hue it had.
    lch: [f32; 3],
    /// How many revisions have been sent.
    sent: u64,
    /// Where the app's drafts stood, as of the last scene built after
    /// everything sent.
    drafted: Drafted,
}

impl Picker {
    /// Pick the topmost thing drawn at `p`, in the scene's own units.
    pub fn pick(&mut self, scene: &Scene, p: Point) {
        self.choose(scene, drawn_at(&scene.display, p).and_then(Cmd::key));
    }

    /// Pick the node keyed `key` in `scene`, or nothing.
    pub fn choose(&mut self, scene: &Scene, key: Option<Key>) {
        self.key = key;
        self.pick = None;
        self.observe(scene);
    }

    /// A revision other than an edit was sent: what is picked is read
    /// again from the scene built after it.
    pub fn revised(&mut self, revision: &Revision) {
        assert!(!matches!(revision, Revision::Edit(_)), "edits are made by `set`");
        self.sent += 1;
    }

    /// Read what the newest scene says of the pick, unless it was built
    /// before the last revision sent.
    pub fn observe(&mut self, scene: &Scene) {
        let Some(sources) = scene.sources.as_deref() else { return };
        if sources.edits != self.sent {
            return;
        }
        self.drafted = sources.drafted;
        let Some(key) = self.key else { return };
        let drawn = scene.display.cmds.iter().find(|c| c.key() == Some(key));
        let Some(finish) = drawn.and_then(|c| c.finishes().next()) else {
            self.pick = None;
            return;
        };
        let Some(made) = sources.get(key) else {
            self.pick = None;
            return;
        };
        let material = sources.material(finish.material).map(|m| (m.clone(), scene.materials.get(finish.material).clone()));
        let pick = Pick {
            element: made.element.clone(),
            at: made.at.clone(),
            finish,
            albedo: made.albedo.clone(),
            emission: made.emission.clone(),
            material,
        };
        // A literal the sliders did not write -- a new pick, or an edit in
        // an editor -- is where they start from.
        if let Some(site) = &pick.albedo
            && parse_hex(&site.text) != Some(lch_hex(self.lch))
            && let Some(v) = parse_hex(&site.text)
        {
            self.lch = lch_of(Color::hex(v));
        }
        self.pick = Some(pick);
    }

    /// Slider `i` of [`View::sliders`] moved to `normalized`: the edit it
    /// makes, if it changes what is written, for the app to draft.
    pub fn set(&mut self, i: usize, normalized: f32) -> Option<SourceEdit> {
        let pick = self.pick.as_mut()?;
        let n = normalized.clamp(0.0, 1.0);
        let edit = if let Some(site) = pick.albedo.as_ref()
            && i < LCH.len()
        {
            self.lch[i] = n * LCH[i].2;
            let hex = lch_hex(self.lch);
            let text = format!("#{hex:06x}");
            let text = if site.text.chars().any(|c| c.is_ascii_uppercase()) { text.to_uppercase() } else { text };
            if text == *site.text {
                return None;
            }
            pick.finish.albedo = Brush::Solid(Color::hex(hex));
            site.edit(text)
        } else {
            let i = i - if pick.albedo.is_some() { LCH.len() } else { 0 };
            let (at, f) = *pick.fields().get(i)?;
            let (m, _) = pick.material.as_mut().expect("it has fields");
            let v = f.lo + n * (f.hi - f.lo);
            let v = if f.whole { v.round() } else { (v * 1000.0).round() / 1000.0 };
            let site = &m.fields[at].2;
            // The unit is kept as written: `4px` stays in pixels.
            let unit: String = site.text.chars().rev().take_while(|c| c.is_ascii_alphabetic() || *c == '%').collect();
            let text = format!("{}{}", number(v), unit.chars().rev().collect::<String>());
            if text == *site.text {
                return None;
            }
            let edit = site.edit(text);
            m.fields[at].1 = v;
            edit
        };
        pick.after(&edit);
        self.sent += 1;
        Some(edit)
    }

    /// What the page shows.
    pub fn view(&self) -> View {
        let drafted = match self.drafted.uncommitted {
            0 => "nothing uncommitted".into(),
            1 => "1 uncommitted step".into(),
            n => format!("{n} uncommitted steps"),
        };
        let Some(p) = &self.pick else {
            let title = match self.key {
                Some(_) => "nothing there was given a finish; pick another".into(),
                None => "click a surface in the scene to pick it".into(),
            };
            return View { title, drafted, ..View::default() };
        };
        let mut sliders = Vec::new();
        let colour = p.finish.solid();
        let [r, g, b, _] = colour.to_srgb8();
        let lab = lab(colour);
        let albedo = match (&p.albedo, p.finish.albedo) {
            (Some(s), _) => {
                for (i, (label, unit, hi)) in LCH.iter().enumerate() {
                    sliders.push(Slider {
                        label: label.to_string(),
                        unit,
                        lo: 0.0,
                        hi: *hi,
                        albedo: true,
                        at: self.lch[i] / hi,
                    });
                }
                format!("ALBEDO {}  {}", s.text, s.place())
            }
            (None, Brush::Linear { .. }) => "ALBEDO a gradient, which is not edited here".into(),
            (None, Brush::Solid(_)) => "ALBEDO not a literal: made by arithmetic, or by the host".into(),
        };
        let c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
        let h = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
        // A grey's hue is noise in the last place.
        let lch = match c < 0.5 {
            true => format!("L* {:.1}  C* {c:.1}", lab[0]),
            false => format!("L* {:.1}  C* {c:.1}  h {h:.0}", lab[0]),
        };
        let readout = format!("{r} {g} {b}   LINEAR {:.3} {:.3} {:.3}", colour.r, colour.g, colour.b);
        let emission = match (&p.emission, p.finish.emission == Color::BLACK) {
            (Some(s), _) => format!("EMISSION {}  {}", s.text, s.place()),
            (None, true) => "EMISSION none".into(),
            (None, false) => {
                let e = p.finish.emission;
                format!("EMISSION {:.3} {:.3} {:.3}, not a literal", e.r, e.g, e.b)
            }
        };
        let material = match &p.material {
            Some((m, _)) => format!("MATERIAL {}  {}", m.name, m.at.place()),
            None => "MATERIAL the prelude's default".into(),
        };
        for (at, f) in p.fields() {
            let v = p.material.as_ref().expect("it has fields").0.fields[at].1;
            sliders.push(Slider {
                label: f.label.to_string(),
                unit: f.unit,
                lo: f.lo,
                hi: f.hi,
                albedo: false,
                at: ((v - f.lo) / (f.hi - f.lo)).clamp(0.0, 1.0),
            });
        }
        View {
            title: format!("{}  {}", p.element.to_uppercase(), p.at.place()),
            picked: true,
            colour,
            hex: format!("#{r:02x}{g:02x}{b:02x}"),
            albedo,
            lch,
            readout,
            emission,
            material,
            drafted,
            sliders,
        }
    }
}

/// A number as a document would write it: no trailing zeros, no `.0`.
fn number(v: f32) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

fn parse_hex(text: &str) -> Option<u32> {
    u32::from_str_radix(text.strip_prefix('#')?, 16).ok()
}

// -- colour ----------------------------------------------------------------

const WHITE: [f32; 3] = [0.950_47, 1.0, 1.088_83];

/// CIE L*a*b* of a linear sRGB colour, D65.
fn lab(c: Color) -> [f32; 3] {
    let x = 0.412_456_4 * c.r + 0.357_576_1 * c.g + 0.180_437_5 * c.b;
    let y = 0.212_672_9 * c.r + 0.715_152_2 * c.g + 0.072_175 * c.b;
    let z = 0.019_333_9 * c.r + 0.119_192 * c.g + 0.950_304_1 * c.b;
    let f = |t: f32| if t > 216.0 / 24389.0 { t.cbrt() } else { (24389.0 / 27.0 * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x / WHITE[0]), f(y / WHITE[1]), f(z / WHITE[2]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// Linear sRGB of a CIE L*a*b* colour, unclamped.
fn from_lab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let fy = (l + 16.0) / 116.0;
    let (fx, fz) = (fy + a / 500.0, fy - b / 200.0);
    let inv = |t: f32| if t.powi(3) > 216.0 / 24389.0 { t.powi(3) } else { (116.0 * t - 16.0) * 27.0 / 24389.0 };
    let (x, y, z) = (inv(fx) * WHITE[0], inv(fy) * WHITE[1], inv(fz) * WHITE[2]);
    [
        3.240_454_2 * x - 1.537_138_5 * y - 0.498_531_4 * z,
        -0.969_266 * x + 1.876_010_8 * y + 0.041_556 * z,
        0.055_643_4 * x - 0.204_025_9 * y + 1.057_225_2 * z,
    ]
}

/// L*, C* and h of a colour.
fn lch_of(c: Color) -> [f32; 3] {
    let [l, a, b] = lab(c);
    [l, (a * a + b * b).sqrt(), b.atan2(a).to_degrees().rem_euclid(360.0)]
}

/// The literal nearest L*, C* and h that is reflectance: the chroma given
/// up first, so the lightness and hue asked for are kept as far as there is
/// a colour with them.
fn lch_hex([l, c, h]: [f32; 3]) -> u32 {
    let rgb = |c: f32| {
        let (a, b) = (c * h.to_radians().cos(), c * h.to_radians().sin());
        from_lab([l, a, b])
    };
    let fits = |v: [f32; 3]| v.iter().all(|x| (-1e-4..=1.0 + 1e-4).contains(x));
    let mut v = rgb(c);
    if !fits(v) {
        let (mut lo, mut hi) = (0.0, c);
        for _ in 0..24 {
            let mid = (lo + hi) / 2.0;
            if fits(rgb(mid)) { lo = mid } else { hi = mid }
        }
        v = rgb(lo);
    }
    let colour = Color::linear(v[0].clamp(0.0, 1.0), v[1].clamp(0.0, 1.0), v[2].clamp(0.0, 1.0), 1.0);
    let [r, g, b, _] = colour.to_srgb8();
    let hex = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
    match Albedo::coerced(Color::hex(hex)).1 {
        Some(out) => out.nearest,
        None => hex,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_survives_the_trip_through_lch() {
        for hex in [0x1d1d1d, 0x7f7f7f, 0xf33535, 0x357bf3, 0x35c944, 0x000000, 0xf3f3f3] {
            assert_eq!(lch_hex(lch_of(Color::hex(hex))), hex, "#{hex:06x}");
        }
    }

    #[test]
    fn a_grey_has_no_chroma_and_white_is_the_ceiling() {
        let [l, c, _] = lch_of(Color::hex(0x7f7f7f));
        assert!((l - 53.2).abs() < 0.2, "{l}");
        assert!(c < 0.01, "{c}");
        // Past what reflectance allows, the nearest that is.
        assert_eq!(lch_hex([100.0, 0.0, 0.0]), 0xf3f3f3);
    }

    #[test]
    fn too_much_chroma_gives_up_chroma_and_keeps_the_lightness() {
        let hex = lch_hex([50.0, 150.0, 30.0]);
        let [l, c, _] = lch_of(Color::hex(hex));
        assert!((l - 50.0).abs() < 1.0, "{l}");
        assert!(c < 150.0 && c > 40.0, "{c}");
    }

    #[test]
    fn a_number_is_written_as_a_document_would() {
        assert_eq!(number(0.5), "0.5");
        assert_eq!(number(1.0), "1");
        assert_eq!(number(0.0), "0");
        assert_eq!(number(0.1234), "0.123");
    }
}
