//! The browser over a document's scene: the tree it shows, what selecting
//! says, picking from the scene, and how it is drawn.
//!
//! Driven as the host drives it, with no window: the scene is a real
//! document's, asked for its sources; the browser's controls are found by
//! their labels and clicked through a router.
//!
//! Set `FAIRLIGHTUI_SHOT=/tmp/shot.ppm` to write what the render test draws.

use std::path::PathBuf;

use fairlightui_core::fit::Fit;
use fairlightui_core::geom::{Point, Size};
use fairlightui_core::interact::Event;
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_core::scene::Scene;
use fairlightui_core::ui::Ui;
use fairlightui_core::window::{DevicePoint, LogicalRect, LogicalSize, ScaleFactor};
use fairlightui_gpu::{Frame, Renderer};
use fairlightui_lang::{Document, Hosted};
use fairlightui_text::bundled;
use fairlightui_inspector::browser::Browser;

const W: f32 = 1200.0;
const H: f32 = 640.0;

fn window() -> LogicalSize {
    LogicalSize::new(W, H)
}

fn compressor() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../fairlightui-lang/examples/compressor.fui"))
}

/// The compressor as a document, asked where everything in it was written.
fn scene() -> Scene {
    let mut hosted = Hosted::new(Document::open(compressor()).unwrap_or_else(|e| panic!("{e}")));
    hosted.set_sources(true);
    hosted.frame(0.0, &mut bundled::shaper())
}

/// Where the scene is drawn: in the canvas right of a browser `left` wide,
/// at one scene pixel to one logical one.
fn scene_fit(scene: &Scene, left: f32) -> Fit {
    let canvas = LogicalRect::new(left, 0.0, W - left, H).to_device(ScaleFactor::ONE);
    Fit::within(scene.viewport(), canvas, 1.0)
}

fn browser_scene(b: &mut Browser, _scene: &Scene) -> (Scene, Fit) {
    let (s, f) = b.scene(window(), ScaleFactor::ONE, 1.0, 1.0, 1.0, &mut bundled::shaper());
    ((*s).clone(), f)
}

/// The window point at the middle of the browser's control labelled
/// `label`, the `nth` of those there are.
fn centre_of(b: &mut Browser, scene: &Scene, label: &str, nth: usize) -> DevicePoint {
    let (chrome, fit) = browser_scene(b, scene);
    let e = chrome
        .display
        .semantics
        .iter()
        .filter(|e| e.semantics.label.as_deref() == Some(label))
        .nth(nth)
        .unwrap_or_else(|| panic!("no control labelled {label} in the browser"));
    fit.point(e.rect.center())
}

/// Click at `at`, rebuilding the browser each event as the host does.
fn click_at(b: &mut Browser, scene: &Scene, at: DevicePoint) {
    let mut ui = Ui::new();
    for ev in [Event::down(at, 0.0), Event::up(at, 0.1)] {
        let (chrome, fit) = browser_scene(b, scene);
        ui.set_fit(fit);
        for action in ui.event(ev, &chrome.display) {
            b.apply(action);
        }
    }
}

fn click(b: &mut Browser, scene: &Scene, label: &str, nth: usize) {
    let at = centre_of(b, scene, label, nth);
    click_at(b, scene, at);
}

fn labels(b: &mut Browser, scene: &Scene) -> Vec<String> {
    let (chrome, _) = browser_scene(b, scene);
    chrome.display.semantics.iter().filter_map(|e| e.semantics.label.as_ref().map(|l| l.to_string())).collect()
}

/// An open browser that has seen the compressor.
fn opened() -> (Browser, Scene) {
    let scene = scene();
    let mut b = Browser::open().unwrap_or_else(|e| panic!("{e}"));
    b.set_open(true);
    b.observe(&scene);
    (b, scene)
}

#[test]
fn the_browser_starts_collapsed_to_a_switch_at_the_top_left() {
    let scene = scene();
    let mut b = Browser::open().unwrap_or_else(|e| panic!("{e}"));
    assert!(!b.is_open() && !b.is_open() && b.panel_w(1.0, 1.0, 1.0) == 0.0);
    assert_eq!(labels(&mut b, &scene), ["SHOW BROWSER"]);
    let at = centre_of(&mut b, &scene, "SHOW BROWSER", 0);
    assert!(at.x < 40.0 && at.y < 40.0, "{at:?}");
    click(&mut b, &scene, "SHOW BROWSER", 0);
    assert!(b.is_open());
    // And the one at the top of the open browser folds it again, from the
    // same place.
    assert_eq!(centre_of(&mut b, &scene, "HIDE BROWSER", 0), at);
    click(&mut b, &scene, "HIDE BROWSER", 0);
    assert!(!b.is_open());
}

#[test]
fn the_tree_shows_the_document_and_folds_its_components() {
    let (mut b, scene) = opened();
    let l = labels(&mut b, &scene);
    assert!(l.contains(&"scene".to_string()), "{l:?}");
    // The compressor's knobs are instances of `lib_knob`, closed, so what is
    // inside them is not listed until one is opened.
    let knobs = l.iter().filter(|l| *l == "lib_knob").count();
    assert!(knobs >= 1, "{l:?}");
    let before = l.len();
    click(&mut b, &scene, "OPEN", 0);
    let after = labels(&mut b, &scene);
    assert!(after.len() > before || after.contains(&"CLOSE".to_string()), "nothing opened: {after:?}");
    assert!(after.contains(&"CLOSE".to_string()), "{after:?}");
}

#[test]
fn selecting_a_line_says_what_the_element_was_written_as() {
    let (mut b, scene) = opened();
    click(&mut b, &scene, "lib_knob", 0);
    let i = b.selected().expect("selected");
    let o = &scene.sources.as_ref().unwrap().outline;
    assert_eq!(&*o.written[i].name, "lib_knob");
    let texts = |b: &mut Browser| -> Vec<String> {
        let (chrome, _) = browser_scene(b, &scene);
        chrome
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                fairlightui_core::display::Cmd::Text { spec, .. } => Some(spec.text.to_string()),
                _ => None,
            })
            .collect()
    };
    let top = texts(&mut b);
    for want in ["ELEMENT", "PROPS", "component", "knob.fui"] {
        assert!(top.iter().any(|t| t.contains(want)), "no {want} in {top:?}");
    }
    // The rest is past the end of the list, which scrolls.
    let bar = {
        let (chrome, _) = browser_scene(&mut b, &scene);
        chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("INFO SCROLL")).unwrap().id.unwrap()
    };
    b.apply(fairlightui_core::ui::Action::SetValue { id: bar, normalized: 0.0 });
    let end = texts(&mut b);
    let info = b.info();
    let last = info.last().expect("lines");
    let said = [&last.value, &last.note, &last.name].into_iter().find(|t| !t.trim().is_empty()).expect("a line says something");
    assert!(end.iter().any(|t| t.trim() == said.trim()), "the end shows the last line, {said:?}, in {end:?}");
    for want in ["SLOTS", "in input", "LETS"] {
        assert!(info.iter().any(|l| l.name.contains(want) || l.note.contains(want)), "no {want} in the info");
    }
}

#[test]
fn a_click_on_the_scene_selects_what_was_drawn_there_and_opens_the_tree_to_it() {
    let (mut b, scene) = opened();
    // The middle of the first knob the compressor draws.
    let o = &scene.sources.as_ref().unwrap().outline;
    let knob = o.written.iter().position(|w| &*w.name == "lib_knob").expect("a knob");
    let r = o.written[knob].rect.expect("laid out");
    let at = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    assert!(b.pick(&scene, at));
    let picked = b.selected().expect("picked");
    assert!(o.ancestry(picked).any(|i| i == knob), "{} is not in the knob", o.written[picked].name);
    // Inside a component that was closed, and now open to it, with its line
    // lit.
    let (chrome, _) = browser_scene(&mut b, &scene);
    assert!(chrome.display.semantics.iter().any(|e| e.semantics.label.as_deref() == Some("CLOSE")));
    // And marked where the scene draws it.
    let mark = b.mark().expect("a box");
    assert!(mark.contains(at) || picked != knob, "{mark:?} {at:?}");
}

#[test]
fn the_tree_scrolls_by_its_scrollbar_and_shows_only_what_fits() {
    let (mut b, scene) = opened();
    // Everything opened, which is more than fits.
    let o = scene.sources.as_ref().unwrap().outline.clone();
    let deepest = o.written.iter().enumerate().max_by_key(|(i, _)| o.ancestry(*i).count()).map(|(i, _)| i).unwrap();
    b.pick(&scene, o.written[deepest].rect.unwrap().center());
    for _ in 0..40 {
        let l = labels(&mut b, &scene);
        if !l.contains(&"OPEN".to_string()) {
            break;
        }
        click(&mut b, &scene, "OPEN", 0);
    }
    let rows = |b: &mut Browser| {
        let (chrome, _) = browser_scene(b, &scene);
        let tree = chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("TREE")).unwrap().rect;
        let n = chrome
            .display
            .semantics
            .iter()
            .filter(|e| e.semantics.role == fairlightui_core::semantics::Role::Button && tree.contains(e.rect.center()))
            .filter(|e| !matches!(e.semantics.label.as_deref(), Some("OPEN" | "CLOSE")))
            .count();
        (n, tree)
    };
    let (n, tree) = rows(&mut b);
    // As many as fit, which the list reads from where it was laid out:
    // more than it would guess.
    assert_eq!(n, (tree.h / 16.0).floor() as usize, "{n} lines in a list {} tall", tree.h);
    assert!(n > 8, "only {n} lines");

    let first = |b: &mut Browser| labels(b, &scene).into_iter().find(|l| !["HIDE BROWSER", "PICK", "TREE"].contains(&l.as_str())).unwrap();
    // To the top, then to the bottom, by the scrollbar's slot.
    let bar = {
        let (chrome, _) = browser_scene(&mut b, &scene);
        chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some("TREE SCROLL")).unwrap().id.unwrap()
    };
    b.apply(fairlightui_core::ui::Action::SetValue { id: bar, normalized: 1.0 });
    let top = first(&mut b);
    assert_eq!(top, "scene");
    b.apply(fairlightui_core::ui::Action::SetValue { id: bar, normalized: 0.0 });
    assert_ne!(first(&mut b), "scene", "the tree did not scroll");
}

#[test]
fn the_browser_draws_over_the_scene_and_marks_the_selection() {
    let (mut b, scene) = opened();
    click(&mut b, &scene, "lib_knob", 0);
    let fit = scene_fit(&scene, b.panel_w(1.0, 1.0, 1.0));
    let (chrome, cfit) = browser_scene(&mut b, &scene);
    let r = fit.rect(b.mark().expect("a box"));
    assert!(r.x >= b.panel_w(1.0, 1.0, 1.0), "the mark is under the browser: {r:?}");
    // The mark is in the scene's units, drawn with the scene's fit.
    let mut marker = fairlightui_inspector::mark::Mark::open().unwrap_or_else(|e| panic!("{e}"));
    marker.rect = b.mark();
    marker.px = 1.0 / fit.scale;
    let mark = marker.scene(&mut bundled::shaper());

    let Some(mut renderer) = pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
        Renderer::with_adapter(&adapter).await.ok()
    }) else {
        eprintln!("no graphics adapter; skipping");
        return;
    };
    let scene_list = scene.display.fitted(fit);
    let chrome_list = chrome.display.fitted(cfit);
    let mark_list = mark.display.fitted(fit);
    let atlas = fairlightui_host::text::atlas_for(&scene_list);
    let mark_atlas = fairlightui_host::text::atlas_for(&mark_list);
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
    let under = frame(&scene_list, &scene.materials, scene.lighting.scaled(fit.scale), &atlas);
    let marked = frame(&mark_list, &mark.materials, mark.lighting.scaled(fit.scale), &mark_atlas);
    let over = frame(&chrome_list, &chrome.materials, chrome.lighting.scaled(cfit.scale), &chrome_atlas);
    let img = renderer.render_layers_to_image(&[under, marked, over], W as u32, H as u32);
    let unmarked = {
        let under = frame(&scene_list, &scene.materials, scene.lighting.scaled(fit.scale), &atlas);
        let over = frame(&chrome_list, &chrome.materials, chrome.lighting.scaled(cfit.scale), &chrome_atlas);
        renderer.render_layers_to_image(&[under, over], W as u32, H as u32)
    };
    if let Ok(path) = std::env::var("FAIRLIGHTUI_SHOT") {
        img.write_ppm(&path).expect("write the shot");
        eprintln!("wrote {path}");
    }
    // The browser is opaque, and the scene is drawn beside it.
    assert_eq!(img.pixel(4, (H / 2.0) as u32)[3], 255);
    // And the outline is just outside the selected element's box.
    let (x, y) = ((r.x - 1.0) as u32, (r.y + r.h / 2.0) as u32);
    assert_ne!(img.pixel(x, y), unmarked.pixel(x, y), "no outline at {x},{y} around {r:?}");
    let _ = Size::ZERO;
}


#[test]
fn the_split_is_between_the_two_panels_and_moves_them() {
    let (mut b, scene) = opened();
    let rect = |b: &mut Browser, label: &str| {
        let (chrome, _) = browser_scene(b, &scene);
        chrome.display.semantics.iter().find(|e| e.semantics.label.as_deref() == Some(label)).unwrap().rect
    };
    let (tree, split, info) = (rect(&mut b, "TREE"), rect(&mut b, "SPLIT"), rect(&mut b, "INFO"));
    assert!(split.y >= tree.max_y() && split.max_y() <= info.y, "{tree:?} {split:?} {info:?}");
    // Clear of the header's switches, which a sash over them would take
    // clicks from.
    assert!(split.y > rect(&mut b, "HIDE BROWSER").max_y());

    // Dragged up, the tree is shorter and the info taller.
    let at = centre_of(&mut b, &scene, "SPLIT", 0);
    let mut ui = Ui::new();
    let to = DevicePoint::new(at.x, at.y - 60.0);
    for ev in [Event::down(at, 0.0), Event::moved(to, 0.05), Event::up(to, 0.1)] {
        let (chrome, fit) = browser_scene(&mut b, &scene);
        ui.set_fit(fit);
        for action in ui.event(ev, &chrome.display) {
            b.apply(action);
        }
    }
    let (tree2, info2) = (rect(&mut b, "TREE"), rect(&mut b, "INFO"));
    assert!(tree2.h < tree.h - 20.0 && info2.h > info.h + 20.0, "{tree:?} {tree2:?} / {info:?} {info2:?}");
}

/// A property not written as a literal is shown with what it was made of:
/// each part as written, down to the literals, each with where it is.
#[test]
fn a_property_says_what_it_was_made_of() {
    let dir = std::env::temp_dir().join(format!("fairlightui-browser-made-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.fui");
    std::fs::write(
        &path,
        "let base = #1d1d1d\nlet bright = 1.5\nscene {\n  size = (40px, 20px)\n  stack { size = (20px, 20px); finish = { albedo = base * bright } }\n}\n",
    )
    .unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    hosted.set_sources(true);
    let scene = hosted.frame(0.0, &mut bundled::shaper());
    let mut b = Browser::open().unwrap_or_else(|e| panic!("{e}"));
    b.set_open(true);
    b.observe(&scene);
    let o = &scene.sources.as_ref().unwrap().outline;
    b.select(o.written.iter().position(|w| &*w.name == "stack").expect("the stack"));
    let lines: Vec<(String, String, String)> = b.info().into_iter().map(|l| (l.name, l.value, l.note)).collect();
    let has = |name: &str, value: &str, note: &str| {
        lines.iter().any(|(n, v, t)| n.trim() == name && v == value && t.contains(note))
    };
    assert!(has("finish", "{ albedo = base * bright }", ""), "{lines:#?}");
    assert!(has("literal", "#1d1d1d", "doc.fui:1"), "{lines:#?}");
    assert!(has("literal", "1.5", "doc.fui:2"), "{lines:#?}");
    assert!(has("name", "base", ""), "{lines:#?}");
    // A size written as a literal says where, on its own line.
    assert!(lines.iter().any(|(n, v, t)| n == "size" && v == "(20px, 20px)" && t.is_empty() || t.contains("doc.fui")));
}
