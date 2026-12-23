//! What a host draws around the app it shows, which it knows only by this.
//!
//! A viewer's sidebar and browser are apps of their own, drawn as
//! [`Layers`] over the app's scene. They decide more than what they draw:
//! where the scene goes in the window and how far it is zoomed, the rig it
//! is lit by, the keys that are theirs, which scheme is in force, and when
//! a frame is worth holding for their answer. A host that has chrome asks it
//! all of that through [`Chrome`], and one without places the scene in the
//! whole window, as it always has.
//!
//! Everything here is in the window's logical pixels and the toolkit's
//! terms, so the chrome needs nothing of the window library the host is
//! written on.

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::interact::KeyPress;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::window::{LogicalPoint, LogicalSize, ScaleFactor};

use crate::Scheme;
use crate::layers::{Layers, Target};
use crate::worker::Fence;

/// Where the app's scene goes this frame, and how it is drawn there.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placed {
    /// From the scene's units to the window's device pixels.
    pub fit: Fit,
    /// What it is lit by: its own rig, or the one the chrome holds instead.
    pub lighting: Lighting,
    /// Drawn at 1:1 and enlarged, nearest-neighbour, rather than drawn again
    /// at the zoom.
    pub pixels: bool,
}

/// What a host draws around the app it shows, and what it asks of it.
///
/// Each `window` is the window's size in logical pixels, and each `natural`
/// is the size the app's scene declares.
pub trait Chrome {
    /// The apps it draws, over the app's scene: the host lays them out,
    /// draws them, routes the pointer to them and holds frames for them.
    fn layers(&self) -> &Layers;

    /// The same, to lay out, draw and route to.
    fn layers_mut(&mut self) -> &mut Layers;

    /// The window to open for a scene this big at its opening zoom, with
    /// room for the chrome beside it.
    fn window(&self, scene: LogicalSize) -> LogicalSize;

    /// The smallest the window may be made, which the chrome is laid out to
    /// fit.
    fn min_window(&self) -> LogicalSize;

    /// Where the scene goes this frame, at `unit` device pixels per logical
    /// one, lit as it asks to be by `lighting`, in the canvas the layers
    /// leave of the window.
    fn place(&mut self, natural: Size, window: LogicalSize, unit: ScaleFactor, lighting: Lighting) -> Placed;

    /// Where the scene was drawn, after the host made `fit` of what
    /// [`place`](Self::place) said: for chrome drawn in the scene's units, as
    /// an outline over it is.
    fn placed(&mut self, unit: ScaleFactor, fit: Fit);

    /// The pointer dragged the canvas from `from` to `to`, panning it.
    fn pan(&mut self, from: LogicalPoint, to: LogicalPoint, natural: Size, window: LogicalSize);

    /// A notch of zoom over the canvas, in or out.
    fn zoom(&mut self, up: bool);

    /// A key pressed while no text field has the keyboard; and whether it
    /// was the chrome's.
    ///
    /// The host keeps what is its own first, such as the key that closes
    /// the window.
    fn key(&mut self, key: KeyPress, natural: Size, window: LogicalSize) -> bool;

    /// The scheme the chrome has chosen, or `None` to leave it to the host.
    fn scheme(&self) -> Option<Scheme>;

    /// Draw in `scheme`, which is in force for the app's scene too.
    fn set_scheme(&mut self, scheme: Scheme);

    /// The text scale the chrome has chosen for the app's scene, or `None`
    /// to leave it to the host.
    fn text_scale(&self) -> Option<f32>;

    /// The host's text scale changed to `scale`: the reader chose another
    /// text size, which the chrome's own text follows too.
    fn set_host_text_scale(&mut self, scale: f32);

    /// Whether the app has to say where its elements, finishes and rig were
    /// written, which costs every element built every frame.
    fn sources(&self) -> bool;

    /// Take the layers' newest scenes, and do what they asked of the chrome
    /// since last time. Returns whether anything was asked, which the next
    /// frame is held to show the answer to: see [`answered`](Self::answered).
    fn take(&mut self, natural: Size, window: LogicalSize) -> bool;

    /// Wait for the layers' scenes built from everything they have been
    /// told, and take them: for the first frame, which shows the window and
    /// so cannot be held for a wake that would only come once it is shown.
    fn settle(&mut self);

    /// The layer and the fence a frame is held for, after
    /// [`take`](Self::take) said something was asked: the chrome's answer to
    /// it.
    fn answered(&mut self) -> (Target, Fence);
}
