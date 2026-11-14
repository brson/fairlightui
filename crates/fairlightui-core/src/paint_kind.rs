//! Distinguishing what a color *means*: reflectance or emission.
//!
//! # What an author has to know
//!
//! Two rules, and the type system enforces both at compile time:
//!
//! 1. **A surface's color is [`Albedo`]** — the fraction of light it returns.
//!    Nothing returns more than fell on it, so [`Albedo::hex`] will not compile
//!    above 0.9, about fresh snow. There is no lower bound: a surface may
//!    return arbitrarily little, and a UI that wants piano black is asking for
//!    a real finish rather than an impossible one.
//! 2. **Anything brighter or more saturated than paint is [`Emission`]** —
//!    an LED, a backlight, a lit legend. It has a hue and a strength in
//!    multiples of diffuse white.
//!
//! # What an author does not have to know
//!
//! The scaling, because there isn't any. The lighting rig is normalized so a
//! flat, front-facing, non-emissive surface returns its albedo unchanged, and
//! the SDR tone curve is the exact identity below its knee. An authored
//! `#3f3f3f` reaches the display as `#3f3f3f`, and this holds across the whole
//! practical range — the first byte of drift is around `#e8e8e8`, which is
//! snow.
//!
//! So albedo can be picked by eye, from a mockup, with a colour picker, the
//! way colours always are. What departs from it are the things that are
//! *supposed* to: relief catching the light, ambient occlusion in a crease,
//! specular on a metal, and emission.

use crate::color::Color;
use crate::lighting::ALBEDO_CEILING;

/// The fraction of incident light a surface returns.
///
/// Constructed from an sRGB literal, the same as any other colour, and checked
/// against the physical range at compile time when used in a constant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Albedo(Color);

/// Shared by [`Albedo::hex`] and [`Albedo::checked_hex`] so the compile error
/// and the interpreter's diagnostic cannot drift apart.
const TOO_BRIGHT: &str =
    "albedo is brighter than any real material (above 0.9 linear, about fresh snow); \
     this element wants Emission, not paint";

impl Albedo {
    /// Build from a `0xRRGGBB` sRGB literal.
    ///
    /// # Panics
    ///
    /// Panics if the value is brighter than a surface can be. In a `const`
    /// context this is a compile error, which is the point: an impossible
    /// material cannot reach a running program.
    ///
    /// If this fires, the element wants [`Emission`]. That is not a
    /// workaround; a saturated cyan indicator genuinely is not paint.
    ///
    /// Nothing is too dark. See [`ALBEDO_CEILING`] for why the bound is
    /// one-sided.
    pub const fn hex(v: u32) -> Self {
        let c = Color::hex(v);
        let max = max3(c.r, c.g, c.b);
        // The wording is duplicated from TOO_BRIGHT because `assert!` in a
        // `const fn` takes a literal and nothing else.
        // `the_two_range_checks_say_the_same_thing` is what keeps them equal.
        assert!(
            max <= ALBEDO_CEILING,
            "albedo is brighter than any real material (above 0.9 linear, about fresh snow); \
             this element wants Emission, not paint"
        );
        Albedo(c)
    }

    /// The same check, reported rather than raised.
    ///
    /// [`Albedo::hex`] is `const fn`, so its range check is a compile error in
    /// Rust and a runtime panic anywhere else — and an interpreter reading a
    /// hex literal out of a document must not panic on it. Both paths share
    /// the message, so the diagnostic a `.fui` author sees is word for word
    /// the one a Rust author gets.
    pub fn checked_hex(v: u32) -> Result<Albedo, &'static str> {
        let c = Color::hex(v);
        if max3(c.r, c.g, c.b) > ALBEDO_CEILING {
            return Err(TOO_BRIGHT);
        }
        Ok(Albedo(c))
    }

    /// The same check, repaired rather than refused.
    ///
    /// A Rust author gets a compile error and fixes it before the program
    /// runs. A `.fui` author is editing a live document, and stopping the
    /// frame over one impossible colour hides the other ninety-nine that were
    /// fine. So the value is clamped into the range and the complaint is
    /// handed back alongside it, for the caller to report as a warning.
    ///
    /// The [`OutOfRange`] says what would have been accepted, which is the
    /// number the author actually needs.
    pub fn coerced_hex(v: u32) -> (Albedo, Option<OutOfRange>) {
        Albedo::coerced(Color::hex(v))
    }

    /// [`Albedo::coerced_hex`] for a colour that need not be a literal.
    ///
    /// A colour computed by arithmetic, `#4fc3f7 * 0.15`, is checked as it is
    /// rather than through the nearest hex, which would move it by up to a
    /// level of sRGB before it was ever drawn.
    pub fn coerced(c: Color) -> (Albedo, Option<OutOfRange>) {
        let asked = max3(c.r, c.g, c.b);
        if asked <= ALBEDO_CEILING {
            return (Albedo(c), None);
        }
        let fixed = Albedo::clamped(c);
        (fixed, Some(OutOfRange { asked, nearest: nearest_legal_hex(fixed) }))
    }

    /// Build without the range check, for values computed at runtime.
    ///
    /// Prefer [`Albedo::hex`]. This exists for gradients and interpolation,
    /// where the endpoints have already been checked.
    pub const fn unchecked(c: Color) -> Self {
        Albedo(c)
    }

    pub const fn color(self) -> Color {
        self.0
    }

    /// Clamp into the physical range, for values derived by arithmetic.
    ///
    /// Only the ceiling scales: a colour above it is pulled back with its hue
    /// intact. Darkness passes through untouched, because there is nothing
    /// below to pull it up to. A negative channel is arithmetic's mistake
    /// rather than a colour, and becomes zero.
    pub fn clamped(c: Color) -> Self {
        let c = Color { r: c.r.max(0.0), g: c.g.max(0.0), b: c.b.max(0.0), a: c.a };
        let max = c.r.max(c.g).max(c.b);
        if max > ALBEDO_CEILING {
            return Albedo(c.scale(ALBEDO_CEILING / max));
        }
        Albedo(c)
    }

    /// Darken, staying inside the physical range.
    pub fn darker(self, factor: f32) -> Self {
        Albedo::clamped(self.0.darker(factor))
    }

    /// Lighten, staying inside the physical range.
    pub fn brighter(self, factor: f32) -> Self {
        Albedo::clamped(self.0.brighter(factor))
    }
}

/// An albedo the physical range refuses, and the nearest one it allows.
///
/// Every field exists to answer the author's actual question, which is never
/// "what is wrong" but "what do I type instead". [`OutOfRange::nearest`] is
/// that number.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct OutOfRange {
    /// The reflectance that was asked for: the largest linear channel.
    pub asked: f32,
    /// The lightest sRGB literal at the same hue that passes.
    pub nearest: u32,
}

impl OutOfRange {
    /// The same sentence [`Albedo::hex`] panics with, so a value repaired at
    /// runtime and one refused at compile time are described identically.
    pub fn why(self) -> &'static str {
        TOO_BRIGHT
    }
}

/// The lightest sRGB literal that survives the range check.
///
/// [`Albedo::clamped`] lands exactly on the ceiling in linear light, and
/// quantizing that to eight bits rounds to whichever side is closer — which
/// may be the wrong side. So the quantized value is stepped down, on the
/// channels that decide the answer, until it is a number the author can paste
/// in and have accepted. Rounding moves at most half a step, so one step is
/// always enough.
fn nearest_legal_hex(fixed: Albedo) -> u32 {
    let px = fixed.color().to_srgb8();
    let mut ch = [px[0], px[1], px[2]];
    for _ in 0..2 {
        let hex = (ch[0] as u32) << 16 | (ch[1] as u32) << 8 | ch[2] as u32;
        if Albedo::checked_hex(hex).is_ok() {
            return hex;
        }
        let top = ch[0].max(ch[1]).max(ch[2]);
        for c in &mut ch {
            if *c == top {
                *c = c.saturating_sub(1);
            }
        }
    }
    panic!("a clamped albedo quantized to {ch:?}, which is still out of range");
}

impl From<Albedo> for Color {
    fn from(a: Albedo) -> Color {
        a.0
    }
}

impl From<Albedo> for crate::color::Brush {
    fn from(a: Albedo) -> Self {
        crate::color::Brush::Solid(a.0)
    }
}

/// An emitter's *chromaticity* as paint, which is a hue and not a lamp.
///
/// There is deliberately no `From<Emission>` for
/// [`Finish`](crate::finish::Finish). A finish carries both terms, so a silent
/// conversion would have to guess how dark the window in front of the lamp is
/// — and guessing bright is how an indicator becomes a sticker. Ask for the
/// pair: `theme::indicator` knows the lens.
impl From<Emission> for crate::color::Brush {
    fn from(e: Emission) -> Self {
        crate::color::Brush::Solid(e.chroma)
    }
}

/// Light a surface produces rather than returns.
///
/// `chroma` is the hue, authored as an ordinary sRGB literal; `strength` is
/// how hard it is driven, in multiples of diffuse white. 1.0 is as bright as
/// fully lit white paper — visible but not obviously luminous. Around 4 to 8
/// is where something reads as *lit*, and is what the display headroom exists
/// for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Emission {
    pub chroma: Color,
    pub strength: f32,
}

impl Emission {
    /// An indicator of the given hue, at the default indicator strength.
    pub const fn hex(v: u32) -> Self {
        Emission { chroma: Color::hex(v), strength: Self::INDICATOR }
    }

    /// Barely lit: an off or idle indicator that is still tinted.
    pub const DIM: f32 = 0.5;
    /// A lit indicator. Clears diffuse white, so it reads as a light source.
    pub const INDICATOR: f32 = 6.0;
    /// A hard-driven element: a clipping warning, a peak hold.
    pub const ALARM: f32 = 12.0;

    pub const fn at(self, strength: f32) -> Self {
        Emission { strength, ..self }
    }

    /// Scale the drive, for a level meter or a dimmed state.
    pub fn scaled(self, k: f32) -> Self {
        Emission { strength: self.strength * k, ..self }
    }

    /// The light this emitter produces, in the same linear units as everything
    /// else.
    pub fn radiance(self) -> Color {
        self.chroma.scale(self.strength)
    }
}

const fn max3(a: f32, b: f32, c: f32) -> f32 {
    let m = if a > b { a } else { b };
    if m > c { m } else { c }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_legal_albedo_round_trips() {
        let a = Albedo::hex(0x3f3f3f);
        assert_eq!(a.color().to_srgb8()[0], 0x3f);
    }

    #[test]
    fn nothing_is_too_dark_to_be_a_surface() {
        // `#101014` was the old backdrop, and was refused for years by a floor
        // that turned out to be a statement about pixels wearing a statement
        // about materials. Piano black is a finish, not an impossibility.
        for v in [0x101014u32, 0x010101, 0x000000] {
            assert!(Albedo::checked_hex(v).is_ok(), "#{v:06x} refused");
            assert_eq!(Albedo::coerced_hex(v).1, None, "#{v:06x} was moved");
        }
        assert_eq!(Albedo::hex(0x000000).color().to_srgb8()[0], 0x00);
    }

    #[test]
    #[should_panic(expected = "wants Emission")]
    fn an_impossible_bright_is_rejected() {
        // The old gain-reduction accent: a perfect red reflector.
        let _ = Albedo::hex(0xff8a65);
    }

    #[test]
    fn clamping_preserves_hue() {
        let a = Albedo::clamped(Color::linear(1.8, 0.9, 0.45, 1.0));
        let c = a.color();
        assert!(c.r > c.g && c.g > c.b, "hue order lost: {c:?}");
        assert!((c.r - ALBEDO_CEILING).abs() < 1e-6, "{c:?}");
        assert!((c.g / c.r - 0.5).abs() < 1e-6, "ratio lost: {c:?}");
    }

    #[test]
    fn clamping_leaves_a_dark_colour_alone() {
        // It used to be pushed up to the floor, and there is no floor.
        let a = Albedo::clamped(Color::linear(0.002, 0.001, 0.0005, 1.0));
        assert_eq!(a.color().r, 0.002);
        assert_eq!(Albedo::clamped(Color::BLACK).color().r, 0.0);
    }

    #[test]
    fn clamping_a_negative_channel_gives_zero() {
        // Arithmetic can produce one; light cannot.
        let a = Albedo::clamped(Color::linear(-0.5, 0.1, 0.0, 1.0));
        assert_eq!(a.color().r, 0.0);
        assert_eq!(a.color().g, 0.1);
    }

    #[test]
    fn darker_goes_all_the_way_down() {
        let a = Albedo::hex(0x343434).darker(10.0);
        let c = a.color();
        assert!(c.r >= 0.0 && c.r < 0.005, "{c:?}");
    }

    #[test]
    fn brighter_stays_legal() {
        let a = Albedo::hex(0x9898a8).brighter(10.0);
        let max = a.color().r.max(a.color().g).max(a.color().b);
        assert!(max <= ALBEDO_CEILING + 1e-6, "{max}");
    }

    #[test]
    fn emission_carries_hue_and_drive_separately() {
        let e = Emission::hex(0x4fc3f7).at(6.0);
        let r = e.radiance();
        assert!(r.is_over_white(), "an indicator should exceed white: {r:?}");
        // Hue survives the drive.
        assert!((r.g / r.b - e.chroma.g / e.chroma.b).abs() < 1e-5);
    }

    #[test]
    fn a_dimmed_emitter_is_proportional() {
        let e = Emission::hex(0x4fc3f7);
        assert_eq!(e.scaled(0.5).strength, e.strength * 0.5);
    }

    #[test]
    fn checked_hex_accepts_exactly_what_hex_accepts() {
        assert_eq!(Albedo::checked_hex(0x3f3f3f), Ok(Albedo::hex(0x3f3f3f)));
        // A saturated indicator is not paint, and neither call pretends it is.
        assert!(Albedo::checked_hex(0xff8a65).is_err());
        assert!(Albedo::checked_hex(0x000000).is_ok());
    }

    #[test]
    fn a_legal_colour_is_coerced_to_itself() {
        let (a, bad) = Albedo::coerced_hex(0x3f3f3f);
        assert_eq!(bad, None);
        assert_eq!(a, Albedo::hex(0x3f3f3f));
    }

    #[test]
    fn the_suggested_hex_is_one_the_check_accepts() {
        // The whole point of reporting a number is that pasting it back in
        // works. Rounding to eight bits is what makes this worth proving.
        for v in [0xffffffu32, 0xff8a65, 0xf0fff0, 0xfafafa, 0xff0000] {
            let (_, bad) = Albedo::coerced_hex(v);
            let bad = bad.unwrap_or_else(|| panic!("#{v:06x} should be out of range"));
            assert!(
                Albedo::checked_hex(bad.nearest).is_ok(),
                "#{v:06x} suggested #{:06x}, which is itself refused",
                bad.nearest
            );
        }
    }

    #[test]
    fn the_suggestion_is_the_lightest_legal_hex_and_not_merely_a_legal_one() {
        // A step lighter must fail, or the reported "lightest that passes" is
        // not the lightest.
        for v in [0xffffffu32, 0xff8a65, 0xff0000] {
            let (_, bad) = Albedo::coerced_hex(v);
            let bad = bad.expect("out of range");
            let top = [(bad.nearest >> 16) & 0xff, (bad.nearest >> 8) & 0xff, bad.nearest & 0xff]
                .into_iter()
                .max()
                .unwrap();
            let over: Vec<u32> = (0..3)
                .map(|i| {
                    let c = (bad.nearest >> (16 - i * 8)) & 0xff;
                    if c == top { (c + 1).min(255) } else { c }
                })
                .collect();
            let over = over[0] << 16 | over[1] << 8 | over[2];
            assert!(
                Albedo::checked_hex(over).is_err(),
                "#{v:06x} suggested #{:06x}, but #{over:06x} passes too",
                bad.nearest
            );
        }
    }

    #[test]
    fn coercing_a_too_bright_colour_lands_on_the_ceiling() {
        let (a, bad) = Albedo::coerced_hex(0xff8a65);
        bad.expect("above the ceiling");
        assert!((a.color().r - ALBEDO_CEILING).abs() < 1e-6, "{:?}", a.color());
    }

    #[test]
    fn the_repaired_value_and_the_suggested_hex_are_the_same_colour() {
        // What the author is told to type and what they are shown until they
        // type it must be the same colour, or the fix looks like a change.
        for v in [0xffffffu32, 0xff8a65] {
            let (a, bad) = Albedo::coerced_hex(v);
            let bad = bad.expect("out of range");
            let drawn = a.color().to_srgb8();
            let suggested = [
                ((bad.nearest >> 16) & 0xff) as u8,
                ((bad.nearest >> 8) & 0xff) as u8,
                (bad.nearest & 0xff) as u8,
            ];
            for i in 0..3 {
                assert!(
                    drawn[i].abs_diff(suggested[i]) <= 1,
                    "#{v:06x}: drew {drawn:?}, suggested {suggested:?}"
                );
            }
        }
    }

    #[test]
    fn a_coerced_complaint_reads_the_same_as_a_raised_one() {
        assert_eq!(
            Albedo::coerced_hex(0xffffff).1.unwrap().why(),
            Albedo::checked_hex(0xffffff).unwrap_err()
        );
    }

    #[test]
    fn the_two_range_checks_say_the_same_thing() {
        // `assert!` in a `const fn` takes a literal, so the wording is written
        // twice. A `.fui` author and a Rust author must get the same sentence,
        // and nothing but this test enforces that.
        for v in [0xffffffu32, 0xfafafa] {
            let reported = Albedo::checked_hex(v).unwrap_err();
            let raised = std::panic::catch_unwind(|| Albedo::hex(v)).unwrap_err();
            let raised = raised
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| raised.downcast_ref::<&str>().copied())
                .expect("a panic message");
            assert_eq!(reported, raised, "the two range checks have drifted");
        }
    }

    #[test]
    fn the_named_strengths_bracket_diffuse_white() {
        // Dim sits below it and reads as tinted; the others sit above and read
        // as lit, to whatever extent the display allows.
        let strengths = [Emission::DIM, Emission::INDICATOR, Emission::ALARM];
        assert!(strengths.windows(2).all(|w| w[0] < w[1]), "{strengths:?}");
        assert_eq!(strengths.iter().filter(|s| **s < 1.0).count(), 1);
    }
}
