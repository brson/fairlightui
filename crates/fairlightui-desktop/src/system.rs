//! What the system says of its reader, where the `system` feature lets the
//! host ask: see `fairlightui-system`.

/// The reader's text scale as the system says it, if it says one and the
/// host may ask.
pub fn text_scale() -> Option<f32> {
    #[cfg(feature = "system")]
    let said = fairlightui_system::text_scale();
    #[cfg(not(feature = "system"))]
    let said = None;
    said
}
