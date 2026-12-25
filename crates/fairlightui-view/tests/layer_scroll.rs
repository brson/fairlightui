//! A layer over the viewed scene scrolls where its router scrolled it, as
//! the viewed scene does: the element page's panel is one.

use std::path::PathBuf;

use web_time::Instant;

use fairlightui_core::interact::{Event, EventKind};
use fairlightui_core::ui::Scheme;
use fairlightui_core::window::{DevicePoint, LogicalSize, ScaleFactor};
use fairlightui_host::Front;
use fairlightui_host::layers::{Layer, Layers};
use fairlightui_view::document::DocumentApp;

const DOC: &str = r#"scene {
  size = (100px, 100px)
  stack {
    pin = 0px; scroll = vertical
    column {
      w = 100pct
      for i in 0 .. 20 {
        stack { h = 20px; finish = { albedo = #808080 } }
      }
    }
  }
}
"#;

fn file() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fairlightui-layer-scroll-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.fui");
    std::fs::write(&path, DOC).unwrap();
    path
}

/// The top of the first thing drawn, as the layer is drawn.
fn top(layers: &mut Layers) -> f32 {
    let drawings = layers.drawings(0.0);
    let list = &drawings[0].list;
    list.cmds.iter().filter_map(|c| c.rect()).map(|r| r.y).fold(f32::INFINITY, f32::min)
}

#[test]
fn a_layer_is_drawn_where_its_router_scrolled_it() {
    let path = file();
    let front = Front::spawn(move |_| DocumentApp::open(&path).unwrap(), Instant::now(), Scheme::Dark, 1.0, || {}, |_| {});
    let mut layers = Layers::new();
    layers.push(Layer { front, input: true, sized: false });
    layers.front_mut(0).wait().expect("a first scene");
    layers.lay_out(LogicalSize::new(100.0, 100.0), ScaleFactor::ONE);
    layers.settle();
    let before = top(&mut layers);
    let wheel = Event::new(EventKind::Scroll { dx: 0.0, dy: -3.0 }, DevicePoint::new(50.0, 50.0), 0.0);
    layers.front_mut(0).input(wheel);
    let after = top(&mut layers);
    assert!(after < before, "the layer was drawn unscrolled: {before} then {after}");
}
