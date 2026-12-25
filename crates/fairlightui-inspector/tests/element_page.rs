//! The element page, end to end: pick a surface in a document's scene, drag a
//! slider in the sidebar, and find the next scene drawn from the literal
//! rewritten, and the file rewritten once committed. And the lighting page,
//! which rewrites the document's rig the same way.
//!
//! Set `FAIRLIGHTUI_SHOT=/tmp/finish.ppm` to write the window the last test
//! ends on, which is the way to look at the page without opening one.

use std::path::PathBuf;

use fairlightui_core::geom::Point;
use fairlightui_core::window::{DevicePoint, LogicalSize, ScaleFactor};
use fairlightui_core::interact::Event;
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_core::scene::Scene;
use fairlightui_core::source::{Revision, SourceEdit};
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Ui;
use fairlightui_gpu::{Frame, Renderer};
use fairlightui_text::bundled;

use fairlightui_host::document::DocumentApp;
use fairlightui_inspector::inspector::{Inspector, Mode};
use fairlightui_inspector::picker::View;
use fairlightui_inspector::sidebar::{Said, Sidebar};
use fairlightui_host::App;

const DOC: &str = r#"defs colors {
  let gray = #4b4b4b
  let red = #f33535
}

materials {
  paint = { roughness = 1, metallic = 0, specular = 0 }
}

scene {
  size = (200px, 100px)
  finish = { albedo = #000000, material = paint }
  row {
    pin = 20px; gap = 20px
    for c in [colors.gray, colors.red] {
      stack { w = 60px; finish = { albedo = c, material = paint } }
    }
  }
}
"#;

/// The window, at one device pixel per logical one.
const WINDOW: LogicalSize = LogicalSize::new(1000.0, 760.0);

/// A window the whole element page fits in, a material's every slider
/// included: the host presses where a control is drawn, not where the page
/// has scrolled it.
const TALL: LogicalSize = LogicalSize::new(1000.0, 1400.0);
const UNIT: ScaleFactor = ScaleFactor::ONE;

fn file(name: &str) -> PathBuf {
    file_of(name, DOC)
}

fn file_of(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fairlightui-element-page-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.fui");
    std::fs::write(&path, text).unwrap();
    path
}

/// The host's half: the app, the sidebar with its pages and the top bar,
/// and a router for each.
struct Host {
    app: DocumentApp,
    scene: Scene,
    insp: Inspector,
    sidebar: Sidebar,
    ui: Ui,
    bar_ui: Ui,
    metrics: fairlightui_text::Shaper,
    window: LogicalSize,
    /// How many revisions were sent to the app, comparisons aside, as the
    /// overlay counts them.
    sent: u64,
}

impl Host {
    fn open(path: &PathBuf) -> Host {
        // Every scene as it is once typing pauses, which is when the pages
        // read one: what they do with it is what is tested here.
        let mut app = DocumentApp::open(path).unwrap().typing_pause(std::time::Duration::ZERO);
        app.scheme(fairlightui_core::ui::Scheme::Dark);
        app.sources(true);
        let mut metrics = bundled::shaper();
        let scene = app.scene(0.0, &mut metrics);
        let insp = Inspector { mode: Mode::Element, collapsed: false, bar_collapsed: false, ..Inspector::default() };
        let sidebar = Sidebar::open().unwrap();
        let mut host = Host { app, scene, insp, sidebar, ui: Ui::new(), bar_ui: Ui::new(), metrics, window: WINDOW, sent: 0 };
        host.sidebar.observe(&host.scene, 0);
        host
    }

    /// Pick for the element page what is under `at` in the scene.
    fn pick(&mut self, at: Point) {
        self.sidebar.pick(&self.scene, at, self.sent);
    }

    /// Send `revision` to the app as the overlay does a revision of the
    /// source panel's, or of a page's made outside the sidebar: the pages
    /// moved by it, counted, and made.
    fn send(&mut self, revision: Revision) {
        self.sidebar.revised(&revision);
        self.sent += 1;
        self.app.revise(revision);
    }

    fn rebuild(&mut self) {
        let said: Vec<String> = self.app.notices().iter().map(ToString::to_string).collect();
        assert!(said.is_empty(), "the app said {}", said.concat());
        self.scene = self.app.scene(0.0, &mut self.metrics);
        self.sidebar.observe(&self.scene, self.sent);
    }

    fn chrome(&mut self) -> (Scene, fairlightui_core::fit::Fit) {
        self.sidebar.inspect(&self.insp);
        let (s, fit) = self.sidebar.scene(self.window, UNIT, &mut self.metrics as &mut dyn TextMeasure);
        ((*s).clone(), fit)
    }

    /// The top bar, as [`chrome`](Self::chrome) is the sidebar.
    fn bar(&mut self) -> (Scene, fairlightui_core::fit::Fit) {
        self.sidebar.inspect(&self.insp);
        let (s, fit) = self.sidebar.bar_scene(self.window, UNIT, 0.0, &mut self.metrics as &mut dyn TextMeasure);
        ((*s).clone(), fit)
    }

    /// Where the control labelled `label` is drawn in the sidebar or, with
    /// `bar`, the top bar, in the window.
    fn find(&mut self, label: &str, bar: bool) -> Option<DevicePoint> {
        let (chrome, fit) = if bar { self.bar() } else { self.chrome() };
        let e = chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label))?;
        Some(fit.point(e.rect.center()))
    }

    /// Where the control labelled `label` is drawn in the sidebar, in the
    /// window.
    fn centre_of(&mut self, label: &str) -> DevicePoint {
        self.find(label, false).unwrap_or_else(|| panic!("no control labelled {label} on the page"))
    }

    /// Send each event to the sidebar as the viewer does, its commands to
    /// the inspector and its revisions to the app, and count the edits.
    fn gesture(&mut self, events: impl IntoIterator<Item = Event>) -> usize {
        self.gesture_on(false, events)
    }

    /// The same, to the top bar with `bar`.
    fn gesture_on(&mut self, bar: bool, events: impl IntoIterator<Item = Event>) -> usize {
        let mut edits = 0;
        for ev in events {
            let (chrome, fit) = if bar { self.bar() } else { self.chrome() };
            let ui = if bar { &mut self.bar_ui } else { &mut self.ui };
            ui.set_fit(fit);
            for action in ui.event(ev, &chrome.display) {
                let said = if bar { self.sidebar.apply_bar(action) } else { self.sidebar.apply(action) };
                for said in said {
                    match said {
                        Said::Command(command) => {
                            let natural = self.scene.viewport();
                            let _ = self.insp.apply(command, natural, self.insp.canvas(self.window));
                        }
                        Said::Revise(revision) => {
                            edits += usize::from(matches!(revision, Revision::Edit(_)));
                            self.sent += u64::from(!matches!(revision, Revision::Compare(_)));
                            self.app.revise(revision);
                        }
                    }
                }
            }
            self.rebuild();
        }
        edits
    }

    fn view(&self) -> View {
        self.sidebar.picker().view()
    }

    /// What the lighting page shows, told the inspector first, as the window
    /// tells the sidebar when it changes: the page reads the scene only once
    /// it is shown.
    fn lighting(&mut self) -> fairlightui_inspector::lighting_page::View {
        self.sidebar.inspect(&self.insp);
        self.sidebar.lighting().view()
    }

    /// Press the key that compares the drafts with the files, as the
    /// viewer does: the sidebar asks the app.
    fn flick(&mut self) {
        for said in self.sidebar.compare() {
            let Said::Revise(revision) = said else { panic!("a comparison asks only of the source") };
            self.app.revise(revision);
        }
        self.rebuild();
    }

    /// Click the button labelled `label`, in the top bar if it is there.
    fn press(&mut self, label: &str) {
        let (bar, at) = match self.find(label, true) {
            Some(at) => (true, at),
            None => (false, self.centre_of(label)),
        };
        self.gesture_on(bar, [Event::down(at, 0.0), Event::up(at, 0.1)]);
    }

    /// Drag the slider labelled `label` by `dx`.
    fn drag(&mut self, label: &str, dx: f32) {
        let at = self.centre_of(label);
        let to = at.offset(dx, 0.0);
        let moves = (1..=4).map(|i| Event::moved(at.offset(dx * i as f32 / 4.0, 0.0), 0.1 * i as f64));
        let edits = self.gesture(std::iter::once(Event::down(at, 0.0)).chain(moves).chain([Event::up(to, 0.5)]));
        assert!(edits > 1, "the drag of {label} made {edits} edits");
    }

    /// The roughness the first patch is drawn with.
    fn roughness(&self) -> f32 {
        let id = self
            .scene
            .display
            .cmds
            .iter()
            .find_map(|c| {
                (c.key().is_some() && c.rect().is_some_and(|r| r.contains(Point::new(40.0, 50.0))))
                    .then(|| c.finishes().next().unwrap().material)
            })
            .unwrap();
        self.scene.materials.get(id).roughness
    }
}

#[test]
fn picking_a_patch_finds_where_its_colour_and_material_are_written() {
    let path = file("pick");
    let mut host = Host::open(&path);
    assert!(!host.view().picked);
    // The first patch: 20px in, 60px wide.
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    assert!(v.picked, "{v:?}");
    assert_eq!(v.hex, "#4b4b4b");
    assert!(v.title.starts_with("STACK  doc.fui:"), "{}", v.title);
    assert!(v.albedo.contains("#4b4b4b  doc.fui:2"), "{}", v.albedo);
    assert!(v.material.contains("paint  doc.fui:"), "{}", v.material);
    // Every field the material has, those its definition does not write
    // at their defaults.
    let labels: Vec<&str> = v.sliders.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(&labels[..7], ["L*", "C*", "HUE", "ROUGHNESS", "METALLIC", "SPECULAR", "ANISOTROPY  default"]);
    assert_eq!(labels.len(), 3 + 15 + 1, "{labels:?}");
    assert_eq!(labels.last(), Some(&"GRAIN ANGLE  default"));

    // The second, and then the backdrop, whose colour is written in place.
    host.pick(Point::new(120.0, 50.0));
    assert_eq!(host.view().hex, "#f33535");
    host.pick(Point::new(5.0, 5.0));
    assert!(host.view().albedo.contains("#000000  doc.fui:12"), "{}", host.view().albedo);
}

#[test]
fn dragging_a_slider_rewrites_the_literal_and_the_scene_follows() {
    let path = file("drag");
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));

    // Lightness up: the grey stays grey, lighter, in the file and drawn.
    let at = host.centre_of("L*");
    let to = at.offset(40.0, 0.0);
    let edits = host.gesture([Event::down(at, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
    assert!(edits > 0, "the drag rewrote nothing");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), DOC, "drafted, not yet written");
    assert_eq!(host.sidebar.drafted(), "1 uncommitted step");
    host.press("COMMIT");
    assert_eq!(host.sidebar.drafted(), "nothing uncommitted");
    let text = std::fs::read_to_string(&path).unwrap();
    let written = text.lines().nth(1).unwrap().trim().strip_prefix("let gray = #").expect("still a literal").to_string();
    let v = host.view();
    assert_eq!(v.hex, format!("#{written}"), "drawn is not written");
    let n = u32::from_str_radix(&written, 16).unwrap();
    let (r, g, b) = (n >> 16, (n >> 8) & 0xff, n & 0xff);
    assert!(r == g && g == b && r > 0x4b, "#{written} is not a lighter grey");
    // Nothing else moved.
    assert!(text.contains("let red = #f33535"));

    // Roughness down, a number of another length than the one written.
    let at = host.centre_of("ROUGHNESS");
    let to = at.offset(-50.0, 0.0);
    assert!(host.gesture([Event::down(at, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]) > 0);
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    let rough: f32 = text
        .split("roughness = ")
        .nth(1)
        .and_then(|s| s.split(',').next())
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or_else(|| panic!("{text}"));
    assert!(rough < 1.0, "{rough}");
    assert!(text.contains(&format!("let gray = #{written}")), "a later edit undid an earlier one:\n{text}");
    let id = host.scene.display.cmds.iter().find_map(|c| (c.key().is_some() && c.rect().is_some_and(|r| r.contains(Point::new(40.0, 50.0)))).then(|| c.finishes().next().unwrap().material)).unwrap();
    assert_eq!(host.scene.materials.get(id).roughness, rough);

    shoot(&mut host);
}

/// Write the window as the viewer draws it, if asked to.
fn shoot(host: &mut Host) {
    let Ok(path) = std::env::var("FAIRLIGHTUI_SHOT") else { return };
    let Some(adapter) = pollster::block_on(async {
        let instance = wgpu::Instance::default();
        fairlightui_gpu::best_adapter(&instance, None).await
    }) else {
        eprintln!("no graphics adapter; no shot");
        return;
    };
    let mut r = pollster::block_on(Renderer::with_adapter(&adapter)).unwrap();
    let insp = &host.insp;
    let fit = insp.fit(host.scene.viewport(), insp.canvas(WINDOW), UNIT);
    let list = host.scene.display.fitted(fit);
    let atlas = fairlightui_host::text::atlas_for(&list);
    let (chrome, cfit) = host.chrome();
    let chrome_list = chrome.display.fitted(cfit);
    let chrome_atlas = fairlightui_host::text::atlas_for(&chrome_list);
    let frame = |display, materials, lighting, glyphs| Frame {
        display,
        materials,
        lighting,
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: OOTF_UNITY,
        glyphs,
        view: fairlightui_gpu::View::Lit,
    };
    let img = r.render_layers_to_image(
        &[
            frame(&list, &host.scene.materials, host.scene.lighting.scaled(fit.scale), &atlas),
            frame(&chrome_list, &chrome.materials, chrome.lighting.scaled(cfit.scale), &chrome_atlas),
        ],
        WINDOW.w as u32,
        WINDOW.h as u32,
    );
    img.write_ppm(&path).expect("write the shot");
    eprintln!("wrote {path}");
}

/// The browser's selection is the element page's pick: a line chosen in the
/// tree is picked by the key of its element's own box, and a click on
/// nothing lets both go.
#[test]
fn a_line_chosen_in_the_browser_is_the_element_pages_pick() {
    let path = file("browsed");
    let mut host = Host::open(&path);
    let mut browser = fairlightui_inspector::browser::Browser::open().unwrap();
    browser.observe(&host.scene);
    let o = &host.scene.sources.as_ref().unwrap().outline;
    let red = o
        .written
        .iter()
        .position(|w| &*w.name == "stack" && w.rect.is_some_and(|r| r.contains(Point::new(120.0, 50.0))))
        .expect("the red patch");
    browser.select(red);
    host.sidebar.choose(&host.scene, browser.selected_ident(), host.sent);
    assert_eq!(host.view().hex, "#f33535");

    let off = Point::new(-10.0, -10.0);
    assert!(!browser.pick(&host.scene, off));
    assert_eq!(browser.selected_ident(), None);
    host.pick(off);
    assert!(!host.view().picked);
}

/// Each drag is one step, undone and redone whole; a revert goes back to
/// what was committed; and only a commit writes the file.
#[test]
fn undo_redo_and_revert_step_through_the_drafts() {
    let path = file("history");
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    let grey = host.view().hex;

    host.drag("L*", 40.0);
    let lighter = host.view().hex;
    assert_ne!(lighter, grey);
    host.drag("ROUGHNESS", -50.0);
    let rough = host.roughness();
    assert!(rough < 1.0, "{rough}");
    assert_eq!(host.sidebar.drafted(), "2 uncommitted steps");

    host.press("UNDO");
    assert_eq!(host.roughness(), 1.0, "the roughness drag undone whole");
    assert_eq!(host.view().hex, lighter, "the lightness kept");
    let at = host.view().sliders.iter().find(|s| s.label == "ROUGHNESS").unwrap().at;
    assert_eq!(at, 1.0, "the slider follows the undo");
    host.press("UNDO");
    assert_eq!(host.view().hex, grey);
    assert_eq!(host.sidebar.drafted(), "nothing uncommitted");
    host.press("REDO");
    host.press("REDO");
    assert_eq!((host.view().hex, host.roughness()), (lighter.clone(), rough));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), DOC);

    // Committed, changed again, and reverted to the commit.
    host.press("COMMIT");
    let committed = std::fs::read_to_string(&path).unwrap();
    assert!(committed.contains(&format!("let gray = {lighter}")), "{committed}");
    host.drag("L*", -80.0);
    assert_ne!(host.view().hex, lighter);
    host.press("REVERT");
    assert_eq!((host.view().hex, host.roughness()), (lighter, rough));
    assert_eq!(host.sidebar.drafted(), "nothing uncommitted");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), committed);
}

/// A literal shared with other elements says how many, since rewriting it
/// changes them too: here, the grey both loops' patches and nothing else.
#[test]
fn a_shared_literal_says_how_many_more_it_feeds() {
    let path = file_of("shared", &DOC.replace("[colors.gray, colors.red]", "[colors.gray, colors.red, colors.gray]"));
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    let grey = v.made.iter().find(|m| m.leaf.is_some()).unwrap();
    assert_eq!(grey.written, "#4b4b4b");
    assert_eq!(grey.note, "doc.fui:2, in 1 more");
}

/// A finish made by arithmetic: a palette colour times a gain.
const MADE: &str = r#"let base = #335577
let gain = 1.5

materials {
  paint = { roughness = 1, metallic = 0, specular = 0 }
}

scene {
  size = (200px, 100px)
  finish = { albedo = #000000, material = paint }
  stack { pin = 20px; finish = { albedo = base * gain, material = paint } }
}
"#;

/// A finish made of two literals by arithmetic shows both, under what
/// made it; either is chosen, and the sliders rewrite the one chosen.
#[test]
fn every_literal_a_finish_was_made_of_can_be_chosen_and_rewritten() {
    let path = file_of("made", MADE);
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    assert_eq!(v.albedo, "ALBEDO made of the literals below");
    let leaves: Vec<&str> = v.made.iter().filter(|m| m.leaf.is_some()).map(|m| m.written.as_str()).collect();
    assert_eq!(leaves, ["#335577", "1.5", "paint"], "the literals, and the material named");
    assert!(v.made.iter().any(|m| m.written == "base * gain"), "{:?}", v.made);
    let note = |v: &View, leaf: usize| v.made.iter().find(|m| m.leaf == Some(leaf)).unwrap().note.clone();
    assert_eq!(note(&v, 0), "doc.fui:1", "used here alone");
    // The first literal that can be is chosen until another is: the colour.
    let labels = |v: &View| v.sliders.iter().map(|s| s.label.clone()).collect::<Vec<_>>();
    assert_eq!(labels(&v)[..3], ["L*", "C*", "HUE"]);
    let before = v.hex.clone();

    host.press("1.5");
    let v = host.view();
    assert_eq!(labels(&v)[..2], ["VALUE", "ROUGHNESS"]);
    assert_eq!((v.sliders[0].lo, v.sliders[0].hi), (0.0, 3.0));
    host.drag("VALUE", -40.0);
    let v = host.view();
    assert_ne!(v.hex, before, "the gain moved and the colour did not");
    let gain = |host: &Host| {
        let lines = host.view().made;
        lines.iter().find(|m| m.leaf == Some(1)).map(|m| m.written.clone()).unwrap()
    };
    let drafted = gain(&host);
    assert!(drafted.parse::<f32>().unwrap() < 1.5, "{drafted}");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), MADE, "drafted, not yet written");

    // The colour, chosen again, keeps the gain.
    host.press("#335577");
    host.drag("L*", 40.0);
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(&format!("let gain = {drafted}")), "{text}");
    assert!(!text.contains("#335577"), "the colour was not rewritten:\n{text}");
    shoot(&mut host);
}

/// The page scrolls, so a finish made of many parts does not push its
/// material's sliders out of reach: a wheel over the tree moves them up.
#[test]
fn the_element_page_scrolls() {
    let path = file_of("scrolls", MADE);
    let mut host = Host::open(&path);
    // As short as the window may be, which the page does not fit.
    host.window = LogicalSize::new(WINDOW.w, host.insp.min_window().h);
    host.pick(Point::new(40.0, 50.0));
    let rough = |host: &mut Host| {
        let (chrome, _) = host.chrome();
        let shown = host.ui.scrolled(&chrome.display).into_owned();
        let e = shown.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("ROUGHNESS")).expect("the slider");
        e.rect.y
    };
    let before = rough(&mut host);
    // Over the note beside a literal, which takes no wheel of its own.
    let over = host.centre_of("1.5").offset(100.0, 0.0);
    host.gesture([Event::scroll(over, 0.0, -3.0, 0.0)]);
    let after = rough(&mut host);
    assert!(after < before, "the sliders did not move up: {before} to {after}");
}

/// A fraction dragged to an end is still a fraction: written `0.0`, not
/// `0`, which reads back as a whole number and whose slider then only
/// snaps between whole ones.
#[test]
fn a_fraction_dragged_to_its_end_can_be_dragged_back() {
    let path = file_of("ends", &MADE.replace("let gain = 1.5", "let gain = 0.5"));
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    host.press("0.5");
    let gain = |host: &Host| host.view().made.iter().find(|m| m.leaf == Some(1)).unwrap().written.clone();
    host.drag("VALUE", -400.0);
    assert_eq!(gain(&host), "0.0", "the end, written as a fraction");
    host.drag("VALUE", 60.0);
    let now: f32 = gain(&host).parse().unwrap();
    assert!(now > 0.0 && now < 1.0 && now.fract() != 0.0, "stuck at {now}");
    host.drag("VALUE", 400.0);
    assert_eq!(gain(&host), "1.0");
    host.drag("VALUE", -60.0);
    let now: f32 = gain(&host).parse().unwrap();
    assert!(now > 0.0 && now < 1.0, "stuck at {now}");
}

/// The literal chosen is held where it is written, not by its place in the
/// tree: an edit made in an editor that puts another literal before it in
/// the tree leaves it chosen.
#[test]
fn a_chosen_literal_stays_chosen_when_the_tree_reorders() {
    let path = file_of("reorder", MADE);
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    host.press("1.5");
    let chosen = |v: &View| v.made.iter().find(|m| m.leaf == v.chosen).unwrap().written.clone();
    assert_eq!(chosen(&host.view()), "1.5");

    // Written in an editor: a literal before the gain, which the gain's own
    // line does not move.
    let edited = MADE.replace("albedo = base * gain", "albedo = base * 0.5 * gain");
    std::fs::write(&path, &edited).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    host.rebuild();
    let v = host.view();
    let leaves: Vec<&str> = v.made.iter().filter(|m| m.leaf.is_some()).map(|m| m.written.as_str()).collect();
    assert_eq!(leaves, ["#335577", "0.5", "1.5", "paint"]);
    assert_eq!(chosen(&v), "1.5", "the gain, not what is now in its place");
}

/// A slider set where it already stands writes nothing: a number written
/// more finely than the slider's steps is not rounded by being touched.
#[test]
fn a_number_is_not_rewritten_by_a_slider_that_did_not_move() {
    let path = file_of("fine", &MADE.replace("let gain = 1.5", "let gain = 0.8869"));
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    host.press("0.8869");
    let at = host.view().sliders[0].at;
    assert_eq!(host.sidebar.picker_mut().set(0, at), None, "rewritten where it stood");
    let edit = host.sidebar.picker_mut().set(0, 0.5).expect("moved");
    assert_eq!(edit.now, "0.5");
}

/// A finish of a fraction written whole and a boolean, through names.
const PLACED: &str = r#"let amount = 1
let warm = true

materials {
  paint = { roughness = 1, metallic = 0, specular = 0 }
}

scene {
  size = (200px, 100px)
  finish = { albedo = #000000, material = paint }
  stack { pin = 20px; finish = { albedo = if warm { darken(#aa5522, amount) } else { #335577 }, material = paint } }
}
"#;

/// A literal is edited as what its place takes, not as what it happens to
/// be written as: `1` where `darken` takes a fraction slides from 0 to 1
/// and is written as one, and a boolean is set by its switches.
#[test]
fn a_literal_is_edited_as_its_place_takes() {
    let path = file_of("placed", PLACED);
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    // Chosen before anything is asked: the first with sliders, the colour,
    // and not the condition before it.
    let v = host.view();
    assert_eq!(v.made.iter().find(|m| m.leaf == v.chosen).unwrap().written, "#aa5522");
    assert_eq!(v.flag, None);

    host.press("1");
    let v = host.view();
    assert_eq!((v.sliders[0].label.as_str(), v.sliders[0].lo, v.sliders[0].hi), ("VALUE", 0.0, 1.0), "a fraction");
    host.drag("VALUE", -60.0);
    let amount = host.view().made.into_iter().find(|m| m.leaf == host.view().chosen).unwrap().written;
    let now: f32 = amount.parse().unwrap();
    assert!(now > 0.0 && now < 1.0, "written {amount}, not snapped to a whole one");

    host.press("true");
    let v = host.view();
    assert_eq!(v.flag, Some(true));
    assert!(v.sliders.iter().all(|s| !s.literal), "a boolean has no slider");
    let before = v.hex.clone();
    host.press("FALSE");
    let v = host.view();
    assert_eq!(v.flag, Some(false));
    assert_eq!(v.hex, "#335577", "the other branch");
    assert!(v.made.iter().any(|m| m.leaf.is_some() && m.written == "false"), "{:?}", v.made);
    host.press("UNDO");
    assert_eq!(host.view().hex, before);
    assert_eq!(host.view().flag, Some(true));
}

/// The finish's material is a part of its tree like a literal: chosen,
/// it is named among the materials in scope where it is named, the
/// document's and the prelude's, and the choice is written there, one step
/// to undo.
#[test]
fn a_finishs_material_is_chosen_by_name() {
    let path = file("material");
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    // The patch's own roughness, as its material slider says it.
    let roughness = |host: &Host| host.view().sliders.iter().find(|s| s.label == "ROUGHNESS").unwrap().at;
    assert_eq!(roughness(&host), 1.0);
    assert!(host.view().names.is_empty(), "the colour is chosen first");

    host.press("paint");
    let v = host.view();
    assert_eq!(v.names.first().map(String::as_str), Some("paint"), "the document's own first");
    assert!(v.names.iter().any(|n| n == "lens"), "{:?}", v.names);
    assert_eq!(v.named, Some(0));
    assert!(v.sliders.iter().all(|s| !s.literal), "a name has no slider");

    host.press("lens");
    let v = host.view();
    assert_eq!(v.names[v.named.unwrap()], "lens");
    assert!(v.material.starts_with("MATERIAL lens"), "{}", v.material);
    assert!((roughness(&host) - 0.15).abs() < 1e-6, "drawn with the prelude's lens");
    assert!(std::fs::read_to_string(&path).unwrap().contains("material = paint"), "drafted, not written");

    host.press("UNDO");
    assert_eq!(host.view().named, Some(0));
    assert_eq!(roughness(&host), 1.0);
}

const LIT: &str = r#"lighting {
  ambient = 0.3
  key_intensity = 0.5 * 2
}

scene {
  size = (200px, 100px)
  finish = { albedo = #808080 }
  stack { pin = 20px; finish = { albedo = #4b4b4b } }
}
"#;

/// A host on the lighting page of `text`.
fn lit(name: &str, text: &str) -> (PathBuf, Host) {
    let path = file_of(name, text);
    let mut host = Host::open(&path);
    host.insp.mode = Mode::Lighting;
    (path, host)
}

#[test]
fn the_lighting_page_lists_each_field_where_it_is_written() {
    let (_, mut host) = lit("lighting-list", LIT);
    let v = host.lighting();
    assert!(v.title.starts_with("LIGHTING  doc.fui"), "{}", v.title);
    let field = |name: &str| v.fields.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("no `{name}` in {v:?}"));
    assert!(field("ambient").written);
    assert_eq!(field("ambient").value, "0.3");
    assert!(field("key_intensity").written);
    assert_eq!(field("key_intensity").value, "1");
    assert!(!field("exposure").written);
    assert_eq!(field("exposure").value, "1.0");
    assert!(v.fields.iter().all(|f| f.name != "normalize"), "the document does not write it");

    // A field written as an expression shows what it was made of, its first
    // literal chosen.
    host.press("key_intensity");
    let v = host.lighting();
    assert!(v.written);
    assert_eq!(v.from, "key_intensity = 0.5 * 2");
    assert!(v.made.iter().all(|m| !m.note.starts_with("prelude")), "{:?}", v.made);
    let leaves: Vec<&str> = v.made.iter().filter(|m| m.leaf.is_some()).map(|m| m.written.as_str()).collect();
    assert_eq!(leaves, ["0.5", "2"]);
    assert_eq!(v.chosen, Some(0));
    assert_eq!(v.sliders.len(), 2, "the literal's, and the field's own");
}

#[test]
fn a_field_the_document_does_not_write_is_overridden_and_then_moved() {
    let (path, mut host) = lit("lighting-override", LIT);
    host.press("exposure");
    let v = host.lighting();
    assert!(!v.written);
    assert!(v.from.contains("the prelude's"), "{}", v.from);
    assert!(v.made[0].note.starts_with("prelude.fui:"), "{:?}", v.made);

    host.press("OVERRIDE HERE");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), LIT, "drafted, not yet written");
    let v = host.lighting();
    assert!(v.written, "{v:?}");
    assert_eq!(host.sidebar.drafted(), "1 uncommitted step");
    assert_eq!(v.fields.iter().find(|f| f.name == "exposure").unwrap().value, "1.0");
    assert_eq!(host.scene.lighting.exposure, 1.0, "the override is the prelude's value");

    // Across where the schema says an exposure is usefully moved, not the
    // 0 to 1 a bare number of 1 would be guessed to go, so it goes up.
    let s = &host.lighting().sliders[0];
    assert_eq!((s.lo, s.hi), (0.0, 4.0));
    host.drag("VALUE", 60.0);
    let exposure = host.scene.lighting.exposure;
    assert!(exposure > 1.0, "{exposure}");
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    let written = text.split("exposure = ").nth(1).and_then(|s| s.lines().next()).unwrap_or_else(|| panic!("{text}"));
    assert_eq!(written.parse::<f32>().unwrap(), exposure);
    assert!(text.starts_with("lighting {\n  ambient = 0.3\n  key_intensity = 0.5 * 2\n  exposure = "), "{text}");

    // Undone, it is the prelude's again.
    host.press("UNDO");
    host.press("UNDO");
    let v = host.lighting();
    assert!(!v.fields.iter().find(|f| f.name == "exposure").unwrap().written, "{v:?}");
}

/// Each page follows the other's edits: moved by them, and reading the
/// scene after them.
#[test]
fn the_two_pages_follow_each_others_edits() {
    let (_, mut host) = lit("lighting-both", LIT);
    host.pick(Point::new(40.0, 50.0));
    assert_eq!(host.view().hex, "#4b4b4b");
    host.press("ambient");
    host.drag("VALUE", 40.0);
    let ambient = host.scene.lighting.ambient;
    assert!(ambient > 0.3, "{ambient}");
    assert!(host.view().picked, "the element page lost its pick");
    assert_eq!(host.sidebar.drafted(), "1 uncommitted step");

    host.insp.mode = Mode::Element;
    host.drag("L*", 40.0);
    assert_ne!(host.view().hex, "#4b4b4b");
    host.insp.mode = Mode::Lighting;
    let v = host.lighting();
    assert_eq!(host.sidebar.drafted(), "2 uncommitted steps");
    assert_eq!(v.fields.iter().find(|f| f.name == "ambient").unwrap().value, format!("{ambient}"));
    host.drag("VALUE", -40.0);
    assert!(host.scene.lighting.ambient < ambient, "the lighting page stopped following");
}

/// An edit neither page made, as the source panel types, moves what both
/// hold, so a slider dragged before any scene after it is read rewrites its
/// literal where it now is.
#[test]
fn an_edit_typed_elsewhere_moves_the_literals_the_pages_hold() {
    let (path, mut host) = lit("lighting-typed", LIT);
    host.pick(Point::new(40.0, 50.0));
    host.press("ambient");
    let file = host.scene.sources.as_ref().unwrap().text.as_ref().unwrap().file.clone();
    let typed = Revision::Edit(SourceEdit { file, start: 0, end: 0, was: "".into(), now: "// typed\n".into() });
    host.send(typed);
    host.drag("VALUE", 40.0);
    let ambient = host.scene.lighting.ambient;
    assert!(ambient > 0.3, "{ambient}");
    host.insp.mode = Mode::Element;
    host.drag("L*", 40.0);
    assert_ne!(host.view().hex, "#4b4b4b");
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("// typed\nlighting {\n  ambient = "), "{text}");
    assert!(!text.contains("#4b4b4b"), "{text}");
}

/// A field the document does not write is the prelude's, edited where the
/// prelude writes it, as a theme role is on the element page: drafted, and
/// never committed here, since that would write the prelude every document
/// reads.
#[test]
fn a_field_the_document_does_not_write_is_moved_in_the_prelude() {
    let (path, mut host) = lit("lighting-prelude", LIT);
    host.press("exposure");
    assert!(!host.lighting().written);
    host.drag("VALUE", -60.0);
    let exposure = host.scene.lighting.exposure;
    assert!(exposure < 1.0, "{exposure}");
    let v = host.lighting();
    assert!(!v.written, "still the prelude's: {v:?}");
    assert_eq!(v.fields.iter().find(|f| f.name == "exposure").unwrap().value.parse::<f32>().unwrap(), exposure);
    assert_eq!(host.sidebar.drafted(), "1 uncommitted step");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), LIT, "the document is not what changed");
    host.press("REVERT");
    assert_eq!(host.scene.lighting.exposure, 1.0);
    assert_eq!(host.sidebar.drafted(), "nothing uncommitted");
}

/// A field made of arithmetic has a slider of its own, over the field's
/// span, which moves the chosen literal to whatever makes the field what
/// it asks.
#[test]
fn a_fields_own_slider_solves_for_the_chosen_literal() {
    let (path, mut host) = lit("lighting-solve", LIT);
    host.press("key_intensity");
    let v = host.lighting();
    let labels: Vec<&str> = v.sliders.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["VALUE", "KEY_INTENSITY"]);
    let field = &v.sliders[1];
    assert_eq!((field.lo, field.hi), (0.0, 4.0));
    assert!((field.at - 0.25).abs() < 1e-6, "1 of 0 to 4: {}", field.at);

    host.drag("KEY_INTENSITY", 50.0);
    let intensity = host.scene.lighting.key_intensity;
    assert!(intensity > 1.0, "{intensity}");
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    let written: f32 = text
        .split("key_intensity = ")
        .nth(1)
        .and_then(|s| s.split(" * 2").next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("the 2 is kept and the 0.5 rewritten:\n{text}"));
    assert!((written * 2.0 - intensity).abs() < 1e-5, "{written} * 2 is not {intensity}");

    // A field written as a literal has no slider but the literal's.
    host.press("ambient");
    let labels: Vec<String> = host.lighting().sliders.iter().map(|s| s.label.clone()).collect();
    assert_eq!(labels, ["VALUE"]);
}

const LAYOUT: &str = r#"let unit = 4px

scene {
  size = (200px, 100px)
  finish = { albedo = #000000 }
  row {
    pin = 20px; gap = 20px
    stack { w = 60px; radius = unit * 1.5; elevation = 2px; finish = { albedo = #4b4b4b } }
    stack { w = 60px; finish = { albedo = #f33535 } }
  }
}
"#;

/// The picked element's other properties are listed below its finish, and
/// one shown in the finish's place is edited as a rig field is: its
/// literals slid across their spans, and one made of arithmetic by a slider
/// of its own.
#[test]
fn a_picked_elements_properties_are_edited_in_the_finishs_place() {
    let path = file_of("layout", LAYOUT);
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    let names: Vec<&str> = v.props.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["finish", "w", "radius", "elevation"]);
    assert_eq!(v.prop, 0);
    assert_eq!(v.props[2].value, "6px");

    // A literal: slid across the schema's span for an elevation.
    host.sidebar.picker_mut().choose_prop(3);
    let v = host.view();
    assert_eq!(v.prop, 3);
    let labels: Vec<&str> = v.sliders.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["VALUE"], "a literal's alone, and no material's");
    assert_eq!((v.sliders[0].lo, v.sliders[0].hi), (-8.0, 8.0));

    // Arithmetic: the chosen literal, `unit`'s 4px, solved for by the
    // radius's own slider.
    host.press("radius");
    let v = host.view();
    assert_eq!(v.prop, 2);
    let labels: Vec<&str> = v.sliders.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["VALUE", "RADIUS"]);
    let radius = &v.sliders[1];
    assert_eq!((radius.lo, radius.hi, radius.unit.as_str()), (0.0, 32.0, "px"));
    host.drag("RADIUS", 40.0);
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    let unit: f32 = text
        .strip_prefix("let unit = ")
        .and_then(|s| s.split("px").next())
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("{text}"));
    assert!(unit > 4.0, "{text}");
    assert!(text.contains("radius = unit * 1.5"), "the 1.5 is kept:\n{text}");
    assert_eq!(host.view().props[2].value, format!("{}px", fairlightui_lang::value::format_num(unit * 1.5)));

    // And back to the finish, with its swatch and its material's sliders.
    host.press("finish");
    let v = host.view();
    assert_eq!(v.prop, 0);
    assert_eq!(v.hex, "#4b4b4b");
}

/// An element that painted nothing where it was clicked is picked there
/// all the same, by its box: a click between a row's children picks the
/// row, whose properties are listed and edited as any picked element's, and
/// which has no finish to show.
#[test]
fn a_row_is_picked_between_its_children_and_its_gap_edited() {
    let path = file_of("row", LAYOUT);
    let mut host = Host::open(&path);
    let between = Point::new(90.0, 50.0);
    host.pick(between);
    let v = host.view();
    assert!(v.picked && !v.finish, "{}", v.title);
    assert!(v.title.starts_with("ROW  "), "{}", v.title);
    let names: Vec<&str> = v.props.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["pin", "gap"], "no finish listed");
    assert_eq!(v.prop, 0, "the first property shown, having no finish");

    // The browser picks the same row there.
    let mut browser = fairlightui_inspector::browser::Browser::open().unwrap();
    browser.observe(&host.scene);
    assert!(browser.pick(&host.scene, between));
    let o = &host.scene.sources.as_ref().unwrap().outline;
    assert_eq!(&*o.written[browser.selected().unwrap()].name, "row");

    host.press("gap");
    let v = host.view();
    assert_eq!(v.prop, 1);
    assert_eq!((v.sliders[0].lo, v.sliders[0].hi), (0.0, 48.0), "the schema's span for a gap");
    host.drag("VALUE", 40.0);
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("gap = 20px") && text.contains("gap = "), "{text}");
    assert!(text.contains("pin = 20px"), "{text}");

    // Outside the row, the scene painted, and is picked with its finish.
    host.pick(Point::new(5.0, 5.0));
    let v = host.view();
    assert!(v.finish && v.title.starts_with("SCENE"), "{}", v.title);
    assert_eq!(v.props[0].name, "finish");
}

const SIZES: &str = r#"let k = 1.5
scene {
  size = (200px, 100px)
  finish = { albedo = #000000 }
  row {
    pin = 20px
    stack { size = (40px * k, 30px); finish = { albedo = #4b4b4b } }
    stack { w = 50pct; finish = { albedo = #f33535 } }
  }
}
"#;

/// A size is slid across the room it is laid out in, the scene's box: a
/// length in pixels from none to all of it on its own axis, and a share of
/// its parent from 0 to 100%. A pair is each of its two so, and has a
/// slider of its own for each made of arithmetic.
#[test]
fn a_size_is_slid_across_its_parents_box() {
    let path = file_of("sizes", SIZES);
    let mut host = Host::open(&path);
    let centre = |host: &Host, prop: &str| {
        let o = &host.scene.sources.as_ref().unwrap().outline;
        let w = o.written.iter().find(|w| &*w.name == "stack" && w.props.iter().any(|f| &*f.name == prop)).unwrap();
        let r = w.rect.unwrap();
        Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    // The scene the stacks are in.
    let (across, down) = (200.0, 100.0);

    host.pick(centre(&host, "size"));
    host.press("size");
    let leaf = |host: &Host, written: &str| host.view().made.iter().find(|m| m.written == written).and_then(|m| m.leaf).unwrap();
    // The 40px, which the first of the pair is made of by arithmetic: its
    // own slider goes as far as keeps the width within the scene, and the
    // pair's first has a slider of its own across the scene's width.
    let i = leaf(&host, "40px");
    host.sidebar.picker_mut().choose_literal(i);
    let v = host.view();
    let labels: Vec<&str> = v.sliders.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["VALUE", "SIZE X"]);
    assert_eq!((v.sliders[1].lo, v.sliders[1].hi, v.sliders[1].unit.as_str()), (0.0, across, "px"));
    assert!((v.sliders[0].hi - across / 1.5).abs() < 0.1, "{:?}", v.sliders[0]);

    // The 30px is the second as it is, slid across the scene's height, with
    // no slider of its own: its literal's is the same.
    let i = leaf(&host, "30px");
    host.sidebar.picker_mut().choose_literal(i);
    let v = host.view();
    let labels: Vec<&str> = v.sliders.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, ["VALUE"]);
    assert_eq!((v.sliders[0].lo, v.sliders[0].hi), (0.0, down));

    // The width's own slider moves the 40px to make the width what it asks,
    // and leaves `k` and the height as they are.
    let i = leaf(&host, "40px");
    host.sidebar.picker_mut().choose_literal(i);
    host.drag("SIZE X", 30.0);
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("(40px * k, 30px)") && text.contains("px * k, 30px)"), "{text}");
    assert!(text.starts_with("let k = 1.5\n"), "{text}");

    // A share of the row it is in, from none of it to all.
    let mut host = Host::open(&path);
    host.pick(centre(&host, "w"));
    host.press("w");
    let v = host.view();
    assert_eq!((v.sliders[0].lo, v.sliders[0].hi, v.sliders[0].unit.as_str()), (0.0, 100.0, "pct"));
}

/// A finish made of more parts than the tree has room for lists every one,
/// and the tree scrolls in its own box: a wheel over it moves its last
/// literal up and leaves the sliders below where they were.
#[test]
fn a_long_tree_lists_every_part_and_scrolls_on_its_own() {
    let gains = vec!["1"; 20].join(" * ");
    let doc = MADE.replace("albedo = base * gain", &format!("albedo = base * {gains}"));
    let path = file_of("long", &doc);
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    assert_eq!(v.made.iter().filter(|m| m.leaf.is_some()).count(), 22, "the colour, twenty gains and the material");
    assert!(v.made.iter().all(|m| m.written != "..."), "none is cut: {:?}", v.made);
    let at = |host: &mut Host| {
        let (chrome, _) = host.chrome();
        let shown = host.ui.scrolled(&chrome.display).into_owned();
        let y = |label: &str| shown.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label)).unwrap().rect.y;
        (y("paint"), y("ROUGHNESS"))
    };
    let (last, rough) = at(&mut host);
    // Over the tree's first lines, which are drawn below the tabs.
    let over = host.centre_of("ELEMENT").offset(0.0, 200.0);
    host.gesture([Event::scroll(over, 0.0, -3.0, 0.0)]);
    let (last_after, rough_after) = at(&mut host);
    assert!(last_after < last, "the tree did not scroll: {last} to {last_after}");
    assert_eq!(rough_after, rough, "the page scrolled, not the tree");
}


/// DISK draws the files as saved and DRAFT the drafts again, the page
/// holding its pick and its sliders meanwhile; the key does the same, and a
/// slider touched while the files are drawn edits the drafts.
#[test]
fn the_drafts_are_compared_with_the_files() {
    let path = file("compare");
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    let saved = host.roughness();
    host.drag("ROUGHNESS", -40.0);
    let drafted = host.roughness();
    assert_ne!(drafted, saved);
    let sliders = host.view().sliders;

    host.press("DISK");
    assert_eq!(host.roughness(), saved);
    assert_eq!(host.sidebar.drafted(), "as saved, without 1 uncommitted step");
    assert_eq!(host.view().sliders, sliders, "the page let go of the drafts");
    host.press("DRAFT");
    assert_eq!(host.roughness(), drafted);
    assert_eq!(host.sidebar.drafted(), "1 uncommitted step");

    host.flick();
    assert_eq!(host.roughness(), saved);
    host.drag("ROUGHNESS", -40.0);
    assert_ne!(host.roughness(), saved);
    assert_ne!(host.roughness(), drafted);
    assert_eq!(host.sidebar.drafted(), "2 uncommitted steps");
    host.flick();
    assert_eq!(host.roughness(), saved);
    host.flick();
    assert_ne!(host.roughness(), saved);

    assert_eq!(std::fs::read_to_string(&path).unwrap(), DOC, "drafted, not yet written");
    host.press("COMMIT");
    assert_ne!(std::fs::read_to_string(&path).unwrap(), DOC);
}

/// A palette whose colour is scaled by a lightness written apart, and a
/// sheet that lists it: a lightness under 0.2 scales it by less than
/// nothing, which leaves it out, and the sheet, which names it, will not
/// draw.
const PALETTE: &str = "let l = 0.5\nlet red = #f33535 * ((l - 0.2) / l)\n";
const SHEET: &str = r#"use "pal.fui" as pal

materials {
  paint = { roughness = 1, metallic = 0, specular = 0 }
}

let patches = [pal.red]

scene {
  size = (200px, 100px)
  finish = { albedo = #000000, material = paint }
  row {
    pin = 20px; gap = 20px
    for c in patches {
      stack { w = 60px; finish = { albedo = c, material = paint } }
    }
  }
}
"#;

/// A draft the document will not draw from leaves the last picture that
/// drew, and the page keeps what it holds of the drafts rather than reading
/// older drafts' places from that picture's scene: the edits after it are
/// made, and one the document draws from again is drawn.
#[test]
fn a_draft_that_will_not_draw_does_not_lose_the_page_its_place() {
    let path = file_of("unread", SHEET);
    std::fs::write(path.with_file_name("pal.fui"), PALETTE).unwrap();
    let mut host = Host::open(&path);
    host.pick(Point::new(40.0, 50.0));
    host.press("0.5");
    let drawn = |host: &Host| host.view().hex;
    let before = drawn(&host);

    // Each step as a drag makes it, its edit drafted and the scene after it
    // read, without the router: the slider is below the window.
    let slide = |host: &mut Host, to: f32| {
        let edit = host.sidebar.picker_mut().set(0, to).expect("an edit");
        host.send(Revision::Edit(edit));
        host.scene = host.app.scene(0.0, &mut host.metrics);
        host.sidebar.observe(&host.scene, host.sent);
        host.app.notices().iter().map(ToString::to_string).collect::<String>()
    };
    let said = slide(&mut host, 0.0);
    assert!(said.contains("no field `red`"), "the draft drew: {said}");
    assert_eq!(drawn(&host), before, "the last picture is drawn");
    let said = slide(&mut host, 0.05);
    assert!(!said.contains("not rewritten"), "{said}");
    let said = slide(&mut host, 0.9);
    assert!(!said.contains("not rewritten") && !said.contains("Error"), "{said}");
    assert_ne!(drawn(&host), before, "the draft that draws again is drawn");
    assert_eq!(std::fs::read_to_string(path.with_file_name("pal.fui")).unwrap(), PALETTE);
}

const GRAINED: &str = r#"materials {
  grained = { roughness = 0.4, anisotropy = 0.6, grain = radial, texture = noise, texture_relief = 0.5px }
}

scene {
  size = (200px, 100px)
  finish = { albedo = #000000 }
  row {
    pin = 20px; gap = 20px
    stack { w = 60px; finish = { albedo = #808080, material = grained } }
    text { content = "AB"; size = 20px; align = right; finish = { albedo = #808080 } }
  }
}
"#;

/// The material the first patch is drawn with: drawn over the backdrop,
/// so the last drawn there.
fn first_material(host: &Host) -> fairlightui_core::material::Material {
    let id = host
        .scene
        .display
        .cmds
        .iter()
        .rev()
        .find_map(|c| {
            (c.key().is_some() && c.rect().is_some_and(|r| r.contains(Point::new(40.0, 50.0))))
                .then(|| c.finishes().next().unwrap().material)
        })
        .unwrap();
    host.scene.materials.get(id).clone()
}

/// A material's pattern and its grain are words its definition writes, each
/// switched among those it takes, and a linear grain's angle is a slider.
#[test]
fn a_materials_pattern_and_grain_are_switched_and_its_angle_slid() {
    use fairlightui_core::material::Grain;
    use fairlightui_core::texture::Pattern;

    let path = file_of("grain", GRAINED);
    let mut host = Host::open(&path);
    host.window = TALL;
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    assert_eq!(v.textures, ["none", "noise", "streaks", "dimples", "pebbles"]);
    assert_eq!(v.texture, Some(1));
    assert_eq!(v.grains, ["radial", "linear"]);
    assert_eq!(v.grain, Some(0));
    assert!(!v.sliders.iter().any(|s| s.label == "GRAIN ANGLE"), "a radial grain has no angle");

    host.press("dimples");
    assert_eq!(first_material(&host).texture.pattern, Pattern::Dimples);
    assert_eq!(host.view().texture, Some(3));

    // Made linear, it is written with an angle, which a slider then moves.
    host.press("linear");
    assert_eq!(first_material(&host).grain, Grain::Linear(0.0));
    let v = host.view();
    assert_eq!(v.grain, Some(1));
    let angle = v.sliders.iter().find(|s| s.label == "GRAIN ANGLE").expect("a linear grain's angle");
    assert_eq!((angle.lo, angle.hi, angle.unit.as_str()), (0.0, 180.0, "deg"));
    host.drag("GRAIN ANGLE", 60.0);
    let Grain::Linear(a) = first_material(&host).grain else { panic!("the grain is linear still") };
    assert!(a > 0.0, "the angle did not move: {a}");

    host.press("radial");
    assert_eq!(first_material(&host).grain, Grain::Radial);
    assert_eq!(host.view().grain, Some(0));
}

/// A word an element is given is a leaf of its tree, named as any of the
/// words its place takes.
#[test]
fn a_word_is_switched_among_those_its_place_takes() {
    let path = file_of("word", GRAINED);
    let mut host = Host::open(&path);
    host.pick(Point::new(120.0, 50.0));
    host.press("align");
    let v = host.view();
    assert_eq!(v.names, ["left", "center", "right"]);
    assert_eq!(v.named, Some(2));
    host.press("center");
    assert_eq!(host.view().named, Some(1));
    assert!(host.view().props.iter().any(|p| p.name == "align" && p.value == "center"), "{:?}", host.view().props);
}

/// A word is not switched to one bound where it is written, which written
/// there would read the binding.
#[test]
fn a_word_is_not_switched_to_a_name_bound_where_it_is_written() {
    let text = GRAINED.replace("scene {", "let center = 20px\n\nscene {").replace("gap = 20px", "gap = center");
    let path = file_of("bound_word", &text);
    let mut host = Host::open(&path);
    host.pick(Point::new(120.0, 50.0));
    host.press("align");
    let v = host.view();
    assert_eq!(v.names, ["left", "right"]);
    assert_eq!(v.named, Some(1));
    host.press("left");
    assert!(host.view().props.iter().any(|p| p.name == "align" && p.value == "left"), "{:?}", host.view().props);
}

/// A field the material's definition does not write is at its default,
/// and dragged is written after its last field, once: the drags after it
/// rewrite it, and an undo takes it back out.
#[test]
fn a_field_a_material_does_not_write_is_written_when_moved() {
    let path = file("unwritten");
    let mut host = Host::open(&path);
    host.window = TALL;
    host.pick(Point::new(40.0, 50.0));
    let sheen = |host: &Host| host.view().sliders.iter().find(|s| s.label == "SHEEN" || s.label == "SHEEN  default").map(|s| (s.label.clone(), s.at)).unwrap();
    assert_eq!(sheen(&host), ("SHEEN  default".to_string(), 0.0));
    assert_eq!(first_material(&host).sheen, 0.0);

    host.drag("SHEEN  default", 60.0);
    let once = first_material(&host).sheen;
    assert!(once > 0.0, "the sheen did not move: {once}");
    let (label, at) = sheen(&host);
    assert_eq!(label, "SHEEN");
    assert!(at > 0.0, "{at}");
    host.drag("SHEEN", 30.0);
    assert!(first_material(&host).sheen > once, "the written field was not dragged on");

    host.press("UNDO");
    assert_eq!(first_material(&host).sheen, once);
    host.press("UNDO");
    assert_eq!(first_material(&host).sheen, 0.0, "the field taken back out");
    assert_eq!(sheen(&host).0, "SHEEN  default");
    host.press("REDO");
    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.matches("sheen").count(), 1, "{text}");
    assert!(text.contains(&format!("paint = {{ roughness = 1, metallic = 0, specular = 0, sheen = {}", once)), "{text}");
}

/// A material's pattern and grain its definition does not write are their
/// defaults, `none` and `linear`, and switched or slid are written.
#[test]
fn a_pattern_and_a_grain_a_material_does_not_write_are_written_when_switched() {
    use fairlightui_core::material::Grain;
    use fairlightui_core::texture::Pattern;

    let path = file("unwritten_words");
    let mut host = Host::open(&path);
    host.window = TALL;
    host.pick(Point::new(40.0, 50.0));
    let v = host.view();
    assert_eq!((v.texture, v.grain), (Some(0), Some(1)));
    assert_eq!(first_material(&host).grain, Grain::Linear(0.0));

    // The default, chosen, writes nothing.
    host.press("none");
    assert_eq!(host.sidebar.drafted(), "nothing uncommitted");
    host.press("noise");
    assert_eq!(first_material(&host).texture.pattern, Pattern::Noise);
    host.drag("GRAIN ANGLE  default", 60.0);
    let Grain::Linear(a) = first_material(&host).grain else { panic!("the grain is linear") };
    assert!(a > 0.0, "the angle did not move: {a}");
    host.press("radial");
    assert_eq!(first_material(&host).grain, Grain::Radial);

    host.press("COMMIT");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("specular = 0, texture = noise, grain = radial }"), "{text}");
}
