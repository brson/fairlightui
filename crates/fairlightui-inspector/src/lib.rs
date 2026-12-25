//! The fairlightui viewer's inspector: the sidebar, the top bar, the browser,
//! the source and the selection mark a viewer draws around the scene it
//! shows.
//!
//! Each but the source is a fairlightui document with Rust behind it, hosted
//! as any app's is; the source is drawn by Rust, as the code editor is. The
//! five are one app, the overlay, drawn as five views. What it
//! needs of the host it is drawn in is in `fairlightui_host`: fronts to run
//! on, layers to be drawn as, and [`Chrome`](fairlightui_host::chrome::Chrome),
//! by which it places the viewed scene, lights it, takes its keys and holds
//! frames for its answers. [`Panels`] is that chrome. Nothing here knows the
//! window library a host is written on.
//!
//! # Layout
//!
//! - [`overlay`]: the app that draws the sidebar, the top bar, the browser,
//!   the source and the mark beside the viewed one, passes what one shows
//!   of another, sends and counts what they ask of the viewed app's source,
//!   and says what they ask of the window; and [`Panels`], the host's hold
//!   on it, which is its chrome.
//! - [`inspector`]: the viewer's own state -- the rig, the zoom, the
//!   sidebar's page -- which the host's thread keeps, and the
//!   [`Command`](inspector::Command)s that change it.
//! - [`rig`]: the tables of the rig's fields and layers, `--rig`, `--layers`
//!   and what `P` prints.
//! - [`sidebar`]: `inspector.fui` and its pages, and `topbar.fui`, and the
//!   controllers behind them, which show the inspector, the element page,
//!   the lighting page and the drafts, and say what a gesture on them asks
//!   for.
//! - [`picker`]: the element page's state: a surface picked in the scene, and
//!   edits to where its finish was written.
//! - [`lighting_page`]: the lighting page's state: the document's own rig,
//!   and edits to where each field is written.
//! - [`literals`]: what those two share: the tree of what a value was made
//!   of, and the edits of the literal chosen in it.
//! - [`browser`]: the scene's elements as a tree, `browser.fui`, and the
//!   controller behind it.
//! - [`scroll_list`]: the controller behind `scroll_list.fui`, the browser's
//!   lists, of which only the lines in view are drawn.
//! - [`source`]: the viewed document's own file, edited in the browser's
//!   place beside the scene it draws.
//! - [`mark`]: the browser's selection, outlined over the scene.
//! - [`panel`]: what the panels share: where their documents are and the
//!   scale they are drawn at.

pub mod browser;
pub mod inspector;
pub mod lighting_page;
pub mod literals;
pub mod mark;
pub mod overlay;
pub mod panel;
pub mod picker;
pub mod rig;
pub mod scroll_list;
pub mod sidebar;
pub mod source;

pub use overlay::Panels;
