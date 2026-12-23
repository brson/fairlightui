//! What the viewer's panels -- the sidebar, the browser and the mark -- have
//! in common: where their documents are, the scale they are drawn at, and
//! the values their Rust writes into them.

use std::path::PathBuf;
use std::sync::Arc;

use fairlightui_core::text::Str;
use fairlightui_lang::Value;

/// How much larger than its own units a panel's document is drawn at a UI
/// scale of one.
///
/// The uilib controls are written against a seven-pixel label and the
/// panels' labels are ten, so the documents are written at seven tenths of
/// their size on screen and drawn up to it, `--ui-scale` on top.
pub const SCALE: f32 = 10.0 / 7.0;

/// Logical pixels per unit of a panel's document at UI scale `ui`.
pub fn scale(ui: f32) -> f32 {
    SCALE * ui
}

/// Logical pixels across a panel takes that is `width` of its units wide at
/// panel zoom one, at UI scale `ui` and panel zoom `zoom`.
///
/// The panel zoom leaves the room a panel takes alone and draws its contents
/// larger in it, so they are laid out in less of their own units -- but
/// never fewer than `narrowest`, below which they no longer fit. Past that
/// the panel grows instead.
pub fn across(width: f32, narrowest: f32, ui: f32, zoom: f32) -> f32 {
    width.max(narrowest * zoom) * scale(ui)
}

/// The panels' documents, embedded, as `crates/fairlightui-inspector/src/<name>`.
pub static FILES: fairlightui_vio::Table = include!(concat!(env!("OUT_DIR"), "/panels.rs"));

/// Where a panel's document is: beside this file, among the resources.
pub fn path(file: &str) -> PathBuf {
    PathBuf::from("@res/crates/fairlightui-inspector/src").join(file)
}

/// The files a panel is read from: the standard ones, with the panels among
/// the resources.
pub fn files() -> Result<fairlightui_vio::DynFs, String> {
    fairlightui_lang::files::standard_with(&[FILES]).map_err(|e| format!("the working directory: {e}"))
}

/// A record value of `fields`, for a model slot.
pub fn record(fields: &[(&str, Value)]) -> Value {
    let fields: Vec<(String, Value)> = fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect();
    Value::Record(Arc::from(fields))
}

/// A text value, for a model slot.
pub fn text(s: &str) -> Value {
    Value::Str(Str::from(s.to_string()))
}
