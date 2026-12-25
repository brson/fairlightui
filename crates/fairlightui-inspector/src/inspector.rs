//! The sidebar's state: the rig being drawn with, the shading switches, the
//! zoom and pan of the canvas, and how the sidebar itself is laid out.
//!
//! Everything the viewer knows that the scene does not. The window's thread
//! keeps it; the sidebar, [`crate::sidebar`], shows it, and every control
//! there and every shortcut key is a [`Command`] applied here, so the whole
//! of what the sidebar does can be tested without drawing it.
//!
//! The sidebar is lit by a rig of its own rather than the one edited here.
//! Switch every layer of the scene's shading off and the sidebar is still lit
//! well enough to switch them back on.

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::Size;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::window::{LogicalPoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_lang::Scheme;

use crate::panel;
use crate::rig::{self, LAYERS, Layers, RigFlags};

/// The zoom, logical pixels per scene pixel, at which a scene of size
/// `natural` just fits in `room`: what FIT sets.
pub fn contain_zoom(natural: Size, room: LogicalSize) -> f32 {
    if natural.w <= 0.0 || natural.h <= 0.0 {
        return 1.0;
    }
    (room.w / natural.w).min(room.h / natural.h)
}

/// The narrowest canvas worth calling one, for the minimum inner width.
const MIN_CANVAS_W: f32 = 160.0;

/// How much bigger than its designed size the sidebar is drawn.
///
/// A taste knob, on top of whatever the display already contributes -- the
/// chrome is laid out in logical pixels and the window's scale factor
/// multiplies them, so this is not a substitute for system scaling but a
/// preference about how much room a tool's controls should take.
///
/// 1.0 is the size these were tuned at. `FAIRLIGHTUI_UI_SCALE` is where a
/// machine-specific answer belongs, the way `FAIRLIGHTUI_DISPLAY` is: set it
/// once in a shell profile and every host built on this obeys it.
pub const DEFAULT_UI_SCALE: f32 = 1.0;

/// How much wider than its narrowest the sidebar can be dragged.
pub const WIDEST: f32 = 2.5;

/// The zooms the `-` and `+` buttons step between.
///
/// A ladder rather than a slider, because the zooms that matter are exact: 1:1
/// is the size the scene was authored at, and 2 and 4 are where a glyph's
/// outline and a bevel's ramp can be counted in pixels. A slider reaches 0.98
/// and says nothing about it.
pub const ZOOMS: [f32; 11] = [0.25, 0.33, 0.5, 0.67, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];

/// The panel zooms the top bar's `-` and `+` step between.
///
/// Finer than [`ZOOMS`] near one, as a browser's are: a panel is read, not
/// counted in pixels, and a tenth larger is often all a tired eye asks.
pub const PANEL_ZOOMS: [f32; 13] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];

/// The text sizes the top bar's text switches step between, the panels'
/// and the scene's, as shares of the host's.
///
/// Android's own font sizes, 85% to 200%: the sizes a reader of an app is
/// likely to have chosen, which is what previewing a design at them is for.
pub const TEXT_SCALES: [f32; 7] = [0.85, 1.0, 1.15, 1.3, 1.5, 1.8, 2.0];

/// What the sidebar is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// The switches for the stages of the rig.
    #[default]
    Rig,
    /// An element picked in the scene, its finish and its other properties,
    /// changed where they are written; see [`crate::picker`].
    Element,
    /// The document's own rig, changed where it is written; see
    /// [`crate::lighting_page`].
    Lighting,
}

/// Where the rig being drawn comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum RigFrom {
    /// The scene's own, whatever it is this frame.
    #[default]
    Scene,
    /// The one `--rig` wrote, which the scene's no longer overwrites.
    Viewer,
}

/// One thing asked of the inspector, by a control in the sidebar or by a key.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Command {
    Mode(Mode),
    /// From the rig to the element page, to the lighting page, and back.
    NextMode,
    /// Switch layer `i` of [`LAYERS`] off, or back on.
    Layer(usize),
    AllLayers(bool),
    /// The sidebar's left edge dragged to `normalized`: see [`Inspector::edge`].
    Edge(f32),
    /// One rung up the zoom ladder, or with `false` down.
    Zoom(bool),
    ZoomFit,
    ZoomOne,
    /// One rung up [`PANEL_ZOOMS`], or with `false` down.
    PanelZoom(bool),
    /// The panels at the size they were designed at.
    PanelZoomOne,
    /// The panels' text a rung up [`TEXT_SCALES`], or with `false` down.
    PanelText(bool),
    /// The panels' text at the host's size.
    PanelTextOne,
    /// The viewed scene's text a rung up [`TEXT_SCALES`], or down.
    SceneText(bool),
    /// The viewed scene's text at the host's size.
    SceneTextOne,
    Pixels,
    /// Write the rig as a `lighting` block for the host to print.
    PrintRig,
    /// Light or dark, or `None` for whatever the window system asks for.
    Scheme(Option<Scheme>),
    /// Step system, light, dark and round again.
    NextScheme,
    /// Fold the sidebar away to the switch that opens it, or open it.
    Collapse,
    /// Fold the top bar away to the switch that opens it, or open it.
    CollapseBar,
    /// Hide the sidebar and the top bar entirely, or show them.
    Hide,
}

/// The sidebar's state.
#[derive(Clone, PartialEq)]
pub struct Inspector {
    pub mode: Mode,
    pub rig_from: RigFrom,
    /// The rig in force, before the switches.
    ///
    /// While [`RigFrom::Scene`] it is overwritten from the scene every frame.
    pub rig: Lighting,
    pub layers: Layers,
    /// Logical pixels per scene pixel, or in pixel mode device pixels per
    /// scene pixel.
    ///
    /// Not a fit: the window does not decide this.
    pub zoom: f32,
    /// How far the scene has been dragged from centred in its canvas.
    pub pan: LogicalPoint,
    /// Pixel mode: the scene is drawn at 1:1 and enlarged, nearest-neighbour,
    /// rather than drawn again at the zoom.
    ///
    /// For counting what one pixel at the authored size holds, so the zoom
    /// counts physical pixels and the display's scaling is left out: at 100%
    /// one scene pixel is one pixel of the screen, and on a desktop scaled
    /// past 100% the scene is smaller than it is without.
    pub pixels: bool,
    /// Device pixels per logical one, which the host sets every frame.
    ///
    /// Only pixel mode needs it outside [`Inspector::fit`], which is handed
    /// it: there the zoom is in device pixels, and FIT and the pan limits
    /// work in logical ones.
    pub unit: ScaleFactor,
    /// Whether the sidebar and the top bar are drawn at all.
    ///
    /// Hidden, the canvas is the window.
    pub shown: bool,
    /// Whether the sidebar is folded away to the switch that opens it.
    ///
    /// The canvas is the window, as when hidden, and the switch is drawn over
    /// it.
    pub collapsed: bool,
    /// Whether the top bar is folded away to the switch that opens it, in
    /// the middle of the top of the window.
    pub bar_collapsed: bool,
    /// Logical pixels the browser takes from the window's left, which the
    /// host keeps up to date: the canvas starts after it.
    pub left: f32,
    /// How wide the sidebar is, in `inspector.fui`'s units: from its
    /// designed width, which is the narrowest, to [`WIDEST`] times that.
    pub width: f32,
    /// How much bigger than its designed size the sidebar is drawn. See
    /// [`DEFAULT_UI_SCALE`].
    pub ui: f32,
    /// How much bigger the panels' contents are drawn inside the room they
    /// take, which this leaves alone: every panel, the editor too, laid out
    /// again in that much less of its own units and drawn up to fill it.
    ///
    /// Where `ui` makes the panels bigger, this makes what is in them
    /// bigger. A panel grows only where its contents would otherwise be
    /// narrower than their narrowest; see [`panel::across`].
    pub panel_zoom: f32,
    /// The host's text scale: the reader's text size, as `--text-scale`
    /// says it, which the panels and the scene start at.
    pub host_text: f32,
    /// How much larger than the host's the panels' text is drawn: see
    /// [`text_scale`](Self::text_scale).
    pub panel_text: f32,
    /// How much larger than the host's the viewed scene's text is drawn, to
    /// see it as a reader who chose another size would: see
    /// [`scene_text_scale`](Self::scene_text_scale).
    pub scene_text: f32,
    /// Light or dark, for the scene and the sidebar both, or `None` for
    /// whatever the window system asks for.
    pub scheme: Option<Scheme>,
}

impl Default for Inspector {
    fn default() -> Self {
        Inspector {
            mode: Mode::default(),
            rig_from: RigFrom::default(),
            rig: Lighting::STUDIO,
            layers: [true; LAYERS.len()],
            zoom: 1.0,
            pan: LogicalPoint::ZERO,
            pixels: false,
            unit: ScaleFactor::ONE,
            shown: true,
            collapsed: true,
            bar_collapsed: true,
            left: 0.0,
            width: crate::sidebar::design(1.0).w,
            ui: DEFAULT_UI_SCALE,
            panel_zoom: 1.0,
            host_text: 1.0,
            panel_text: 1.0,
            scene_text: 1.0,
            scheme: None,
        }
    }
}

impl Inspector {
    /// Start where `--layers` and `--rig` said.
    ///
    /// A named field means the viewer's rig is in force, since that is what
    /// the flag is asking for -- otherwise the first frame would overwrite it
    /// with the scene's and the flag would do nothing.
    pub fn seed(&mut self, flags: &RigFlags) {
        if let Some(layers) = flags.layers {
            self.layers = layers;
        }
        // The stored rig is unswitched, as it always is: the switches are
        // applied when it is drawn, so a layer the flags turned off comes
        // back with its value when it is turned on.
        if flags.writes() {
            self.rig_from = RigFrom::Viewer;
            self.rig = flags.written(self.rig);
        }
    }

    /// Take note of the rig the scene just asked for.
    ///
    /// While following, the stored rig is the scene's, so the switches zero
    /// what is actually being drawn and PRINT writes it. While `--rig`
    /// overrides it, the scene's is ignored entirely.
    pub fn observe(&mut self, scene: Lighting) {
        if self.rig_from == RigFrom::Scene {
            self.rig = scene;
        }
    }

    /// The rig to draw the scene with: the one in force, switched.
    pub fn lighting(&self) -> Lighting {
        rig::switched(&self.layers, self.rig)
    }

    /// Whether the whole sidebar is drawn: shown, and not collapsed.
    pub fn open(&self) -> bool {
        self.shown && !self.collapsed
    }

    /// Whether the whole top bar is drawn: shown, and not collapsed.
    pub fn bar_open(&self) -> bool {
        self.shown && !self.bar_collapsed
    }

    /// Logical pixels the top bar takes from the canvas's top, which is
    /// none when it is hidden or collapsed.
    pub fn top(&self) -> f32 {
        if self.bar_open() { crate::sidebar::bar_design(self.text_scale()).h * self.content_scale() } else { 0.0 }
    }

    /// How much larger than written the panels' type is drawn: what their
    /// documents' `text_scale` reads.
    ///
    /// Their rows grow with it, and their narrowest widths, so the panels
    /// are wider and the top bar taller at a larger one.
    pub fn text_scale(&self) -> f32 {
        self.host_text * self.panel_text
    }

    /// What the viewed scene's `text_scale` reads.
    pub fn scene_text_scale(&self) -> f32 {
        self.host_text * self.scene_text
    }

    /// Logical pixels per unit of a panel's document: the UI scale and the
    /// panel zoom together.
    pub fn content_scale(&self) -> f32 {
        panel::scale(self.ui) * self.panel_zoom
    }

    /// Whether a click on the scene picks an element for the element page.
    pub fn is_picking(&self) -> bool {
        self.open() && self.mode == Mode::Element
    }

    /// Logical pixels of sidebar, which is none when it is hidden or
    /// collapsed.
    pub fn sidebar_w(&self) -> f32 {
        if self.open() { self.panel_w() } else { 0.0 }
    }

    /// Logical pixels the sidebar's document is placed across, collapsed or
    /// not, so the switch that opens it stays where the one that closed it
    /// was.
    pub fn panel_w(&self) -> f32 {
        panel::across(self.width, crate::sidebar::design(self.text_scale()).w, self.ui, self.panel_zoom)
    }

    /// The narrowest and widest the sidebar is, in `inspector.fui`'s units at
    /// text scale one, which [`width`](Self::width) is kept in: the sash's
    /// range, which a larger text scale narrows from the left as it widens
    /// the narrowest; see [`panel_w`](Self::panel_w).
    pub fn widths() -> (f32, f32) {
        let narrowest = crate::sidebar::design(1.0).w;
        (narrowest, narrowest * WIDEST)
    }

    /// Where the left edge's sash is for a sidebar `width` wide, 0 to 1: 0
    /// at the widest and 1 at the narrowest, so dragging it right narrows
    /// the sidebar.
    pub fn edge(width: f32) -> f32 {
        let (lo, hi) = Inspector::widths();
        ((hi - width) / (hi - lo)).clamp(0.0, 1.0)
    }

    /// The shortest window the sidebar's contents fit in, so it cannot be
    /// dragged into a shape it was not laid out for.
    pub fn min_h(&self) -> f32 {
        if self.open() { crate::sidebar::design(self.text_scale()).h * self.content_scale() } else { 0.0 }
    }

    /// What is left of a `window` for the scene.
    pub fn canvas(&self, window: LogicalSize) -> LogicalRect {
        let top = self.top();
        LogicalRect::new(self.left, top, (window.w - self.left - self.sidebar_w()).max(0.0), (window.h - top).max(0.0))
    }

    /// Where a scene of size `natural` lands in a window whose canvas is
    /// `canvas`, at `unit` device pixels per logical one.
    ///
    /// A fit at zoom 1 puts one scene pixel on one *logical* pixel, so the
    /// scene is the same size on any display. Inspecting device pixels is
    /// what a zoom of 4 is for -- or pixel mode, where the zoom is device
    /// pixels and `unit` only places the canvas.
    pub fn fit(&self, natural: Size, canvas: LogicalRect, unit: ScaleFactor) -> Fit {
        let f = Fit::within(natural, canvas.to_device(unit), self.scale(unit));
        let pan = self.pan.to_device(unit);
        Fit { dx: f.dx + pan.x, dy: f.dy + pan.y, ..f }
    }

    /// Device pixels per scene pixel.
    fn scale(&self, unit: ScaleFactor) -> f32 {
        if self.pixels { self.zoom } else { self.zoom * unit.get() }
    }

    /// The window that holds a scene of this size and the controls beside it.
    ///
    /// The scene still decides its own half: `Args::target` answers how big
    /// the scene is and this adds the furniture, so a scene opens at the size
    /// it was designed for whether or not there is a sidebar.
    pub fn window(&self, scene: LogicalSize) -> LogicalSize {
        // Up, not down: a window a fraction short of the sidebar cuts its
        // last row.
        let w = scene.w + self.left + self.sidebar_w();
        LogicalSize::new(w.ceil(), (scene.h + self.top()).max(self.min_h()).ceil())
    }

    /// The smallest window the sidebar and the top bar can be drawn in.
    pub fn min_window(&self) -> LogicalSize {
        let bar = if self.bar_open() { crate::sidebar::bar_design(self.text_scale()).w * self.content_scale() } else { 0.0 };
        let w = self.left + self.sidebar_w() + MIN_CANVAS_W.max(bar);
        LogicalSize::new(w.ceil(), self.min_h().max(self.top() + 1.0).ceil())
    }

    /// Apply one command.
    ///
    /// Returns anything the host should print, which only `P` produces:
    /// whether a thing is worth saying is known here, and saying it is the
    /// host's business. It also makes the button testable without a window.
    ///
    /// `natural` and `canvas` are only for FIT, which is the one command
    /// whose answer depends on how big the window currently is.
    #[must_use]
    pub fn apply(&mut self, command: Command, natural: Size, canvas: LogicalRect) -> Option<String> {
        match command {
            Command::Mode(mode) => self.mode = mode,
            Command::NextMode => {
                self.mode = match self.mode {
                    Mode::Rig => Mode::Element,
                    Mode::Element => Mode::Lighting,
                    Mode::Lighting => Mode::Rig,
                }
            }
            Command::Layer(i) => self.layers[i] = !self.layers[i],
            Command::AllLayers(on) => self.layers = [on; LAYERS.len()],
            Command::Edge(normalized) => {
                let (lo, hi) = Inspector::widths();
                self.width = hi - normalized.clamp(0.0, 1.0) * (hi - lo);
            }
            Command::Zoom(up) => self.zoom_step(up),
            Command::ZoomFit => {
                let fit = contain_zoom(natural, canvas.size());
                self.zoom = if self.pixels { fit * self.unit.get() } else { fit };
                self.pan = LogicalPoint::ZERO;
            }
            Command::ZoomOne => {
                self.zoom = 1.0;
                self.pan = LogicalPoint::ZERO;
            }
            Command::PanelZoom(up) => self.panel_zoom = step(&PANEL_ZOOMS, self.panel_zoom, up),
            Command::PanelZoomOne => self.panel_zoom = 1.0,
            Command::PanelText(up) => self.panel_text = step(&TEXT_SCALES, self.panel_text, up),
            Command::PanelTextOne => self.panel_text = 1.0,
            Command::SceneText(up) => self.scene_text = step(&TEXT_SCALES, self.scene_text, up),
            Command::SceneTextOne => self.scene_text = 1.0,
            Command::Pixels => self.pixels = !self.pixels,
            Command::PrintRig => return Some(rig::print(&self.rig)),
            Command::Scheme(scheme) => self.scheme = scheme,
            Command::NextScheme => {
                self.scheme = match self.scheme {
                    None => Some(Scheme::Light),
                    Some(Scheme::Light) => Some(Scheme::Dark),
                    Some(Scheme::Dark) => None,
                }
            }
            Command::Collapse => self.collapsed = !self.collapsed,
            Command::CollapseBar => self.bar_collapsed = !self.bar_collapsed,
            Command::Hide => self.shown = !self.shown,
        }
        None
    }

    /// One rung up or down [`ZOOMS`].
    ///
    /// A zoom that is not on the ladder -- which is what FIT leaves -- steps
    /// to the next rung past it rather than to the nearest, so a press always
    /// moves in the direction it was pressed.
    pub fn zoom_step(&mut self, up: bool) {
        self.zoom = step(&ZOOMS, self.zoom, up);
    }

    /// Move the scene as far as the pointer moved `from` one place `to`
    /// another, clamped.
    pub fn pan_by(&mut self, from: LogicalPoint, to: LogicalPoint, natural: Size, canvas: LogicalRect) {
        let (dx, dy) = to.since(from);
        self.pan = self.pan.offset(dx, dy);
        self.clamp_pan(natural, canvas);
    }

    /// Keep the scene and the canvas overlapping.
    ///
    /// Idempotent, and called every frame: the zoom and the window both move
    /// the limit, so clamping only on a drag would leave a scene flung off the
    /// edge by a zoom-out it was legal before.
    ///
    /// A quarter of whichever is smaller has to stay in view, which is enough
    /// to grab and drag back.
    pub fn clamp_pan(&mut self, natural: Size, canvas: LogicalRect) {
        let limit = |content: f32, extent: f32| {
            let keep = 0.25 * content.min(extent);
            ((content + extent) / 2.0 - keep).max(0.0)
        };
        // The scene's size on screen, in the canvas's logical pixels.
        let shown = self.scale(self.unit) / self.unit.get();
        let lx = limit(natural.w * shown, canvas.w);
        let ly = limit(natural.h * shown, canvas.h);
        self.pan = LogicalPoint::new(self.pan.x.clamp(-lx, lx), self.pan.y.clamp(-ly, ly));
    }
}

/// The rung of `ladder` past `from`, up or down, or `from` at either end.
///
/// A value that is not on the ladder steps to the next rung past it rather
/// than to the nearest, so a press always moves in the direction it was
/// pressed.
fn step(ladder: &[f32], from: f32, up: bool) -> f32 {
    let next = if up {
        ladder.iter().copied().find(|z| *z > from * 1.001)
    } else {
        ladder.iter().rev().copied().find(|z| *z < from * 0.999)
    };
    next.unwrap_or(from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::color::Color;
    use fairlightui_core::display::Cmd;
    use fairlightui_core::geom::Rect;
    use fairlightui_core::text::FixedMetrics;

    /// The inspector with its sidebar open, which most of these look at.
    fn opened() -> Inspector {
        Inspector { collapsed: false, ..Inspector::default() }
    }

    #[test]
    fn the_sidebar_and_the_top_bar_start_folded_to_their_switches() {
        let i = Inspector::default();
        assert!(i.shown && i.collapsed && i.bar_collapsed);
        assert_eq!((i.sidebar_w(), i.top()), (0.0, 0.0));
        let window = LogicalSize::new(1000.0, 600.0);
        assert_eq!(i.canvas(window), LogicalRect::new(0.0, 0.0, 1000.0, 600.0));
    }

    #[test]
    fn the_open_top_bar_takes_the_top_of_the_canvas_and_keeps_the_window_wide_enough() {
        let mut i = opened();
        let window = LogicalSize::new(1200.0, 700.0);
        press(&mut i, Command::CollapseBar);
        assert!(i.bar_open());
        let top = i.top();
        assert!(top > 0.0);
        let c = i.canvas(window);
        assert_eq!((c.y, c.h), (top, 700.0 - top));
        assert_eq!(c.w, 1200.0 - i.sidebar_w(), "the sidebar keeps the window's whole height beside it");
        let bar = crate::sidebar::bar_design(1.0).w * panel::scale(i.ui);
        assert!(i.min_window().w >= (i.sidebar_w() + bar).floor());
        assert_eq!(i.window(LogicalSize::new(400.0, 400.0)).h, (400.0 + top).max(i.min_h()).ceil());
        // Hiding the panels hides the bar too.
        press(&mut i, Command::Hide);
        assert_eq!(i.top(), 0.0);
    }

    #[test]
    fn a_layer_switch_zeroes_the_scenes_own_value_rather_than_the_studio_one() {
        // The property that lets a switch work without adopting the rig: it
        // multiplies what is in force rather than setting what STUDIO holds.
        let scene = Lighting { ao_strength: 0.3, ambient: 0.5, ..Lighting::STUDIO };
        let mut i = opened();
        i.observe(scene);
        assert_eq!(i.lighting().ao_strength, 0.3);
        i.layers[4] = false;
        assert_eq!(i.lighting().ao_strength, 0.0);
        i.layers[4] = true;
        assert_eq!(i.lighting().ao_strength, 0.3, "switching back invented a value");
        assert_eq!(i.lighting().ambient, 0.5);
    }

    #[test]
    fn the_stored_rig_follows_the_scene_until_the_source_is_the_viewer() {
        let mut i = opened();
        i.observe(Lighting { exposure: 2.0, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
        // Adopting starts exactly where the scene was, so nothing jumps.
        i.rig_from = RigFrom::Viewer;
        i.observe(Lighting { exposure: 3.0, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
        assert_eq!(i.lighting().exposure, 2.0);
    }

    /// Every font size the sidebar draws, at a given scale.
    fn font_sizes(ui: f32) -> Vec<f32> {
        drawn_sizes(Inspector { ui, ..opened() })
    }

    /// Every font size the sidebar draws for `i`, in logical pixels.
    fn drawn_sizes(i: Inspector) -> Vec<f32> {
        drawn_sizes_at(i, 1.0)
    }

    /// The same, at text scale `text`.
    fn drawn_sizes_at(i: Inspector, text: f32) -> Vec<f32> {
        let window = i.window(LogicalSize::new(400.0, 200.0));
        let mut sidebar = crate::sidebar::Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
        sidebar.view().hosted_mut().set_text_scale(text);
        sidebar.inspect(&i);
        let (chrome, fit) = sidebar.scene(window, ScaleFactor::ONE, &mut FixedMetrics::default());
        let chrome = chrome.display.fitted(fit);
        let mut out: Vec<f32> = chrome
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Text { spec, .. } => Some(spec.font.size),
                _ => None,
            })
            .collect();
        out.sort_by(f32::total_cmp);
        out.dedup();
        out
    }

    #[test]
    fn every_type_size_on_every_page_of_the_sidebar_follows_the_text_scale() {
        // None written in pixels alone, which would stay small as the rest
        // grew.
        for mode in [Mode::Rig, Mode::Element, Mode::Lighting] {
            let i = Inspector { mode, ..opened() };
            let (one, more) = (drawn_sizes(i.clone()), drawn_sizes_at(i, 1.5));
            assert!(!one.is_empty(), "{mode:?} draws no text");
            assert_eq!(one.len(), more.len(), "{mode:?}: {one:?} against {more:?}");
            for (a, b) in one.iter().zip(&more) {
                assert!((b - a * 1.5).abs() < 1e-3, "{mode:?}: {a} did not follow: {one:?} {more:?}");
            }
        }
    }

    #[test]
    fn a_ui_scale_moves_every_size_in_the_sidebar_together() {
        // Including the text, which is the half that goes wrong silently: a
        // sidebar that scaled its boxes and not its type grows buttons with
        // the same small labels in them. The document is fitted whole, which
        // cannot do that, and this says so.
        let one = Inspector { ui: 1.0, ..opened() };
        let two = Inspector { ui: 2.0, ..opened() };
        assert_eq!(two.sidebar_w(), 2.0 * one.sidebar_w());
        assert_eq!(two.min_h(), 2.0 * one.min_h());

        let (small, large) = (font_sizes(1.0), font_sizes(2.0));
        assert!(small.len() >= 2, "only {small:?} in the sidebar");
        assert_eq!(small.len(), large.len(), "{small:?} against {large:?}");
        for (a, b) in small.iter().zip(&large) {
            assert!((b - a * 2.0).abs() < 1e-3, "{a} did not double: {small:?} {large:?}");
        }
    }

    #[test]
    fn the_panel_zoom_draws_the_contents_larger_in_the_room_the_sidebar_takes() {
        // Dragged out to its widest, so there is room to zoom into.
        let (_, widest) = Inspector::widths();
        let wide = |panel_zoom| Inspector { width: widest, panel_zoom, ..opened() };
        let (one, more, less) = (wide(1.0), wide(1.5), wide(0.8));
        assert_eq!(more.sidebar_w(), one.sidebar_w());
        assert_eq!(less.sidebar_w(), one.sidebar_w());

        let (at_one, at_more, at_less) = (drawn_sizes(one.clone()), drawn_sizes(more.clone()), drawn_sizes(less));
        assert_eq!(at_one.len(), at_more.len(), "{at_one:?} against {at_more:?}");
        for ((a, b), c) in at_one.iter().zip(&at_more).zip(&at_less) {
            assert!((b - a * 1.5).abs() < 1e-3, "{a} did not grow by half: {at_one:?} {at_more:?}");
            assert!((c - a * 0.8).abs() < 1e-3, "{a} did not shrink by a fifth: {at_one:?} {at_less:?}");
        }
        // What is laid out against the window's height grows with it.
        assert!((more.min_h() - 1.5 * one.min_h()).abs() < 1e-3);
    }

    #[test]
    fn a_sidebar_too_narrow_for_its_zoomed_contents_widens_to_fit_them() {
        // At its narrowest, which is where it opens, there is no less of its
        // own units to lay the contents out in.
        let one = opened();
        let more = Inspector { panel_zoom: 1.5, ..opened() };
        assert!((more.sidebar_w() - 1.5 * one.sidebar_w()).abs() < 1e-3);
        // And the sash is drawn where that edge is, not where the narrower
        // width stored would put it.
        assert!(Inspector::edge(more.panel_w() / panel::scale(more.ui)) < Inspector::edge(more.width));
    }

    #[test]
    fn the_text_scales_step_their_ladder_apart_and_go_back_to_the_hosts() {
        let mut i = Inspector { host_text: 1.5, ..opened() };
        assert_eq!((i.text_scale(), i.scene_text_scale()), (1.5, 1.5));
        press(&mut i, Command::PanelText(true));
        press(&mut i, Command::SceneText(false));
        assert_eq!((i.panel_text, i.scene_text), (1.15, 0.85));
        assert_eq!((i.text_scale(), i.scene_text_scale()), (1.5 * 1.15, 1.5 * 0.85));
        for _ in 0..TEXT_SCALES.len() {
            press(&mut i, Command::PanelText(true));
        }
        assert_eq!(i.panel_text, 2.0, "it stops at the top");
        press(&mut i, Command::PanelTextOne);
        press(&mut i, Command::SceneTextOne);
        assert_eq!((i.text_scale(), i.scene_text_scale()), (1.5, 1.5));
    }

    #[test]
    fn the_panel_zoom_steps_its_ladder_and_goes_back_to_one() {
        let mut i = opened();
        press(&mut i, Command::PanelZoom(true));
        assert_eq!(i.panel_zoom, 1.1);
        press(&mut i, Command::PanelZoom(false));
        press(&mut i, Command::PanelZoom(false));
        assert_eq!(i.panel_zoom, 0.9);
        for _ in 0..PANEL_ZOOMS.len() {
            press(&mut i, Command::PanelZoom(true));
        }
        assert_eq!(i.panel_zoom, PANEL_ZOOMS[PANEL_ZOOMS.len() - 1], "it stops at the top");
        press(&mut i, Command::PanelZoomOne);
        assert_eq!(i.panel_zoom, 1.0);
        // The canvas's zoom is a separate thing.
        assert_eq!(i.zoom, 1.0);
    }

    #[test]
    fn nothing_in_the_sidebar_is_too_small_to_read() {
        // The complaint that produced the scale in the first place. Seven
        // logical pixels is the compressor's caption size, and a plugin panel
        // packed to fit can afford it where a tool's controls cannot.
        for size in font_sizes(1.0) {
            assert!(size >= 9.0, "a {size}px label is chrome nobody can read");
        }
    }

    #[test]
    fn the_canvas_is_the_window_less_the_sidebar_and_all_of_it_when_hidden() {
        let mut i = opened();
        let w = LogicalSize::new(1088.0, 420.0);
        assert_eq!(i.canvas(w), LogicalRect::new(0.0, 0.0, 1088.0 - i.sidebar_w(), 420.0));
        i.shown = false;
        assert_eq!(i.canvas(w), LogicalRect::new(0.0, 0.0, 1088.0, 420.0));
    }

    #[test]
    fn the_canvas_starts_after_the_browser() {
        let i = Inspector { left: 300.0, ..opened() };
        let c = i.canvas(LogicalSize::new(1200.0, 400.0));
        assert_eq!(c.x, 300.0);
        assert_eq!(c.w, 1200.0 - 300.0 - i.sidebar_w());
        assert_eq!(i.window(LogicalSize::new(400.0, 400.0)).w, (400.0 + 300.0 + i.sidebar_w()).ceil());
    }

    #[test]
    fn the_window_opens_wide_enough_for_the_sidebar_and_the_scene() {
        let i = opened();
        let w = (840.0 + i.sidebar_w()).ceil();
        // A scene shorter than the sidebar is given all of the sidebar, its
        // last fraction of a pixel included.
        let h = i.window(LogicalSize::new(840.0, 200.0)).h;
        assert_eq!(i.window(LogicalSize::new(840.0, 200.0)), LogicalSize::new(w, h));
        assert!(h >= i.min_h() && h < i.min_h() + 1.0, "{h} for a sidebar {} tall", i.min_h());
        // A tall scene is not cropped to make room for controls that fit.
        assert_eq!(i.window(LogicalSize::new(840.0, 900.0)), LogicalSize::new(w, 900.0));
    }

    #[test]
    fn a_collapsed_sidebar_takes_no_room_but_keeps_its_width() {
        let mut i = opened();
        let open = i.panel_w();
        press(&mut i, Command::Collapse);
        assert_eq!(i.sidebar_w(), 0.0);
        assert_eq!(i.min_h(), 0.0);
        assert_eq!(i.panel_w(), open, "the switch that opens it moved");
        assert_eq!(i.min_window().w, MIN_CANVAS_W);
    }

    #[test]
    fn a_scene_at_one_to_one_sits_at_the_canvass_origin_not_the_windows() {
        // The bug `Fit::within` exists to prevent: a fit that ignored the
        // canvas would place the scene under the controls.
        let i = opened();
        let natural = Size::new(400.0, 200.0);
        // A window sized so the canvas is exactly the scene, which is what
        // `window` computes and the viewer opens at.
        let canvas = i.canvas(LogicalSize::new(natural.w + i.sidebar_w(), 420.0));
        assert_eq!(canvas.w, natural.w);
        let f = i.fit(natural, canvas, ScaleFactor::ONE);
        let c = f.content(natural);
        assert_eq!(c.w, 400.0);
        assert_eq!(c.x, 0.0, "a scene the width of its canvas is flush with it");
        assert_eq!(c.y, 110.0);
    }

    #[test]
    fn a_zoom_of_one_means_one_logical_pixel_whatever_the_display_scale() {
        let i = opened();
        let natural = Size::new(400.0, 200.0);
        let canvas = i.canvas(LogicalSize::new(natural.w + i.sidebar_w(), 420.0));
        assert_eq!(i.fit(natural, canvas, ScaleFactor::ONE).scale, 1.0);
        assert_eq!(i.fit(natural, canvas, ScaleFactor(2.0)).scale, 2.0);
    }

    /// The canvas the demo opens with, for the commands that need one.
    fn canvas() -> LogicalRect {
        let i = opened();
        i.canvas(i.window(LogicalSize::new(natural().w, natural().h)))
    }

    fn natural() -> Size {
        Size::new(840.0, 408.0)
    }

    /// Apply a command, and say what it asked to be printed.
    fn press(i: &mut Inspector, command: Command) -> Option<String> {
        i.apply(command, natural(), canvas())
    }

    #[test]
    fn the_buttons_do_what_they_say() {
        let mut i = opened();
        press(&mut i, Command::Layer(0));
        assert!(!i.layers[0]);
        press(&mut i, Command::Layer(0));
        assert!(i.layers[0]);
        press(&mut i, Command::AllLayers(false));
        assert_eq!(i.layers, [false; LAYERS.len()]);
        press(&mut i, Command::AllLayers(true));
        assert_eq!(i.layers, [true; LAYERS.len()]);
        press(&mut i, Command::Hide);
        assert!(!i.shown && !i.open());
        press(&mut i, Command::Hide);
        assert!(i.open());
    }

    #[test]
    fn the_element_page_picks_only_while_it_is_open() {
        let mut i = opened();
        assert!(!i.is_picking());
        press(&mut i, Command::NextMode);
        assert_eq!(i.mode, Mode::Element);
        assert!(i.is_picking());
        press(&mut i, Command::Collapse);
        assert!(!i.is_picking(), "a folded sidebar's page does not take clicks");
        press(&mut i, Command::Collapse);
        press(&mut i, Command::NextMode);
        assert_eq!(i.mode, Mode::Lighting);
        assert!(!i.is_picking(), "the lighting page picks nothing");
        press(&mut i, Command::NextMode);
        assert_eq!(i.mode, Mode::Rig);
    }

    #[test]
    fn the_scheme_is_system_light_or_dark_and_the_key_steps_through_them() {
        let mut i = opened();
        assert_eq!(i.scheme, None, "a sidebar opens following the system");
        press(&mut i, Command::Scheme(Some(Scheme::Light)));
        assert_eq!(i.scheme, Some(Scheme::Light));
        press(&mut i, Command::Scheme(None));
        assert_eq!(i.scheme, None);

        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut i, Command::NextScheme);
            seen.push(i.scheme);
        }
        assert_eq!(seen, [Some(Scheme::Light), Some(Scheme::Dark), None]);
    }

    #[test]
    fn dragging_the_edge_narrows_the_sidebar_between_its_limits() {
        let mut i = opened();
        let (lo, hi) = Inspector::widths();
        press(&mut i, Command::Edge(0.0));
        assert_eq!(i.width, hi);
        assert_eq!(Inspector::edge(i.width), 0.0);
        press(&mut i, Command::Edge(1.0));
        assert_eq!(i.width, lo);
        assert_eq!(Inspector::edge(i.width), 1.0);
        press(&mut i, Command::Edge(5.0));
        assert_eq!(i.width, lo, "past the end is the end");
    }

    #[test]
    fn pixel_mode_zooms_in_physical_pixels() {
        // On a 1.5x display. Without pixel mode a zoom of 1 is a logical
        // pixel, which is one and a half physical ones; with it, one.
        let unit = ScaleFactor(1.5);
        let mut i = Inspector { zoom: 2.0, unit, ..opened() };
        assert_eq!(i.fit(natural(), canvas(), unit).scale, 3.0);
        press(&mut i, Command::Pixels);
        assert_eq!(i.zoom, 2.0);
        assert_eq!(i.fit(natural(), canvas(), unit).scale, 2.0);
        // FIT still fills the canvas, which is in logical pixels.
        press(&mut i, Command::ZoomFit);
        let want = contain_zoom(natural(), canvas().size()) * 1.5;
        assert_eq!(i.zoom, want);
    }

    #[test]
    fn the_zoom_buttons_step_the_ladder_and_fit_leaves_it() {
        let mut i = opened();
        press(&mut i, Command::Zoom(true));
        assert_eq!(i.zoom, 1.5);
        press(&mut i, Command::Zoom(false));
        assert_eq!(i.zoom, 1.0);
        // The ends hold rather than wrapping.
        for _ in 0..20 {
            press(&mut i, Command::Zoom(true));
        }
        assert_eq!(i.zoom, *ZOOMS.last().expect("a ladder"));

        // FIT is not on the ladder: it lands where the window puts it, and a
        // step from there goes to the next rung past it.
        press(&mut i, Command::ZoomFit);
        assert_eq!(i.zoom, canvas().w / natural().w);
        let fit = i.zoom;
        press(&mut i, Command::Zoom(true));
        assert_eq!(i.zoom, ZOOMS.iter().copied().find(|z| *z > fit).expect("a rung past FIT"));
        press(&mut i, Command::ZoomOne);
        assert_eq!(i.zoom, 1.0);
    }

    #[test]
    fn fitting_or_going_to_one_to_one_recentres_the_scene() {
        let mut i = Inspector { zoom: 4.0, ..opened() };
        i.pan_by(LogicalPoint::ZERO, LogicalPoint::new(-300.0, 40.0), natural(), canvas());
        assert_ne!(i.pan.x, 0.0);
        press(&mut i, Command::ZoomFit);
        assert_eq!(i.pan, LogicalPoint::ZERO);
    }

    #[test]
    fn panning_cannot_push_the_scene_out_of_the_canvas() {
        let mut i = Inspector { zoom: 2.0, ..opened() };
        let (n, c) = (natural(), canvas());
        i.pan_by(LogicalPoint::ZERO, LogicalPoint::new(-100000.0, -100000.0), n, c);
        let content = Rect::new(0.0, 0.0, n.w * i.zoom, n.h * i.zoom);
        // At one device pixel per logical one, so the two compare directly.
        let shown = i.fit(n, c, ScaleFactor::ONE).content(n).to_logical(ScaleFactor::ONE);
        let overlap = |a: f32, b: f32, x: f32, w: f32| (a.min(x + w) - b.max(x)).max(0.0);
        let ox = overlap(c.max_x(), c.x, shown.x, shown.w);
        let oy = overlap(c.max_y(), c.y, shown.y, shown.h);
        assert!(ox >= 0.25 * c.w.min(content.w) - 0.01, "only {ox}px of it left in view");
        assert!(oy >= 0.25 * c.h.min(content.h) - 0.01, "only {oy}px of it left in view");
    }

    #[test]
    fn printing_is_the_hosts_business_and_nothing_else_asks_for_it() {
        let mut i = opened();
        assert!(press(&mut i, Command::PrintRig).is_some_and(|s| s.starts_with("lighting {")));
        for c in [
            Command::Zoom(true),
            Command::ZoomFit,
            Command::AllLayers(false),
            Command::Layer(3),
        ] {
            assert!(press(&mut i, c).is_none(), "{c:?} wanted to print");
        }
    }

    #[test]
    fn a_seeded_sidebar_holds_the_rig_the_flags_asked_for() {
        // Otherwise the first frame overwrites it with the scene's and the
        // flag does nothing at all.
        let (flags, _) = RigFlags::parse(Some("011111"), Some("exposure=2"));
        let mut i = opened();
        i.seed(&flags);
        assert_eq!(i.rig_from, RigFrom::Viewer);
        i.observe(Lighting { exposure: 0.5, ..Lighting::STUDIO });
        assert_eq!(i.rig.exposure, 2.0);
        assert_eq!(i.lighting().key_intensity, 0.0);
        // The stored rig is unswitched, so the KEY switch can bring it back.
        assert_eq!(i.rig.key_intensity, Lighting::STUDIO.key_intensity);
        // And a seeded sidebar says the same thing the headless path does.
        assert_eq!(i.lighting().exposure, flags.applied(Lighting::STUDIO).exposure);
        assert_eq!(i.lighting().key_intensity, flags.applied(Lighting::STUDIO).key_intensity);
    }

    #[test]
    fn a_key_colour_flag_alone_adopts_the_rig() {
        let (flags, _) = RigFlags::parse(None, Some("key_color=#ffc890"));
        let mut i = opened();
        i.seed(&flags);
        assert_eq!(i.rig_from, RigFrom::Viewer);
        assert_eq!(i.rig.key_color, Color::hex(0xffc890));
    }

    #[test]
    fn no_flags_leave_the_sidebar_following_the_scene() {
        let (flags, _) = RigFlags::parse(None, None);
        let mut i = opened();
        i.seed(&flags);
        assert_eq!(i.rig_from, RigFrom::Scene);
    }

    #[test]
    fn the_zoom_ladder_lands_exactly_on_one_to_one() {
        assert!(ZOOMS.contains(&1.0));
        assert!(ZOOMS.contains(&2.0));
        assert!(ZOOMS.contains(&4.0));
        assert!(ZOOMS.windows(2).all(|w| w[0] < w[1]), "the ladder is not sorted");
    }
}
