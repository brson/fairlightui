//! The sidebar over the scene, composited as the window composites it.
//!
//! `fairlightui-gpu` proves that a second frame can be drawn over a first, and
//! `inspector.rs`'s unit tests prove the geometry. What is left is the join:
//! that the sidebar really is opaque where it is drawn, really is absent over
//! the canvas, and really is lit by its own rig when the scene's has been
//! switched off entirely. None of that is visible from either half alone.
//!
//! Set `FAIRLIGHTUI_SHOT=/tmp/shot.ppm` to write what these render, which is
//! the only way to *look* at the sidebar without opening a window.

use fairlightui_core::geom::Size;
use fairlightui_core::window::{DevicePoint, LogicalPoint, LogicalSize, ScaleFactor};
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_core::prelude::*;
use fairlightui_gpu::{Frame, GlyphAtlas, Image, Renderer};
use fairlightui_text::bundled;

use fairlightui_inspector::sidebar::{Said, Sidebar};
use fairlightui_inspector::inspector::{Command, Inspector, Mode, Source, Tab};

/// The compressor, the scene these tests draw the sidebar beside: one of
/// the language's examples, read strictly and measured with the bundled
/// font.
mod compressor {
    /// The scene's width and height, as the document's `scene` block
    /// declares them.
    pub const WIDTH: f32 = 840.0;
    pub const HEIGHT: f32 = 340.0;

    /// A frame of it at time `t`.
    pub fn scene(t: f64) -> fairlightui_core::scene::Scene {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../fairlightui-lang/examples/compressor.fui");
        let doc = fairlightui_lang::Document::open_strict(path).unwrap_or_else(|e| panic!("{e}"));
        let scene = doc.scene(t, &mut fairlightui_text::bundled::shaper()).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((scene.display.viewport.w, scene.display.viewport.h), (WIDTH, HEIGHT));
        scene
    }
}

/// The suite's one renderer, locked for the calling test.
///
/// A device per test meant several Vulkan devices alive at once in one
/// process, and that segfaulted a few runs in a hundred inside the Vulkan
/// loader's `vkSetDebugUtilsObjectNameEXT`. `fairlightui-gpu`'s render tests
/// share one device for the same reason.
///
/// Poisoning is ignored: a failed assertion in one test says nothing about the
/// device.
fn renderer() -> Option<std::sync::MutexGuard<'static, Renderer>> {
    static SHARED: std::sync::OnceLock<Option<std::sync::Mutex<Renderer>>> =
        std::sync::OnceLock::new();
    let shared = SHARED.get_or_init(|| {
        pollster::block_on(async {
            let instance = wgpu::Instance::default();
            let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
            Renderer::with_adapter(&adapter).await.ok()
        })
        .map(std::sync::Mutex::new)
    });
    Some(shared.as_ref()?.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The inspector with its sidebar open, which these look at: it starts
/// folded to its switch.
fn opened() -> Inspector {
    Inspector { collapsed: false, ..Inspector::default() }
}

/// What a gesture on the rig page asks of the inspector, which is all of
/// what these tests make.
fn commands(said: Vec<Said>) -> Vec<Command> {
    said.into_iter()
        .map(|said| match said {
            Said::Command(c) => c,
            other => panic!("{other:?} is the finish page's, not the rig's"),
        })
        .collect()
}

/// The sidebar showing `insp`, built for a window of `size`, and its fit.
fn shown(
    sidebar: &mut Sidebar,
    insp: &Inspector,
    size: LogicalSize,
    unit: ScaleFactor,
    metrics: &mut dyn fairlightui_core::text::TextMeasure,
) -> (fairlightui_core::scene::Scene, fairlightui_core::fit::Fit) {
    sidebar.inspect(insp);
    let (s, fit) = sidebar.scene(size, unit, metrics);
    ((*s).clone(), fit)
}

/// The top bar showing `insp`, built for a window of `size` with the
/// browser folded, and its fit.
fn bar_shown(
    sidebar: &mut Sidebar,
    insp: &Inspector,
    size: LogicalSize,
    metrics: &mut dyn fairlightui_core::text::TextMeasure,
) -> (fairlightui_core::scene::Scene, fairlightui_core::fit::Fit) {
    sidebar.inspect(insp);
    let (s, fit) = sidebar.bar_scene(size, ScaleFactor::ONE, 0.0, metrics);
    ((*s).clone(), fit)
}

/// The sidebar as the host draws it over a window of `size`, in the window's
/// pixels, lit for its size.
fn chrome(insp: &Inspector, size: LogicalSize) -> fairlightui_core::scene::Scene {
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    drawn(shown(&mut sidebar, insp, size, ScaleFactor::ONE, &mut bundled::shaper()))
}

/// A sidebar scene and its placement, as they are drawn.
fn drawn((s, fit): (fairlightui_core::scene::Scene, fairlightui_core::fit::Fit)) -> fairlightui_core::scene::Scene {
    fairlightui_core::scene::Scene::new(s.display.fitted(fit), s.materials.clone(), s.lighting.scaled(fit.scale))
}

/// The window as the host draws it: the compressor, then the sidebar over it.
///
/// One logical pixel per physical one, which is what makes a pixel assertion
/// here mean what it says.
fn window(insp: &Inspector, w: u32, h: u32) -> Option<Image> {
    let mut r = renderer()?;
    let size = LogicalSize::new(w as f32, h as f32);
    let natural = Size::new(compressor::WIDTH, compressor::HEIGHT);
    let scene = compressor::scene(0.0);

    let fit = insp.fit(natural, insp.canvas(size), ScaleFactor::ONE);
    let scene_list = scene.display.fitted(fit);
    let scene_atlas = fairlightui_host::text::atlas_for(&scene_list);

    let chrome = chrome(insp, size);
    let chrome_atlas = fairlightui_host::text::atlas_for(&chrome.display);

    fn frame<'a>(
        list: &'a DisplayList,
        materials: &'a MaterialTable,
        lighting: Lighting,
        glyphs: &'a GlyphAtlas,
    ) -> Frame<'a> {
        Frame {
            display: list,
            materials,
            lighting,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs,
            view: fairlightui_gpu::View::Lit,
        }
    }
    let img = r.render_layers_to_image(
        &[
            frame(
                &scene_list,
                &scene.materials,
                insp.lighting().scaled(fit.scale),
                &scene_atlas,
            ),
            frame(&chrome.display, &chrome.materials, chrome.lighting, &chrome_atlas),
        ],
        w,
        h,
    );
    if let Ok(path) = std::env::var("FAIRLIGHTUI_SHOT") {
        img.write_ppm(&path).expect("write the shot");
        eprintln!("wrote {path}");
    }
    Some(img)
}

macro_rules! shot {
    ($img:ident, $insp:expr, $w:expr, $h:expr, $body:block) => {
        let Some($img) = window(&$insp, $w, $h) else {
            eprintln!("no graphics adapter; skipping");
            return;
        };
        $body
    };
}

/// A window big enough for the compressor beside the sidebar, at the size the
/// viewer would actually open.
fn window_size() -> (u32, u32) {
    opened().window(LogicalSize::new(compressor::WIDTH, compressor::HEIGHT)).whole()
}

fn sidebar_w() -> f32 {
    opened().sidebar_w()
}

/// The window these render into. Not a round number on purpose: it is what the
/// viewer opens at, so a size the sidebar cannot fit in fails here.
const W: u32 = 1160;
const H: u32 = 594;

/// Which is what this holds it to.
#[test]
fn the_tests_here_use_a_window_the_viewer_would_actually_open() {
    let (w, h) = window_size();
    assert!(W >= w && H >= h, "the viewer opens at {w}x{h}, not {W}x{H}");
}

fn lum(img: &Image, x: u32, y: u32) -> u32 {
    let p = img.pixel(x, y);
    (p[0] as u32 + p[1] as u32 + p[2] as u32) / 3
}

#[test]
fn the_sidebar_is_opaque_and_the_canvas_is_the_scene() {
    let insp = opened();
    shot!(img, insp, W, H, {
        // Every pixel of the sidebar is covered. It has to be: the scene is
        // drawn into the whole window rather than into the canvas, so an
        // overflowing zoom runs underneath the controls and it is the
        // sidebar's own opacity that hides it.
        for y in [2, H / 2, H - 3] {
            for x in [W - sidebar_w() as u32 + 2, W - 40, W - 2] {
                assert_eq!(img.pixel(x, y)[3], 255, "the sidebar is see-through at {x},{y}");
            }
        }
        // And the canvas is the scene, which at this size fills it.
        assert!(lum(&img, 40, H / 2) > 8, "the canvas is dark at 40,{}", H / 2);
    });
}

#[test]
fn the_sidebar_stays_lit_when_the_scene_has_no_light_at_all() {
    // The whole reason the chrome is a second scene with a rig of its own:
    // with all six layers off there is no light in the scene and only what
    // makes its own is left, and the controls that would switch them back on
    // must not go with it.
    let dark = Inspector { layers: [false; 6], ..opened() };
    let lit = opened();
    let Some(a) = window(&dark, W, H) else {
        eprintln!("no graphics adapter; skipping");
        return;
    };
    let Some(b) = window(&lit, W, H) else { return };

    let at = (W - sidebar_w() as u32 / 2, 8);
    assert!(
        lum(&a, at.0, at.1) > 10,
        "the sidebar went dark with the scene: {}",
        a.hex(at.0, at.1)
    );
    assert_eq!(
        a.pixel(at.0, at.1),
        b.pixel(at.0, at.1),
        "the sidebar changed when only the scene's rig did"
    );
    // The scene itself really did go dark, or the test above proved nothing.
    assert!(
        lum(&a, 40, H / 2) + 4 < lum(&b, 40, H / 2),
        "the scene did not darken: {} then {}",
        lum(&a, 40, H / 2),
        lum(&b, 40, H / 2)
    );
}

#[test]
fn hiding_the_sidebar_gives_the_whole_window_to_the_scene() {
    let hidden = Inspector { shown: false, ..opened() };
    shot!(img, hidden, W, H, {
        // Nothing is drawn over the canvas, so the far right is whatever the
        // scene put there -- which at this width is the letterbox, since the
        // the compressor is 840 wide and centred.
        let insp = Inspector { shown: false, ..opened() };
        let canvas = insp.canvas(LogicalSize::new(W as f32, H as f32));
        assert_eq!(canvas.w, W as f32);
        let content = insp.fit(Size::new(compressor::WIDTH, compressor::HEIGHT), canvas, ScaleFactor::ONE);
        let c = content.content(Size::new(compressor::WIDTH, compressor::HEIGHT));
        assert!(c.x > 100.0, "the scene should be centred in the whole window");
        assert_eq!(img.pixel(2, H / 2)[3], 0, "the letterbox is uncovered");
    });
}

// ---------------------------------------------------------------------------
// The whole loop, with no window and no GPU.
//
// The unit tests prove the model and `route` proves the routing. What is left
// is that the ids the sidebar *builds* are the ids it *applies* -- the link
// that is a separate file from either half and that nothing in a unit test
// crosses. `tests/input.rs` makes the same argument about the compressor.
// ---------------------------------------------------------------------------

use fairlightui_core::interact::Event;
use fairlightui_core::ui::{Action, Ui};

/// Where a control sits in the sidebar, found rather than hardcoded so this
/// does not quietly stop testing the control when the layout moves.
///
/// In the window's pixels: found in the document's own and placed through the
/// fit the host gives the router, so a control the router would look for in
/// the wrong place is clicked where it is drawn and missed. Fitting a list
/// moves what is drawn and not the controls' regions, and a sidebar that
/// fitted its own list once drew in one place and answered in another.
fn centre_of(insp: &Inspector, label: &str, size: LogicalSize) -> DevicePoint {
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let (chrome, fit) = shown(&mut sidebar, insp, size, ScaleFactor::ONE, &mut bundled::shaper());
    let e = chrome
        .display
        .semantics
        .iter()
        .find(|e| e.semantics.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no control labelled {label} in the sidebar"));
    let at = fit.point(e.rect.center());
    let x = at.to_logical(ScaleFactor::ONE).x;
    assert!(x >= size.w - insp.panel_w(), "{label} is at {x}, left of the sidebar");
    at
}

/// Click a control by its label, rebuilding the scene each event as the host
/// does, and return what the sidebar asked to be printed.
///
/// One sidebar across the click, as the host has: what a gesture meant is read
/// from the bindings of the frame it landed on.
fn click(insp: &mut Inspector, label: &str, size: LogicalSize) -> Vec<String> {
    let at = centre_of(insp, label, size);
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let mut ui = Ui::new();
    let mut said = Vec::new();
    let canvas = insp.canvas(size);
    for ev in [Event::down(at, 0.0), Event::up(at, 0.1)] {
        let (chrome, fit) = shown(&mut sidebar, insp, size, ScaleFactor::ONE, &mut bundled::shaper());
        ui.set_fit(fit);
        for action in ui.event(ev, &chrome.display).into_iter().flat_map(|a| commands(sidebar.apply(a))) {
            if let Some(line) = insp.apply(action, Size::new(compressor::WIDTH, compressor::HEIGHT), canvas) {
                said.push(line);
            }
        }
    }
    said
}

#[test]
fn clicking_a_switch_in_the_sidebar_changes_what_the_next_frame_draws() {
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = opened();
    insp.observe(Lighting { ao_strength: 0.3, ..Lighting::STUDIO });
    assert_eq!(insp.lighting().ao_strength, 0.3);

    assert!(click(&mut insp, "AO", size).is_empty());
    assert_eq!(insp.lighting().ao_strength, 0.0, "the AO switch did not reach the rig");
    click(&mut insp, "AO", size);
    assert_eq!(insp.lighting().ao_strength, 0.3);
}

#[test]
fn collapsing_the_sidebar_leaves_the_switch_that_opens_it_where_it_was() {
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = opened();
    let closing = centre_of(&insp, "HIDE SIDEBAR", size);
    click(&mut insp, "HIDE SIDEBAR", size);
    assert!(insp.collapsed, "the switch did not collapse the sidebar");
    assert_eq!(insp.canvas(size).w, size.w, "collapsed, the canvas is the window");
    let opening = centre_of(&insp, "SHOW SIDEBAR", size);
    assert!(
        (closing.x - opening.x).abs() < 0.5 && (closing.y - opening.y).abs() < 0.5,
        "the switch moved from {closing:?} to {opening:?}"
    );
    click(&mut insp, "SHOW SIDEBAR", size);
    assert!(!insp.collapsed, "the switch did not open the sidebar again");
}

#[test]
fn the_collapsed_sidebar_is_one_white_switch_over_the_scene() {
    let size = LogicalSize::new(W as f32, H as f32);
    let collapsed = Inspector { collapsed: true, ..opened() };
    let at = centre_of(&collapsed, "SHOW SIDEBAR", size);
    shot!(img, collapsed, W, H, {
        // Where the sidebar's backdrop was is now the scene's letterbox,
        // uncovered, so nothing but the switch is drawn there.
        for y in [2, H / 2, H - 3] {
            for x in [W - 100, W - 2] {
                assert_eq!(img.pixel(x, y)[3], 0, "something is drawn at {x},{y}");
            }
        }
        // The icon's strokes are white, and ringed in black.
        let (cx, cy) = (at.x as u32, at.y as u32);
        let span = 16;
        let around = (cx - span..cx + span).flat_map(|x| (cy - span..cy + span).map(move |y| (x, y)));
        let (mut white, mut black) = (0, 0);
        for (x, y) in around {
            let p = img.pixel(x, y);
            if p[3] == 255 && lum(&img, x, y) > 230 {
                white += 1;
            }
            if p[3] == 255 && lum(&img, x, y) < 16 {
                black += 1;
            }
        }
        assert!(white > 20 && black > 20, "{white} white and {black} black pixels at the switch");
    });
}

/// Click a control in the top bar by its label, as [`click`] does in the
/// sidebar, and return the commands it asked for.
fn click_bar(insp: &mut Inspector, label: &str, size: LogicalSize) -> Vec<Command> {
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let (bar, fit) = bar_shown(&mut sidebar, insp, size, &mut bundled::shaper());
    let e = bar
        .display
        .semantics
        .iter()
        .find(|e| e.semantics.label.as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no control labelled {label} in the top bar"));
    let at = fit.point(e.rect.center());
    let x = at.to_logical(ScaleFactor::ONE).x;
    assert!(x < size.w - insp.sidebar_w(), "{label} is at {x}, under the sidebar");
    let mut ui = Ui::new();
    let mut asked = Vec::new();
    let canvas = insp.canvas(size);
    for ev in [Event::down(at, 0.0), Event::up(at, 0.1)] {
        let (bar, fit) = bar_shown(&mut sidebar, insp, size, &mut bundled::shaper());
        ui.set_fit(fit);
        for command in ui.event(ev, &bar.display).into_iter().flat_map(|a| commands(sidebar.apply_bar(a))) {
            let _ = insp.apply(command, Size::new(compressor::WIDTH, compressor::HEIGHT), canvas);
            asked.push(command);
        }
    }
    asked
}

#[test]
fn clicking_a_scheme_in_the_top_bar_chooses_it() {
    use fairlightui_lang::Scheme;
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = Inspector::default();
    assert_eq!(click_bar(&mut insp, "SHOW TOOLBAR", size), [Command::CollapseBar]);
    assert!(insp.bar_open());
    click_bar(&mut insp, "LIGHT", size);
    assert_eq!(insp.scheme, Some(Scheme::Light));
    click_bar(&mut insp, "DARK", size);
    assert_eq!(insp.scheme, Some(Scheme::Dark));
    click_bar(&mut insp, "SYSTEM", size);
    assert_eq!(insp.scheme, None);
    // And with the sidebar open beside it.
    insp.collapsed = false;
    click_bar(&mut insp, "LIGHT", size);
    assert_eq!(insp.scheme, Some(Scheme::Light));
    click_bar(&mut insp, "HIDE TOOLBAR", size);
    assert!(!insp.bar_open());
}

#[test]
fn clicking_a_tab_in_the_sidebar_turns_the_page() {
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = opened();
    click(&mut insp, "OCCLUSION & BLOOM", size);
    assert_eq!(insp.tab, Tab::Occlusion);
    // And the page really is the one asked for: a control from it is now
    // findable, and one from the page before is not.
    let chrome = chrome(&insp, size);
    let labelled = |name: &str| {
        chrome
            .display
            .semantics
            .iter()
            .any(|e| e.semantics.label.as_deref() == Some(name))
    };
    assert!(labelled("BLOOM RADIUS"), "the occlusion page did not draw");
    assert!(!labelled("ALL"), "the shading page is still there");
}

#[test]
fn dragging_a_slider_in_the_sidebar_adopts_the_rig_and_moves_it() {
    // The one interaction the two-source design rests on: no button is pressed
    // first, and the drag starts from the value the slider was showing, which
    // while following was the scene's.
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = Inspector { tab: Tab::Key, ..opened() };
    insp.observe(Lighting { key_elevation_deg: 55.0, ..Lighting::STUDIO });

    let at = centre_of(&insp, "ELEVATION", size);
    let mut ui = Ui::new();
    let canvas = insp.canvas(size);
    let natural = Size::new(compressor::WIDTH, compressor::HEIGHT);
    let mut begun = false;
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    for ev in [
        Event::down(at, 0.0),
        Event::moved(at.offset(-60.0, 0.0), 0.1),
        Event::up(at.offset(-60.0, 0.0), 0.2),
    ] {
        let (chrome, fit) = shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut bundled::shaper());
        ui.set_fit(fit);
        for action in ui.event(ev, &chrome.display) {
            begun |= matches!(action, Action::Begin { .. });
            for command in commands(sidebar.apply(action)) {
                assert!(insp.apply(command, natural, canvas).is_none());
            }
        }
    }
    assert!(begun, "the press never reached a control");
    assert_eq!(insp.source, Source::Viewer, "the drag did not adopt the rig");
    assert!(
        insp.rig.key_elevation_deg < 55.0,
        "dragging left should lower the elevation, got {}",
        insp.rig.key_elevation_deg
    );
    // The scene's rig no longer overwrites what was just dialled in.
    insp.observe(Lighting { key_elevation_deg: 55.0, ..Lighting::STUDIO });
    assert!(insp.rig.key_elevation_deg < 55.0);
}

#[test]
fn dragging_the_saturation_tints_the_key_and_the_swatch_shows_it() {
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = Inspector { tab: Tab::KeyColour, ..opened() };
    let at = centre_of(&insp, "SAT", size);
    let mut ui = Ui::new();
    let canvas = insp.canvas(size);
    let natural = Size::new(compressor::WIDTH, compressor::HEIGHT);
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let swatch = |sidebar: &mut Sidebar, insp: &Inspector| {
        let (chrome, _) = shown(sidebar, insp, size, ScaleFactor::ONE, &mut bundled::shaper());
        let hex = chrome
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                fairlightui_core::display::Cmd::Text { spec, .. } => Some(spec.text.to_string()),
                _ => None,
            })
            .find(|t| t.starts_with('#'));
        hex.expect("the key page shows its colour")
    };
    assert_eq!(swatch(&mut sidebar, &insp), "#ffffff");
    for ev in [
        Event::down(at, 0.0),
        Event::moved(at.offset(40.0, 0.0), 0.1),
        Event::up(at.offset(40.0, 0.0), 0.2),
    ] {
        let (chrome, fit) = shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut bundled::shaper());
        ui.set_fit(fit);
        for action in ui.event(ev, &chrome.display) {
            for command in commands(sidebar.apply(action)) {
                assert!(insp.apply(command, natural, canvas).is_none());
            }
        }
    }
    let c = insp.rig.key_color;
    assert_eq!(insp.source, Source::Viewer);
    assert!(c.r > c.b, "dragging SAT right should warm a white key, got {c:?}");
    assert_ne!(swatch(&mut sidebar, &insp), "#ffffff", "the swatch did not follow");
}

#[test]
fn print_reaches_the_host_through_the_click_that_asked_for_it() {
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = opened();
    let said = click(&mut insp, "PRINT RIG", size);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("lighting {"), "{}", said[0]);
}

#[test]
fn every_tab_draws_and_lays_out_inside_the_sidebar() {
    // A page that overflows its column would spill over the canvas, and the
    // clip is what stops it. This is the cheaper half of that claim: every
    // page fits, so the clip is a guard rather than the thing holding the
    // layout together.
    let mut metrics = bundled::shaper();
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let size = LogicalSize::new(W as f32, H as f32);
    for tab in Tab::ALL {
        for source in [Source::Scene, Source::Viewer] {
            let insp = Inspector { tab, source, ..opened() };
            let chrome = drawn(shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut metrics));
            let left = W as f32 - sidebar_w();
            assert!(!chrome.display.cmds.is_empty(), "{} drew nothing", tab.name());
            for c in &chrome.display.cmds {
                let Some(r) = c.rect() else { continue };
                assert!(
                    r.x >= left - 0.01 && r.max_y() <= size.h + 0.01,
                    "{} put {r:?} outside the sidebar",
                    tab.name()
                );
            }
        }
    }
}

#[test]
fn a_held_sidebar_switch_sinks() {
    // The host hands the sidebar the control its router has held down before
    // drawing it; a switch held sits below the panel, as a button does.
    let size = LogicalSize::new(1200.0, 700.0);
    let insp = opened();
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let up = drawn(shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut bundled::shaper())).display.snapshot();
    sidebar.pointer(None, &[fairlightui_core::node::Id::new("rig/layer[0]/hit")]);
    let held = drawn(shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut bundled::shaper())).display.snapshot();
    let changed: Vec<(&str, &str)> = up.lines().zip(held.lines()).filter(|(a, b)| a != b).collect();
    assert_eq!(changed.len(), 2, "the switch and its label move, and nothing else: {changed:?}");
    // The sidebar's lengths are scaled, so the depth is not -0.5 as written;
    // what matters is that it is KEY that moved, and down.
    assert!(changed[1].1.contains("\"KEY\""), "{changed:?}");
    let elev = |line: &str| -> f32 {
        // A snapshot leaves out an elevation of zero, which is where a switch
        // standing 1px proud of a 1px recess is.
        line.split_whitespace().find_map(|w| w.strip_prefix("elev=")).map_or(0.0, |v| v.parse().expect("an elevation"))
    };
    assert!(elev(changed[0].1) < elev(changed[0].0), "{changed:?}");
}

#[test]
fn the_sidebar_is_built_again_when_what_it_shows_changes() {
    // It keeps the scene it last built, so whatever it shows has to reach
    // the comparison, or a frame draws the old readout under the new state.
    let size = LogicalSize::new(1200.0, 700.0);
    let mut insp = opened();
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let mut metrics = bundled::shaper();
    fn shows(sidebar: &mut Sidebar, insp: &Inspector, metrics: &mut fairlightui_text::Shaper, text: &str) -> bool {
        let size = LogicalSize::new(1200.0, 700.0);
        drawn(shown(sidebar, insp, size, ScaleFactor::ONE, metrics)).display.snapshot().contains(&format!("\"{text}\""))
    }
    let bar_shows = |sidebar: &mut Sidebar, insp: &Inspector, metrics: &mut fairlightui_text::Shaper, text: &str| {
        let (s, _) = bar_shown(sidebar, insp, size, metrics);
        s.display.snapshot().contains(&format!("\"{text}\""))
    };
    insp.bar_collapsed = false;
    assert!(bar_shows(&mut sidebar, &insp, &mut metrics, "100%"));
    insp.zoom = 2.0;
    assert!(bar_shows(&mut sidebar, &insp, &mut metrics, "200%"), "the zoom readout stayed at 100%");
    insp.layers[0] = false;
    assert!(shows(&mut sidebar, &insp, &mut metrics, "without the directional light"));
    let before = drawn(shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut metrics)).display.snapshot();
    insp.pan = LogicalPoint::new(40.0, 0.0);
    let panned = drawn(shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut metrics)).display.snapshot();
    assert_eq!(before, panned, "the sidebar does not show the pan");
}

/// Drag the control labelled `label` by `steps`, rebuilding the sidebar
/// before each event as the host does, so a sidebar that changes size under
/// the drag is placed where it now is.
fn drag_by(insp: &mut Inspector, label: &str, size: LogicalSize, unit: ScaleFactor, steps: &[f32]) {
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let (chrome, fit) = shown(&mut sidebar, insp, size, unit, &mut bundled::shaper());
    let e = chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label)).expect("drawn");
    let at = fit.point(e.rect.center());
    let natural = Size::new(compressor::WIDTH, compressor::HEIGHT);
    let mut ui = Ui::new();
    let events = std::iter::once(Event::down(at, 0.0))
        .chain(steps.iter().map(|dx| Event::moved(at.offset(*dx, 0.0), 0.1)))
        .chain(std::iter::once(Event::up(at.offset(*steps.last().unwrap_or(&0.0), 0.0), 0.2)));
    for ev in events {
        let (chrome, fit) = shown(&mut sidebar, insp, size, unit, &mut bundled::shaper());
        ui.set_fit(fit);
        for action in ui.event(ev, &chrome.display).into_iter().flat_map(|a| commands(sidebar.apply(a))) {
            let canvas = insp.canvas(size);
            assert!(insp.apply(action, natural, canvas).is_none());
        }
    }
}

#[test]
fn dragging_the_left_edge_resizes_the_sidebar_by_as_much_as_the_pointer_moved() {
    // The edge moves with the pointer, so the drag is measured in the window
    // and not in the sidebar's own pixels, which move under it. On a 1.5x
    // display, so the device pixels the pointer moves in are not logical
    // ones.
    let unit = ScaleFactor(1.5);
    let size = LogicalSize::new(W as f32, H as f32);
    let mut insp = opened();
    let narrowest = insp.sidebar_w();
    drag_by(&mut insp, "WIDTH", size, unit, &[-30.0, -90.0, -150.0]);
    let wider = insp.sidebar_w();
    assert!((wider - (narrowest + 100.0)).abs() < 0.5, "150 device pixels left made {narrowest} {wider}");

    // Back the other way, and past the narrowest, which holds.
    drag_by(&mut insp, "WIDTH", size, unit, &[60.0, 600.0]);
    assert!((insp.sidebar_w() - narrowest).abs() < 0.01, "{}", insp.sidebar_w());

    // And past the widest.
    drag_by(&mut insp, "WIDTH", size, unit, &[-3000.0]);
    assert_eq!(insp.width, Inspector::widths().1);
}

#[test]
fn a_wider_sidebar_lays_its_controls_out_across_its_width() {
    let size = LogicalSize::new(1600.0, H as f32);
    let narrow = opened();
    let wide = Inspector { width: Inspector::widths().0 * 1.5, ..opened() };
    let right_of = |insp: &Inspector, label: &str| {
        let chrome = chrome(insp, size);
        let e = chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label)).expect("drawn");
        (e.rect.x, e.rect.max_x())
    };
    for insp in [&narrow, &wide] {
        let chrome = chrome(insp, size);
        let left = size.w - insp.sidebar_w();
        for c in &chrome.display.cmds {
            let Some(r) = c.rect() else { continue };
            assert!(r.x >= left - 0.01 && r.max_x() <= size.w + 0.01, "{r:?} outside a sidebar from {left}");
        }
    }
    // A switch that grows spans more of it.
    let (a, b) = (right_of(&narrow, "RESET RIG"), right_of(&wide, "RESET RIG"));
    assert!(b.1 - b.0 > (a.1 - a.0) * 1.3, "{a:?} then {b:?}");

    // The edge is a strip down the whole left of it, however wide it is: in
    // the sidebar's own pixels, which its semantics stay in.
    for insp in [&narrow, &wide] {
        let chrome = chrome(insp, size);
        let e = chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("WIDTH")).expect("drawn");
        let tall = size.h / fairlightui_inspector::panel::SCALE;
        assert!(e.rect.x.abs() < 0.01 && e.rect.w < 10.0, "{:?}", e.rect);
        assert!(e.rect.y.abs() < 0.01 && (e.rect.h - tall).abs() < 0.01, "{:?} in {tall}", e.rect);
    }
}

#[test]
fn the_sidebar_document_says_nothing_is_wrong_with_it() {
    let files = fairlightui_inspector::panel::files().unwrap();
    let said = fairlightui_host::document::check_in(files, &fairlightui_inspector::sidebar::path(), fairlightui_lang::Mode::Complete);
    assert!(said.is_empty(), "{}", said.concat());
}

/// Each page is drawn with the Rust behind it, which writes nothing its
/// document does not declare; and the frame's switches reach the window,
/// and its drafts switches the viewed source.
#[test]
fn every_page_is_drawn_and_the_frame_answers_its_switches() {
    let size = LogicalSize::new(W as f32, H as f32);
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    for (mode, shows) in [(Mode::Rig, "SCENE"), (Mode::Lighting, "OVERRIDE HERE")] {
        let insp = Inspector { mode, ..opened() };
        let (chrome, _) = shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut bundled::shaper());
        assert!(chrome.display.semantics.iter().any(|e| e.semantics.label.as_deref() == Some(shows)), "{mode:?} shows no {shows}");
        let said = sidebar.view().hosted_mut().take_notices();
        assert!(said.is_empty(), "{mode:?}: {}", said.iter().map(ToString::to_string).collect::<String>());
    }
    {
        let insp = Inspector { mode: Mode::Finish, ..opened() };
        let (chrome, _) = shown(&mut sidebar, &insp, size, ScaleFactor::ONE, &mut bundled::shaper());
        assert!(chrome.display.snapshot().contains("click the scene to pick what is there"), "the finish page did not draw");
        let said = sidebar.view().hosted_mut().take_notices();
        assert!(said.is_empty(), "Finish: {}", said.iter().map(ToString::to_string).collect::<String>());
    }

    let mut insp = opened();
    click(&mut insp, "FINISH", size);
    assert_eq!(insp.mode, Mode::Finish);
    // Pressed twice, a momentary switch in the top bar is heard twice.
    insp.bar_collapsed = false;
    let mut sidebar = Sidebar::open().unwrap_or_else(|e| panic!("{e}"));
    let mut ui = Ui::new();
    let mut said = Vec::new();
    for _ in 0..2 {
        let (bar, fit) = bar_shown(&mut sidebar, &insp, size, &mut bundled::shaper());
        let e = bar.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("UNDO")).expect("an undo");
        let at = fit.point(e.rect.center());
        for ev in [Event::down(at, 0.0), Event::up(at, 0.1)] {
            let (bar, fit) = bar_shown(&mut sidebar, &insp, size, &mut bundled::shaper());
            ui.set_fit(fit);
            for action in ui.event(ev, &bar.display) {
                said.extend(sidebar.apply_bar(action));
            }
        }
    }
    let undo = Said::Revise(fairlightui_core::source::Revision::Undo);
    assert_eq!(said, [undo.clone(), undo]);
}
