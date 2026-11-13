//! The two bundled glyph libraries: Lucide's icons and Twemoji's emoji.
//!
//!     cargo run --release -p fairlightui-view --example glyphs
//!     cargo run --release -p fairlightui-view --example glyphs -- --png /tmp/g.png
//!
//! A grid of every icon or every emoji, a page at a time, and beside it the
//! one selected: large, at the small sizes a UI actually uses, and in each of
//! four finishes, because both libraries draw through the same lit pipeline as
//! everything else and a gold or engraved icon is just a finish.
//!
//! Icons are stroked paths (`fairlightui-icons`), so their line weight is a
//! parameter: in grid units it grows with the icon, in pixels it holds still.
//! Emoji are text (`fairlightui-text`): any label falls back to the emoji face
//! for a character its own face lacks, which the line at the bottom shows with
//! flags, skin tones and joined sequences mixed into running text.
//!
//! `GLYPHS_TAB=emoji`, `GLYPHS_PAGE=3`, `GLYPHS_PICK=rocket` (an icon's name,
//! or an emoji's code point in hex) and `GLYPHS_FINISH=2` choose the starting
//! state, which is what lets `--png` capture any of it without a display.

use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;
use fairlightui_icons::Look;
use fairlightui_io::Scene;
use fairlightui_widgets::{Build, ConfigSlider, Switch, theme, theme::material};

const W: f32 = 980.0;
const H: f32 = 716.0;
const COLS: usize = 10;
const ROWS: usize = 7;
const PER_PAGE: usize = COLS * ROWS;
const CELL: f32 = 62.0;
const SIDEBAR: f32 = 250.0;

const FINISHES: [&str; 4] = ["PAINT", "LIT", "GOLD", "ENGRAVED"];

/// Running text with emoji in it: a plain one, one chosen by U+FE0F, a skin
/// tone, a flag, a keycap and a joined sequence.
const MIXED: &str = "PLAY \u{25B6}\u{FE0F} REC \u{1F534} level \u{1F44D}\u{1F3FD} \
                     \u{1F1EF}\u{1F1F5} take 1\u{FE0F}\u{20E3} \u{1F469}\u{200D}\u{1F4BB} ok";

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Icons,
    Emoji,
}

struct Glyphs {
    tab: Tab,
    /// Per tab, so switching back finds the page that was left.
    page: [usize; 2],
    /// Per tab, an index into that tab's list.
    pick: [usize; 2],
    hover: Option<Id>,
    /// Icon size within its cell, 0 to 1 over 16 to 48 pixels.
    size: f32,
    /// Stroke weight, 0 to 1 over 0.5 to 3 grid units or pixels.
    weight: f32,
    pixels: bool,
    finish: usize,
    /// Every colour emoji the face maps, in code point order.
    emoji: Vec<char>,
}

impl Default for Glyphs {
    fn default() -> Self {
        let font = fairlightui_text::bundled::emoji();
        let tables = fairlightui_text::bundled::emoji_tables();
        // Only the colour glyphs: the face also maps the digits, `#`, the
        // joiner and the selectors, which are pieces of sequences rather than
        // pictures of their own.
        let emoji: Vec<char> = font
            .mappings()
            .into_iter()
            .filter(|(_, g)| tables.layers(*g).is_some())
            .map(|(c, _)| c)
            .collect();

        let env = |k: &str| std::env::var(k).ok();
        let tab = if env("GLYPHS_TAB").as_deref() == Some("emoji") {
            Tab::Emoji
        } else {
            Tab::Icons
        };
        let t = tab as usize;
        let mut g = Glyphs {
            tab,
            page: [0, 0],
            pick: [
                fairlightui_icons::all()
                    .iter()
                    .position(|i| i.name == "audio-waveform")
                    .unwrap_or(0),
                0,
            ],
            hover: None,
            size: 0.4,
            weight: 0.6,
            pixels: false,
            finish: env("GLYPHS_FINISH")
                .and_then(|v| v.parse().ok())
                .filter(|f| *f < FINISHES.len())
                .unwrap_or(0),
            emoji,
        };
        if let Some(name) = env("GLYPHS_PICK") {
            let found = match tab {
                Tab::Icons => fairlightui_icons::all().iter().position(|i| i.name == name),
                Tab::Emoji => u32::from_str_radix(&name, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .and_then(|c| g.emoji.iter().position(|e| *e == c)),
            };
            let found =
                found.unwrap_or_else(|| panic!("GLYPHS_PICK: nothing called {name:?} here"));
            g.pick[t] = found;
            g.page[t] = found / PER_PAGE;
        }
        if let Some(p) = env("GLYPHS_PAGE").and_then(|v| v.parse::<usize>().ok()) {
            g.page[t] = p.min(g.pages() - 1);
        }
        g
    }
}

fn tab_id(t: Tab) -> Id {
    Id::new("tab").indexed(t as usize)
}

fn cell_id(i: usize) -> Id {
    Id::new("cell").indexed(i)
}

fn finish_id(i: usize) -> Id {
    Id::new("finish").indexed(i)
}

impl Glyphs {
    fn len(&self) -> usize {
        match self.tab {
            Tab::Icons => fairlightui_icons::all().len(),
            Tab::Emoji => self.emoji.len(),
        }
    }

    fn pages(&self) -> usize {
        self.len().div_ceil(PER_PAGE)
    }

    fn icon_px(&self) -> f32 {
        16.0 + self.size * 32.0
    }

    fn look(&self) -> Look {
        let w = 0.5 + self.weight * 2.5;
        let look = Look::new(self.finish()).relief(self.relief());
        if self.pixels {
            look.pixels(w)
        } else {
            look.weight(w)
        }
    }

    fn finish(&self) -> Finish {
        match self.finish {
            0 => theme::reflective(theme::TEXT_LABEL.brighter(1.6), material::PAINT),
            1 => theme::indicator(theme::ACCENT_INPUT),
            2 => theme::reflective(theme::GOLD_METAL, material::POLISHED_METAL),
            _ => theme::reflective(theme::BG_INSET, material::PAINT),
        }
    }

    /// Engraving is relief, not paint: the glyph is cut a pixel into the
    /// panel and the light finds the walls.
    fn relief(&self) -> Relief {
        if self.finish == 3 {
            Relief {
                elevation: -1.5,
                ..Relief::FLAT
            }
        } else {
            Relief::FLAT
        }
    }

    /// A label for item `i` of the current tab.
    fn name(&self, i: usize) -> String {
        match self.tab {
            Tab::Icons => fairlightui_icons::all()[i].name.to_string(),
            Tab::Emoji => format!("U+{:04X}", self.emoji[i] as u32),
        }
    }

    /// Item `i` of the current tab, `px` square.
    fn glyph(&self, b: Build<'_>, i: usize, px: f32) {
        match self.tab {
            Tab::Icons => {
                fairlightui_icons::all()[i].draw(b, px, &self.look());
            }
            Tab::Emoji => {
                b.leaf(
                    Node::text(
                        Style::stack().size(px, px),
                        TextSpec {
                            text: self.emoji[i].to_string().into(),
                            // Twemoji draws a little under an em, so the type
                            // size is the box's to fill it.
                            font: fairlightui_core::text::Font::new(px).face(Face::Emoji),
                            align: TextAlign::Center,
                            valign: TextValign::Center,
                            ..Default::default()
                        },
                        self.finish(),
                    )
                    .relief(self.relief()),
                );
            }
        }
    }
}

impl fairlightui_view::App for Glyphs {
    fn scene(&self, _t: f32, metrics: &mut dyn TextMeasure) -> Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), theme::BG_BACKDROP), |b| {
            b.child(Node::new(Style::column().pin(12.0).gap(10.0)), |b| {
                top_bar(b, self);
                b.child(Node::new(Style::row().grow(1.0).gap(10.0)), |b| {
                    grid(b, self);
                    sidebar(b, self);
                });
                mixed_text(b);
                weights(b);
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
        let t = self.tab as usize;
        match action {
            Action::Activate { id } => {
                if id == tab_id(Tab::Icons) {
                    self.tab = Tab::Icons;
                } else if id == tab_id(Tab::Emoji) {
                    self.tab = Tab::Emoji;
                } else if id == Id::new("prev") {
                    self.page[t] = self.page[t].saturating_sub(1);
                } else if id == Id::new("next") {
                    self.page[t] = (self.page[t] + 1).min(self.pages() - 1);
                } else if id == Id::new("pixels") {
                    self.pixels = !self.pixels;
                } else if let Some(i) = (0..FINISHES.len()).find(|i| finish_id(*i) == id) {
                    self.finish = i;
                } else if let Some(k) = (0..PER_PAGE).find(|k| cell_id(*k) == id) {
                    self.pick[t] = self.page[t] * PER_PAGE + k;
                }
            }
            Action::SetValue { id, normalized } => {
                if id == Id::new("page") {
                    self.page[t] = ((normalized * (self.pages() - 1) as f32).round() as usize)
                        .min(self.pages() - 1);
                } else if id == Id::new("size") {
                    self.size = normalized;
                } else if id == Id::new("weight") {
                    self.weight = normalized;
                }
            }
            _ => {}
        }
    }

    fn pointer(&mut self, hover: Option<Id>, _pressed: Option<Id>) {
        self.hover = hover;
    }

    fn title(&self) -> &str {
        "fairlightui glyphs"
    }
}

fn label(b: Build<'_>, style: Style, text: impl Into<Str>, size: f32, align: TextAlign) {
    b.leaf(Node::text(
        style,
        TextSpec {
            text: text.into(),
            font: theme::label_font(size),
            align,
            valign: TextValign::Center,
            overflow: Overflow::Elide,
            ..Default::default()
        },
        theme::TEXT_LABEL,
    ));
}

fn top_bar(b: Build<'_>, g: &Glyphs) {
    fairlightui_widgets::panel_with(b, Style::stack().h(38.0), false, |b| {
        b.child(
            Node::new(Style::row().pin(5.0).gap(6.0).align(Align::Center)),
            |b| {
                for (tab, name) in [(Tab::Icons, "ICONS"), (Tab::Emoji, "EMOJI")] {
                    fairlightui_widgets::button(
                        b,
                        tab_id(tab),
                        name,
                        g.tab == tab,
                        false,
                        1.0,
                    );
                }
                b.leaf(Node::new(Style::stack().w(12.0)));
                fairlightui_widgets::button(b, Id::new("prev"), "PREV", false, false, 1.0);
                fairlightui_widgets::button(b, Id::new("next"), "NEXT", false, false, 1.0);
                let t = g.tab as usize;
                let pages = g.pages();
                // A column, not a stack: a stack places what is in it by its
                // own insets and stretches nothing, so the slider's row was
                // only as wide as its label and readout, and its track and
                // the travel the pointer grabs were 0px wide -- a thumb with
                // nothing to drag.
                b.child(Node::new(Style::column().grow(1.0)), |b| {
                    fairlightui_widgets::config_slider(
                        b,
                        ConfigSlider {
                            id: Id::new("page"),
                            label: "PAGE".into(),
                            unit: "".into(),
                            value: g.page[t] as f32 / (pages - 1).max(1) as f32,
                            min: 1.0,
                            max: pages as f32,
                            scale: 1.0,
                        },
                    );
                });
                let first = g.page[t] * PER_PAGE;
                let last = (first + PER_PAGE).min(g.len());
                let what = match g.tab {
                    Tab::Icons => "icons, Lucide 1.72, ISC",
                    Tab::Emoji => "emoji, Twemoji 14, CC-BY 4.0",
                };
                label(
                    b,
                    Style::stack().w(250.0),
                    format!("{}-{} of {} {what}", first + 1, last, g.len()),
                    8.0,
                    TextAlign::Right,
                );
            },
        );
    });
}

fn grid(b: Build<'_>, g: &Glyphs) {
    let t = g.tab as usize;
    let first = g.page[t] * PER_PAGE;
    fairlightui_widgets::panel_with(b, Style::stack().grow(1.0), true, |b| {
        b.child(Node::new(Style::column().pin(8.0).gap(2.0)), |b| {
            for r in 0..ROWS {
                b.child(Node::new(Style::row().gap(2.0)), |b| {
                    for c in 0..COLS {
                        let k = r * COLS + c;
                        let i = first + k;
                        if i >= g.len() {
                            break;
                        }
                        cell(b, g, k, i);
                    }
                });
            }
        });
    });
}

fn cell(b: Build<'_>, g: &Glyphs, k: usize, i: usize) {
    let t = g.tab as usize;
    let picked = g.pick[t] == i;
    let hovered = g.hover == Some(cell_id(k));
    let face: Finish = if picked {
        theme::reflective(theme::BG_PANEL.brighter(1.25), material::PLASTIC)
    } else if hovered {
        theme::reflective(theme::BG_PANEL, material::PLASTIC)
    } else {
        theme::reflective(theme::BG_INSET, material::PLASTIC)
    };
    let name = g.name(i);
    b.child(
        Node::rounded(
            Style::column()
                .size(CELL + 4.0, CELL + 6.0)
                .align(Align::Center)
                .justify(Justify::Center)
                .gap(3.0),
            face,
            4.0,
        )
        .id(cell_id(k))
        .semantics(
            Semantics::new(Role::Button)
                .label(name.clone())
                .actions(Actions::ACTIVATE),
        ),
        |b| {
            b.child(
                Node::new(
                    Style::stack()
                        .size(48.0, 48.0)
                        .align(Align::Center)
                        .justify(Justify::Center),
                ),
                |b| {
                    g.glyph(b, i, g.icon_px());
                },
            );
            label(
                b,
                Style::stack().w(CELL).h(10.0),
                name,
                6.0,
                TextAlign::Center,
            );
        },
    );
}

fn sidebar(b: Build<'_>, g: &Glyphs) {
    let t = g.tab as usize;
    let i = g.pick[t];
    fairlightui_widgets::panel_with(b, Style::stack().w(SIDEBAR), false, |b| {
        b.child(
            Node::new(Style::column().pin(12.0).gap(10.0).align(Align::Stretch)),
            |b| {
                label(
                    b,
                    Style::stack().h(14.0),
                    g.name(i),
                    10.0,
                    TextAlign::Center,
                );
                b.child(
                    Node::new(
                        Style::row()
                            .h(150.0)
                            .justify(Justify::Center)
                            .align(Align::Center),
                    ),
                    |b| {
                        g.glyph(b, i, 140.0);
                    },
                );
                // The sizes a UI uses, where a line weight that suits 140 pixels
                // is too thin or too heavy.
                b.child(
                    Node::new(
                        Style::row()
                            .h(52.0)
                            .gap(10.0)
                            .justify(Justify::Center)
                            .align(Align::End),
                    ),
                    |b| {
                        for px in [12.0, 16.0, 24.0, 32.0, 48.0] {
                            g.glyph(b, i, px);
                        }
                    },
                );
                b.child(Node::new(Style::row().gap(4.0)), |b| {
                    for (k, name) in FINISHES.iter().enumerate() {
                        fairlightui_widgets::switch(
                            b,
                            Switch {
                                id: finish_id(k),
                                text: (*name).into(),
                                on: g.finish == k,
                                style: Style::stack().grow(1.0).h(20.0),
                                scale: 1.0,
                            },
                        );
                    }
                });
                fairlightui_widgets::config_slider(
                    b,
                    ConfigSlider {
                        id: Id::new("size"),
                        label: "SIZE".into(),
                        unit: "px".into(),
                        value: g.size,
                        min: 16.0,
                        max: 48.0,
                        scale: 1.0,
                    },
                );
                if g.tab == Tab::Icons {
                    fairlightui_widgets::config_slider(
                        b,
                        ConfigSlider {
                            id: Id::new("weight"),
                            label: "WEIGHT".into(),
                            unit: if g.pixels { "px" } else { "/24" }.into(),
                            value: g.weight,
                            min: 0.5,
                            max: 3.0,
                            scale: 1.0,
                        },
                    );
                    fairlightui_widgets::switch(
                        b,
                        Switch {
                            id: Id::new("pixels"),
                            text: "WEIGHT IN PIXELS".into(),
                            on: g.pixels,
                            style: Style::stack().h(20.0),
                            scale: 1.0,
                        },
                    );
                    let icon = &fairlightui_icons::all()[i];
                    let cmds = icon.stroke.len() + icon.fill.as_ref().map_or(0, |f| f.len());
                    label(
                        b,
                        Style::stack().h(12.0),
                        format!(
                            "{cmds} path commands{}",
                            if icon.fill.is_some() {
                                ", some filled"
                            } else {
                                ""
                            }
                        ),
                        7.0,
                        TextAlign::Center,
                    );
                } else {
                    let tables = fairlightui_text::bundled::emoji_tables();
                    let gid = fairlightui_text::bundled::emoji()
                        .glyph_for(g.emoji[i])
                        .expect("listed from the charmap");
                    let layers = tables.layers(gid).map_or(0, <[_]>::len);
                    label(
                        b,
                        Style::stack().h(12.0),
                        format!("{layers} colour layers"),
                        7.0,
                        TextAlign::Center,
                    );
                }
            },
        );
    });
}

/// Emoji in running text, in both text faces: no markup, only fallback.
fn mixed_text(b: Build<'_>) {
    fairlightui_widgets::panel_with(b, Style::stack().h(56.0), false, |b| {
        b.child(
            Node::new(Style::column().pin(6.0).gap(4.0).justify(Justify::Center)),
            |b| {
                for face in [Face::Sans, Face::Mono] {
                    b.leaf(Node::text(
                        Style::stack().h(20.0),
                        TextSpec {
                            text: MIXED.into(),
                            font: theme::label_font(14.0).face(face),
                            valign: TextValign::Center,
                            ..Default::default()
                        },
                        theme::reflective(theme::TEXT_LABEL.brighter(1.6), material::PAINT),
                    ));
                }
            },
        );
    });
}

/// Every hundred of the weight axis, in both text faces.
///
/// Both are variable fonts, so a weight is a point on an axis rather than a
/// file: 550 is as available as 500. Roboto Mono's axis stops at 700, so its
/// last two are drawn at 700.
fn weights(b: Build<'_>) {
    fairlightui_widgets::panel_with(b, Style::stack().h(46.0), false, |b| {
        b.child(Node::new(Style::column().pin(6.0).gap(2.0).justify(Justify::Center)), |b| {
            for face in [Face::Sans, Face::Mono] {
                b.child(Node::new(Style::row().h(16.0).gap(14.0).align(Align::Center)), |b| {
                    for w in (100..=900).step_by(100) {
                        b.leaf(Node::text(
                            Style::stack(),
                            TextSpec {
                                text: format!("Weight {w}").into(),
                                font: theme::label_font(12.0).face(face).weight(w),
                                valign: TextValign::Center,
                                ..Default::default()
                            },
                            theme::reflective(theme::TEXT_LABEL.brighter(1.6), material::PAINT),
                        ));
                    }
                });
            }
        });
    });
}

fn main() {
    fairlightui_view::run(Glyphs::default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::geom::Point;
    use fairlightui_core::interact::Event;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    fn frame(g: &Glyphs) -> Scene {
        g.scene(0.0, &mut fairlightui_text::bundled::shaper())
    }

    /// Run events through the real router, drawing a frame before each.
    fn gesture(g: &mut Glyphs, ui: &mut Ui, events: &[Event]) {
        for ev in events {
            let s = frame(g);
            for a in ui.event(*ev, &s.display) {
                g.apply(a);
            }
        }
    }

    #[test]
    fn the_page_slider_has_a_track_to_drag() {
        let mut g = Glyphs::default();
        let s = frame(&g);
        let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new("page"))).expect("the slider is drawn");
        assert!(e.rect.w > 100.0, "the page slider's travel is {}px wide", e.rect.w);

        // From the left end to the right end is the first page to the last.
        let y = e.rect.y + e.rect.h / 2.0;
        let (from, to) = (Point::new(e.rect.x, y), Point::new(e.rect.x + e.rect.w, y));
        let mut ui = Ui::new();
        gesture(&mut g, &mut ui, &[Event::down(from, 0.0), Event::moved(to, 0.1), Event::up(to, 0.2)]);
        assert_eq!(g.page[g.tab as usize], g.pages() - 1);
    }
}
