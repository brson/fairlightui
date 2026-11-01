//! A four-channel mixer: a demo app that is a whole application.
//!
//!     cargo run -p fairlightui-view --example mixer
//!     cargo run -p fairlightui-view --example mixer -- --zoom 2
//!     cargo run -p fairlightui-view --example mixer -- --png /tmp/mixer.png
//!
//! `demo.rs` is the compressor port and its meters run off the clock. This one
//! runs them off the *model*: a channel's meter is its own envelope times its
//! fader, the master meter is the sum of what the channels send, and the clip
//! indicator lights when that sum runs out of room. So a drag has a visible
//! consequence somewhere other than the control being dragged, which is the
//! thing a static scene cannot show and the swatch sheet cannot either.
//!
//! Everything below the line is state, a function from it to a scene, and a
//! match on intents. The window, the fit, the atlas and the event routing come
//! from [`fairlightui_view::run`].

use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;
use fairlightui_widgets::theme::{self, elevation};
use fairlightui_widgets::{ConfigSlider, Knob, StereoMeter};

const CHANNELS: usize = 4;
const NAMES: [&str; CHANNELS] = ["DRUMS", "BASS", "KEYS", "VOX"];
const ACCENTS: [Emission; CHANNELS] = [
    theme::ACCENT_INPUT,
    theme::ACCENT_OUTPUT,
    theme::ACCENT_INPUT,
    theme::ACCENT_OUTPUT,
];

const STRIP_W: f32 = 150.0;
const MASTER_W: f32 = 170.0;
const GAP: f32 = 1.0;
const WIDTH: f32 = STRIP_W * CHANNELS as f32 + MASTER_W + GAP * CHANNELS as f32;
const HEIGHT: f32 = 400.0;

const ID_GAIN: Id = Id::new("gain");
const ID_PAN: Id = Id::new("pan");
const ID_MUTE: Id = Id::new("mute");
const ID_MASTER: Id = Id::new("master");
const ID_CLEAR: Id = Id::new("clear");

/// Everything the user can change. Values are normalized because that is what
/// an [`Action`] carries; dB and pan positions are this layer's business.
#[derive(Clone, Debug)]
struct Mixer {
    gain: [f32; CHANNELS],
    pan: [f32; CHANNELS],
    muted: [bool; CHANNELS],
    master: f32,
    /// The value a gesture started from, so `Cancel` can put it back. A right
    /// click mid-drag is what produces one.
    pending: Option<(Id, f32)>,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer {
            gain: [0.8, 0.65, 0.5, 0.72],
            pan: [0.5, 0.5, 0.3, 0.7],
            muted: [false; CHANNELS],
            master: 0.75,
            pending: None,
        }
    }
}

impl Mixer {
    fn slot(&mut self, id: Id) -> Option<&mut f32> {
        if id == ID_MASTER {
            return Some(&mut self.master);
        }
        for i in 0..CHANNELS {
            if id == ID_GAIN.indexed(i) {
                return Some(&mut self.gain[i]);
            }
            if id == ID_PAN.indexed(i) {
                return Some(&mut self.pan[i]);
            }
        }
        None
    }

    /// What channel `i` is sending, before the fader. Stands in for audio.
    fn envelope(i: usize, t: f32) -> f32 {
        let rate = 0.7 + i as f32 * 0.31;
        let phase = i as f32 * 1.1;
        let v = (t * rate + phase).sin() * 0.5 + 0.5;
        // Squared, so the meters spend most of their time low and peak
        // briefly, which is what makes a peak readable at all.
        v * v
    }

    /// Post-fader level, split across the pair. Muting is a gain of zero
    /// rather than a hidden meter: an audio UI should show the signal it is
    /// throwing away.
    fn channel_level(&self, i: usize, t: f32) -> (f32, f32) {
        let g = if self.muted[i] { 0.0 } else { self.gain[i] };
        let v = Mixer::envelope(i, t) * g;
        let pan = self.pan[i];
        ((v * (1.0 - pan) * 2.0).min(1.0), (v * pan * 2.0).min(1.0))
    }

    /// The bus: what the channels sum to, through the master fader.
    fn master_level(&self, t: f32) -> (f32, f32) {
        let (mut l, mut r) = (0.0, 0.0);
        for i in 0..CHANNELS {
            let (cl, cr) = self.channel_level(i, t);
            l += cl;
            r += cr;
        }
        let k = self.master / CHANNELS as f32 * 2.0;
        (l * k, r * k)
    }
}

/// One channel strip.
fn strip(b: &mut Builder, m: &Mixer, i: usize, t: f32) {
    let (left, right) = m.channel_level(i, t);
    fairlightui_widgets::panel_with(b, Style::stack().w(STRIP_W), false, |b| {
        b.child(
            Node::new(
                Style::column()
                    .pin(0.0)
                    .padding(Edges::all(8.0))
                    .gap(6.0)
                    .justify(Justify::Center),
            ),
            |b| {
                fairlightui_widgets::heading(b, NAMES[i], 8.0, theme::TEXT_LABEL, 1.0);

                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    fairlightui_widgets::knob(
                        b,
                        Knob {
                            id: ID_GAIN.indexed(i),
                            label: "GAIN".into(),
                            accent: theme::indicator(ACCENTS[i]),
                            value: m.gain[i],
                            size: 64.0,
                            min_db: -60.0,
                            max_db: 12.0,
                        },
                    );
                });

                // The meters. Clamped to 0..1 by `meter_bar`, and driven by
                // the model rather than the clock alone.
                b.child(
                    Node::new(Style::row().h(120.0).gap(3.0).justify(Justify::Center)),
                    |b| {
                        fairlightui_widgets::meter_bar(b, theme::indicator(ACCENTS[i]), left, false, 16.0);
                        fairlightui_widgets::meter_bar(b, theme::indicator(ACCENTS[i]), right, false, 16.0);
                    },
                );

                fairlightui_widgets::config_slider(
                    b,
                    ConfigSlider {
                        id: ID_PAN.indexed(i),
                        label: "PAN".into(),
                        unit: "".into(),
                        // A pan law would belong here in a real mixer; the
                        // point of the readout is that it is the model's
                        // value in the model's units, not the widget's.
                        value: m.pan[i] * 200.0 - 100.0,
                        min: -100.0,
                        max: 100.0,
                        scale: 1.0,
                    },
                );

                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    fairlightui_widgets::toolbar_button(
                        b,
                        ID_MUTE.indexed(i),
                        "MUTE",
                        m.muted[i],
                        false,
                        1.0,
                    );
                });
            },
        );
    });
}

/// The master section: the bus meter, the master fader, and the clip lamp.
fn master(b: &mut Builder, m: &Mixer, t: f32) {
    let (left, right) = m.master_level(t);
    let clipping = left.max(right) >= 0.98;
    fairlightui_widgets::panel_with(b, Style::stack().w(MASTER_W), false, |b| {
        b.child(
            Node::new(
                Style::column()
                    .pin(0.0)
                    .padding(Edges::all(8.0))
                    .gap(6.0)
                    .justify(Justify::Center),
            ),
            |b| {
                fairlightui_widgets::heading(b, "MASTER", 8.0, theme::TEXT_LABEL, 1.0);

                b.child(Node::new(Style::row().h(180.0)), |b| {
                    let marks: Vec<(Str, f32)> =
                        vec![("0".into(), 0.0), ("-12".into(), 0.35), ("-24".into(), 0.6), ("-48".into(), 1.0)];
                    fairlightui_widgets::stereo_meter(
                        b,
                        StereoMeter {
                            label: "BUS".into(),
                            accent: theme::indicator(theme::ACCENT_OUTPUT),
                            left,
                            right,
                            top_down: false,
                            marks: marks.clone(),
                            scale: 1.0,
                        },
                    );
                });

                // A lamp, not a coloured rectangle: `DIM` is off, and off is
                // still a tinted window rather than nothing, so lighting it is
                // a change in brightness the eye reads immediately.
                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    b.leaf(
                        Node::rounded(
                            Style::stack().size(46.0, 12.0),
                            theme::indicator(
                                theme::ACCENT_GR
                                    .at(if clipping { Emission::ALARM } else { Emission::DIM }),
                            ),
                            3.0,
                        )
                        .relief(Relief {
                            elevation: elevation::BUTTON,
                            profile: Profile::Bevel(1.0),
                            ..Relief::FLAT
                        }),
                    );
                });

                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    fairlightui_widgets::knob(
                        b,
                        Knob {
                            id: ID_MASTER,
                            label: "OUT".into(),
                            accent: theme::indicator(theme::ACCENT_OUTPUT),
                            value: m.master,
                            size: 64.0,
                            min_db: -60.0,
                            max_db: 6.0,
                        },
                    );
                });

                b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                    fairlightui_widgets::toolbar_button(b, ID_CLEAR, "UNMUTE", false, false, 1.0);
                });
            },
        );
    });
}

impl fairlightui_view::App for Mixer {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
            b.child(
                Node::fill(Style::row().size(WIDTH, HEIGHT).gap(GAP).clip(), theme::BG),
                |b| {
                    for i in 0..CHANNELS {
                        strip(b, self, i, t);
                    }
                    master(b, self, t);
                },
            );
        });
        let layout = layout::solve(tree, Size::new(WIDTH, HEIGHT), metrics);
        fairlightui_io::Scene::new(
            display::flatten(tree, &layout),
            theme::standard_materials(),
            Lighting::STUDIO,
        )
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Begin { id } => {
                self.pending = self.slot(id).map(|v| *v).map(|v| (id, v));
            }
            Action::SetValue { id, normalized } => {
                if let Some(v) = self.slot(id) {
                    *v = normalized;
                }
            }
            Action::End { .. } => self.pending = None,
            Action::Cancel { id } => {
                if let Some((pid, before)) = self.pending.take()
                    && pid == id
                    && let Some(v) = self.slot(id)
                {
                    *v = before;
                }
            }
            Action::Activate { id } => {
                if id == ID_CLEAR {
                    self.muted = [false; CHANNELS];
                }
                for i in 0..CHANNELS {
                    if id == ID_MUTE.indexed(i) {
                        self.muted[i] = !self.muted[i];
                    }
                }
            }
            // Nothing here has a second meaning.
            Action::AltActivate { .. } | Action::StrokeOver { .. } => {}
        }
    }

    fn title(&self) -> &str {
        "fairlightui - mixer"
    }
}

fn main() {
    fairlightui_view::run(Mixer::default());
}
