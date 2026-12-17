//! fairlightui on Android.
//!
//! The fourth host, after the viewer's window, the plugin's and the web
//! page's: an [`App`] drawn into a NativeActivity's window with wgpu, on
//! Vulkan where the device has it and GLES where it does not, with a finger
//! as its pointer and the system's dark mode as its scheme. Like the others
//! it is the window around `fairlightui-host`'s
//! [`Front`](fairlightui_host::Front), which builds the app's scenes on a
//! thread of its own.
//!
//! An application is a `cdylib` whose `android_main` hands `run` what
//! makes its app, which is made on the thread it is built on:
//!
//! ```ignore
//! #[unsafe(no_mangle)]
//! fn android_main(android: fairlightui_android::AndroidApp) {
//!     fairlightui_android::run(android, |_| MyApp::new());
//! }
//! ```
//!
//! `examples/library.rs` is one, showing a swatch from a [`Bundle`], and
//! `botdocs/android.md` says how to build it into an APK and run it.
//!
//! # The surface comes and goes
//!
//! Android destroys an activity's window when it goes into the background,
//! and gives it a new one when it comes back. The surface on it goes with
//! it; the device, the renderer, the glyph atlas and the app's state do not,
//! so coming back costs a swapchain rather than a start.
//!
//! # Not yet
//!
//! Gestures of more than one finger together, such as a pinch: each finger
//! is a pointer of its own (see [`touch::events`]), and nothing reads two
//! at once. SDR only.

pub mod touch;

#[cfg(target_os = "android")]
mod activity;
#[cfg(target_os = "android")]
pub mod timing;

#[cfg(target_os = "android")]
pub use activity::{logcat, run};
#[cfg(target_os = "android")]
pub use winit::platform::android::activity::AndroidApp;

pub use fairlightui_host::{App, Link, Message, NextFrame, Notice, Scheme};
pub use fairlightui_lang::Bundle;
