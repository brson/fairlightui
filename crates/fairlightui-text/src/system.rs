//! Finding a font on the machine.
//!
//! A list of likely paths rather than fontconfig, which is a dependency this
//! crate does not want yet and which would not help on Windows anyway. Callers
//! that care about a specific face should load it by path.

use crate::{Font, Shaper};

/// Paths tried in order, first hit wins.
pub const CANDIDATES: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    "/System/Library/Fonts/Helvetica.ttc",
    "C:\\Windows\\Fonts\\segoeui.ttf",
];

/// The first font found, if any.
pub fn find_font() -> Option<Font> {
    Font::find_any(CANDIDATES)
}

/// A shaper over [`find_font`], for measuring during layout.
pub fn shaper() -> Option<Shaper> {
    find_font().map(Shaper::new)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_font_is_none_rather_than_a_panic() {
        assert!(crate::Font::find_any(&["/nonexistent/nope.ttf"]).is_none());
    }
}
