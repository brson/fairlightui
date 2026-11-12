//! Finding a font on the machine. **Opt-in; the default is [`crate::bundled`].**
//!
//! Kept for the cases that genuinely want the host's idea of a UI font -- a
//! desktop app matching its desktop, or a user substituting a face. It is the
//! wrong default for anything whose geometry is pinned by a test or shipped
//! into someone else's process, because layout is computed from metrics and
//! these paths resolve differently on every machine.
//!
//! A list of likely paths rather than fontconfig, which is a dependency this
//! crate does not want and which would not help on Windows anyway. The list is
//! best-effort and known incomplete: Fedora, for one, installs DejaVu under a
//! package-named directory that is not the Debian path. That incompleteness is
//! survivable precisely because nothing depends on it by default.
//!
//! Callers that care about a specific face should load it by path with
//! [`Font::load`].

use crate::{Font, Shaper};

/// Paths tried in order, first hit wins.
pub const CANDIDATES: &[&str] = &[
    // Debian and Ubuntu.
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    // Fedora and RHEL.
    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
    "/usr/share/fonts/liberation-sans-fonts/LiberationSans-Regular.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    // Arch.
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    // macOS.
    "/System/Library/Fonts/Helvetica.ttc",
    "/Library/Fonts/Arial.ttf",
    // Windows.
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "C:\\Windows\\Fonts\\arial.ttf",
];

/// The first font found, if any.
pub fn find_font() -> Option<Font> {
    Font::find_any(CANDIDATES)
}

/// A shaper over [`find_font`], for measuring during layout.
///
/// Only the proportional face is looked up; mono text still uses
/// [`crate::bundled::mono`].
pub fn shaper() -> Option<Shaper> {
    find_font().map(|sans| Shaper::new(sans, crate::bundled::mono()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_font_is_none_rather_than_a_panic() {
        assert!(crate::Font::find_any(&["/nonexistent/nope.ttf"]).is_none());
    }

    #[test]
    fn the_candidate_list_is_absolute_paths() {
        for p in super::CANDIDATES {
            assert!(
                p.starts_with('/') || p.contains(":\\"),
                "{p} is relative, so it would resolve against the working directory"
            );
        }
    }
}
