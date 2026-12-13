//! A core calculus of fairlightui's expressions whose values carry how they
//! were made.
//!
//! A fragment of the language -- numbers with units, whole numbers, colours,
//! text, lists, records, materials, `let`, `if`, loops, components, the
//! prelude's palette and theme, the model and the clock -- with one evaluator that,
//! traced, gives each value a [`Derivation`]: the expression that made it,
//! down to every literal that fed it. An editor shows a value's derivation
//! and edits its leaves.
//!
//! The calculus is held to laws, which the tests check exhaustively on small
//! programs and the Lean model in `formal/` proves:
//!
//! 1. **Erasure**: a traced evaluation makes the values an untraced one does.
//! 2. **Replay**: a derivation makes its value again.
//! 3. **Completeness**: a literal that is not a leaf of a value's derivation
//!    cannot change the value.
//! 4. **Local edits**: replaying with a leaf edited makes what the edited
//!    program makes, wherever the replay does not diverge.
//! 5. **Equality ignores derivations.**
//! 6. **Resolution**: every name is bound where [`resolve()`] says.
//!
//! The operators' rules are `fairlightui_lang::env`'s, and the language's
//! evaluator is held to this one, on what they share, by tests outside both.
//! See `botdocs/plan-derivations.md`.

pub mod derivation;
pub mod eval;
pub mod expr;
pub mod ops;
pub mod resolve;
pub mod value;

pub use derivation::{Derivation, How, Input, Replay};
pub use eval::{Error, Evaluated, Inputs, eval};
pub use expr::{Binary, Binding, Builtin, Component, Expr, File, Kind, Lit, Program, Span, Unary};
pub use resolve::{Binder, resolve};
pub use value::{Data, Unit, Value};
