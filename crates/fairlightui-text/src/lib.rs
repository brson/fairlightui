//! Fonts, layout and glyph outlines for fairlightui.
//!
//! # Why outlines rather than an atlas
//!
//! Glyphs are rasterized on the GPU straight from their Bézier outlines, by
//! the Slug algorithm (Lengyel, JCGT 6(2) 2017; see
//! `botdocs/fairlightui-design.md` Appendix A). No texture atlas, no signed
//! distance field, no per-size cache.
//!
//! Two reasons, both specific to this project. Our UIs scale continuously, so
//! font sizes are arbitrary and fractional and never repeat — an atlas either
//! blurs or thrashes. And the fragment shader computes analytic coverage,
//! which means the material pass gets exact per-glyph coverage and text can be
//! engraved or embossed rather than sitting flat on the surface.
//!
//! # Layout
//!
//! Text is shaped by HarfRust, the Rust port of HarfBuzz: kerning,
//! ligatures, marks placed on their bases, contextual forms, and emoji
//! sequences, all from the fonts' own tables. HarfRust rather than parley,
//! which the design once called for, because parley pins an older skrifa and
//! brings system font discovery, and the faces here are bundled on purpose;
//! HarfRust reads fonts with the same read-fonts this crate already does.
//!
//! Text that wraps is broken into lines in [`wrap`], at the places Unicode's
//! line breaking algorithm allows. What is still missing is bidirectional
//! reordering: a run is shaped in its own direction, so right-to-left text on
//! its own is correct, but mixed with left-to-right text its runs stay in the
//! order they were typed. None of the bundled faces has a right-to-left
//! script, so this waits for one that does.
//!
//! # Emoji
//!
//! A character the requested face lacks is looked up in the bundled emoji
//! face instead, so a label can hold emoji with no markup. Flags, skin tones
//! and zero-width-joined families are the emoji face's own ligatures, formed
//! by shaping like any other. Each emoji is drawn as a stack of coloured glyph
//! layers, read in [`emoji`].

pub mod atlas;
pub mod bundled;
pub mod emoji;
pub mod outline;
pub mod wrap;
pub mod system;

use std::sync::Arc;

use fairlightui_core::geom::Size;
use fairlightui_core::text::{Available, Face, TextMeasure, TextSpec};
use skrifa::MetadataProvider;
use skrifa::prelude::*;
use skrifa::instance::Size as SkSize;

pub use atlas::{Placement, TextAtlas};
pub use outline::{GlyphOutlines, Quad};
pub use wrap::{Line, ShapedText};

/// A loaded font.
///
/// Owns its bytes so that `skrifa`'s zero-copy views stay valid, and is cheap
/// to clone because everything behind it is shared.
#[derive(Clone)]
pub struct Font {
    data: Arc<Vec<u8>>,
    /// The same bytes, as HarfRust's font at its default location. Every
    /// [`Instance`] is built from this one.
    shaping: harfrust::Font,
    /// The weight axis's minimum and maximum, or `None` for a font that has
    /// one weight.
    weight_axis: Option<(f32, f32)>,
    /// The weight a static font is, from its OS/2 table.
    own_weight: u16,
    /// One per weight drawn so far. Behind the `Arc` so every clone of the
    /// font shares them: a UI uses two or three weights, and each instance
    /// keeps the shape plans compiled for it.
    instances: Arc<std::sync::Mutex<Vec<Arc<Instance>>>>,
    units_per_em: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
}

impl Font {
    pub fn from_bytes(data: Vec<u8>) -> Option<Font> {
        let data = Arc::new(data);
        let f = FontRef::new(&data).ok()?;
        let m = f.metrics(SkSize::unscaled(), LocationRef::default());
        let upem = m.units_per_em as f32;
        let bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = data.clone();
        let shaping = harfrust::Font::new(bytes, 0)?;
        let weight_axis = f
            .axes()
            .iter()
            .find(|a| a.tag() == skrifa::Tag::new(b"wght"))
            .map(|a| (a.min_value(), a.max_value()));
        let own_weight = f.attributes().weight.value().round() as u16;
        Some(Font {
            shaping,
            weight_axis,
            own_weight,
            instances: Arc::default(),
            units_per_em: upem,
            ascent: m.ascent,
            descent: m.descent,
            line_gap: m.leading,
            data: data.clone(),
        })
    }

    pub fn load(path: impl AsRef<std::path::Path>) -> Option<Font> {
        Font::from_bytes(std::fs::read(path).ok()?)
    }

    /// The first font found among a list of candidate paths.
    ///
    /// A stand-in for fontconfig, which is a dependency this crate does not
    /// want yet. Callers that care should load a specific file.
    pub fn find_any(paths: &[&str]) -> Option<Font> {
        paths.iter().find_map(Font::load)
    }

    fn font_ref(&self) -> FontRef<'_> {
        FontRef::new(&self.data).expect("validated on construction")
    }

    pub fn units_per_em(&self) -> f32 {
        self.units_per_em
    }

    /// Distance from the baseline to the top of the tallest glyph, in ems.
    pub fn ascent_em(&self) -> f32 {
        self.ascent / self.units_per_em
    }

    /// Negative: the baseline to the bottom of the deepest descender, in ems.
    pub fn descent_em(&self) -> f32 {
        self.descent / self.units_per_em
    }

    /// Default line spacing, in ems.
    pub fn line_height_em(&self) -> f32 {
        (self.ascent - self.descent + self.line_gap) / self.units_per_em
    }

    pub fn glyph_for(&self, ch: char) -> Option<GlyphId> {
        self.font_ref().charmap().map(ch)
    }

    /// Every character the font maps, with its glyph, in code point order.
    pub fn mappings(&self) -> Vec<(char, GlyphId)> {
        self.font_ref()
            .charmap()
            .mappings()
            .filter_map(|(cp, g)| char::from_u32(cp).map(|c| (c, g)))
            .collect()
    }

    /// Horizontal advance in ems.
    pub fn advance_em(&self, glyph: GlyphId) -> f32 {
        let f = self.font_ref();
        f.glyph_metrics(SkSize::unscaled(), LocationRef::default())
            .advance_width(glyph)
            .unwrap_or(0.0)
            / self.units_per_em
    }
}

type PlanKey = (harfrust::Direction, Option<harfrust::Script>, Option<harfrust::Language>);

/// A font at one weight.
///
/// Holds what drawing and shaping need at that point on the weight axis: the
/// normalized coordinates outlines are drawn at, the HarfRust font that
/// shapes with the same coordinates, and the plans compiled for it.
pub struct Instance {
    /// The weight this draws, after clamping to the font's axis.
    pub weight: u16,
    coords: Vec<skrifa::instance::NormalizedCoord>,
    shaping: harfrust::Font,
    /// Compiled shape plans, by the segment properties they were made for.
    ///
    /// Compiling a plan resolves the font's features into lookups, which is
    /// too much to do per run; a UI's text is nearly all one script, so this
    /// holds a plan or two.
    plans: std::sync::Mutex<Vec<(PlanKey, Arc<harfrust::ShapePlan>)>>,
}

impl Instance {
    /// Where on the font's axes this instance is, for drawing outlines.
    pub fn location(&self) -> LocationRef<'_> {
        LocationRef::new(&self.coords)
    }

    /// The shape plan for a buffer with these properties, compiled once.
    fn plan(&self, buf: &harfrust::Buffer) -> Arc<harfrust::ShapePlan> {
        let key: PlanKey = (buf.direction(), buf.script(), buf.language().cloned());
        let mut plans = self.plans.lock().expect("no plan is compiled while panicking");
        if let Some((_, plan)) = plans.iter().find(|(k, _)| *k == key) {
            return plan.clone();
        }
        let plan = Arc::new(harfrust::ShapePlan::new(&self.shaping, key.0, key.1, key.2.as_ref(), &[]));
        plans.push((key, plan.clone()));
        plan
    }
}

impl Font {
    /// The weight `requested` is drawn at: clamped to the weight axis, or
    /// the font's own weight if it has no axis.
    pub fn weight_for(&self, requested: u16) -> u16 {
        match self.weight_axis {
            Some((min, max)) => (requested as f32).clamp(min, max).round() as u16,
            None => self.own_weight,
        }
    }

    /// Whether the font has a weight axis.
    pub fn is_variable_weight(&self) -> bool {
        self.weight_axis.is_some()
    }

    /// This font at `requested` weight, made on first use and then shared.
    pub fn instance(&self, requested: u16) -> Arc<Instance> {
        let weight = self.weight_for(requested);
        let mut all = self.instances.lock().expect("no instance is made while panicking");
        if let Some(i) = all.iter().find(|i| i.weight == weight) {
            return i.clone();
        }
        let coords: Vec<_> = match self.weight_axis {
            Some(_) => {
                let loc = self.font_ref().axes().location([("wght", weight as f32)]);
                loc.coords().to_vec()
            }
            None => Vec::new(),
        };
        let shaping = self.shaping.instance_builder().normalized_coords(coords.iter().copied()).build();
        let instance =
            Arc::new(Instance { weight, coords, shaping, plans: std::sync::Mutex::new(Vec::new()) });
        all.push(instance.clone());
        instance
    }
}

/// One glyph placed on a line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlacedGlyph {
    pub glyph: GlyphId,
    /// The face `glyph` indexes into, which is the run's own face unless the
    /// character fell back to another.
    pub face: Face,
    /// The byte offset in the text of the first character this glyph draws.
    /// Glyphs from one character, or from several joined into one, share it.
    pub cluster: u32,
    /// Where the pen was before this glyph, tracking included, in logical
    /// pixels from the run's origin. `x` is this plus the glyph's own offset;
    /// a span of text is as wide as the pen moved across it.
    pub pen: f32,
    /// Where this glyph's origin is drawn, in logical pixels, relative to the
    /// run's origin. The baseline is at y = 0.
    pub x: f32,
    pub y: f32,
}

/// A laid-out line of text.
#[derive(Clone, Debug, Default)]
pub struct ShapedRun {
    pub glyphs: Vec<PlacedGlyph>,
    /// Total advance, in logical pixels.
    pub width: f32,
    /// Distance from the run's top edge down to the baseline.
    pub baseline: f32,
    pub height: f32,
    pub font_size: f32,
    /// The face that was asked for, whose line metrics the run uses. Each
    /// glyph says which face it was actually found in.
    pub face: Face,
    /// The weight that was asked for. Each face draws it as near as it can:
    /// see [`Font::weight_for`].
    pub weight: u16,
}

/// Remembers measured sizes so layout does not reshape the same string.
///
/// Layout asks for the same measurement far more often than it asks for
/// distinct ones. Measured on a grid of 512 sliders: **3072 measure calls,
/// 101 distinct `(text, size)` pairs.** taffy measures each node about twice
/// while resolving flex, and labels like "ATK" and units like "ms" repeat
/// across every row.
///
/// Keys are hashed rather than stored as owned strings so a lookup allocates
/// nothing, and the full key is kept alongside and **verified on hit** -- a
/// hash collision therefore costs a miss, never a wrong size.
#[derive(Default)]
struct MeasureCache {
    map: std::collections::HashMap<u64, Entry>,
}

struct Entry {
    text: Box<str>,
    key: Key,
    result: Size,
}

/// Everything besides the text that changes a measurement.
#[derive(Clone, Copy, PartialEq)]
struct Key {
    face: Face,
    weight: u16,
    size: u32,
    spacing: u32,
    wrap: bool,
    max_lines: Option<u16>,
    width: u32,
}

/// Cleared wholesale past this many entries.
///
/// Animated numeric readouts produce endlessly new strings -- "25ms", "26ms" --
/// so an unbounded cache would grow forever. Nearly all the win is *within* a
/// frame, so discarding across frames costs almost nothing, and clearing is
/// simpler than an eviction policy.
const CACHE_CAP: usize = 512;

impl MeasureCache {
    fn key(spec: &TextSpec, available: Available) -> (u64, Key) {
        // FNV-1a, as used for `Id`, over the text and the metrics that change
        // the answer.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |bytes: &[u8]| {
            for b in bytes {
                h ^= *b as u64;
                h = h.wrapping_mul(0x1000_0000_01b3);
            }
        };
        let key = Key {
            face: spec.font.face,
            weight: spec.font.weight,
            size: spec.font.size.to_bits(),
            spacing: spec.font.letter_spacing.to_bits(),
            wrap: spec.wrap,
            max_lines: spec.max_lines,
            // Wrapped text measures differently at every width, so the width
            // is part of the key. The two content sizes take two values no
            // finite width's bits can have: they are NaNs.
            width: match available {
                Available::Definite(w) => w.to_bits(),
                Available::MinContent => u32::MAX,
                Available::MaxContent => u32::MAX - 1,
            },
        };
        eat(spec.text.as_str().as_bytes());
        eat(&[key.face as u8]);
        eat(&key.weight.to_le_bytes());
        eat(&key.size.to_le_bytes());
        eat(&key.spacing.to_le_bytes());
        eat(&[key.wrap as u8]);
        eat(&key.max_lines.map_or(0, |m| m as u32 + 1).to_le_bytes());
        eat(&key.width.to_le_bytes());
        (h, key)
    }

    fn get(&self, spec: &TextSpec, available: Available) -> Option<Size> {
        let (h, key) = Self::key(spec, available);
        let e = self.map.get(&h)?;
        (e.key == key && &*e.text == spec.text.as_str()).then_some(e.result)
    }

    fn put(&mut self, spec: &TextSpec, available: Available, result: Size) {
        let (h, key) = Self::key(spec, available);
        if self.map.len() >= CACHE_CAP {
            self.map.clear();
        }
        self.map.insert(h, Entry { text: spec.text.as_str().into(), key, result });
    }
}

/// Turns a [`TextSpec`] into positioned glyphs.
///
/// Two steps. Each character is given a face -- the requested one, or the
/// emoji face for what it lacks -- and each run of characters in one face is
/// then shaped by HarfRust with that face's own tables: kerning, ligatures,
/// mark positioning, contextual forms, and the emoji face's sequences.
pub struct Shaper {
    pub sans: Font,
    pub mono: Font,
    /// Always the bundled face: its layers are read once for the process,
    /// and a second emoji font would need its own.
    pub emoji: Font,
    pub emoji_tables: &'static emoji::EmojiTables,
    cache: MeasureCache,
    /// See [`TextMeasure::identity`]: one per shaper made, with the top bit
    /// set. The faces are not replaced once it is made, as the cache of what
    /// it has measured already assumes.
    identity: u64,
}

/// Selectors and joiners that continue an emoji sequence. After an emoji they
/// stay in the emoji face, or the ligature they belong to cannot form.
fn continues_emoji(ch: char) -> bool {
    matches!(ch,
        '\u{200D}'                     // zero-width joiner
        | '\u{FE0F}'                   // emoji presentation selector
        | '\u{20E3}'                   // combining keycap
        | '\u{1F3FB}'..='\u{1F3FF}'    // skin tones
        | '\u{E0020}'..='\u{E007F}')   // tags, for subdivision flags
}

/// A stretch of the text set in one face, as a byte range.
#[derive(Clone, PartialEq, Debug)]
struct FaceRun {
    face: Face,
    range: std::ops::Range<usize>,
}

impl Shaper {
    /// A shaper over two text faces, with the bundled emoji face behind both.
    pub fn new(sans: Font, mono: Font) -> Self {
        Shaper {
            sans,
            mono,
            emoji: bundled::emoji(),
            emoji_tables: bundled::emoji_tables(),
            cache: MeasureCache::default(),
            identity: {
                static MADE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                1 << 63 | MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            },
        }
    }

    /// The font that sets `face`.
    pub fn font(&self, face: Face) -> &Font {
        match face {
            Face::Sans => &self.sans,
            Face::Mono => &self.mono,
            Face::Emoji => &self.emoji,
        }
    }

    /// The text face behind `face`: itself, or sans for [`Face::Emoji`].
    fn text_face(face: Face) -> Face {
        match face {
            Face::Mono => Face::Mono,
            Face::Sans | Face::Emoji => Face::Sans,
        }
    }

    /// Split `text` into runs by the face that draws each character.
    ///
    /// The requested face first and the emoji face second, except where the
    /// text asks for the emoji form: a character followed by U+FE0F, anything
    /// continuing an emoji sequence, and everything in [`Face::Emoji`]. A
    /// character neither face has stays in the text face, where shaping
    /// finds no glyph for it and [`Shaper::shape`] drops it.
    fn itemize(&self, primary: Face, text: &str) -> Vec<FaceRun> {
        let text_face = Self::text_face(primary);
        let text_ref = self.font(text_face).font_ref();
        let emoji_ref = self.emoji.font_ref();
        let (text_map, emoji_map) = (text_ref.charmap(), emoji_ref.charmap());

        let mut runs: Vec<FaceRun> = Vec::new();
        let mut prev: Option<(Face, char)> = None;
        let mut chars = text.char_indices().peekable();
        while let Some((i, ch)) = chars.next() {
            let after_emoji = prev.is_some_and(|(f, p)| {
                f == Face::Emoji && (continues_emoji(ch) || p == '\u{200D}')
            });
            let next = chars.peek().map(|&(_, c)| c);
            let wants_emoji = primary == Face::Emoji || after_emoji || next == Some('\u{FE0F}');
            let order = if wants_emoji { [Face::Emoji, text_face] } else { [text_face, Face::Emoji] };
            let face = order
                .into_iter()
                .find(|&f| {
                    let map = if f == Face::Emoji { &emoji_map } else { &text_map };
                    map.map(ch).is_some()
                })
                .unwrap_or(text_face);
            let end = i + ch.len_utf8();
            match runs.last_mut() {
                Some(r) if r.face == face => r.range.end = end,
                _ => runs.push(FaceRun { face, range: i..end }),
            }
            prev = Some((face, ch));
        }
        runs
    }

    /// Shape one run with HarfRust, in font units.
    ///
    /// The text either side is passed as context, so a contextual form at a
    /// face boundary is chosen as it would be without the boundary.
    fn shape_run(&self, text: &str, run: &FaceRun, weight: u16) -> harfrust::Buffer {
        let source = self.font(run.face).instance(weight);
        let font = harfrust::ShaperFont::new(&source.shaping);
        let mut buf = harfrust::Buffer::new();
        buf.push_str(&text[run.range.clone()]);
        buf.set_pre_context(&text[..run.range.start]);
        buf.set_post_context(&text[run.range.end..]);
        buf.guess_segment_properties();
        // Joiners and selectors have done their work once the sequence they
        // were part of is formed. Left in, they would be zero-width spaces.
        let mut flags = harfrust::BufferFlags::REMOVE_DEFAULT_IGNORABLES;
        if run.range.start == 0 {
            flags |= harfrust::BufferFlags::BEGINNING_OF_TEXT;
        }
        if run.range.end == text.len() {
            flags |= harfrust::BufferFlags::END_OF_TEXT;
        }
        buf.set_flags(flags);
        let plan = source.plan(&buf);
        harfrust::shape(&font, &mut buf, harfrust::ShapeOptions::new().plan(Some(&plan)))
            .unwrap_or_else(|e| panic!("shaping {:?} in {:?}: {e:?}", &text[run.range.clone()], run.face));
        buf
    }

    pub fn shape(&self, spec: &TextSpec) -> ShapedRun {
        let size = spec.font.size;
        let face = spec.font.face;
        // The line is the text face's even for `Face::Emoji`, whose own
        // ascent and descent are for pictures rather than for lines of type,
        // so that swapping a face never moves a baseline.
        let line = self.font(Self::text_face(face));
        let text = spec.text.as_str();

        let mut glyphs = Vec::with_capacity(text.len());
        let mut pen = 0.0f32;
        let mut last_cluster: Option<u32> = None;
        for run in self.itemize(face, text) {
            let buf = self.shape_run(text, &run, spec.font.weight);
            let k = size / self.font(run.face).units_per_em();
            for (info, pos) in buf.glyph_infos().iter().zip(buf.glyph_positions()) {
                // `.notdef`: a character no face has. Dropped, advance and
                // all, rather than drawn as a box.
                if info.glyph_id == 0 {
                    continue;
                }
                let cluster = run.range.start as u32 + info.cluster;
                // Tracking goes between clusters, not inside one: a base and
                // the mark on it, or the pieces of a ligature, stay together.
                if last_cluster.is_some_and(|c| c != cluster) {
                    pen += spec.font.letter_spacing;
                }
                last_cluster = Some(cluster);
                glyphs.push(PlacedGlyph {
                    glyph: GlyphId::new(info.glyph_id),
                    face: run.face,
                    cluster,
                    pen,
                    x: pen + pos.x_offset as f32 * k,
                    // Font y grows up, the line's y grows down.
                    y: -(pos.y_offset as f32) * k,
                });
                pen += pos.x_advance as f32 * k;
            }
        }
        ShapedRun {
            glyphs,
            width: pen,
            baseline: line.ascent_em() * size,
            height: line.line_height_em() * size,
            font_size: size,
            face,
            weight: spec.font.weight,
        }
    }

    /// Shape `spec`, truncating with an ellipsis if it would exceed `max_width`.
    ///
    /// The cut is at a cluster boundary, and what is kept is shaped again with
    /// the ellipsis after it rather than sliced out of the full run: a kerning
    /// pair or a ligature that spanned the cut is no longer there.
    ///
    /// If not even the ellipsis fits, the ellipsis is what is returned. Keeping
    /// the box's promise is the parent's job, via `clip`.
    pub fn shape_elided(&self, spec: &TextSpec, max_width: f32) -> ShapedRun {
        let run = self.shape(spec);
        if run.width <= max_width {
            return run;
        }
        let text = spec.text.as_str();
        let with_ellipsis = |cut: usize| {
            let head = text[..cut].trim_end();
            let spec = TextSpec { text: format!("{head}\u{2026}").into(), ..spec.clone() };
            self.shape(&spec)
        };

        // Every place the text may be cut, longest first. A cluster start in
        // the full run is a boundary its shaping agreed to.
        let mut cuts: Vec<usize> = run.glyphs.iter().map(|g| g.cluster as usize).collect();
        cuts.sort_unstable();
        cuts.dedup();
        cuts.reverse();
        cuts.push(0);
        cuts.dedup();

        // Cheapest first: the full run says roughly where to start, and
        // re-shaping walks back from there until the result fits.
        let guess = run
            .glyphs
            .iter()
            .filter(|g| g.x <= max_width)
            .map(|g| g.cluster as usize)
            .max()
            .unwrap_or(0);
        for &cut in cuts.iter().filter(|&&c| c <= guess) {
            let e = with_ellipsis(cut);
            if e.width <= max_width || cut == 0 {
                return e;
            }
        }
        unreachable!("the list of cuts ends with zero, which always returns")
    }
}

impl TextMeasure for Shaper {
    fn identity(&self) -> u64 {
        self.identity
    }

    fn measure(&mut self, spec: &TextSpec, available: Available) -> Size {
        if let Some(hit) = self.cache.get(spec, available) {
            return hit;
        }
        let laid = self.lay_out(spec, available);
        let size = Size::new(laid.width, laid.height());
        self.cache.put(spec, available, size);
        size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::Font as SpecFont;

    fn font() -> Font {
        crate::bundled::sans()
    }

    #[test]
    fn a_font_reports_sane_metrics() {
        let f = font();
        assert!(f.units_per_em() >= 16.0);
        assert!(f.ascent_em() > 0.5 && f.ascent_em() < 1.5, "{}", f.ascent_em());
        assert!(f.descent_em() < 0.0, "descent is below the baseline");
        assert!(f.line_height_em() > f.ascent_em());
    }

    #[test]
    fn advances_are_real_and_differ_per_glyph() {
        let f = font();
        let i = f.glyph_for('i').unwrap();
        let m = f.glyph_for('M').unwrap();
        assert!(f.advance_em(m) > f.advance_em(i) * 1.5, "M should be much wider than i");
        assert!(f.advance_em(m) < 2.0);
    }

    #[test]
    fn a_run_advances_by_the_sum_of_its_glyphs() {
        let f = font();
        let s = crate::bundled::shaper();
        let run = s.shape(&TextSpec::new("MMM", SpecFont::new(100.0)));
        assert_eq!(run.glyphs.len(), 3);
        let one = f.advance_em(f.glyph_for('M').unwrap()) * 100.0;
        assert!((run.width - one * 3.0).abs() < 0.01, "{} vs {}", run.width, one * 3.0);
        assert!((run.glyphs[1].x - one).abs() < 0.01);
    }

    #[test]
    fn letter_spacing_lands_between_glyphs_only() {
        let s = crate::bundled::shaper();
        let plain = s.shape(&TextSpec::new("AB", SpecFont::new(20.0)));
        let spaced = s.shape(&TextSpec::new("AB", SpecFont::new(20.0).tracking(5.0)));
        assert!((spaced.width - plain.width - 5.0).abs() < 0.01);
    }

    #[test]
    fn measuring_scales_with_size() {
        let mut s = crate::bundled::shaper();
        let a = s.measure(&TextSpec::new("HELLO", SpecFont::new(10.0)), Available::MaxContent);
        let b = s.measure(&TextSpec::new("HELLO", SpecFont::new(20.0)), Available::MaxContent);
        assert!((b.w - a.w * 2.0).abs() < 0.01, "{} {}", a.w, b.w);
        assert!((b.h - a.h * 2.0).abs() < 0.01);
    }

    #[test]
    fn an_unmapped_character_is_skipped_rather_than_panicking() {
        let s = crate::bundled::shaper();
        let run = s.shape(&TextSpec::new("A\u{10FFFF}B", SpecFont::new(12.0)));
        assert!(run.glyphs.len() <= 3);
        assert!(run.width > 0.0);
    }

    #[test]
    fn the_cache_returns_what_shaping_would_have() {
        // The cache is only safe if it is invisible. Measure everything twice
        // and check the second answer against a shaper that never caches.
        let mut cached = crate::bundled::shaper();
        for text in ["ATK", "25ms", "", "RATIO", "-20", "ATK"] {
            for size in [7.0, 9.0, 12.5] {
                let spec = TextSpec::new(text, SpecFont::new(size));
                let fresh = crate::bundled::shaper().shape(&spec);
                let a = cached.measure(&spec, Available::MaxContent);
                let b = cached.measure(&spec, Available::MaxContent);
                assert_eq!(a, b, "{text:?} at {size} changed on the second call");
                assert_eq!(a, Size::new(fresh.width, fresh.height), "{text:?} at {size}");
            }
        }
    }

    #[test]
    fn size_and_spacing_are_part_of_the_key() {
        let mut s = crate::bundled::shaper();
        let a = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0)), Available::MaxContent);
        let b = s.measure(&TextSpec::new("ATK", SpecFont::new(20.0)), Available::MaxContent);
        let c = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0).tracking(4.0)), Available::MaxContent);
        assert!(b.w > a.w * 1.9, "size did not reach the key: {a:?} {b:?}");
        assert!(c.w > a.w, "letter spacing did not reach the key: {a:?} {c:?}");
    }

    #[test]
    fn the_face_is_part_of_the_key() {
        // "ATK" measured in sans first must not answer for "ATK" in mono.
        let mut s = crate::bundled::shaper();
        let sans = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0)), Available::MaxContent);
        let mono = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0).face(Face::Mono)), Available::MaxContent);
        let fresh = crate::bundled::shaper()
            .measure(&TextSpec::new("ATK", SpecFont::new(10.0).face(Face::Mono)), Available::MaxContent);
        assert_ne!(sans, mono);
        assert_eq!(mono, fresh);
    }

    #[test]
    fn the_cache_stays_bounded_and_correct_past_its_cap() {
        // Animated readouts make endlessly new strings, so the cache clears
        // rather than growing. Correctness must survive the clear.
        let mut s = crate::bundled::shaper();
        let spec = TextSpec::new("ATK", SpecFont::new(9.0));
        let before = s.measure(&spec, Available::MaxContent);
        for i in 0..(CACHE_CAP * 2) {
            let t = TextSpec::new(format!("{i}ms"), SpecFont::new(9.0));
            s.measure(&t, Available::MaxContent);
        }
        assert!(s.cache.map.len() <= CACHE_CAP, "cache grew to {}", s.cache.map.len());
        assert_eq!(s.measure(&spec, Available::MaxContent), before, "a value changed across a clear");
    }

    #[test]
    fn the_bundled_font_can_draw_an_ellipsis() {
        // Elision degrades to a bare truncation without it, which would be a
        // silent loss of the only cue that anything was cut.
        assert!(font().glyph_for('\u{2026}').is_some());
    }

    #[test]
    fn text_that_fits_is_not_elided() {
        let s = crate::bundled::shaper();
        let spec = TextSpec::new("ATK", SpecFont::new(10.0));
        let full = s.shape(&spec);
        let elided = s.shape_elided(&spec, full.width + 1.0);
        assert_eq!(elided.glyphs.len(), full.glyphs.len());
        assert_eq!(elided.width, full.width);
    }

    #[test]
    fn an_elided_run_fits_the_width_it_was_given() {
        let s = crate::bundled::shaper();
        let spec = TextSpec::new("BD_808_Punchy.wav", SpecFont::new(12.0));
        let full = s.shape(&spec);
        for w in [10.0, 25.0, 40.0, 60.0, full.width - 0.5] {
            let e = s.shape_elided(&spec, w);
            assert!(e.width <= w + 0.01, "width {} exceeded the {w} it was given", e.width);
            assert!(e.glyphs.len() < full.glyphs.len(), "nothing was cut at {w}");
        }
    }

    #[test]
    fn an_elided_run_ends_with_the_ellipsis_and_keeps_the_head() {
        let s = crate::bundled::shaper();
        let spec = TextSpec::new("BD_808_Punchy.wav", SpecFont::new(12.0));
        let full = s.shape(&spec);
        let e = s.shape_elided(&spec, 50.0);
        let ellipsis = font().glyph_for('\u{2026}').unwrap();

        assert_eq!(e.glyphs.last().unwrap().glyph, ellipsis);
        // The head is untouched, at the same positions it had before.
        let kept = e.glyphs.len() - 1;
        assert!(kept > 0);
        for i in 0..kept {
            assert_eq!(e.glyphs[i], full.glyphs[i], "glyph {i} moved");
        }
        // And the ellipsis sits after the last kept glyph, not on top of it.
        assert!(e.glyphs[kept].x > e.glyphs[kept - 1].x);
    }

    #[test]
    fn a_width_too_small_for_anything_still_marks_the_elision() {
        let s = crate::bundled::shaper();
        let e = s.shape_elided(&TextSpec::new("BD_808.wav", SpecFont::new(12.0)), 0.0);
        assert_eq!(e.glyphs.len(), 1);
        assert_eq!(e.glyphs[0].glyph, font().glyph_for('\u{2026}').unwrap());
    }

    #[test]
    fn elision_accounts_for_letter_spacing() {
        // Tracked text runs out of room sooner, so a run measured without the
        // spacing would overflow the box it was fitted to.
        let s = crate::bundled::shaper();
        let plain = s.shape_elided(&TextSpec::new("BD_808_Punchy.wav", SpecFont::new(12.0)), 50.0);
        let tracked = s
            .shape_elided(&TextSpec::new("BD_808_Punchy.wav", SpecFont::new(12.0).tracking(3.0)), 50.0);
        assert!(tracked.glyphs.len() < plain.glyphs.len(), "{} {}", tracked.glyphs.len(), plain.glyphs.len());
        assert!(tracked.width <= 50.01, "{}", tracked.width);
    }

    #[test]
    fn eliding_leaves_the_line_metrics_alone() {
        // Only the glyphs change: a shorter run must not shift the baseline, or
        // an elided cell would sit at a different height from its neighbours.
        let s = crate::bundled::shaper();
        let spec = TextSpec::new("BD_808_Punchy.wav", SpecFont::new(12.0));
        let full = s.shape(&spec);
        let e = s.shape_elided(&spec, 40.0);
        assert_eq!((e.baseline, e.height, e.font_size), (full.baseline, full.height, full.font_size));
    }

    fn faces(text: &'static str, face: Face) -> Vec<Face> {
        crate::bundled::shaper()
            .shape(&TextSpec::new(text, SpecFont::new(12.0).face(face)))
            .glyphs
            .iter()
            .map(|g| g.face)
            .collect()
    }

    #[test]
    fn a_character_the_face_lacks_falls_back_to_emoji() {
        assert_eq!(faces("A\u{1F3B5}B", Face::Sans), [Face::Sans, Face::Emoji, Face::Sans]);
        assert_eq!(faces("A\u{1F3B5}B", Face::Mono), [Face::Mono, Face::Emoji, Face::Mono]);
    }

    #[test]
    fn an_emoji_has_the_width_the_emoji_face_gives_it() {
        let mut s = crate::bundled::shaper();
        let one = s.measure(&TextSpec::new("\u{1F3B5}", SpecFont::new(20.0)), Available::MaxContent).w;
        let two = s.measure(&TextSpec::new("\u{1F3B5}\u{1F3B5}", SpecFont::new(20.0)), Available::MaxContent).w;
        assert!(one > 15.0, "an emoji is about an em wide: {one}");
        assert!((two - one * 2.0).abs() < 0.01);
    }

    #[test]
    fn the_presentation_selector_picks_the_emoji_form_and_then_vanishes() {
        // Roboto has a heart suit of its own. Followed by U+FE0F, the emoji
        // is meant, and the selector must not leave a glyph behind.
        let s = crate::bundled::shaper();
        let plain = s.shape(&TextSpec::new("\u{2764}", SpecFont::new(12.0)));
        let asked = s.shape(&TextSpec::new("\u{2764}\u{FE0F}", SpecFont::new(12.0)));
        assert_eq!(asked.glyphs.len(), 1, "{:?}", asked.glyphs);
        assert_eq!(asked.glyphs[0].face, Face::Emoji);
        if crate::bundled::sans().glyph_for('\u{2764}').is_some() {
            assert_eq!(plain.glyphs[0].face, Face::Sans);
        }
    }

    #[test]
    fn the_emoji_face_draws_a_digit_as_an_emoji() {
        // A keycap: digit, selector, combining keycap. One picture.
        let run = crate::bundled::shaper()
            .shape(&TextSpec::new("1\u{FE0F}\u{20E3}", SpecFont::new(12.0)));
        assert_eq!(run.glyphs.len(), 1, "{:?}", run.glyphs);
        assert_eq!(run.glyphs[0].face, Face::Emoji);
        assert_eq!(faces("1", Face::Sans), [Face::Sans]);
    }

    #[test]
    fn a_joined_sequence_is_one_glyph_inside_a_label() {
        // A woman, a joiner and a laptop: one technologist, between text.
        let f = faces("A\u{1F469}\u{200D}\u{1F4BB}B", Face::Sans);
        assert_eq!(f, [Face::Sans, Face::Emoji, Face::Sans]);
        // A flag between two words.
        let f = faces("go \u{1F1EF}\u{1F1F5} go", Face::Sans);
        assert_eq!(f.iter().filter(|f| **f == Face::Emoji).count(), 1, "{f:?}");
    }

    #[test]
    fn the_emoji_face_keeps_the_text_faces_line() {
        // A face change must not move a baseline.
        let s = crate::bundled::shaper();
        let sans = s.shape(&TextSpec::new("x", SpecFont::new(12.0)));
        let emoji = s.shape(&TextSpec::new("x", SpecFont::new(12.0).face(Face::Emoji)));
        assert_eq!((sans.baseline, sans.height), (emoji.baseline, emoji.height));
    }

    fn width(text: &'static str) -> f32 {
        crate::bundled::shaper().shape(&TextSpec::new(text, SpecFont::new(100.0))).width
    }

    #[test]
    fn kerning_pairs_are_closer_than_their_advances() {
        // The sum of the two advances is what one-glyph-per-character gave.
        // Pairs this Roboto kerns; it has V-A, but no A-V.
        for pair in ["VA", "To", "Wa", "LT"] {
            let mut cs = pair.chars();
            let (a, b) = (cs.next().unwrap(), cs.next().unwrap());
            let f = font();
            let apart = (f.advance_em(f.glyph_for(a).unwrap()) + f.advance_em(f.glyph_for(b).unwrap())) * 100.0;
            assert!(width(pair) < apart - 1.0, "{pair} is not kerned: {} vs {apart}", width(pair));
        }
    }

    #[test]
    fn a_decomposed_accent_composes_to_the_precomposed_glyph() {
        // "e" and a combining acute is the same text as "é", and with a
        // precomposed glyph in the font it draws as that glyph.
        let s = crate::bundled::shaper();
        let decomposed = s.shape(&TextSpec::new("e\u{301}", SpecFont::new(12.0)));
        let composed = s.shape(&TextSpec::new("\u{E9}", SpecFont::new(12.0)));
        assert_eq!(decomposed.glyphs.len(), 1, "{:?}", decomposed.glyphs);
        assert_eq!(decomposed.glyphs[0].glyph, composed.glyphs[0].glyph);
    }

    #[test]
    fn a_mark_with_no_precomposed_form_takes_no_room() {
        // "q" with an acute has no single glyph. The mark is drawn over the q,
        // so the pair is no wider than the q, and both are one cluster.
        let s = crate::bundled::shaper();
        let q = s.shape(&TextSpec::new("q", SpecFont::new(12.0)));
        let marked = s.shape(&TextSpec::new("q\u{301}", SpecFont::new(12.0)));
        assert_eq!(marked.glyphs.len(), 2);
        assert_eq!(marked.width, q.width);
        assert_eq!(marked.glyphs[0].cluster, marked.glyphs[1].cluster);
    }

    #[test]
    fn tracking_does_not_separate_a_mark_from_its_base() {
        let s = crate::bundled::shaper();
        let plain = s.shape(&TextSpec::new("q\u{301}q", SpecFont::new(12.0)));
        let tracked = s.shape(&TextSpec::new("q\u{301}q", SpecFont::new(12.0).tracking(5.0)));
        assert!((tracked.width - plain.width - 5.0).abs() < 0.01, "one gap, between the clusters");
    }

    #[test]
    fn empty_text_has_width_zero_but_a_line_height() {
        let s = crate::bundled::shaper();
        let run = s.shape(&TextSpec::new("", SpecFont::new(14.0)));
        assert_eq!(run.width, 0.0);
        assert!(run.height > 0.0);
    }
}
