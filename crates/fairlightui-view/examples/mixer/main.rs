//! A four-channel mixer: a document for the controls, Rust for the signal.
//!
//!     cargo run -p fairlightui-view --example mixer
//!     cargo run -p fairlightui-view --example mixer -- --zoom 2
//!     cargo run -p fairlightui-view --example mixer -- --png /tmp/mixer.png
//!
//! `mixer.fui` is everything you see and everything you can change: the
//! faders, pans and mutes are its own model's slots, and its controls write
//! them with no Rust involved. What a document cannot be is an audio engine,
//! so that is what this file is, in two parts, as a plugin's would be, and
//! talking as a plugin's must, through `fairlightui-rt`.
//!
//! The [`Signal`] runs on a thread of its own, standing in for an audio
//! thread, so it may not wait, allocate or wake anyone. At the top of each
//! block it takes the [`Mix`] it was last sent on a ring, puts what each
//! channel is sending through it, and publishes the [`Levels`] to a
//! snapshot. The document's own controller, [`Engine`], sends the mix
//! whenever the controls move, and hears the levels, which `DocumentApp`
//! finds in the snapshot when it polls, and writes them for the meters and
//! the clip lamp to draw.
//!
//! A channel's meter is its envelope times its fader, the master meter is
//! the sum of what the channels send, and the lamp lights when that sum
//! runs out of room. The signal says nothing until it is told the mix,
//! which the first frame does, so a picture of that frame is the
//! document's own.
//!
//! The document is reloaded when it is saved, and the mixer keeps its
//! settings across the reload: the new document's model starts from the old
//! one's wherever the two have a slot in common.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use fairlightui_lang::{Controller, Document, Hosted, Scope, Value};
use fairlightui_rt::{Inbox, Sender, Tap, View, events, snapshot};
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

/// The controls, as the signal is told them.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Mix {
    gain: [f32; CHANNELS],
    pan: [f32; CHANNELS],
    muted: [bool; CHANNELS],
    master: f32,
}

/// What the signal sends, as the meters are told it.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Levels {
    left: [f32; CHANNELS],
    right: [f32; CHANNELS],
    bus_left: f32,
    bus_right: f32,
    clipping: bool,
}

/// What `heard` comes to through `mix`.
fn levels(heard: &Envelopes, mix: &Mix) -> Levels {
    let (mut left, mut right) = ([0.0; CHANNELS], [0.0; CHANNELS]);
    for i in 0..CHANNELS {
        let g = if mix.muted[i] { 0.0 } else { mix.gain[i] };
        let v = heard[i] * g;
        left[i] = (v * (1.0 - mix.pan[i]) * 2.0).min(1.0);
        right[i] = (v * mix.pan[i] * 2.0).min(1.0);
    }
    let k = mix.master / CHANNELS as f32 * 2.0;
    let bus_left = left.iter().sum::<f32>() * k;
    let bus_right = right.iter().sum::<f32>() * k;
    Levels { left, right, bus_left, bus_right, clipping: bus_left.max(bus_right) >= CLIP }
}

/// How long a block of the signal is.
const BLOCK: Duration = Duration::from_millis(5);

/// The audio thread's half of the mixer: told the mix, publishing the
/// levels, and doing nothing an audio thread may not.
struct Signal {
    mixes: Inbox<Mix>,
    levels: Tap<Levels>,
    /// The mix last told, and none until the first.
    mix: Option<Mix>,
}

impl Signal {
    /// One block, at `t`: the newest mix sent, then the levels through it.
    fn block(&mut self, t: f64) {
        self.mixes.drain(|mix| self.mix = Some(mix));
        if let Some(mix) = &self.mix {
            self.levels.publish_changed(levels(&envelopes(t), mix));
        }
    }

    /// Run on a thread of its own until the mixer is gone.
    fn spawn(mut self) {
        std::thread::spawn(move || {
            let start = Instant::now();
            while !self.levels.abandoned() {
                self.block(start.elapsed().as_secs_f64());
                std::thread::sleep(BLOCK);
            }
        });
    }
}

/// The app's half of the mixer: tells the signal the controls, and writes
/// what it hears back for the meters.
struct Engine {
    /// Shared by the engine the document makes at each reload, since a ring
    /// has one sender.
    mixes: Rc<RefCell<Sender<Mix>>>,
    /// The mix the signal was last told, by this engine.
    told: Option<Mix>,
}

impl Engine {
    /// The controls, as `scope` holds them.
    fn mix(scope: &Scope<'_>) -> Mix {
        let gain = nums(scope.get("gain"), "gain");
        let pan = nums(scope.get("pan"), "pan");
        let muted = bools(scope.get("muted"), "muted");
        Mix {
            gain: std::array::from_fn(|i| gain[i]),
            pan: std::array::from_fn(|i| pan[i]),
            muted: std::array::from_fn(|i| muted[i]),
            master: scope.get("master").as_num().expect("`master` is a number"),
        }
    }
}

impl Controller for Engine {
    fn start(&mut self, _: &mut Scope<'_>) {}

    /// Tell the signal the controls if they moved. A ring too full to take
    /// the mix is tried again at the next frame, which the signal's levels
    /// will ask for.
    fn frame(&mut self, scope: &mut Scope<'_>, _: f64) {
        let mix = Engine::mix(scope);
        if self.told != Some(mix) && self.mixes.borrow_mut().try_send(mix).is_ok() {
            self.told = Some(mix);
        }
    }

    fn message(&mut self, scope: &mut Scope<'_>, message: &dyn std::any::Any) -> bool {
        let Some(levels) = message.downcast_ref::<Levels>() else { return false };
        scope.set("left", list(levels.left.into_iter().map(Value::num)));
        scope.set("right", list(levels.right.into_iter().map(Value::num)));
        scope.set("bus_left", Value::num(levels.bus_left));
        scope.set("bus_right", Value::num(levels.bus_right));
        scope.set("clipping", Value::Bool(levels.clipping));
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

/// The mixer document, with the engine under it, keeping its settings when
/// the document is saved, and the signal it talks to, not yet running.
fn engine(path: PathBuf) -> (DocumentApp, Signal) {
    let doc = Document::open(&path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    let (mixes, mixes_in) = events(8);
    let mixes = Rc::new(RefCell::new(mixes));
    let (levels_out, levels): (Tap<Levels>, View<Levels>) = snapshot(Levels {
        left: [0.0; CHANNELS],
        right: [0.0; CHANNELS],
        bus_left: 0.0,
        bus_right: 0.0,
        clipping: false,
    });
    let mut hosted = Hosted::new(doc);
    hosted.control_root(move |_| Box::new(Engine { mixes: mixes.clone(), told: None }));
    let app = DocumentApp::hosting(hosted).titled("fairlightui - mixer").carrying().listening(levels);
    (app, Signal { mixes: mixes_in, levels: levels_out, mix: None })
}

/// The mixer, with its signal running.
fn mixer(path: PathBuf) -> DocumentApp {
    let (app, signal) = engine(path);
    signal.spawn();
    app
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/mixer/mixer.fui"))
}

fn main() {
    fairlightui_view::run(|_| mixer(path()));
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

    /// The round trip at `t`, with the signal run by hand: a frame, which
    /// tells the signal the controls; a block of the signal; and the frame
    /// that hears what it published.
    fn at(m: &mut DocumentApp, signal: &mut Signal, t: f64) {
        m.scene(t, &mut FixedMetrics::default());
        signal.block(t);
        m.scene(t, &mut FixedMetrics::default());
    }

    #[test]
    fn muting_a_channel_silences_its_meters_and_unmute_restores_them() {
        let (mut m, mut signal) = engine(path());
        let mut ui = Ui::new();
        let mut level = |m: &mut DocumentApp| {
            at(m, &mut signal, T);
            nums_of(m, "left")[1] + nums_of(m, "right")[1]
        };
        assert!(level(&mut m) > 0.0);

        click(&mut m, &mut ui, Id::new("mute[1]/hit"));
        assert_eq!(bools_of(&m, "muted"), [false, true, false, false]);
        assert_eq!(level(&mut m), 0.0);

        click(&mut m, &mut ui, Id::new("mute[1]/hit"));
        assert!(level(&mut m) > 0.0);

        click(&mut m, &mut ui, Id::new("mute[0]/hit"));
        click(&mut m, &mut ui, Id::new("mute[3]/hit"));
        click(&mut m, &mut ui, Id::new("clear/hit"));
        assert_eq!(bools_of(&m, "muted"), [false; CHANNELS]);
    }

    /// The signal's thread wakes no one, and the host, polling its feed,
    /// builds frames as the meters move, with no input and a document that
    /// reads no clock.
    #[test]
    fn the_signal_thread_has_the_host_build_its_frames() {
        let (woke, wakes) = std::sync::mpsc::channel();
        let mut front = fairlightui_host::Front::spawn(
            |_| mixer(path()),
            Instant::now(),
            fairlightui_lang::Scheme::Dark,
            1.0,
            move || {
                let _ = woke.send(());
            },
            |_| {},
        );
        front.wait();
        let soon = Duration::from_secs(5);
        for _ in 0..3 {
            wakes.recv_timeout(soon).expect("woken for the signal");
            front.take();
        }
    }

    /// The first frame is the document's own: the signal says nothing
    /// until that frame tells it the mix, so a picture of it is the same
    /// every time.
    #[test]
    fn the_first_frame_is_drawn_before_the_signal_says_anything() {
        let m = mixer(path());
        m.scene(0.0, &mut FixedMetrics::default());
        assert_eq!(nums_of(&m, "left"), [0.0; CHANNELS]);
        assert_eq!(num(&m, "bus_left"), 0.0);
    }

    #[test]
    fn the_bus_is_the_channels_through_the_master() {
        let (mut m, mut signal) = engine(path());
        at(&mut m, &mut signal, T);
        let bus = num(&m, "bus_left");
        assert!(bus > 0.0);

        model_mut(&mut m).set("master", Value::num(0.375));
        at(&mut m, &mut signal, T);
        assert!((num(&m, "bus_left") - bus / 2.0).abs() < 1e-6);
    }

    #[test]
    fn the_lamp_lights_when_the_bus_clips() {
        let (mut m, mut signal) = engine(path());
        at(&mut m, &mut signal, T);
        assert_eq!(model(&m).get("clipping").and_then(Value::as_bool), Some(false));

        model_mut(&mut m).set("gain", list([1.0; CHANNELS].into_iter().map(Value::num)));
        model_mut(&mut m).set("master", Value::num(1.0));
        // Every envelope near its peak at once is rare, so look for a time
        // when the sum runs out of room rather than naming one.
        let clips = (0..2000).any(|i| {
            at(&mut m, &mut signal, i as f64 * 0.05);
            model(&m).get("clipping").and_then(Value::as_bool).unwrap()
        });
        assert!(clips);
    }

    #[test]
    fn dragging_a_fader_writes_its_slot() {
        let (mut m, _signal) = engine(path());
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
