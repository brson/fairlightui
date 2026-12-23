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
    /// An angle, in degrees, the one unit an angle has.
    Deg,
    /// A time, in milliseconds, the one unit a time has.
    Ms,
    /// A length that follows the reader's text size: `7sp` is
    /// `7px * text_scale`.
    ///
    /// Only ever written. The parser makes it that product, so no value
    /// and no type is in it: it is pixels by the time anything reads it,
    /// and a literal is written back in it, which is all it is kept for.
    Sp,
}

impl Unit {
    /// Every unit a number can be written in, in the order a list of them is
    /// shown.
    pub const WRITTEN: [Unit; 6] = [Unit::Px, Unit::Pct, Unit::Db, Unit::Deg, Unit::Ms, Unit::Sp];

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
    /// Each quantity has one unit, so two numbers are one quantity just when
    /// they are in one unit.
    pub fn quantity(self) -> &'static str {
        match self {
            Unit::None => "a bare number",
            Unit::Px => "a length",
            Unit::Pct => "a percentage",
            Unit::Db => "a level in dB",
            Unit::Deg => "an angle",
            Unit::Ms => "a time",
            Unit::Sp => "a length",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Unit::None => "",
            Unit::Px => "px",
            Unit::Pct => "pct",
            Unit::Db => "db",
            Unit::Deg => "deg",
            Unit::Ms => "ms",
            Unit::Sp => "sp",
        }
    }

    /// The unit of what a number written in this one comes to: itself, but
    /// for `sp`, which comes to pixels.
    pub fn valued(self) -> Unit {
        match self {
            Unit::Sp => Unit::Px,
            u => u,
        }
    }

    /// Whether this is a length, which is what a box's measurements take.
    pub fn is_length(self) -> bool {
        matches!(self, Unit::Px | Unit::Pct)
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
    fn every_unit_reads_back_from_its_suffix() {
        for u in Unit::WRITTEN {
            assert_eq!(Unit::from_suffix(u.as_str()), Some(u));
        }
        assert_eq!(Unit::suffixes(), "px pct db deg ms sp");
    }
}
