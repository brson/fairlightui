//! The page's root font size, against the 16 pixels it is by default: what
//! a browser's text size, or a reader's style sheet, sets.

/// The root font size at the default text size.
const ROOT: f32 = 16.0;

pub fn text_scale() -> Option<f32> {
    let window = web_sys::window()?;
    let root = window.document()?.document_element()?;
    let style = window.get_computed_style(&root).ok()??;
    let size = style.get_property_value("font-size").ok()?;
    let px: f32 = size.strip_suffix("px")?.parse().ok()?;
    Some(px / ROOT)
}
