//! Dynamic Type: the body text style's size, against the 17 points it is at
//! the default size, Large. Settings' Text Size and the accessibility sizes
//! move it from 14 to 53.

use objc2_ui_kit::{UIFont, UIFontTextStyleBody};

/// The body style's size at the default content size category.
const BODY: f32 = 17.0;

pub fn text_scale() -> Option<f32> {
    // SAFETY: UIKit's constant, which it never writes; and a font's size is
    // a plain read.
    let size = unsafe { UIFont::preferredFontForTextStyle(UIFontTextStyleBody).pointSize() };
    Some(size as f32 / BODY)
}
