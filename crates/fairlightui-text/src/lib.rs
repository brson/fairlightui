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
//! Deliberately simple for now: one line, real advances, no shaping. The
//! design calls for parley, and this is a staging decision rather than a
//! reversal — text input is out of MVP scope, so parley's editor is not needed
//! yet, and the genuinely novel risk in this milestone is the shader rather
//! than the layout. [`Shaper`] is the seam parley slots into.
//!
//! # Emoji
//!
//! A character the requested face lacks is looked up in the bundled emoji
//! face instead, so a label can hold emoji with no markup. That face is the
//! one place anything like shaping happens: its sequences -- flags, skin tones,
//! zero-width-joined families -- are a single ligature lookup, applied in
//! [`emoji`]. Each emoji is drawn as a stack of coloured glyph layers.

pub mod atlas;
pub mod bundled;
pub mod emoji;
pub mod outline;
pub mod system;

use std::sync::Arc;

use fairlightui_core::geom::Size;
use fairlightui_core::text::{Face, TextMeasure, TextSpec};
use skrifa::MetadataProvider;
use skrifa::prelude::*;
use skrifa::instance::Size as SkSize;

pub use atlas::{Placement, TextAtlas};
pub use outline::{GlyphOutlines, Quad};

/// A loaded font.
///
/// Owns its bytes so that `skrifa`'s zero-copy views stay valid, and is cheap
/// to clone because everything behind it is shared.
#[derive(Clone)]
pub struct Font {
    data: Arc<Vec<u8>>,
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
        Some(Font {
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

/// One glyph placed on a line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlacedGlyph {
    pub glyph: GlyphId,
    /// The face `glyph` indexes into, which is the run's own face unless the
    /// character fell back to another.
    pub face: Face,
    /// Pen position of this glyph's origin, in logical pixels, relative to the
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
    face: Face,
    size: u32,
    spacing: u32,
    width: u32,
    result: Size,
}

/// Cleared wholesale past this many entries.
///
/// Animated numeric readouts produce endlessly new strings -- "25ms", "26ms" --
/// so an unbounded cache would grow forever. Nearly all the win is *within* a
/// frame, so discarding across frames costs almost nothing, and clearing is
/// simpler than an eviction policy.
const CACHE_CAP: usize = 512;

impl MeasureCache {
    fn key(spec: &TextSpec, available_width: Option<f32>) -> (u64, Face, u32, u32, u32) {
        // FNV-1a, as used for `Id`, over the text and the metrics that change
        // the answer.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |bytes: &[u8]| {
            for b in bytes {
                h ^= *b as u64;
                h = h.wrapping_mul(0x1000_0000_01b3);
            }
        };
        let size = spec.font.size.to_bits();
        let spacing = spec.font.letter_spacing.to_bits();
        // Width is part of the key so that adding wrapping later cannot
        // silently serve a size measured against a different constraint.
        let width = available_width.map_or(u32::MAX, f32::to_bits);
        let face = spec.font.face;
        eat(spec.text.as_str().as_bytes());
        eat(&[face as u8]);
        eat(&size.to_le_bytes());
        eat(&spacing.to_le_bytes());
        eat(&width.to_le_bytes());
        (h, face, size, spacing, width)
    }

    fn get(&self, spec: &TextSpec, available_width: Option<f32>) -> Option<Size> {
        let (h, face, size, spacing, width) = Self::key(spec, available_width);
        let e = self.map.get(&h)?;
        (e.face == face
            && e.size == size && e.spacing == spacing && e.width == width
            && &*e.text == spec.text.as_str())
            .then_some(e.result)
    }

    fn put(&mut self, spec: &TextSpec, available_width: Option<f32>, result: Size) {
        let (h, face, size, spacing, width) = Self::key(spec, available_width);
        if self.map.len() >= CACHE_CAP {
            self.map.clear();
        }
        self.map.insert(h, Entry { text: spec.text.as_str().into(), face, size, spacing, width, result });
    }
}

/// Turns a [`TextSpec`] into positioned glyphs.
///
/// The seam parley replaces: swapping in real shaping means implementing this
/// differently and changing nothing else.
pub struct Shaper {
    pub sans: Font,
    pub mono: Font,
    /// Always the bundled face: its ligatures and layers are read once for
    /// the process, and a second emoji font would need its own.
    pub emoji: Font,
    pub emoji_tables: &'static emoji::EmojiTables,
    cache: MeasureCache,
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

impl Shaper {
    /// A shaper over two text faces, with the bundled emoji face behind both.
    pub fn new(sans: Font, mono: Font) -> Self {
        Shaper {
            sans,
            mono,
            emoji: bundled::emoji(),
            emoji_tables: bundled::emoji_tables(),
            cache: MeasureCache::default(),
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

    /// Which face draws each character, and with which glyph.
    ///
    /// The requested face first and the emoji face second, except where the
    /// text asks for the emoji form: a character followed by U+FE0F, anything
    /// continuing an emoji sequence, and everything in [`Face::Emoji`]. A
    /// character neither face has is dropped. Emoji sequences are then joined
    /// into their ligatures, and a presentation selector left over -- one the
    /// font had no ligature for -- is dropped, since it only ever chose a form.
    fn resolve(&self, primary: Face, text: &str) -> Vec<(Face, GlyphId)> {
        let text_face = match primary {
            Face::Mono => Face::Mono,
            Face::Sans | Face::Emoji => Face::Sans,
        };
        let primary_ref = self.font(text_face).font_ref();
        let emoji_ref = self.emoji.font_ref();
        let (text_map, emoji_map) = (primary_ref.charmap(), emoji_ref.charmap());

        let chars: Vec<char> = text.chars().collect();
        let mut items: Vec<(Face, GlyphId, char)> = Vec::with_capacity(chars.len());
        for (i, &ch) in chars.iter().enumerate() {
            let after_emoji = items.last().is_some_and(|&(f, _, prev)| {
                f == Face::Emoji && (continues_emoji(ch) || prev == '\u{200D}')
            });
            let wants_emoji = primary == Face::Emoji
                || after_emoji
                || chars.get(i + 1) == Some(&'\u{FE0F}');
            let order = if wants_emoji { [Face::Emoji, text_face] } else { [text_face, Face::Emoji] };
            let found = order.into_iter().find_map(|face| {
                let map = if face == Face::Emoji { &emoji_map } else { &text_map };
                map.map(ch).map(|g| (face, g, ch))
            });
            items.extend(found);
        }

        let mut out = Vec::with_capacity(items.len());
        let mut k = 0;
        while k < items.len() {
            if items[k].0 != Face::Emoji {
                out.push((items[k].0, items[k].1));
                k += 1;
                continue;
            }
            let end = items[k..].iter().position(|it| it.0 != Face::Emoji).map_or(items.len(), |n| k + n);
            let mut glyphs: Vec<GlyphId> = items[k..end].iter().map(|it| it.1).collect();
            let spans = self.emoji_tables.ligate(&mut glyphs);
            let mut at = k;
            for (g, span) in glyphs.into_iter().zip(spans) {
                let lone_selector = span == 1 && matches!(items[at].2, '\u{FE00}'..='\u{FE0F}');
                if !lone_selector {
                    out.push((Face::Emoji, g));
                }
                at += span;
            }
            k = end;
        }
        out
    }

    pub fn shape(&self, spec: &TextSpec) -> ShapedRun {
        let size = spec.font.size;
        let face = spec.font.face;
        // The line is the text face's even for `Face::Emoji`, whose own
        // ascent and descent are for pictures rather than for lines of type,
        // so that swapping a face never moves a baseline.
        let font = match face {
            Face::Mono => &self.mono,
            Face::Sans | Face::Emoji => &self.sans,
        };

        // Parse each font once for the whole run.
        //
        // `Font::glyph_for` and `Font::advance_em` each build a `FontRef` from
        // the raw bytes, so going through them per character re-parsed the
        // table directory twice per glyph. That was about half of layout, and
        // layout is 94% of a frame. The charmap and metrics views are cheap to
        // hold and valid for the whole run.
        let (text_ref, emoji_ref) = (font.font_ref(), self.emoji.font_ref());
        let metrics = [
            (font.units_per_em(), text_ref.glyph_metrics(SkSize::unscaled(), LocationRef::default())),
            (self.emoji.units_per_em(), emoji_ref.glyph_metrics(SkSize::unscaled(), LocationRef::default())),
        ];

        let resolved = self.resolve(face, spec.text.as_str());
        let mut glyphs = Vec::with_capacity(resolved.len());
        let mut pen = 0.0f32;
        for (k, (gface, gid)) in resolved.into_iter().enumerate() {
            if k > 0 {
                pen += spec.font.letter_spacing;
            }
            glyphs.push(PlacedGlyph { glyph: gid, face: gface, x: pen, y: 0.0 });
            let (upem, m) = &metrics[usize::from(gface == Face::Emoji)];
            pen += m.advance_width(gid).unwrap_or(0.0) / upem * size;
        }
        ShapedRun {
            glyphs,
            width: pen,
            baseline: font.ascent_em() * size,
            height: font.line_height_em() * size,
            font_size: size,
            face,
        }
    }

    /// Shape `spec`, truncating with an ellipsis if it would exceed `max_width`.
    ///
    /// Truncation happens after shaping rather than by trimming the string,
    /// because how much fits is a question about advances and only the shaped
    /// run knows them. That also means this is the seam where a real shaper
    /// would need to re-shape the truncated text — cluster boundaries can move
    /// under it — which is noted here rather than discovered later.
    ///
    /// If not even the ellipsis fits, the ellipsis is what is returned. Keeping
    /// the box's promise is the parent's job, via `clip`.
    pub fn shape_elided(&self, spec: &TextSpec, max_width: f32) -> ShapedRun {
        let run = self.shape(spec);
        if run.width <= max_width {
            return run;
        }

        let ls = spec.font.letter_spacing;
        let ellipsis = self.shape(&TextSpec {
            text: "\u{2026}".into(),
            font: spec.font.clone(),
            ..Default::default()
        });

        // `glyphs[k].x` is the pen position before glyph k, which includes the
        // letter spacing that precedes it; the first k glyphs alone are that
        // much less one gap.
        let prefix = |k: usize| -> f32 {
            match k {
                0 => 0.0,
                k if k >= run.glyphs.len() => run.width,
                k => run.glyphs[k].x - ls,
            }
        };
        let total = |k: usize| prefix(k) + if k > 0 { ls } else { 0.0 } + ellipsis.width;

        let mut keep = 0;
        while keep < run.glyphs.len() && total(keep + 1) <= max_width {
            keep += 1;
        }

        let pen = prefix(keep) + if keep > 0 { ls } else { 0.0 };
        let mut glyphs: Vec<PlacedGlyph> = run.glyphs[..keep].to_vec();
        glyphs.extend(ellipsis.glyphs.iter().map(|g| PlacedGlyph { x: g.x + pen, ..*g }));

        ShapedRun { glyphs, width: pen + ellipsis.width, ..run }
    }
}

impl TextMeasure for Shaper {
    fn measure(&mut self, spec: &TextSpec, available_width: Option<f32>) -> Size {
        if let Some(hit) = self.cache.get(spec, available_width) {
            return hit;
        }
        let run = self.shape(spec);
        let size = Size::new(run.width, run.height);
        self.cache.put(spec, available_width, size);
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
        let a = s.measure(&TextSpec::new("HELLO", SpecFont::new(10.0)), None);
        let b = s.measure(&TextSpec::new("HELLO", SpecFont::new(20.0)), None);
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
                let a = cached.measure(&spec, None);
                let b = cached.measure(&spec, None);
                assert_eq!(a, b, "{text:?} at {size} changed on the second call");
                assert_eq!(a, Size::new(fresh.width, fresh.height), "{text:?} at {size}");
            }
        }
    }

    #[test]
    fn size_and_spacing_are_part_of_the_key() {
        let mut s = crate::bundled::shaper();
        let a = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0)), None);
        let b = s.measure(&TextSpec::new("ATK", SpecFont::new(20.0)), None);
        let c = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0).tracking(4.0)), None);
        assert!(b.w > a.w * 1.9, "size did not reach the key: {a:?} {b:?}");
        assert!(c.w > a.w, "letter spacing did not reach the key: {a:?} {c:?}");
    }

    #[test]
    fn the_face_is_part_of_the_key() {
        // "ATK" measured in sans first must not answer for "ATK" in mono.
        let mut s = crate::bundled::shaper();
        let sans = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0)), None);
        let mono = s.measure(&TextSpec::new("ATK", SpecFont::new(10.0).face(Face::Mono)), None);
        let fresh = crate::bundled::shaper()
            .measure(&TextSpec::new("ATK", SpecFont::new(10.0).face(Face::Mono)), None);
        assert_ne!(sans, mono);
        assert_eq!(mono, fresh);
    }

    #[test]
    fn the_cache_stays_bounded_and_correct_past_its_cap() {
        // Animated readouts make endlessly new strings, so the cache clears
        // rather than growing. Correctness must survive the clear.
        let mut s = crate::bundled::shaper();
        let spec = TextSpec::new("ATK", SpecFont::new(9.0));
        let before = s.measure(&spec, None);
        for i in 0..(CACHE_CAP * 2) {
            let t = TextSpec::new(format!("{i}ms"), SpecFont::new(9.0));
            s.measure(&t, None);
        }
        assert!(s.cache.map.len() <= CACHE_CAP, "cache grew to {}", s.cache.map.len());
        assert_eq!(s.measure(&spec, None), before, "a value changed across a clear");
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
        let one = s.measure(&TextSpec::new("\u{1F3B5}", SpecFont::new(20.0)), None).w;
        let two = s.measure(&TextSpec::new("\u{1F3B5}\u{1F3B5}", SpecFont::new(20.0)), None).w;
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

    #[test]
    fn empty_text_has_width_zero_but_a_line_height() {
        let s = crate::bundled::shaper();
        let run = s.shape(&TextSpec::new("", SpecFont::new(14.0)));
        assert_eq!(run.width, 0.0);
        assert!(run.height > 0.0);
    }
}
