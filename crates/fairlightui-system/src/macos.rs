//! The body text style's size, against the 13 points it is by default.
//!
//! What a Mac app's preferred fonts are drawn at, and so what text sizes it
//! as the system's own apps are; where the system lets its reader choose a
//! size, this is where an app that follows it is told.

use objc2_app_kit::{NSFont, NSFontTextStyleBody};
use objc2_foundation::NSDictionary;

/// The body style's size at the default text size.
const BODY: f32 = 13.0;

pub fn text_scale() -> Option<f32> {
    // SAFETY: AppKit's constant, which it never writes; and an empty
    // dictionary is options of the right type.
    let font = unsafe { NSFont::preferredFontForTextStyle_options(NSFontTextStyleBody, &NSDictionary::new()) };
    Some(font.pointSize() as f32 / BODY)
}
