//! The fairlightui control library and the prelude, carried in the crate.
//!
//! The `.fui` files beside this crate's manifest are the library: the
//! prelude every document is written over, and the controls a document
//! `use`s. They are embedded as [`FILES`], each named as it is from the
//! repository's root, `uilib/knob.fui`, so that a document using
//! `../uilib/knob.fui` from a sibling directory finds the same file embedded
//! as in a checkout.

use fairlightui_vio::{StaticFs, Table};

/// Every `.fui` file of the library, as `uilib/<name>`.
pub static FILES: Table = include!(concat!(env!("OUT_DIR"), "/files.rs"));

/// The prelude's text.
pub const PRELUDE: &str = include_str!("../prelude.fui");

/// The root of the repository this crate was built from, when it was built
/// from a checkout of one, and not from a package.
pub const CHECKOUT: Option<&str> = option_env!("FAIRLIGHTUI_CHECKOUT");

/// The library as a filesystem, with the library at `uilib/`.
pub fn files() -> StaticFs {
    StaticFs::new(FILES)
}
