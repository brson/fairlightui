//! Distinguishing what a color *means*: reflectance or emission.
//!
//! # What an author has to know
//!
//! Two rules, and the type system enforces both at compile time:
//!
//! 1. **A surface's color is [`Albedo`]** — the fraction of light it returns.
//!    Real materials run from about 0.02 (coal) to 0.9 (fresh snow), and
//!    [`Albedo::hex`] will not compile outside that range.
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
use crate::lighting::{ALBEDO_CEILING, ALBEDO_FLOOR};

/// The fraction of incident light a surface returns.
///
/// Constructed from an sRGB literal, the same as any other colour, and checked
/// against the physical range at compile time when used in a constant.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Albedo(Color);

/// Shared by [`Albedo::hex`] and [`Albedo::checked_hex`] so the compile error
/// and the interpreter's diagnostic cannot drift apart.
const TOO_DARK: &str = "albedo is darker than any real material (below 0.02 linear, about coal); \
     a surface cannot be this dark, so either light it less or use Emission";
const TOO_BRIGHT: &str =
    "albedo is brighter than any real material (above 0.9 linear, about fresh snow); \
     this element wants Emission, not paint";

impl Albedo {
    /// Build from a `0xRRGGBB` sRGB literal.
    ///
    /// # Panics
    ///
    /// Panics if the value is outside the physical range for a surface. In a
    /// `const` context this is a compile error, which is the point: an
    /// impossible material cannot reach a running program.
    ///
    /// If this fires, the element wants [`Emission`]. That is not a
    /// workaround; a saturated cyan indicator genuinely is not paint.
    pub const fn hex(v: u32) -> Self {
        let c = Color::hex(v);
        let max = max3(c.r, c.g, c.b);
        // The wording is duplicated from TOO_DARK and TOO_BRIGHT because
        // `assert!` in a `const fn` takes a literal and nothing else.
        // `the_two_range_checks_say_the_same_thing` is what keeps them equal.
        assert!(
            max >= ALBEDO_FLOOR,
            "albedo is darker than any real material (below 0.02 linear, about coal); \
             a surface cannot be this dark, so either light it less or use Emission"
        );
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
        let max = max3(c.r, c.g, c.b);
        if max < ALBEDO_FLOOR {
            return Err(TOO_DARK);
        }
        if max > ALBEDO_CEILING {
            return Err(TOO_BRIGHT);
        }
        Ok(Albedo(c))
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
    pub fn clamped(c: Color) -> Self {
        let max = c.r.max(c.g).max(c.b);
        if max <= 0.0 {
            return Albedo(Color { r: ALBEDO_FLOOR, g: ALBEDO_FLOOR, b: ALBEDO_FLOOR, a: c.a });
        }
        let k = if max < ALBEDO_FLOOR {
            ALBEDO_FLOOR / max
        } else if max > ALBEDO_CEILING {
            ALBEDO_CEILING / max
        } else {
            1.0
        };
        Albedo(c.scale(k))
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

/// An emitter contributes its *chromaticity* to the display list; the strength
/// travels separately on [`Surface::emissive`](crate::surface::Surface::emissive)
/// so the renderer can multiply it by the material's emission.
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
    #[should_panic(expected = "darker than any real material")]
    fn an_impossible_dark_is_rejected() {
        // The old backdrop. In a `const` this is a compile error instead.
        let _ = Albedo::hex(0x101014);
    }

    #[test]
    #[should_panic(expected = "wants Emission")]
    fn an_impossible_bright_is_rejected() {
        // The old gain-reduction accent: a perfect red reflector.
        let _ = Albedo::hex(0xff8a65);
    }

    #[test]
    fn clamping_preserves_hue() {
        let a = Albedo::clamped(Color::linear(0.002, 0.001, 0.0005, 1.0));
        let c = a.color();
        assert!(c.r > c.g && c.g > c.b, "hue order lost: {c:?}");
        assert!(c.r >= ALBEDO_FLOOR - 1e-6);
    }

    #[test]
    fn clamping_a_black_gives_the_floor_rather_than_dividing_by_zero() {
        let a = Albedo::clamped(Color::linear(0.0, 0.0, 0.0, 1.0));
        assert_eq!(a.color().r, ALBEDO_FLOOR);
    }

    #[test]
    fn darker_stays_legal() {
        let a = Albedo::hex(0x343434).darker(10.0);
        let c = a.color();
        assert!(c.r >= ALBEDO_FLOOR - 1e-6, "{c:?}");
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
        assert!(Albedo::checked_hex(0x000000).is_err());
    }

    #[test]
    fn the_two_range_checks_say_the_same_thing() {
        // `assert!` in a `const fn` takes a literal, so the wording is written
        // twice. A `.fui` author and a Rust author must get the same sentence,
        // and nothing but this test enforces that.
        for v in [0x000000u32, 0xffffff] {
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
