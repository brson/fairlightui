//! What the system says of its reader's preferences, asked of each platform.
//!
//! So far that is one thing: how much larger than designed the reader wants
//! text, which a document reads as `text_scale`. Each platform keeps it
//! somewhere of its own, and asking is this crate's whole business, so the
//! hosts ask here and nothing else in the toolkit knows how:
//!
//! | platform | where | one is |
//! | --- | --- | --- |
//! | Linux and the BSDs | the settings portal's `org.gnome.desktop.interface` `text-scaling-factor`, which GNOME publishes | 1.0 |
//! | Windows | `TextScaleFactor` in `HKCU\Software\Microsoft\Accessibility`, Settings' "Text size" | 100 |
//! | macOS | the body text style's size | 13 points |
//! | iOS | the body text style's size, which Dynamic Type sets | 17 points |
//! | Android | `Configuration.fontScale`, Settings' "Font size" | 1.0 |
//! | the web | the page's root font size, which the browser's text size sets | 16 pixels |
//!
//! `None` is the system saying nothing: no portal, a desktop that keeps no
//! such setting, a value never set. The reader's choice is then the default,
//! which a host takes to be one.
//!
//! A host depends on this crate through a `system` feature of its own, on by
//! default. An app that will not follow the system turns it off, and builds
//! none of this; one that follows it may still be told otherwise, as the
//! desktop's `--text-scale` does.

#[cfg(freedesktop)]
mod freedesktop;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "android")]
pub mod android;

#[cfg(freedesktop)]
use freedesktop as platform;
#[cfg(target_os = "ios")]
use ios as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(target_arch = "wasm32")]
use web as platform;
#[cfg(windows)]
use windows as platform;

/// A platform with nowhere to ask, as WASI.
#[cfg(not(any(freedesktop, target_os = "android", target_os = "ios", target_os = "macos", target_arch = "wasm32", windows)))]
mod platform {
    pub fn text_scale() -> Option<f32> {
        None
    }
}

/// How much larger than designed the system's reader wants text, if the
/// system says.
///
/// On Android, where it is the activity's to say, see [`android::text_scale`].
#[cfg(not(target_os = "android"))]
pub fn text_scale() -> Option<f32> {
    platform::text_scale().filter(|k| plausible(*k))
}

/// Whether `k` could be a text scale: positive and finite.
///
/// What a platform keeps is whatever was written there, and a factor of
/// zero would draw no text at all.
fn plausible(k: f32) -> bool {
    k.is_finite() && k > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_positive_finite_scale_is_one() {
        assert!(plausible(1.25));
        for k in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            assert!(!plausible(k), "{k}");
        }
    }

    /// Whatever this machine says, it is a scale or nothing.
    #[test]
    #[cfg(not(target_os = "android"))]
    fn the_system_says_a_plausible_scale_or_nothing() {
        if let Some(k) = text_scale() {
            assert!(plausible(k), "{k}");
        }
    }
}
