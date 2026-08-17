//! Colors and fill brushes.
//!
//! Components are non-linear sRGB in the range 0 to 1, which is what the
//! `.slint` sources being ported are written in. Conversion to linear light
//! happens in the shader, not here.

/// A non-premultiplied sRGB color with alpha.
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

    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Color { r, g, b, a }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Color { r, g, b, a: 1.0 }
    }

    /// Build a color from a `0xRRGGBB` literal, the form `.slint` uses.
    pub const fn hex(v: u32) -> Self {
        Color {
            r: ((v >> 16) & 0xff) as f32 / 255.0,
            g: ((v >> 8) & 0xff) as f32 / 255.0,
            b: (v & 0xff) as f32 / 255.0,
            a: 1.0,
        }
    }

    /// Build a color from a `0xAARRGGBB` literal.
    pub const fn hexa(v: u32) -> Self {
        Color {
            r: ((v >> 16) & 0xff) as f32 / 255.0,
            g: ((v >> 8) & 0xff) as f32 / 255.0,
            b: (v & 0xff) as f32 / 255.0,
            a: ((v >> 24) & 0xff) as f32 / 255.0,
        }
    }

    pub fn with_alpha(self, a: f32) -> Self {
        Color { a, ..self }
    }

    /// Reduce brightness by dividing the HSV value by `1 + factor`.
    ///
    /// This reproduces Slint's `Color::darker` exactly, so ported themes keep
    /// their colors.
    pub fn darker(self, factor: f32) -> Self {
        let (h, s, v) = self.to_hsv();
        Color::from_hsv(h, s, v / (1.0 + factor), self.a)
    }

    /// Increase brightness by multiplying the HSV value by `1 + factor`.
    ///
    /// This reproduces Slint's `Color::brighter` exactly.
    pub fn brighter(self, factor: f32) -> Self {
        let (h, s, v) = self.to_hsv();
        Color::from_hsv(h, s, v * (1.0 + factor), self.a)
    }

    /// Multiply the alpha channel by `1 - factor`, as Slint's `transparentize`.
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

    /// Hue in degrees, saturation and value in the range 0 to 1.
    pub fn to_hsv(self) -> (f32, f32, f32) {
        let max = self.r.max(self.g).max(self.b);
        let min = self.r.min(self.g).min(self.b);
        let d = max - min;
        let h = if d == 0.0 {
            0.0
        } else if max == self.r {
            60.0 * (((self.g - self.b) / d) % 6.0)
        } else if max == self.g {
            60.0 * ((self.b - self.r) / d + 2.0)
        } else {
            60.0 * ((self.r - self.g) / d + 4.0)
        };
        let h = if h < 0.0 { h + 360.0 } else { h };
        let s = if max == 0.0 { 0.0 } else { d / max };
        (h, s, max)
    }

    pub fn from_hsv(h: f32, s: f32, v: f32, a: f32) -> Self {
        let v = v.clamp(0.0, 1.0);
        let s = s.clamp(0.0, 1.0);
        let c = v * s;
        let hp = (h.rem_euclid(360.0)) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r1, g1, b1) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = v - c;
        Color { r: r1 + m, g: g1 + m, b: b1 + m, a }
    }

    pub fn to_rgba8(self) -> [u8; 4] {
        let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        [q(self.r), q(self.g), q(self.b), q(self.a)]
    }
}

/// How a shape's interior is filled.
///
/// Every gradient in the UIs being ported is a vertical two-stop, so the
/// gradient case is deliberately not a general stop list. Widening this is a
/// change to one enum and its shader, and should be resisted until something
/// actually needs it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Brush {
    Solid(Color),
    /// A two-stop linear gradient. `angle_deg` follows the CSS and `.slint`
    /// convention: 0 points up, 90 points right, 180 points down.
    Linear { angle_deg: f32, from: Color, to: Color },
}

impl Brush {
    pub const NONE: Brush = Brush::Solid(Color::TRANSPARENT);

    /// The `@linear-gradient(180deg, from, to)` case, which is every gradient
    /// in the compressor UI.
    pub fn vertical(from: Color, to: Color) -> Self {
        Brush::Linear { angle_deg: 180.0, from, to }
    }

    pub fn is_invisible(&self) -> bool {
        match self {
            Brush::Solid(c) => c.a <= 0.0,
            Brush::Linear { from, to, .. } => from.a <= 0.0 && to.a <= 0.0,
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
    fn hex_matches_slint_literal() {
        let c = Color::hex(0x262626);
        assert_eq!(c.to_rgba8(), [0x26, 0x26, 0x26, 0xff]);
    }

    #[test]
    fn hsv_round_trips() {
        for hex in [0x4fc3f7u32, 0xff8a65, 0xaed581, 0x101014, 0x9898a8, 0xffffff, 0x000000] {
            let c = Color::hex(hex);
            let (h, s, v) = c.to_hsv();
            let back = Color::from_hsv(h, s, v, c.a);
            assert_eq!(back.to_rgba8(), c.to_rgba8(), "round trip failed for {hex:#08x}");
        }
    }

    #[test]
    fn darker_divides_hsv_value() {
        // This is the definition Slint uses; the compressor theme calls
        // `.darker(0.5)` on the meter background and `.darker(0.3)` on the
        // detent dots, so the arithmetic has to agree.
        let c = Color::hex(0x808080);
        let (_, _, v) = c.to_hsv();
        let (_, _, v2) = c.darker(0.5).to_hsv();
        assert!(close(v2, v / 1.5), "{v2} vs {}", v / 1.5);
    }

    #[test]
    fn brighter_multiplies_hsv_value() {
        let c = Color::hex(0x404040);
        let (_, _, v) = c.to_hsv();
        let (_, _, v2) = c.brighter(0.5).to_hsv();
        assert!(close(v2, v * 1.5));
    }

    #[test]
    fn value_saturates_rather_than_wrapping() {
        let c = Color::hex(0xf0f0f0).brighter(4.0);
        assert_eq!(c.to_rgba8(), [255, 255, 255, 255]);
    }
}
