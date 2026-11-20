//! A four-channel mixer: a document for the controls, Rust for the signal.
//!
//!     cargo run -p fairlightui-view --example mixer
//!     cargo run -p fairlightui-view --example mixer -- --zoom 2
//!     cargo run -p fairlightui-view --example mixer -- --png /tmp/mixer.png
//!
//! `mixer.fui` is everything you see and everything you can change: the
//! faders, pans and mutes are its own model's slots, and its controls write
//! them with no Rust involved. What a document cannot be is an audio engine,
//! so that is what this file is. Before each frame [`Engine::run`] reads the
//! slots the controls wrote and writes back what each channel and the bus are
//! sending, and the meters and the clip lamp draw those. A channel's meter is
//! its own envelope times its fader, the master meter is the sum of what the
//! channels send, and the lamp lights when that sum runs out of room.
//!
//! The document is reloaded when it is saved, and the mixer keeps its
//! settings across the reload: the new document's model starts from the old
//! one's wherever the two have a slot in common.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use fairlightui_core::node::Id;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Model, Value};

const CHANNELS: usize = 4;

/// What the bus is at when it counts as clipping.
const CLIP: f32 = 0.98;

/// The stand-in for audio: a function from the controls and the clock to the
/// levels the meters show.
struct Engine;

impl Engine {
    /// What channel `i` is sending, before the fader.
    fn envelope(i: usize, t: f64) -> f32 {
        let rate = 0.7 + i as f64 * 0.31;
        let phase = i as f64 * 1.1;
        let v = ((t * rate + phase).sin() * 0.5 + 0.5) as f32;
        // Squared, so the meters spend most of their time low and peak
        // briefly, which is what makes a peak readable at all.
        v * v
    }

    /// Read the controls from `model` and write the levels into it.
    fn run(model: &mut Model, t: f64) {
        let gain = nums(model, "gain");
        let pan = nums(model, "pan");
        let muted = bools(model, "muted");
        let master = model.get("master").and_then(Value::as_num).expect("`master` is a number");

        let (mut left, mut right) = (Vec::new(), Vec::new());
        for i in 0..CHANNELS {
            let g = if muted[i] { 0.0 } else { gain[i] };
            let v = Engine::envelope(i, t) * g;
            left.push((v * (1.0 - pan[i]) * 2.0).min(1.0));
            right.push((v * pan[i] * 2.0).min(1.0));
        }
        let k = master / CHANNELS as f32 * 2.0;
        let bus_left = left.iter().sum::<f32>() * k;
        let bus_right = right.iter().sum::<f32>() * k;

        model.set("left", list(left.into_iter().map(Value::num)));
        model.set("right", list(right.into_iter().map(Value::num)));
        model.set("bus_left", Value::num(bus_left));
        model.set("bus_right", Value::num(bus_right));
        model.set("clipping", Value::Bool(bus_left.max(bus_right) >= CLIP));
    }
}

/// A list slot of `CHANNELS` values, each read by `read`.
fn channels<T>(model: &Model, name: &str, read: fn(&Value) -> Option<T>) -> Vec<T> {
    let Some(Value::List(xs)) = model.get(name) else { panic!("`{name}` is a list") };
    assert_eq!(xs.len(), CHANNELS, "`{name}` has one entry per channel");
    xs.iter().map(|x| read(x).unwrap_or_else(|| panic!("`{name}` holds {x:?}"))).collect()
}

fn nums(model: &Model, name: &str) -> Vec<f32> {
    channels(model, name, Value::as_num)
}

fn bools(model: &Model, name: &str) -> Vec<bool> {
    channels(model, name, Value::as_bool)
}

fn list(xs: impl Iterator<Item = Value>) -> Value {
    Value::List(xs.collect::<Arc<[Value]>>())
}

/// The mixer document, with the engine running under it.
struct Mixer {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When each file the document was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
}

impl Mixer {
    fn new(path: PathBuf) -> Mixer {
        let doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        let stamp = RefCell::new(doc.stamp());
        Mixer { path, hosted: RefCell::new(Hosted::new(doc)), stamp }
    }

    /// Reparse if the document was saved, keeping the settings.
    fn reload_if_changed(&self) {
        let now = self.hosted.borrow().doc.stamp();
        if now == *self.stamp.borrow() {
            return;
        }
        *self.stamp.borrow_mut() = now;
        match Document::open(&self.path) {
            Ok(mut doc) => {
                *self.stamp.borrow_mut() = doc.stamp();
                let mut hosted = self.hosted.borrow_mut();
                let old = &hosted.doc.model;
                for name in old.names() {
                    if doc.model.get(name).is_some() {
                        doc.model.set(name, old.get(name).expect("named by the model").clone());
                    }
                }
                match hosted.reload(doc) {
                    Ok(()) => eprintln!("{}: reloaded", self.path.display()),
                    Err(e) => eprintln!("{}: changed, and will not draw in this scheme\n{e}", self.path.display()),
                }
            }
            Err(e) => eprintln!("{}: changed, and will not parse\n{e}", self.path.display()),
        }
    }
}

impl fairlightui_view::App for Mixer {
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        Engine::run(&mut hosted.doc.model, t);
        let scene = hosted.frame(t, metrics);
        for w in hosted.doc.take_warnings() {
            eprint!("{w}");
        }
        scene
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action);
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: Option<Id>) {
        self.hosted.borrow().doc.pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: fairlightui_view::Scheme) {
        if let Err(e) = self.hosted.borrow_mut().doc.set_scheme(scheme) {
            eprintln!("{}: will not draw {scheme}\n{e}", self.path.display());
        }
    }

    fn title(&self) -> &str {
        "fairlightui - mixer"
    }
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/mixer/mixer.fui"))
}

fn main() {
    fairlightui_view::run(Mixer::new(path()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::geom::Point;
    use fairlightui_core::interact::Event;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    fn model(m: &Mixer) -> std::cell::Ref<'_, Model> {
        std::cell::Ref::map(m.hosted.borrow(), |h| &h.doc.model)
    }

    fn num(m: &Mixer, name: &str) -> f32 {
        model(m).get(name).and_then(Value::as_num).unwrap()
    }

    fn centre(m: &Mixer, id: Id) -> Point {
        let s = m.scene(0.0, &mut FixedMetrics::default());
        let e = s.display.semantics.iter().find(|e| e.id == Some(id)).expect("the control is drawn");
        Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
    }

    /// Run events through the real router, drawing a frame before each.
    fn events(m: &mut Mixer, ui: &mut Ui, evs: impl IntoIterator<Item = Event>) {
        let mut metrics = FixedMetrics::default();
        for ev in evs {
            let s = m.scene(0.0, &mut metrics);
            for a in ui.event(ev, &s.display) {
                m.apply(a);
            }
        }
    }

    fn click(m: &mut Mixer, ui: &mut Ui, id: Id) {
        let p = centre(m, id);
        events(m, ui, [Event::down(p, 0.0), Event::up(p, 0.05)]);
    }

    /// A time at which every channel is sending something.
    const T: f64 = 1.0;

    #[test]
    fn muting_a_channel_silences_its_meters_and_unmute_restores_them() {
        let mut m = Mixer::new(path());
        let mut ui = Ui::new();
        let level = |m: &Mixer| {
            m.scene(T, &mut FixedMetrics::default());
            nums(&model(m), "left")[1] + nums(&model(m), "right")[1]
        };
        assert!(level(&m) > 0.0);

        click(&mut m, &mut ui, Id::new("mute[1]/hit"));
        assert_eq!(bools(&model(&m), "muted"), [false, true, false, false]);
        assert_eq!(level(&m), 0.0);

        click(&mut m, &mut ui, Id::new("mute[1]/hit"));
        assert!(level(&m) > 0.0);

        click(&mut m, &mut ui, Id::new("mute[0]/hit"));
        click(&mut m, &mut ui, Id::new("mute[3]/hit"));
        click(&mut m, &mut ui, Id::new("clear/hit"));
        assert_eq!(bools(&model(&m), "muted"), [false; CHANNELS]);
    }

    #[test]
    fn the_bus_is_the_channels_through_the_master() {
        let mut m = Mixer::new(path());
        m.scene(T, &mut FixedMetrics::default());
        let bus = num(&m, "bus_left");
        assert!(bus > 0.0);

        model_mut(&mut m).set("master", Value::num(0.375));
        m.scene(T, &mut FixedMetrics::default());
        assert!((num(&m, "bus_left") - bus / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_lamp_lights_when_the_bus_clips() {
        let mut m = Mixer::new(path());
        m.scene(T, &mut FixedMetrics::default());
        assert_eq!(model(&m).get("clipping").and_then(Value::as_bool), Some(false));

        model_mut(&mut m).set("gain", list([1.0; CHANNELS].into_iter().map(Value::num)));
        model_mut(&mut m).set("master", Value::num(1.0));
        // Every envelope near its peak at once is rare, so look for a time
        // when the sum runs out of room rather than naming one.
        let clips = (0..2000).any(|i| {
            m.scene(i as f64 * 0.05, &mut FixedMetrics::default());
            model(&m).get("clipping").and_then(Value::as_bool).unwrap()
        });
        assert!(clips);
    }

    #[test]
    fn dragging_a_fader_writes_its_slot() {
        let mut m = Mixer::new(path());
        let mut ui = Ui::new();
        let before = nums(&model(&m), "gain")[2];
        let p = centre(&m, Id::new("gain[2]/hit"));
        let up = Point::new(p.x, p.y - 30.0);
        events(&mut m, &mut ui, [Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);
        let after = nums(&model(&m), "gain")[2];
        assert!(after > before, "{before} to {after}");
        // The other channels are where they were.
        assert_eq!(nums(&model(&m), "gain")[0], 0.8);
    }

    fn model_mut(m: &mut Mixer) -> std::cell::RefMut<'_, Model> {
        std::cell::RefMut::map(m.hosted.borrow_mut(), |h| &mut h.doc.model)
    }
}
