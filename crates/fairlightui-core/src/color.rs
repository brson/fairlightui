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

    /// The colour of OKLCH lightness `l`, chroma `c` and hue `h` in degrees,
    /// as the nearest eight-bit sRGB colour that is.
    ///
    /// `l` is held to 0 to 1. A colour the display cannot show gives up
    /// chroma until it can, keeping its lightness and hue, as CSS's gamut
    /// mapping does. Rounding to eight bits is what makes a colour written
    /// this way exactly the hex literal it rounds to, so that one at the
    /// albedo ceiling, `#f3dc30`, is not a hair over it.
    ///
    /// Panics on a chroma that is infinite or not a number, which gives up
    /// chroma forever: the language refuses one before it gets here.
    pub fn oklch(l: f32, c: f32, h: f32) -> Color {
        assert!(c.is_finite(), "an OKLCH chroma is finite, not {c}");
        let v = gamut_mapped(l.clamp(0.0, 1.0), c.max(0.0), h);
        let [r, g, b, _] = Color::linear(v[0], v[1], v[2], 1.0).to_srgb8();
        Color::hex(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }

    /// OKLCH lightness, chroma and hue in degrees, from 0 to 360. A grey's
    /// hue is 0.
    pub fn to_oklch(self) -> [f32; 3] {
        let [l, a, b] = oklab([self.r, self.g, self.b]);
        let c = (a * a + b * b).sqrt();
        let h = if c < GREY { 0.0 } else { b.atan2(a).to_degrees().rem_euclid(360.0) };
        [l, c, h]
    }

    /// This colour with its OKLCH lightness moved by `by`, held to 0 to 1:
    /// lighter for a positive `by` and darker for a negative one, of the
    /// same chroma and hue as far as the display can show them. See
    /// [`Color::oklch`].
    pub fn lightened(self, by: f32) -> Color {
        let [l, c, h] = self.to_oklch();
        Color::oklch(l + by, c, h)
    }

    /// This colour with its OKLCH chroma moved by `by`, held to no less than
    /// 0: more saturated for a positive `by` and less for a negative one, of
    /// the same lightness and hue as far as the display can show them. See
    /// [`Color::oklch`]. A grey stays as it is, having no hue to be more of.
    ///
    /// Panics on a `by` that is infinite or not a number, as `oklch` does on
    /// such a chroma: the language refuses one before it gets here.
    pub fn saturated(self, by: f32) -> Color {
        let [l, c, h] = self.to_oklch();
        assert!(by.is_finite(), "an OKLCH chroma moves by a finite amount, not {by}");
        Color::oklch(l, if c < GREY { 0.0 } else { c + by }, h)
    }

    /// This colour as a metal can be: its OKLCH lightness moved, as little as
    /// will do, until its brightest channel is from [`METAL_BASE_FLOOR`] to
    /// [`ALBEDO_CEILING`], of the same hue and as much of its chroma as the
    /// display shows at that lightness. See [`Color::oklch`].
    ///
    /// A colour already in that range is returned as it is. Black, having no
    /// hue, is the grey at the floor.
    ///
    /// [`METAL_BASE_FLOOR`]: crate::lighting::METAL_BASE_FLOOR
    /// [`ALBEDO_CEILING`]: crate::lighting::ALBEDO_CEILING
    pub fn as_metal(self) -> Color {
        use crate::lighting::{ALBEDO_CEILING, METAL_BASE_FLOOR};
        let brightest = |c: Color| c.r.max(c.g).max(c.b);
        let m = brightest(self);
        if (METAL_BASE_FLOOR..=ALBEDO_CEILING).contains(&m) {
            return self;
        }
        let [l, c, h] = self.to_oklch();
        // A grey is built as one, since OKLCH's rounding would tint it.
        let at = |l: f32| {
            if c < GREY {
                let [v, ..] = Color::linear(l * l * l, 0.0, 0.0, 1.0).to_srgb8();
                Color::hex((v as u32) * 0x010101)
            } else {
                Color::oklch(l, c, h)
            }
        };
        // The brightest channel rises with the lightness, so a bisection
        // finds where it crosses the bound. The end kept is always on the
        // right side of it, rounding to eight bits included.
        let (mut lo, mut hi) = if m < METAL_BASE_FLOOR { (l, 1.0) } else { (0.0, l) };
        let fits = |c: Color| if m < METAL_BASE_FLOOR { brightest(c) >= METAL_BASE_FLOOR } else { brightest(c) <= ALBEDO_CEILING };
        for _ in 0..32 {
            let mid = (lo + hi) / 2.0;
            match (fits(at(mid)), m < METAL_BASE_FLOOR) {
                (true, true) | (false, false) => hi = mid,
                (false, true) | (true, false) => lo = mid,
            }
        }
        if m < METAL_BASE_FLOOR { at(hi) } else { at(lo) }
    }

    /// The colour `t` of the way from this one to `other`, in OKLab, where
    /// halfway looks halfway. See [`Color::oklch`].
    pub fn mixed(self, other: Color, t: f32) -> Color {
        let (p, q) = (oklab([self.r, self.g, self.b]), oklab([other.r, other.g, other.b]));
        let [l, a, b] = [0, 1, 2].map(|i| p[i] + (q[i] - p[i]) * t);
        let c = (a * a + b * b).sqrt();
        Color::oklch(l, c, b.atan2(a).to_degrees())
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

/// The OKLCH chroma below which a colour is a grey, whose hue is only
/// rounding: an eight-bit colour that is not a grey has far more.
const GREY: f32 = 1e-4;

/// The linear sRGB colour, each channel 0 to 1, nearest OKLCH `l`, `c` and
/// `h` in degrees: CSS Color 4's gamut mapping.
///
/// One a hair outside is clipped, since clipping it moves it less than can
/// be seen: a just noticeable difference in OKLab, 0.02. One further out
/// gives up chroma, by bisection, to the most that clips to within that.
/// Bisecting on whether it fits alone is not enough: near a corner of the
/// gamut, less chroma at the same lightness and hue can be further out, and
/// a pure blue rounded to four places came back a different blue.
fn gamut_mapped(l: f32, c: f32, h: f32) -> [f32; 3] {
    const JND: f32 = 0.02;
    const EPSILON: f32 = 1e-4;
    let (sin, cos) = h.to_radians().sin_cos();
    let at = |c: f32| from_oklab([l, c * cos, c * sin]);
    let fits = |v: [f32; 3]| v.iter().all(|x| (0.0..=1.0).contains(x));
    let clip = |v: [f32; 3]| v.map(|x| x.clamp(0.0, 1.0));
    let apart = |p: [f32; 3], q: [f32; 3]| {
        let (p, q) = (oklab(p), oklab(q));
        ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2)).sqrt()
    };
    let asked = at(c);
    if fits(asked) {
        return asked;
    }
    if l >= 1.0 {
        return [1.0; 3];
    }
    if l <= 0.0 {
        return [0.0; 3];
    }
    let clipped = clip(asked);
    if apart(clipped, asked) < JND {
        return clipped;
    }
    let (mut lo, mut hi, mut lo_fits) = (0.0, c, true);
    while hi - lo > EPSILON {
        let mid = (lo + hi) / 2.0;
        let now = at(mid);
        if lo_fits && fits(now) {
            lo = mid;
            continue;
        }
        let clipped = clip(now);
        let e = apart(clipped, now);
        if e < JND {
            if JND - e < EPSILON {
                return clipped;
            }
            lo_fits = false;
            lo = mid;
        } else {
            hi = mid;
        }
    }
    clip(at(lo))
}

/// OKLab of a linear sRGB colour: Björn Ottosson's, 2020.
fn oklab([r, g, b]: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_47 * r + 0.536_332_55 * g + 0.051_445_99 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Linear sRGB of an OKLab colour, unclamped.
fn from_oklab([l, a, b]: [f32; 3]) -> [f32; 3] {
    let l_ = (l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m_ = (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s_ = (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [
        4.076_741_7 * l_ - 3.307_711_6 * m_ + 0.230_969_94 * s_,
        -1.268_438 * l_ + 2.609_757_4 * m_ - 0.341_319_38 * s_,
        -0.004_196_086_3 * l_ - 0.703_418_6 * m_ + 1.707_614_7 * s_,
    ]
}

#[cfg(test)]
mod tests {
    /// Every eight-bit sRGB colour of a coarse grid comes back from its
    /// OKLCH exactly, so a hex literal rewritten as `oklch`, its lightness
    /// and chroma to five places and its hue to three, is the same colour.
    /// Four is not enough near nothing of a channel, where sRGB is steep.
    #[test]
    fn a_hex_colour_survives_the_trip_through_oklch() {
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(51) {
                    let hex = (r << 16) | (g << 8) | b;
                    let [l, c, h] = Color::hex(hex).to_oklch();
                    let round = |x: f32, k: f32| (x * k).round() / k;
                    let back = Color::oklch(round(l, 1e5), round(c, 1e5), round(h, 1e3));
                    assert_eq!(back, Color::hex(hex), "#{hex:06x}");
                    assert_eq!(Color::hex(hex).lightened(0.0), Color::hex(hex), "#{hex:06x}");
                    assert_eq!(Color::hex(hex).saturated(0.0), Color::hex(hex), "#{hex:06x}");
                }
            }
        }
    }

    #[test]
    fn oklch_gives_up_chroma_to_fit_and_keeps_its_lightness() {
        let c = Color::oklch(0.7, 0.4, 150.0);
        assert!(!c.is_over_white());
        let [l, chroma, h] = c.to_oklch();
        // Within what can be seen of what was asked, which is what CSS's
        // mapping promises once it gives up chroma.
        assert!((l - 0.7).abs() < 0.02, "{l}");
        assert!(chroma < 0.4 && chroma > 0.1, "{chroma}");
        assert!((h - 150.0).abs() < 5.0, "{h}");
    }

    #[test]
    fn lightening_and_mixing_move_lightness_as_asked() {
        let red = Color::hex(0xf35256);
        let [l, ..] = red.to_oklch();
        // Within a just noticeable difference, which is what the gamut
        // mapping may move a colour it clips.
        for by in [0.05, 0.1, 0.2, -0.1, -0.2] {
            let now = red.lightened(by).to_oklch()[0];
            assert!((now - (l + by)).abs() < 0.02, "{by}: {now}");
        }
        assert_eq!(red.lightened(2.0), Color::hex(0xffffff));
        assert_eq!(red.lightened(-2.0), Color::hex(0x000000));
        let (black, white) = (Color::hex(0x000000), Color::hex(0xffffff));
        assert_eq!(black.mixed(white, 0.0), black);
        assert_eq!(black.mixed(white, 1.0), white);
        let mid = black.mixed(white, 0.5).to_oklch()[0];
        assert!((mid - 0.5).abs() < 0.02, "{mid}");
    }

    #[test]
    fn saturating_moves_chroma_as_asked_and_keeps_the_rest() {
        let brown = Color::hex(0xb67c55);
        let [l, c, h] = brown.to_oklch();
        for by in [0.03, 0.05, -0.03, -0.06] {
            let [l2, c2, h2] = brown.saturated(by).to_oklch();
            assert!((c2 - (c + by)).abs() < 0.005, "{by}: {c2}");
            assert!((l2 - l).abs() < 0.005, "{by}: {l2}");
            assert!((h2 - h).abs() < 5.0, "{by}: {h2}");
        }
        // Past none is the grey of its lightness, and past what the display
        // shows is the most it does.
        let [r, g, b, _] = brown.saturated(-1.0).to_srgb8();
        assert!(r == g && g == b, "{r} {g} {b}");
        let most = brown.saturated(1.0);
        assert!((most.to_oklch()[0] - l).abs() < 0.02);
        assert!(most.to_oklch()[1] > c + 0.05);
    }

    /// Every eight-bit colour comes out as a metal can be, one already so
    /// unchanged, and none further than it had to go.
    #[test]
    fn as_metal_brings_every_colour_into_a_metals_range() {
        use crate::lighting::{ALBEDO_CEILING, METAL_BASE_FLOOR};
        let brightest = |c: Color| c.r.max(c.g).max(c.b);
        for hex in (0..=0xffffffu32).step_by(0x010307) {
            let c = Color::hex(hex);
            let m = c.as_metal();
            let b = brightest(m);
            assert!((METAL_BASE_FLOOR..=ALBEDO_CEILING).contains(&b), "#{hex:06x} gives {b}");
            if (METAL_BASE_FLOOR..=ALBEDO_CEILING).contains(&brightest(c)) {
                assert_eq!(m, c, "#{hex:06x} was a metal already");
            } else {
                // Within a few eight-bit steps of the bound it was held to.
                let bound = if brightest(c) < METAL_BASE_FLOOR { METAL_BASE_FLOOR } else { ALBEDO_CEILING };
                assert!((b - bound).abs() < 0.03, "#{hex:06x} gives {b}, far past {bound}");
            }
        }
    }

    #[test]
    fn as_metal_keeps_the_hue_and_makes_black_a_grey() {
        let [r, g, b, _] = Color::hex(0x000000).as_metal().to_srgb8();
        assert_eq!([r, g, b], [0xbc; 3]);
        let blue = Color::hex(0x1a3a8a);
        let h = blue.to_oklch()[2];
        let [_, c2, h2] = blue.as_metal().to_oklch();
        assert!(c2 > 0.05, "{c2}");
        assert!((h2 - h).abs() < 5.0, "{h} became {h2}");
        let [r, g, b, _] = Color::hex(0xffffff).as_metal().to_srgb8();
        assert!(r == g && g == b && r <= 0xf3, "{r} {g} {b}");
    }

    /// A grey has no hue, so more chroma would be of a hue nobody chose.
    #[test]
    fn a_grey_does_not_saturate() {
        for v in 0..=255u32 {
            let grey = Color::hex(v << 16 | v << 8 | v);
            for by in [-0.2, 0.0, 0.2, 1.0] {
                assert_eq!(grey.saturated(by), grey, "{v} by {by}");
            }
        }
        // The faintest tint is not one.
        let tint = Color::hex(0xfffffe);
        assert!(tint.saturated(0.1).to_oklch()[1] > 0.05);
    }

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
