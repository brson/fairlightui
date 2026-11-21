//! What a number is measured in.
//!
//! A number in a position that has a unit writes it, and a number in a
//! position that has none must not: `w = 200px` and `grow = 1`, never the
//! other way round. A bare number used to mean logical pixels wherever a
//! length was wanted, which is a rule a reader has to carry rather than
//! something a line tells them.
//!
//! Units survive arithmetic — `100px * 1.28` is `128px` — so a computed length
//! carries its unit from whichever operand had one and nothing has to be
//! written on it.

/// The suffix written onto a number's digits.
///
/// [`Unit::None`] is a quantity with no unit at all: a share, a ratio, a font
/// weight, a normalized position. It is not "pixels by default".
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    None,
    Px,
    Pct,
    Db,
    Deg,
    /// Radians, for an angle written the way `sin` and `cos` read one.
    Rad,
    /// Time, for how long something takes.
    Ms,
    S,
}

impl Unit {
    /// Every unit a number can be written in, in the order a list of them is
    /// shown.
    pub const WRITTEN: [Unit; 7] = [Unit::Px, Unit::Pct, Unit::Db, Unit::Deg, Unit::Rad, Unit::Ms, Unit::S];

    /// The suffix a literal was written with, or `None` for a word that is not
    /// a unit this language knows.
    pub fn from_suffix(s: &str) -> Option<Unit> {
        Unit::WRITTEN.into_iter().find(|u| u.as_str() == s)
    }

    /// Every suffix, space-separated, for a note that lists them.
    pub fn suffixes() -> String {
        Unit::WRITTEN.map(Unit::as_str).join(" ")
    }

    /// What the unit measures, in the words a diagnostic uses for it.
    ///
    /// Two units that read the same here are one quantity, and convert:
    /// `10deg - 1rad` is a difference of angles.
    pub fn quantity(self) -> &'static str {
        match self {
            Unit::None => "a bare number",
            Unit::Px => "a length",
            Unit::Pct => "a percentage",
            Unit::Db => "a level in dB",
            Unit::Deg | Unit::Rad => "an angle",
            Unit::Ms | Unit::S => "a time",
        }
    }

    /// Whether `self` and `other` measure the same thing.
    pub fn same_quantity(self, other: Unit) -> bool {
        self.quantity() == other.quantity()
    }

    /// `v`, measured in `self`, measured in `to` instead.
    ///
    /// The two are one quantity. A unit converted to itself is the number
    /// written, exactly, which is what keeps a rig's `30deg` thirty.
    pub fn convert(self, v: f32, to: Unit) -> f32 {
        match (self, to) {
            (a, b) if a == b => v,
            (Unit::Deg, Unit::Rad) => self.to_radians(v),
            (Unit::Rad, Unit::Deg) => self.to_degrees(v),
            (Unit::Ms, Unit::S) => v / 1000.0,
            (Unit::S, Unit::Ms) => v * 1000.0,
            (a, b) => panic!("{} and {} are not one quantity", a.quantity(), b.quantity()),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Unit::None => "",
            Unit::Px => "px",
            Unit::Pct => "pct",
            Unit::Db => "db",
            Unit::Deg => "deg",
            Unit::Rad => "rad",
            Unit::Ms => "ms",
            Unit::S => "s",
        }
    }

    pub fn is_time(self) -> bool {
        matches!(self, Unit::Ms | Unit::S)
    }

    /// The time in seconds, which is what a spring is measured in.
    pub fn to_seconds(self, v: f32) -> f32 {
        match self {
            Unit::Ms => v / 1000.0,
            _ => v,
        }
    }

    /// Whether this is a length, which is what a box's measurements take.
    pub fn is_length(self) -> bool {
        matches!(self, Unit::Px | Unit::Pct)
    }

    pub fn is_angle(self) -> bool {
        matches!(self, Unit::Deg | Unit::Rad)
    }

    /// The angle in radians, which is what every trigonometric function and
    /// the renderer's grain want.
    pub fn to_radians(self, v: f32) -> f32 {
        match self {
            Unit::Deg => v * std::f32::consts::PI / 180.0,
            _ => v,
        }
    }

    /// The angle in degrees, which is what the rig and a gradient hold.
    ///
    /// Not `to_radians(v).to_degrees()`: that round trip moves `30deg` to
    /// 30.000002, and a rig written in degrees should hold what was written.
    pub fn to_degrees(self, v: f32) -> f32 {
        match self {
            Unit::Rad => v.to_degrees(),
            _ => v,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suffix_that_is_not_a_unit_is_not_one() {
        assert_eq!(Unit::from_suffix("px"), Some(Unit::Px));
        assert_eq!(Unit::from_suffix("em"), None);
    }

    #[test]
    fn a_right_angle_is_a_right_angle_either_way() {
        let quarter = std::f32::consts::FRAC_PI_2;
        assert!((Unit::Deg.to_radians(90.0) - quarter).abs() < 1e-6);
        assert!((Unit::Rad.to_radians(quarter) - quarter).abs() < 1e-6);
        assert!((Unit::Rad.to_degrees(quarter) - 90.0).abs() < 1e-5);
    }

    #[test]
    fn every_unit_reads_back_from_its_suffix() {
        for u in Unit::WRITTEN {
            assert_eq!(Unit::from_suffix(u.as_str()), Some(u));
        }
        assert_eq!(Unit::suffixes(), "px pct db deg rad ms s");
    }

    #[test]
    fn units_of_one_quantity_convert() {
        assert!((Unit::Rad.convert(std::f32::consts::PI, Unit::Deg) - 180.0).abs() < 1e-4);
        assert_eq!(Unit::Deg.convert(30.0, Unit::Deg), 30.0);
        assert_eq!(Unit::S.convert(1.5, Unit::Ms), 1500.0);
        assert!(Unit::Deg.same_quantity(Unit::Rad));
        assert!(!Unit::Px.same_quantity(Unit::Pct));
    }

    #[test]
    fn an_angle_in_degrees_stays_the_number_written() {
        assert_eq!(Unit::Deg.to_degrees(30.0), 30.0);
        assert_eq!(Unit::Deg.to_degrees(-15.0), -15.0);
    }
}
