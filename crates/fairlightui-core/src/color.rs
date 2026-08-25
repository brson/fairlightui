//! Colors and fill brushes, in unbounded linear light.
//!
//! # Why linear, and why unbounded
//!
//! The renderer is an HDR pipeline: the scene is composited in linear light at
//! floating point precision, bloom runs before any tone curve, and an output
//! transform at the end maps to whatever the display can show. Emissive
//! surfaces are meant to exceed diffuse white, so a color channel may be
//! greater than 1.0 and must not be clamped on the way through.
//!
//! Authoring stays in sRGB, because that is how a theme is written and how a
//! color picker reports. [`Color::hex`] converts on the way in; nothing
//! downstream ever sees a non-linear value.
//!
//! Alpha is coverage, not light, so it stays in 0 to 1.

/// sRGB transfer function for the 256 eight-bit values, as linear light.
///
/// A table rather than the piecewise formula so that [`Color::hex`] can be a
/// `const fn` and themes can be constants.
const SRGB_TO_LINEAR: [f32; 256] = [
    0.0, 0.000303527, 0.000607054, 0.000910581,
    0.001214108, 0.001517635, 0.001821162, 0.0021246888,
    0.002428216, 0.0027317428, 0.00303527, 0.0033465358,
    0.0036765074, 0.004024717, 0.004391442, 0.0047769533,
    0.0051815165, 0.0056053917, 0.006048833, 0.0065120906,
    0.00699541, 0.007499032, 0.008023193, 0.008568126,
    0.009134059, 0.009721218, 0.010329823, 0.010960094,
    0.011612245, 0.012286488, 0.0129830325, 0.013702083,
    0.014443844, 0.015208514, 0.015996294, 0.016807375,
    0.017641954, 0.01850022, 0.019382361, 0.020288562,
    0.02121901, 0.022173885, 0.023153367, 0.024157632,
    0.02518686, 0.026241222, 0.027320892, 0.02842604,
    0.029556835, 0.030713445, 0.031896032, 0.033104766,
    0.034339808, 0.035601314, 0.03688945, 0.038204372,
    0.039546236, 0.0409152, 0.04231141, 0.04373503,
    0.045186203, 0.046665087, 0.048171826, 0.049706567,
    0.051269457, 0.052860647, 0.054480277, 0.05612849,
    0.05780543, 0.059511237, 0.061246052, 0.063010015,
    0.064803265, 0.06662594, 0.06847817, 0.070360094,
    0.07227185, 0.07421357, 0.07618538, 0.07818742,
    0.08021982, 0.08228271, 0.08437621, 0.08650046,
    0.08865558, 0.09084171, 0.093058966, 0.09530747,
    0.09758735, 0.099898726, 0.10224173, 0.104616486,
    0.107023105, 0.10946171, 0.11193243, 0.114435375,
    0.116970666, 0.11953843, 0.122138776, 0.12477182,
    0.12743768, 0.13013647, 0.13286832, 0.13563333,
    0.13843161, 0.14126329, 0.14412847, 0.14702727,
    0.14995979, 0.15292615, 0.15592647, 0.15896083,
    0.16202937, 0.1651322, 0.1682694, 0.17144111,
    0.1746474, 0.17788842, 0.18116425, 0.18447499,
    0.18782078, 0.19120169, 0.19461784, 0.19806932,
    0.20155625, 0.20507874, 0.20863687, 0.21223076,
    0.2158605, 0.2195262, 0.22322796, 0.22696587,
    0.23074006, 0.23455058, 0.23839757, 0.24228112,
    0.24620132, 0.25015828, 0.2541521, 0.25818285,
    0.26225066, 0.2663556, 0.2704978, 0.2746773,
    0.27889428, 0.28314874, 0.28744084, 0.29177064,
    0.29613826, 0.30054379, 0.3049873, 0.30946892,
    0.31398872, 0.31854677, 0.3231432, 0.3277781,
    0.33245152, 0.33716363, 0.34191442, 0.34670407,
    0.3515326, 0.35640013, 0.3613068, 0.3662526,
    0.3712377, 0.37626213, 0.38132602, 0.38642943,
    0.39157248, 0.39675522, 0.40197778, 0.4072402,
    0.4125426, 0.41788507, 0.42326766, 0.4286905,
    0.43415365, 0.43965718, 0.4452012, 0.4507858,
    0.45641103, 0.462077, 0.4677838, 0.47353148,
    0.47932017, 0.48514995, 0.49102086, 0.49693298,
    0.5028865, 0.50888133, 0.5149177, 0.52099556,
    0.5271151, 0.5332764, 0.5394795, 0.54572445,
    0.55201143, 0.5583404, 0.5647115, 0.57112485,
    0.57758045, 0.58407843, 0.59061885, 0.59720176,
    0.60382736, 0.61049557, 0.6172066, 0.6239604,
    0.63075715, 0.63759685, 0.6444797, 0.65140563,
    0.65837485, 0.6653873, 0.67244315, 0.6795425,
    0.6866853, 0.69387174, 0.7011019, 0.70837575,
    0.7156935, 0.7230551, 0.73046076, 0.7379104,
    0.7454042, 0.7529422, 0.7605245, 0.76815116,
    0.7758222, 0.7835378, 0.7912979, 0.7991027,
    0.80695224, 0.8148466, 0.82278574, 0.8307699,
    0.838799, 0.8468732, 0.8549926, 0.8631572,
    0.8713671, 0.8796224, 0.8879231, 0.8962694,
    0.9046612, 0.91309863, 0.92158186, 0.9301109,
    0.9386857, 0.9473065, 0.9559733, 0.9646863,
    0.9734453, 0.9822506, 0.9911021, 1.0,
];

/// Convert one linear channel back to non-linear sRGB, for display and tests.
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A non-premultiplied color in unbounded linear light.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 };
    pub const BLACK: Color = Color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
    pub const WHITE: Color = Color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };

    /// Build from linear components, which may exceed 1.0.
    pub const fn linear(r: f32, g: f32, b: f32, a: f32) -> Self {
        Color { r, g, b, a }
    }

    /// Build from a `0xRRGGBB` sRGB literal, the form a theme is written in.
    pub const fn hex(v: u32) -> Self {
        Color {
            r: SRGB_TO_LINEAR[((v >> 16) & 0xff) as usize],
            g: SRGB_TO_LINEAR[((v >> 8) & 0xff) as usize],
            b: SRGB_TO_LINEAR[(v & 0xff) as usize],
            a: 1.0,
        }
    }

    /// Build from a `0xAARRGGBB` sRGB literal.
    pub const fn hexa(v: u32) -> Self {
        Color {
            r: SRGB_TO_LINEAR[((v >> 16) & 0xff) as usize],
            g: SRGB_TO_LINEAR[((v >> 8) & 0xff) as usize],
            b: SRGB_TO_LINEAR[(v & 0xff) as usize],
            a: ((v >> 24) & 0xff) as f32 / 255.0,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Color { a, ..self }
    }

    /// Scale the light this color emits or reflects.
    ///
    /// Values above 1.0 push a color past diffuse white, which is how an
    /// emissive element is made to exceed the rest of the scene rather than
    /// merely being the brightest thing that still fits in the display range.
    pub fn scale(self, k: f32) -> Self {
        Color { r: self.r * k, g: self.g * k, b: self.b * k, a: self.a }
    }

    /// Reduce brightness by dividing the light by `1 + factor`.
    ///
    /// Working in linear light means this is a physical statement about how
    /// much less light leaves the surface, not a manipulation of an encoded
    /// value, so `darker(1.0)` really is half.
    pub fn darker(self, factor: f32) -> Self {
        self.scale(1.0 / (1.0 + factor))
    }

    /// Increase brightness by multiplying the light by `1 + factor`.
    ///
    /// This may take the result above 1.0, which is deliberate and is not
    /// clamped.
    pub fn brighter(self, factor: f32) -> Self {
        self.scale(1.0 + factor)
    }

    /// Multiply the alpha channel by `1 - factor`.
    pub fn transparentize(self, factor: f32) -> Self {
        Color { a: (self.a * (1.0 - factor)).clamp(0.0, 1.0), ..self }
    }

    pub fn lerp(self, other: Color, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        Color {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }

    /// Rec. 709 relative luminance, in the same unbounded units as the
    /// channels. 1.0 is diffuse white.
    pub fn luminance(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    /// Whether any channel exceeds diffuse white, and so needs headroom the
    /// display may not have.
    pub fn is_over_white(self) -> bool {
        self.r > 1.0 || self.g > 1.0 || self.b > 1.0
    }

    /// Encode to eight-bit sRGB, clamping. For display and for tests; the
    /// renderer never does this, the output transform does.
    pub fn to_srgb8(self) -> [u8; 4] {
        let q = |c: f32| (linear_to_srgb(c.clamp(0.0, 1.0)) * 255.0 + 0.5) as u8;
        [q(self.r), q(self.g), q(self.b), (self.a.clamp(0.0, 1.0) * 255.0 + 0.5) as u8]
    }

    /// The largest channel, which is the factor by which this color exceeds
    /// diffuse white.
    pub fn over_white_factor(self) -> f32 {
        self.r.max(self.g).max(self.b).max(1.0)
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a shape's interior is filled.
///
/// Every gradient in the UIs seen so far is a vertical two-stop, so the
/// gradient case is deliberately not a general stop list. Widening this is a
/// change to one enum and its shader, and should be resisted until something
/// needs it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Brush {
    Solid(Color),
    /// A two-stop linear gradient, interpolated in linear light. `angle_deg`
    /// follows the CSS convention: 0 points up, 90 right, 180 down.
    Linear { angle_deg: f32, from: Color, to: Color },
}

impl Brush {
    pub const NONE: Brush = Brush::Solid(Color::TRANSPARENT);

    pub fn vertical(from: Color, to: Color) -> Self {
        Brush::Linear { angle_deg: 180.0, from, to }
    }

    pub fn is_invisible(&self) -> bool {
        match self {
            Brush::Solid(c) => c.a <= 0.0,
            Brush::Linear { from, to, .. } => from.a <= 0.0 && to.a <= 0.0,
        }
    }

    /// Whether this brush needs display headroom above diffuse white.
    pub fn is_over_white(&self) -> bool {
        match self {
            Brush::Solid(c) => c.is_over_white(),
            Brush::Linear { from, to, .. } => from.is_over_white() || to.is_over_white(),
        }
    }
}

impl From<Color> for Brush {
    fn from(c: Color) -> Self {
        Brush::Solid(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn hex_round_trips_through_srgb() {
        for hex in [0x262626u32, 0x4fc3f7, 0xff8a65, 0xaed581, 0x101014, 0x9898a8, 0xffffff, 0x000000] {
            let c = Color::hex(hex);
            let [r, g, b, _] = c.to_srgb8();
            let back = ((r as u32) << 16) | ((g as u32) << 8) | b as u32;
            assert_eq!(back, hex, "{hex:#08x} did not survive the round trip");
        }
    }

    #[test]
    fn hex_decodes_to_linear_not_encoded_values() {
        // Mid grey in sRGB is a long way below half the light.
        let c = Color::hex(0x808080);
        assert!(close(c.r, 0.2158), "{}", c.r);
    }

    #[test]
    fn white_is_unity_and_black_is_zero() {
        assert!(close(Color::hex(0xffffff).r, 1.0));
        assert!(close(Color::hex(0x000000).r, 0.0));
    }

    #[test]
    fn darker_halves_the_light() {
        let c = Color::hex(0xffffff).darker(1.0);
        assert!(close(c.r, 0.5), "{}", c.r);
    }

    #[test]
    fn brighter_goes_past_white_without_clamping() {
        let c = Color::hex(0xffffff).brighter(3.0);
        assert!(close(c.r, 4.0), "{}", c.r);
        assert!(c.is_over_white());
        assert!(close(c.over_white_factor(), 4.0));
        // Encoding for display is where clamping happens, and only there.
        assert_eq!(c.to_srgb8(), [255, 255, 255, 255]);
    }

    #[test]
    fn scale_is_the_emissive_knob() {
        let c = Color::hex(0x4fc3f7).scale(6.0);
        assert!(c.is_over_white());
        assert!(close(c.luminance(), Color::hex(0x4fc3f7).luminance() * 6.0));
    }

    #[test]
    fn alpha_is_coverage_and_stays_bounded() {
        let c = Color::hex(0xffffff).brighter(9.0).with_alpha(0.5);
        assert_eq!(c.a, 0.5);
        assert_eq!(c.to_srgb8()[3], 128);
    }

    #[test]
    fn luminance_weights_green_most() {
        assert!(Color::linear(0.0, 1.0, 0.0, 1.0).luminance() > Color::linear(1.0, 0.0, 0.0, 1.0).luminance());
        assert!(close(Color::WHITE.luminance(), 1.0));
    }

    #[test]
    fn an_over_white_gradient_is_flagged() {
        let b = Brush::vertical(Color::hex(0x202020), Color::hex(0xffffff).scale(3.0));
        assert!(b.is_over_white());
        assert!(!Brush::vertical(Color::hex(0x202020), Color::hex(0xffffff)).is_over_white());
    }
}
