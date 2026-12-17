//! The `.fui` document language.
//!
//! A text format describing a fairlightui interface, loaded and reloaded
//! without a Rust compile. See `botdocs/fairlightui-language.md`.

pub mod ast;
pub mod build;
pub mod diag;
pub mod doc;
pub mod env;
pub mod files;
#[cfg(feature = "formal")]
pub mod formal;
pub mod highlight;
pub mod inbox;
pub mod history;
pub mod literal;
pub mod parse;
pub mod check;
pub mod props;
pub mod replay;
pub mod schema;
pub mod unit;
pub mod value;

pub use ast::Scheme;
pub use doc::{BoundTo, Controller, Document, Event, Hosted, Mode, Notice, Reuse, ReuseStats, Scope};
pub use env::Model;
pub use files::Bundle;
pub use inbox::{Inbox, Post, inbox};
pub use fairlightui_vio::{DynFs, Fs};
pub use value::Value;
