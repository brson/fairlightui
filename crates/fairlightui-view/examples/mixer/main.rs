//! A four-channel mixer: a document for the controls, Rust for the signal.
//!
//!     cargo run -p fairlightui-view --example mixer
//!     cargo run -p fairlightui-view --example mixer -- --zoom 2
//!     cargo run -p fairlightui-view --example mixer -- --png /tmp/mixer.png
//!
//! `mixer.fui` is everything you see and everything you can change: the
//! faders, pans and mutes are its own model's slots, and its controls write
//! them with no Rust involved. What a document cannot be is an audio engine,
//! so that is what this file is, in two parts, as a plugin's would be.
//!
//! The signal runs on a thread of its own, as audio would, and posts what
//! each channel is sending, its envelope, to an inbox. The document's own
//! controller, [`Engine`], which `DocumentApp` hosts as it does any, takes
//! the latest envelopes before each frame, puts them through the slots the
//! controls wrote, and writes back what each channel and the bus are
//! sending, and the meters and the clip lamp draw those. A channel's meter
//! is its envelope times its fader, the master meter is the sum of what the
//! channels send, and the lamp lights when that sum runs out of room.
//!
//! The document is reloaded when it is saved, and the mixer keeps its
//! settings across the reload: the new document's model starts from the old
//! one's wherever the two have a slot in common.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fairlightui_lang::{Controller, Document, Hosted, Inbox, Post, Scope, Value};
use fairlightui_view::document::DocumentApp;

const CHANNELS: usize = 4;

/// What the bus is at when it counts as clipping.
const CLIP: f32 = 0.98;

/// What each channel is sending, before its fader.
type Envelopes = [f32; CHANNELS];

/// The stand-in for audio: what each channel is sending at time `t`.
fn envelopes(t: f64) -> Envelopes {
    std::array::from_fn(|i| {
        let rate = 0.7 + i as f64 * 0.31;
        let phase = i as f64 * 1.1;
        let v = ((t * rate + phase).sin() * 0.5 + 0.5) as f32;
        // Squared, so the meters spend most of their time low and peak
        // briefly, which is what makes a peak readable at all.
        v * v
    })
}

/// How often the signal thread posts.
const BLOCK: Duration = Duration::from_millis(5);

/// Run the signal on a thread of its own, posting to `post` until the
/// mixer is gone.
fn signal(post: Post<Envelopes>) {
    std::thread::spawn(move || {
        let start = Instant::now();
        while post.send(envelopes(start.elapsed().as_secs_f64())) {
            std::thread::sleep(BLOCK);
        }
    });
}

/// What the meters show: the envelopes the signal posts, through the
/// controls.
struct Engine {
    inbox: Inbox<Envelopes>,
    /// The envelopes posted last, kept for a frame with none new.
    heard: Envelopes,
}

impl Engine {
    /// Read the controls from `scope` and write the levels into it.
    fn run(&self, scope: &mut Scope<'_>) {
        let gain = nums(scope.get("gain"), "gain");
        let pan = nums(scope.get("pan"), "pan");
        let muted = bools(scope.get("muted"), "muted");
        let master = scope.get("master").as_num().expect("`master` is a number");

        let (mut left, mut right) = (Vec::new(), Vec::new());
        for i in 0..CHANNELS {
            let g = if muted[i] { 0.0 } else { gain[i] };
            let v = self.heard[i] * g;
            left.push((v * (1.0 - pan[i]) * 2.0).min(1.0));
            right.push((v * pan[i] * 2.0).min(1.0));
        }
        let k = master / CHANNELS as f32 * 2.0;
        let bus_left = left.iter().sum::<f32>() * k;
        let bus_right = right.iter().sum::<f32>() * k;

        scope.set("left", list(left.into_iter().map(Value::num)));
        scope.set("right", list(right.into_iter().map(Value::num)));
        scope.set("bus_left", Value::num(bus_left));
        scope.set("bus_right", Value::num(bus_right));
        scope.set("clipping", Value::Bool(bus_left.max(bus_right) >= CLIP));
    }
}

impl Controller for Engine {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn frame(&mut self, scope: &mut Scope<'_>, _: f64) {
        if let Some(heard) = self.inbox.latest() {
            self.heard = heard;
        }
        self.run(scope);
    }

    /// The signal posts faster than the screen refreshes, so the meters
    /// have something new at every refresh while it runs; and a frame
    /// built for nothing new is at worst a frame early.
    fn ticking(&self) -> bool {
        true
    }
}

/// The list slot `name`, of `CHANNELS` values, each read by `read`.
fn channels<T>(slot: &Value, name: &str, read: fn(&Value) -> Option<T>) -> Vec<T> {
    let Value::List(xs) = slot else { panic!("`{name}` is a list") };
    assert_eq!(xs.len(), CHANNELS, "`{name}` has one entry per channel");
    xs.iter().map(|x| read(x).unwrap_or_else(|| panic!("`{name}` holds {x:?}"))).collect()
}

fn nums(slot: &Value, name: &str) -> Vec<f32> {
    channels(slot, name, Value::as_num)
}

fn bools(slot: &Value, name: &str) -> Vec<bool> {
    channels(slot, name, Value::as_bool)
}

fn list(xs: impl Iterator<Item = Value>) -> Value {
    Value::List(xs.collect::<Arc<[Value]>>())
}

/// The mixer document, with the engine under it hearing from `inbox`,
/// keeping its settings when the document is saved.
fn hearing(path: PathBuf, inbox: Inbox<Envelopes>) -> DocumentApp {
    let doc = Document::open(&path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let mut hosted = Hosted::new(doc);
    hosted.control_root(move |_| Box::new(Engine { inbox: inbox.clone(), heard: [0.0; CHANNELS] }));
    DocumentApp::hosting(hosted).titled("fairlightui - mixer").carrying()
}

/// The mixer, with its signal running.
fn mixer(path: PathBuf) -> DocumentApp {
    let (post, inbox) = fairlightui_lang::inbox();
    signal(post);
    hearing(path, inbox)
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/mixer/mixer.fui"))
}

fn main() {
    fairlightui_view::run(|| mixer(path()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::fit::Fit;
    use fairlightui_core::node::Id;
    use fairlightui_lang::Model;
    use fairlightui_core::interact::Event;
    use fairlightui_core::window::DevicePoint;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    fn model(m: &DocumentApp) -> std::cell::Ref<'_, Model> {
        std::cell::Ref::map(m.hosted(), |h| &h.doc.model)
    }

    fn num(m: &DocumentApp, name: &str) -> f32 {
        model(m).get(name).and_then(Value::as_num).unwrap()
    }

    /// The list slot `name`, a number or a flag per channel.
    fn nums_of(m: &DocumentApp, name: &str) -> Vec<f32> {
        nums(model(m).get(name).expect("a slot"), name)
    }

    fn bools_of(m: &DocumentApp, name: &str) -> Vec<bool> {
        bools(model(m).get(name).expect("a slot"), name)
    }

    /// Where `id` is drawn, in the window's pixels, which with no fit are
    /// the scene's.
    fn centre(m: &DocumentApp, id: Id) -> DevicePoint {
        let s = m.scene(0.0, &mut FixedMetrics::default());
        let e = s.display.semantics.iter().find(|e| e.id == Some(id)).expect("the control is drawn");
        Fit::IDENTITY.point(e.rect.center())
    }

    /// Run events through the real router, drawing a frame before each.
    fn events(m: &mut DocumentApp, ui: &mut Ui, evs: impl IntoIterator<Item = Event>) {
        let mut metrics = FixedMetrics::default();
        for ev in evs {
            let s = m.scene(0.0, &mut metrics);
            for a in ui.event(ev, &s.display) {
                m.apply(a);
            }
        }
    }

    fn click(m: &mut DocumentApp, ui: &mut Ui, id: Id) {
        let p = centre(m, id);
        events(m, ui, [Event::down(p, 0.0), Event::up(p, 0.05)]);
    }

    /// A time at which every channel is sending something.
    const T: f64 = 1.0;

    /// The mixer, with no signal running: what it hears is posted by the
    /// test.
    fn fed() -> (DocumentApp, Post<Envelopes>) {
        let (post, inbox) = fairlightui_lang::inbox();
        (hearing(path(), inbox), post)
    }

    /// Post what the signal sends at `t`, and build the frame that hears it.
    fn at(m: &DocumentApp, post: &Post<Envelopes>, t: f64) {
        assert!(post.send(envelopes(t)));
        m.scene(t, &mut FixedMetrics::default());
    }

    #[test]
    fn muting_a_channel_silences_its_meters_and_unmute_restores_them() {
        let (mut m, post) = fed();
        let mut ui = Ui::new();
        let level = |m: &DocumentApp| {
            at(m, &post, T);
            nums_of(m, "left")[1] + nums_of(m, "right")[1]
        };
        assert!(level(&m) > 0.0);

        click(&mut m, &mut ui, Id::new("mute[1]/hit"));
        assert_eq!(bools_of(&m, "muted"), [false, true, false, false]);
        assert_eq!(level(&m), 0.0);

        click(&mut m, &mut ui, Id::new("mute[1]/hit"));
        assert!(level(&m) > 0.0);

        click(&mut m, &mut ui, Id::new("mute[0]/hit"));
        click(&mut m, &mut ui, Id::new("mute[3]/hit"));
        click(&mut m, &mut ui, Id::new("clear/hit"));
        assert_eq!(bools_of(&m, "muted"), [false; CHANNELS]);
    }

    /// The document reads no clock; the engine's meters move at every
    /// refresh, and saying so is what has the host build a frame at each,
    /// so the meters run.
    #[test]
    fn the_engine_asks_for_a_frame_at_every_refresh() {
        let m = mixer(path());
        m.scene(T, &mut FixedMetrics::default());
        assert!(!m.hosted().doc.reads_clock());
        assert!(matches!(m.next_frame(T), fairlightui_view::NextFrame::Now));
    }

    /// What the signal thread posts reaches the meters.
    #[test]
    fn the_meters_show_what_the_signal_thread_sends() {
        let m = mixer(path());
        let soon = Instant::now() + Duration::from_secs(5);
        while num(&m, "bus_left") == 0.0 {
            assert!(Instant::now() < soon, "nothing heard from the signal");
            m.scene(0.0, &mut FixedMetrics::default());
            std::thread::sleep(BLOCK);
        }
    }

    #[test]
    fn the_bus_is_the_channels_through_the_master() {
        let (mut m, post) = fed();
        at(&m, &post, T);
        let bus = num(&m, "bus_left");
        assert!(bus > 0.0);

        model_mut(&mut m).set("master", Value::num(0.375));
        at(&m, &post, T);
        assert!((num(&m, "bus_left") - bus / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_lamp_lights_when_the_bus_clips() {
        let (mut m, post) = fed();
        at(&m, &post, T);
        assert_eq!(model(&m).get("clipping").and_then(Value::as_bool), Some(false));

        model_mut(&mut m).set("gain", list([1.0; CHANNELS].into_iter().map(Value::num)));
        model_mut(&mut m).set("master", Value::num(1.0));
        // Every envelope near its peak at once is rare, so look for a time
        // when the sum runs out of room rather than naming one.
        let clips = (0..2000).any(|i| {
            at(&m, &post, i as f64 * 0.05);
            model(&m).get("clipping").and_then(Value::as_bool).unwrap()
        });
        assert!(clips);
    }

    #[test]
    fn dragging_a_fader_writes_its_slot() {
        let (mut m, _post) = fed();
        let mut ui = Ui::new();
        let before = nums_of(&m, "gain")[2];
        let p = centre(&m, Id::new("gain[2]/hit"));
        let up = p.offset(0.0, -30.0);
        events(&mut m, &mut ui, [Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)]);
        let after = nums_of(&m, "gain")[2];
        assert!(after > before, "{before} to {after}");
        // The other channels are where they were.
        assert_eq!(nums_of(&m, "gain")[0], 0.8);
    }

    fn model_mut(m: &mut DocumentApp) -> &mut Model {
        &mut m.hosted_mut().doc.model
    }
}
