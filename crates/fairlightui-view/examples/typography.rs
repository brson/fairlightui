//! Everything the toolkit does with text, on four pages.
//!
//!     cargo run --release -p fairlightui-view --example typography
//!     cargo run --release -p fairlightui-view --example typography -- --png /tmp/t.png
//!
//! TYPE is the faces and what can be asked of them: size, weight anywhere on
//! the axis, tracking, and digits that hold still as they change. SHAPING is
//! what HarfRust does that one glyph per character could not, each shown
//! beside the same characters set one at a time so the difference is there to
//! see: kerning, ligatures, accents placed on their letters, and emoji built
//! from sequences. WRAPPING is a paragraph in a box you can resize, align and
//! cap. SURFACE is text as a surface like any other: painted, lit, metal,
//! engraved and embossed.
//!
//! `TYPO_PAGE=2` picks the starting page, `TYPO_WEIGHT=650` the specimen's
//! weight, `TYPO_WIDTH=0.3` the paragraph's width (0 to 1), `TYPO_ALIGN=1` its
//! alignment and `TYPO_LINES=1` its cap (all lines, 3, 1), so `--png` can
//! capture any state without a display.

use fairlightui_core::prelude::*;
use fairlightui_core::text::{Available, TextMeasure};
use fairlightui_io::Scene;
use fairlightui_widgets::{Build, ConfigSlider, Switch, theme, theme::material};

const W: f32 = 1000.0;
const H: f32 = 700.0;
const PAGES: [&str; 4] = ["TYPE", "SHAPING", "WRAPPING", "SURFACE"];
const ALIGNS: [(&str, TextAlign); 3] = [
    ("LEFT", TextAlign::Left),
    ("CENTER", TextAlign::Center),
    ("RIGHT", TextAlign::Right),
];
const CAPS: [(&str, Option<u16>); 3] = [
    ("ALL LINES", None),
    ("3 LINES", Some(3)),
    ("1 LINE", Some(1)),
];

/// The paragraph on the WRAPPING page. Each sentence exercises one rule.
const PARAGRAPH: &str = "Lines break where Unicode allows: after spaces and \
hyphens in well-known places, never between 10\u{A0}dB and its unit, which a \
no-break space holds together. A word longer than the line, like \
SUPERCALIFRAGILISTICEXPIALIDOCIOUS, breaks between letters rather than \
running off the edge. Emoji \u{1F3B5}\u{1F3A7} wrap like words.\nA newline \
always starts a new line.";

struct Typography {
    page: usize,
    weight: f32,
    width: f32,
    align: usize,
    cap: usize,
}

impl Default for Typography {
    fn default() -> Self {
        let env = |k: &str| std::env::var(k).ok();
        let index = |k: &str, n: usize| {
            env(k)
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|i| *i < n)
        };
        Typography {
            page: index("TYPO_PAGE", PAGES.len()).unwrap_or(0),
            weight: env("TYPO_WEIGHT")
                .and_then(|v| v.parse::<f32>().ok())
                .map_or(0.375, |w| ((w - 100.0) / 800.0).clamp(0.0, 1.0)),
            // Narrower than the long word, so it opens on an emergency break.
            width: env("TYPO_WIDTH")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0.3f32)
                .clamp(0.0, 1.0),
            align: index("TYPO_ALIGN", ALIGNS.len()).unwrap_or(0),
            cap: index("TYPO_LINES", CAPS.len()).unwrap_or(0),
        }
    }
}

fn page_id(i: usize) -> Id {
    Id::new("page").indexed(i)
}

fn align_id(i: usize) -> Id {
    Id::new("align").indexed(i)
}

fn cap_id(i: usize) -> Id {
    Id::new("cap").indexed(i)
}

impl Typography {
    fn weight(&self) -> u16 {
        (100.0 + self.weight * 800.0).round() as u16
    }

    fn box_width(&self) -> f32 {
        80.0 + self.width * 480.0
    }
}

impl fairlightui_view::App for Typography {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
            b.child(Node::new(Style::column().pin(12.0).gap(10.0)), |b| {
                tabs(b, self.page);
                b.child(Node::new(Style::stack().grow(1.0)), |b| match self.page {
                    0 => type_page(b, self, t),
                    1 => shaping_page(b),
                    2 => wrapping_page(b, self, metrics),
                    _ => surface_page(b),
                });
            });
        });
        let l = layout::solve(tree, Size::new(W, H), metrics);
        Scene::new(
            display::flatten(tree, &l),
            theme::standard_materials(),
            Lighting::STUDIO,
        )
    }

    fn apply(&mut self, action: Action) {
        match action {
            Action::Activate { id } => {
                if let Some(i) = (0..PAGES.len()).find(|i| page_id(*i) == id) {
                    self.page = i;
                } else if let Some(i) = (0..ALIGNS.len()).find(|i| align_id(*i) == id) {
                    self.align = i;
                } else if let Some(i) = (0..CAPS.len()).find(|i| cap_id(*i) == id) {
                    self.cap = i;
                }
            }
            Action::SetValue { id, normalized } => {
                if id == Id::new("weight") {
                    self.weight = normalized;
                } else if id == Id::new("width") {
                    self.width = normalized;
                }
            }
            _ => {}
        }
    }

    fn title(&self) -> &str {
        "fairlightui typography"
    }
}

// --- pieces ----------------------------------------------------------------

fn ink() -> Finish {
    theme::reflective(theme::TEXT_LABEL.brighter(1.7), material::PAINT)
}

fn dim() -> Finish {
    theme::reflective(theme::TEXT_LABEL, material::PAINT)
}

/// One line of text at its natural size.
fn line(b: Build<'_>, text: impl Into<Str>, font: Font, finish: Finish) {
    b.leaf(Node::text(
        Style::stack(),
        TextSpec::new(text, font),
        finish,
    ));
}

/// A small heading over a group.
fn caption(b: Build<'_>, text: &'static str) {
    b.leaf(Node::text(
        Style::stack(),
        TextSpec::new(text, theme::label_font(8.0).weight(700).tracking(0.8)),
        dim(),
    ));
}

/// A panel holding a captioned group, stacked downwards.
fn group(b: Build<'_>, style: Style, title: &'static str, body: impl FnOnce(Build<'_>)) {
    fairlightui_widgets::panel_with(b, style, false, |b| {
        b.child(Node::new(Style::column().pin(10.0).gap(8.0)), |b| {
            caption(b, title);
            body(b);
        });
    });
}

fn row(b: Build<'_>, gap: f32, body: impl FnOnce(Build<'_>)) {
    b.child(Node::new(Style::row().gap(gap).align(Align::End)), body);
}

fn tabs(b: Build<'_>, page: usize) {
    fairlightui_widgets::panel_with(b, Style::stack().h(38.0), false, |b| {
        b.child(Node::new(Style::row().pin(5.0).gap(6.0).align(Align::Center)), |b| {
            for (i, name) in PAGES.iter().enumerate() {
                fairlightui_widgets::toolbar_button(b, page_id(i), *name, i == page, false, 1.0);
            }
            b.leaf(Node::new(Style::stack().grow(1.0)));
            b.leaf(Node::text(
                Style::stack(),
                TextSpec {
                    valign: TextValign::Center,
                    ..TextSpec::new("Roboto 3.016 \u{B7} Roboto Mono 3.001 \u{B7} Twemoji 14 \u{B7} shaped by HarfRust", theme::label_font(8.0))
                },
                dim(),
            ));
        });
    });
}

/// A choice of one, as a row of switches.
fn choices(b: Build<'_>, names: &[&'static str], chosen: usize, id: fn(usize) -> Id) {
    b.child(Node::new(Style::row().gap(4.0)), |b| {
        for (i, name) in names.iter().enumerate() {
            fairlightui_widgets::switch(
                b,
                Switch {
                    id: id(i),
                    text: (*name).into(),
                    on: i == chosen,
                    style: Style::stack().size(74.0, 20.0),
                    scale: 1.0,
                },
            );
        }
    });
}

// --- TYPE ------------------------------------------------------------------

fn type_page(b: Build<'_>, app: &Typography, t: f32) {
    b.child(Node::new(Style::column().fill().gap(10.0)), |b| {
        b.child(Node::new(Style::row().gap(10.0)), |b| {
            group(b, Style::stack().grow(1.0).h(150.0), "FACES", |b| {
                line(b, "Roboto, proportional", Font::new(24.0), ink());
                line(
                    b,
                    "Roboto Mono, fixed width",
                    Font::new(24.0).face(Face::Mono),
                    ink(),
                );
                line(
                    b,
                    "Emoji \u{1F600}\u{1F680}\u{1F3B9} from Twemoji, by fallback",
                    Font::new(18.0),
                    ink(),
                );
            });
            group(
                b,
                Style::stack().w(330.0).h(150.0),
                "DIGITS HOLD STILL",
                |b| {
                    // A readout animating every frame. Roboto's figures share one
                    // advance, so neither line jitters sideways as it changes.
                    let v = (t * 1.7 + 1.0).sin() * 48.0 + (t * 5.3).sin() * 11.0;
                    let readout = format!("{v:+06.1} dB");
                    line(b, readout.clone(), Font::new(28.0), ink());
                    line(b, readout, Font::new(28.0).face(Face::Mono), ink());
                },
            );
        });

        group(b, Style::stack().h(96.0), "SIZE", |b| {
            row(b, 18.0, |b| {
                for size in [8.0, 10.0, 12.0, 16.0, 20.0, 28.0, 40.0, 56.0] {
                    line(b, format!("Ag{}", size as u32), Font::new(size), ink());
                }
            });
        });

        group(
            b,
            Style::stack().grow(1.0),
            "WEIGHT, ANYWHERE ON THE AXIS",
            |b| {
                for face in [Face::Sans, Face::Mono] {
                    row(b, 12.0, |b| {
                        for w in (100..=900).step_by(100) {
                            line(
                                b,
                                format!("{w}"),
                                Font::new(16.0).face(face).weight(w),
                                ink(),
                            );
                        }
                    });
                }
                b.child(
                    Node::new(Style::row().gap(16.0).align(Align::Center)),
                    |b| {
                        b.child(Node::new(Style::column().w(260.0)), |b| {
                            fairlightui_widgets::config_slider(
                                b,
                                ConfigSlider {
                                    id: Id::new("weight"),
                                    label: "WEIGHT".into(),
                                    unit: "".into(),
                                    value: app.weight,
                                    min: 100.0,
                                    max: 900.0,
                                    scale: 1.0,
                                },
                            );
                        });
                        line(
                            b,
                            format!("{}", app.weight()),
                            Font::new(28.0).face(Face::Mono).weight(app.weight()),
                            ink(),
                        );
                    },
                );
                line(
                    b,
                    "Hamburgefonstiv",
                    Font::new(88.0).weight(app.weight()),
                    ink(),
                );
            },
        );

        group(b, Style::stack().h(72.0), "TRACKING", |b| {
            row(b, 28.0, |b| {
                for px in [0.0, 1.0, 2.0, 4.0] {
                    line(
                        b,
                        format!("TRACK {px}PX"),
                        Font::new(14.0).weight(700).tracking(px),
                        ink(),
                    );
                }
            });
        });
    });
}

// --- SHAPING ---------------------------------------------------------------

/// The same text twice: shaped as one run, and set one character per node,
/// which is what text was before shaping. The second has no kerning, no
/// ligatures and no marks placed on their bases.
fn compare(b: Build<'_>, text: &'static str, size: f32) {
    b.child(Node::new(Style::row().gap(36.0).align(Align::End)), |b| {
        b.child(Node::new(Style::column().gap(2.0)), |b| {
            line(b, text, Font::new(size), ink());
            line(b, "shaped", theme::label_font(7.0), dim());
        });
        b.child(Node::new(Style::column().gap(2.0)), |b| {
            b.child(Node::new(Style::row()), |b| {
                for ch in text.chars() {
                    line(b, ch.to_string(), Font::new(size), dim());
                }
            });
            line(b, "a character at a time", theme::label_font(7.0), dim());
        });
    });
}

fn shaping_page(b: Build<'_>) {
    b.child(Node::new(Style::row().fill().gap(10.0)), |b| {
        b.child(Node::new(Style::column().grow(1.0).gap(10.0)), |b| {
            group(b, Style::stack().grow(1.0), "KERNING", |b| compare(b, "VAT To Wave", 36.0));
            group(b, Style::stack().grow(1.0), "LIGATURES", |b| compare(b, "fifl office waffle", 36.0));
            group(b, Style::stack().grow(1.0), "MARKS STACKED ON THEIR LETTERS", |b| {
                // Letters followed by two combining marks each, with no
                // precomposed form. Shaped, the second mark is lifted clear of
                // the first; a character at a time, both sit at their default
                // height, on top of each other.
                compare(b, "q\u{302}\u{301} k\u{303}\u{301} x\u{308}\u{304} g\u{306}\u{301}", 36.0);
            });
        });
        b.child(Node::new(Style::column().w(380.0).gap(10.0)), |b| {
            group(b, Style::stack().grow(1.0), "SCRIPTS", |b| {
                for s in [
                    "Latin: Tiếng Việt, Łódź, Ærøskøbing",
                    "Greek: Καλημέρα κόσμε",
                    "Cyrillic: Съешь же ещё этих",
                    "Symbols: \u{2264} \u{2265} \u{B1} \u{D7} \u{F7} \u{2212} \u{B0} \u{221E} \u{2030} \u{B5} \u{20AC}",
                ] {
                    line(b, s, Font::new(16.0), ink());
                }
            });
            group(b, Style::stack().grow(1.0), "EMOJI SEQUENCES", |b| {
                for (what, s) in [
                    ("flags", "\u{1F1EF}\u{1F1F5} \u{1F1EB}\u{1F1F7} \u{1F1E7}\u{1F1F7} \u{1F1FA}\u{1F1E6}"),
                    ("skin tones", "\u{1F44D}\u{1F3FB} \u{1F44D}\u{1F3FD} \u{1F44D}\u{1F3FF}"),
                    ("joined", "\u{1F469}\u{200D}\u{1F4BB} \u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467} \u{1F3F3}\u{FE0F}\u{200D}\u{1F308}"),
                    ("keycaps", "1\u{FE0F}\u{20E3} 2\u{FE0F}\u{20E3} #\u{FE0F}\u{20E3}"),
                    ("text or emoji", "\u{2764} \u{2764}\u{FE0F}"),
                ] {
                    b.child(Node::new(Style::row().gap(10.0).align(Align::Center)), |b| {
                        b.leaf(Node::text(Style::stack().w(90.0), TextSpec::new(what, theme::label_font(9.0)), dim()));
                        line(b, s, Font::new(22.0), ink());
                    });
                }
            });
        });
    });
}

// --- WRAPPING --------------------------------------------------------------

fn wrapping_page(b: Build<'_>, app: &Typography, metrics: &mut dyn TextMeasure) {
    let width = app.box_width();
    let spec = TextSpec {
        text: PARAGRAPH.into(),
        font: Font::new(14.0),
        align: ALIGNS[app.align].1,
        wrap: true,
        max_lines: CAPS[app.cap].1,
        overflow: Overflow::Elide,
        ..Default::default()
    };
    // Asked of the same shaper that lays the scene out, so the numbers are
    // the ones the box below was given.
    let size = metrics.measure(&spec, Available::Definite(width));
    let line_h = metrics
        .measure(
            &TextSpec::new("x", spec.font.clone()),
            Available::MaxContent,
        )
        .h;
    let min = metrics.measure(&spec, Available::MinContent).w;
    let max = metrics
        .measure(
            &TextSpec {
                max_lines: None,
                ..spec.clone()
            },
            Available::MaxContent,
        )
        .w;

    b.child(Node::new(Style::row().fill().gap(10.0)), |b| {
        group(b, Style::stack().grow(1.0), "A PARAGRAPH IN A BOX", |b| {
            b.child(Node::new(Style::row().gap(10.0).align(Align::Center)), |b| {
                b.child(Node::new(Style::column().w(300.0)), |b| {
                    fairlightui_widgets::config_slider(
                        b,
                        ConfigSlider {
                            id: Id::new("width"),
                            label: "WIDTH".into(),
                            unit: "px".into(),
                            value: app.width,
                            min: 80.0,
                            max: 560.0,
                            scale: 1.0,
                        },
                    );
                });
                choices(b, &ALIGNS.map(|a| a.0), app.align, align_id);
            });
            b.child(Node::new(Style::row().gap(10.0).align(Align::Center)), |b| {
                choices(b, &CAPS.map(|c| c.0), app.cap, cap_id);
                b.leaf(Node::text(
                    Style::stack(),
                    TextSpec::new(
                        format!(
                            "{} lines, {:.0} x {:.0} px. Narrowest it goes: {min:.0} px. Widest it wants: {max:.0} px.",
                            (size.h / line_h).round(),
                            size.w,
                            size.h
                        ),
                        theme::label_font(9.0),
                    ),
                    dim(),
                ));
            });
            // The box is drawn so the measure is visible: the paragraph is laid
            // out against its inner width, and the box is as tall as that made
            // it.
            b.child(
                Node::rounded(Style::column().w(width + 16.0).padding(Edges::all(8.0)), theme::BG_INSET, 3.0)
                    .relief(Relief { elevation: -1.0, ..Relief::FLAT }),
                |b| {
                    b.leaf(Node::text(Style::stack().w(width), spec, ink()));
                },
            );
        });

        group(b, Style::stack().w(280.0), "ONE LINE THAT DOES NOT FIT", |b| {
            let name = "BD_808_Punchy_Long_Tail_Room.wav";
            for (what, overflow) in [("clipped", Overflow::Clip), ("elided", Overflow::Elide)] {
                b.leaf(Node::text(Style::stack(), TextSpec::new(what, theme::label_font(8.0)), dim()));
                b.child(
                    Node::rounded(Style::stack().w(180.0).h(22.0).clip(), theme::BG_INSET, 3.0),
                    |b| {
                        b.leaf(Node::text(
                            Style::inset_fill(4.0),
                            TextSpec {
                                overflow,
                                valign: TextValign::Center,
                                ..TextSpec::new(name, Font::new(12.0))
                            },
                            ink(),
                        ));
                    },
                );
            }
            b.leaf(Node::text(
                Style::stack().w(250.0),
                TextSpec {
                    wrap: true,
                    ..TextSpec::new(
                        "Without wrapping a label is one line whatever its box. Elided, \
                         the cut is at a character and marked; clipped, the box hides the rest.",
                        theme::label_font(9.0),
                    )
                },
                dim(),
            ));
        });
    });
}

// --- SURFACE ---------------------------------------------------------------

fn surface_page(b: Build<'_>) {
    let finishes: [(&str, Finish, Relief); 5] = [
        ("PAINTED", ink(), Relief::FLAT),
        ("LIT", theme::indicator(theme::ACCENT_INPUT), Relief::FLAT),
        (
            "GOLD",
            theme::reflective(theme::GOLD_METAL, material::POLISHED_METAL),
            Relief::FLAT,
        ),
        (
            "ENGRAVED",
            theme::reflective(theme::BG_PANEL, material::PAINT),
            Relief {
                elevation: -1.5,
                ..Relief::FLAT
            },
        ),
        (
            "EMBOSSED",
            theme::reflective(theme::BG_PANEL, material::PAINT),
            Relief {
                elevation: 1.5,
                ..Relief::FLAT
            },
        ),
    ];
    b.child(Node::new(Style::column().fill().gap(10.0)), |b| {
        for (name, finish, relief) in finishes {
            group(b, Style::stack().grow(1.0), name, |b| {
                b.child(
                    Node::new(Style::row().gap(28.0).align(Align::Center)),
                    |b| {
                        for (text, font) in [
                            ("GAIN", Font::new(48.0).weight(800).tracking(2.0)),
                            ("-12.0 dB", Font::new(40.0).face(Face::Mono).weight(500)),
                            ("Threshold", Font::new(36.0).weight(300)),
                            ("\u{1F3B5}\u{1F525}", Font::new(36.0)),
                        ] {
                            b.leaf(
                                Node::text(
                                    Style::stack(),
                                    TextSpec::new(text, font),
                                    finish.clone(),
                                )
                                .relief(relief),
                            );
                        }
                    },
                );
            });
        }
    });
}

fn main() {
    fairlightui_view::run(Typography::default())
}
