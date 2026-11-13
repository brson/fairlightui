//! The compressor UI's widget set.

use std::sync::Arc;

use fairlightui_core::prelude::*;

use crate::Build;
use crate::theme::{self, elevation, material};

/// A raised section panel.
///
/// The Slint original was three nested rectangles: a rim gradient, a second
/// rim gradient inset by one pixel, and the surface inset by two. All three
/// were painting a bevel. This is one rectangle with a [`Profile::Bevel`], and
/// the bevel is shaded from the same light as everything else.
pub fn panel(b: Build<'_>, style: Style, inset: bool) -> NodeId {
    let elev = if inset { -elevation::PANEL } else { elevation::PANEL };
    b.child(
        Node::fill(style, theme::BG_PANEL).material(material::PLASTIC)
        .relief(Relief { elevation: elev, profile: Profile::Bevel(2.0), ..Relief::FLAT }),
        |_| {},
    )
}

/// Same as [`panel`], but with children.
pub fn panel_with(
    b: Build<'_>,
    style: Style,
    inset: bool,
    f: impl FnOnce(&mut Builder),
) -> NodeId {
    let elev = if inset { -elevation::PANEL } else { elevation::PANEL };
    b.child(
        Node::fill(style, theme::BG_PANEL).material(material::PLASTIC)
        .relief(Relief { elevation: elev, profile: Profile::Bevel(2.0), ..Relief::FLAT }),
        f,
    )
}

/// Everything a [`knob`] needs.
pub struct Knob {
    pub id: Id,
    pub label: Str,
    pub accent: Finish,
    /// Position in range, 0 to 1.
    pub value: f32,
    /// Diameter of the body in logical pixels.
    pub size: f32,
    pub min_db: f32,
    pub max_db: f32,
}

impl Knob {
    pub fn db(&self) -> f32 {
        self.min_db + self.value * (self.max_db - self.min_db)
    }
}

/// A rotary control.
///
/// The Slint original stacked the body plus six inset circles, each with its
/// own vertical gradient, to fake a machined rim. Here the body is one circle
/// with [`Profile::Dome`] on a brushed-aluminium material: eight nodes become
/// three, and the highlight moves when the light does.
pub fn knob(b: Build<'_>, k: Knob) -> NodeId {
    let size = k.size;
    let db = k.db().round() as i32;
    let readout = if db >= 0 { format!("+{db} dB") } else { format!("{db} dB") };
    let readout_lamp = k.accent.dimmed(0.5);

    b.child(
        Node::new(
            Style::column().w(size * 1.28).gap(size * 0.06).justify(Justify::Center).align(Align::Center),
        ),
        |b| {
            b.leaf(Node::text(
                Style::stack(),
                TextSpec {
                    text: readout.into(),
                    font: theme::label_font(size * 0.14).weight(500),
                    align: TextAlign::Center,
                    ..Default::default()
                },
                readout_lamp,
            ));

            b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                b.child(
                    Node::rounded(Style::stack().size(size, size), theme::KNOB_SURFACE, size / 2.0)
                        .id(k.id)
                        .material(material::ANODISED)
                        .relief(Relief { elevation: elevation::KNOB, profile: Profile::Dome(None), ..Relief::FLAT })
                        .semantics(
                            Semantics::new(Role::Knob)
                                .label(k.label.clone())
                                .value(k.value, readout_of(k.db()))
                                .actions(Actions::ADJUSTABLE)
                                .control(Control::KNOB),
                        ),
                    |b| {
                        b.leaf(Node::path(
                            Style::inset_fill(0.0),
                            pointer_path(k.value),
                            // The whitest paint there is, at the 0.9 ceiling: a
                            // white beyond it is a light, and the pointer is
                            // engraved paint, not a lamp.
                            Stroke::new(Albedo::hex(0xf3f3f3), size * 0.02).cap(LineCap::Round),
                        ));
                    },
                );
            });

            b.leaf(Node::text(
                Style::stack(),
                TextSpec {
                    text: k.label.clone(),
                    font: theme::label_font(size * 0.12).weight(700).tracking(size * 0.02),
                    align: TextAlign::Center,
                    ..Default::default()
                },
                theme::reflective(theme::TEXT_LABEL, material::PAINT),
            ));
        },
    )
}

fn readout_of(db: f32) -> String {
    format!("{:.1} dB", db)
}

/// The indicator line, in the 0-to-1 box the path is scaled into.
///
/// Sweeps 300 degrees starting 240 degrees back from the positive x axis,
/// which is the range the Slint original used.
fn pointer_path(value: f32) -> Arc<[PathCmd]> {
    let angle = (-240.0 + value * 300.0f32).to_radians();
    let (inner, outer) = (0.21, 0.42);
    Arc::from(
        [
            PathCmd::MoveTo(0.5 + angle.cos() * inner, 0.5 + angle.sin() * inner),
            PathCmd::LineTo(0.5 + angle.cos() * outer, 0.5 + angle.sin() * outer),
        ]
        .as_slice(),
    )
}

/// One channel of a level meter.
///
/// The fill is sized as a fraction of the track rather than in pixels, so the
/// widget does not need to know its own resolved height. The Slint version
/// needed the same thing and got it from a property binding.
pub fn meter_bar(
    b: Build<'_>,
    accent: Finish,
    level: f32,
    top_down: bool,
    width: f32,
) -> NodeId {
    let level = level.clamp(0.0, 1.0);
    b.child(
        Node::fill(Style::stack().w(width).grow(0.0), theme::BG.darker(0.5)).material(MaterialId::DEFAULT)
        .relief(Relief { elevation: elevation::TRACK, profile: Profile::Groove(1.0), ..Relief::FLAT }),
        |b| {
            // Pinning the fill to the top or the bottom is what makes a
            // gain-reduction meter grow downward and a level meter upward.
            let mut style = if top_down {
                Style::stack().at(0.0, 0.0)
            } else {
                let mut s = Style::stack();
                s.position = Position::Absolute {
                    left: Some(Dim::Px(0.0)),
                    top: None,
                    right: Some(Dim::Px(0.0)),
                    bottom: Some(Dim::Px(0.0)),
                };
                s
            };
            style.width = Dim::Pct(1.0);
            style.height = Dim::Pct(level);
            // The fill is backlit and driven by the signal: a meter near the
            // top emits several times diffuse white, which is what makes it
            // read as a lit bar rather than a coloured rectangle. On an SDR
            // display the output transform rolls it off; given headroom it
            // simply is brighter than the panel around it.
            let lamp = accent.dimmed(0.25 + level * 0.75);
            b.leaf(Node::fill(style, lamp).relief(Relief::raised(elevation::TRACK)));
        },
    )
}

/// A dB tick label beside a meter.
///
/// `pos` is the fraction of the tick column the label centres on, and the
/// column is whatever the layout gave it. This was the one place a caller had
/// to hand-compute a resolved height — Slint's `area-height: marks.height` —
/// and it was also computing the label's own height from a line-height ratio
/// that only happened to match the test metrics.
pub fn scale_mark(b: Build<'_>, text: impl Into<Str>, pos: f32, scale: f32) {
    let font = theme::label_font(8.0 * scale);
    let mut style = Style::stack().at(0.0, 0.0).place_y(Anchor::at(pos).clamped());
    style.width = Dim::Pct(1.0);
    b.leaf(Node::text(
        style,
        TextSpec { text: text.into(), font, align: TextAlign::Center, ..Default::default() },
        theme::reflective(theme::TEXT_LABEL, material::PAINT),
    ));
}

/// A stereo pair of meters with a tick scale between them.
pub struct StereoMeter {
    pub label: Str,
    pub accent: Finish,
    pub left: f32,
    pub right: f32,
    pub top_down: bool,
    pub marks: Vec<(Str, f32)>,
    pub scale: f32,
}

pub fn stereo_meter(b: Build<'_>, m: StereoMeter) -> NodeId {
    let s = m.scale;
    b.child(
        Node::new(
            Style::column()
                .padding(Edges { left: 4.0 * s, right: 4.0 * s, top: 10.0 * s, bottom: 4.0 * s })
                .gap(10.0 * s),
        ),
        |b| {
            b.child(
                Node::new(Style::row().gap(2.0 * s).grow(1.0).justify(Justify::Center)),
                |b| {
                    meter_bar(b, m.accent, m.left, m.top_down, 24.0 * s);
                    b.child(Node::new(Style::stack().w(28.0 * s)), |b| {
                        for (text, pos) in &m.marks {
                            scale_mark(b, text.clone(), *pos, s);
                        }
                    });
                    meter_bar(b, m.accent, m.right, m.top_down, 24.0 * s);
                },
            );
            b.leaf(Node::text(
                Style::stack(),
                TextSpec {
                    text: m.label.clone(),
                    font: theme::label_font(8.0 * s).weight(700).tracking(1.0 * s),
                    align: TextAlign::Center,
                    ..Default::default()
                },
                theme::reflective(theme::TEXT_LABEL, material::PAINT),
            ));
        },
    )
}

/// The detented response slider.
pub struct ResponseSlider {
    pub id: Id,
    pub value: f32,
    pub scale: f32,
}

pub fn response_slider(b: Build<'_>, r: ResponseSlider) -> NodeId {
    let s = r.scale;
    let track_h = 4.0 * s;
    let thumb = 16.0 * s;
    let dot = 6.0 * s;
    let rim = 12.0 * s;
    let pad = 20.0 * s;

    b.child(
        Node::new(
            Style::column()
                .h(40.0 * s)
                .gap(2.0 * s)
                .padding(Edges { left: pad, right: pad, top: 0.0, bottom: 0.0 })
                .justify(Justify::Center),
        ),
        |b| {
            b.child(Node::new(Style::stack().h(thumb)), |b| {
                // Groove, spanning the thumb's travel.
                b.leaf(
                    Node::rounded(
                        Style::stack()
                            .pin_x(thumb / 2.0, thumb / 2.0)
                            .at_y((thumb - track_h) / 2.0)
                            .h(track_h),
                        theme::BG_INSET,
                        track_h / 2.0,
                    )
                    .material(MaterialId::DEFAULT)
                    .relief(Relief { elevation: elevation::TRACK, profile: Profile::Groove(1.0), ..Relief::FLAT }),
                );

                // Detent dots. The Slint version could not give these ids, so
                // their positions were recomputed in Rust from six exported
                // geometry properties; here they are nodes like any other.
                for i in 0..5 {
                    let frac = i as f32 / 4.0;
                    b.child(
                        Node::new(Style::stack().pin_x(thumb / 2.0, thumb / 2.0).at_y(0.0).h(thumb)),
                        |b| {
                            let mut style = Style::stack()
                                .at_frac_x(frac, (thumb - rim) / 2.0)
                                .size(rim, rim);
                            style.margin = Edges { left: -rim / 2.0, ..Edges::ZERO };
                            b.child(
                                Node::rounded(style, theme::BG_PANEL, rim / 2.0)
                                    .id(r.id.indexed(i))
                                    .material(material::PLASTIC)
                                    .relief(Relief { elevation: elevation::DETENT_DOT, profile: Profile::Dome(None), ..Relief::FLAT }),
                                |b| {
                                    let inset = (rim - dot) / 2.0;
                                    b.leaf(Node::rounded(
                                        Style::inset_fill(inset),
                                        theme::TEXT_LABEL.darker(0.3),
                                        dot / 2.0,
                                    ));
                                },
                            );
                        },
                    );
                }

                travelling_thumb(
                    b,
                    ThumbSpec {
                        id: r.id,
                        frac: r.value,
                        size: thumb,
                        row_h: thumb,
                        color: theme::indicator(theme::ACCENT_INPUT),
                        semantics: Semantics::new(Role::Slider)
                            .label("RESPONSE")
                            .value(r.value, format!("{:.2}", r.value))
                            .actions(Actions::ADJUSTABLE)
                            .control(Control::SLIDER),
                    },
                );
            });

            b.child(Node::new(Style::stack().h(10.0 * s)), |b| {
                let font = theme::label_font(6.0 * s).weight(700);
                b.leaf(Node::text(
                    Style::stack().at(0.0, 0.0),
                    TextSpec { text: "FAST".into(), font: font.clone(), ..Default::default() },
                    theme::reflective(theme::TEXT_LABEL, material::PAINT),
                ));
                let mut right = Style::stack();
                right.position = Position::Absolute {
                    left: None,
                    top: Some(Dim::Px(0.0)),
                    right: Some(Dim::Px(0.0)),
                    bottom: None,
                };
                b.leaf(Node::text(
                    right,
                    TextSpec { text: "SLOW".into(), font, ..Default::default() },
                    theme::reflective(theme::TEXT_LABEL, material::PAINT),
                ));
            });
        },
    )
}

/// A thumb that travels the usable width of a track.
struct ThumbSpec {
    id: Id,
    frac: f32,
    size: f32,
    row_h: f32,
    /// A slider cap is an illuminated indicator, the same accent as the meter
    /// it belongs to, so it is a lit finish rather than a painted one.
    color: Finish,
    semantics: Semantics,
}

/// Place a thumb at `frac` along a track, centered on that fraction.
///
/// The usable travel is the parent's width minus one thumb, which is a length
/// the widget cannot know while building. A travel box pinned half a thumb in
/// from each edge turns it into a percentage the layout engine can resolve, and
/// a negative margin of half a thumb centers the thumb on it rather than
/// starting it there. This is why [`Position::Absolute`] insets take a [`Dim`].
fn travelling_thumb(b: Build<'_>, t: ThumbSpec) {
    // The id and semantics go on the travel box, not on the thumb.
    //
    // Two reasons, and the first is a correctness one. A slider declares
    // `Extent::Own`, so its sensitivity is the width of the rect that declared
    // it, and this box is *exactly* the distance the thumb's centre moves.
    // Declaring on the thumb instead made a 10 px dot the travel, so ten pixels
    // of mouse swept the whole parameter.
    //
    // The second is that grabbing anywhere on the track should work, which is
    // what every slider does and what a 10 px target does not.
    b.child(
        Node::new(Style::stack().pin_x(t.size / 2.0, t.size / 2.0).at_y(0.0).h(t.row_h))
            .id(t.id)
            .semantics(t.semantics),
        |b| {
            let mut style = Style::stack()
                .at_frac_x(t.frac.clamp(0.0, 1.0), (t.row_h - t.size) / 2.0)
                .size(t.size, t.size);
            style.margin = Edges { left: -t.size / 2.0, ..Edges::ZERO };
            let lamp = t.color.dimmed(0.4);
            b.leaf(
                Node::rounded(style, lamp, t.size / 2.0)
                    .relief(Relief::dome(elevation::SLIDER_THUMB)),
            );
        },
    );
}

/// A labelled horizontal parameter slider with a value readout.
pub struct ConfigSlider {
    pub id: Id,
    pub label: Str,
    pub unit: Str,
    /// Position in range, 0 to 1, as every control's `value` is. `min` and
    /// `max` label it for the readout and nothing more.
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub scale: f32,
}

pub fn config_slider(b: Build<'_>, c: ConfigSlider) -> NodeId {
    let s = c.scale;
    let row_h = 18.0 * s;
    let track_h = 3.0 * s;
    let thumb = 10.0 * s;
    let frac = c.value.clamp(0.0, 1.0);
    let shown = c.min + frac * (c.max - c.min);
    let readout = format!("{}{}", (shown * 10.0).round() / 10.0, c.unit);

    b.child(Node::new(Style::row().h(row_h).gap(4.0 * s).align(Align::Center)), |b| {
        b.leaf(Node::text(
            Style::stack().w(30.0 * s),
            TextSpec {
                text: c.label.clone(),
                font: theme::label_font(7.0 * s),
                valign: TextValign::Center,
                ..Default::default()
            },
            theme::reflective(theme::TEXT_LABEL, material::PAINT),
        ));

        b.child(Node::new(Style::stack().grow(1.0).h(row_h)), |b| {
            b.leaf(
                Node::rounded(
                    Style::stack().pin_x(thumb / 2.0, thumb / 2.0).h(track_h).at_y(
                        (row_h - track_h) / 2.0,
                    ),
                    theme::BG_INSET,
                    track_h / 2.0,
                )
                .material(MaterialId::DEFAULT)
                .relief(Relief { elevation: elevation::TRACK, profile: Profile::Groove(1.0), ..Relief::FLAT }),
            );

            travelling_thumb(
                b,
                ThumbSpec {
                    id: c.id,
                    frac,
                    size: thumb,
                    row_h,
                    color: theme::indicator(theme::ACCENT_INPUT),
                    semantics: Semantics::new(Role::Slider)
                        .label(c.label.clone())
                        .value(frac, readout.clone())
                        .actions(Actions::ADJUSTABLE)
                        .control(Control::SLIDER),
                },
            );
        });

        b.leaf(Node::text(
            Style::stack().w(40.0 * s),
            TextSpec {
                text: readout.into(),
                font: theme::label_font(7.0 * s),
                align: TextAlign::Right,
                valign: TextValign::Center,
                ..Default::default()
            },
            theme::reflective(theme::TEXT_LABEL, material::PAINT),
        ));
    })
}

/// A latching switch: quieter than a [`button`], and the same shape.
pub struct Switch {
    pub id: Id,
    pub text: Str,
    pub on: bool,
    /// Whether the pointer is holding it down, so it sits just below the
    /// panel as a held [`button`] does.
    pub pressed: bool,
    /// The box it fills. The caller gives the whole [`Style`] rather than a
    /// size, because a row of six wants a fixed one and a sidebar wants three
    /// of them sharing the width they are given.
    pub style: Style,
    pub scale: f32,
}

/// Lifted out of `examples/showcase.rs`, whose comment is the specification:
/// six lit accents in a row is a lot of glare from something that is chrome
/// rather than content. With bloom on they wash the top of the frame and the
/// eye reads them as the subject. An indicator says "this is happening"; this
/// says "this is switched on", which wants far less light.
pub fn switch(b: Build<'_>, s: Switch) -> NodeId {
    let k = s.scale;
    let face: Finish = if s.on {
        theme::indicator(theme::ACCENT_INPUT.at(0.55))
    } else {
        theme::reflective(theme::BG_INSET, material::PLASTIC)
    };
    // Elevation and bevel width scale with the rest. They are lengths in the
    // same units as x and y -- which is the rule `DisplayList::fitted` follows
    // for the same reason -- so a button drawn twice the size with the same
    // one-pixel bevel is a button that got flatter.
    let relief = Relief {
        // Held down, it sits just below the panel, as a button does.
        elevation: if s.pressed { elevation::BUTTON_HELD } else { elevation::BUTTON } * k,
        profile: Profile::Bevel(1.5 * k),
        ..Relief::FLAT
    };
    b.child(
        Node::rounded(s.style, face, 3.0 * k)
            .id(s.id)
            .relief(relief)
            .semantics(
                Semantics::new(Role::Button).label(s.text.clone()).actions(Actions::ACTIVATE),
            ),
        |b| {
            b.leaf(Node::text(
                Style::inset_fill(0.0),
                TextSpec {
                    text: s.text.clone(),
                    font: theme::label_font(7.0 * k).weight(700).tracking(0.5 * k),
                    align: TextAlign::Center,
                    valign: TextValign::Center,
                    ..Default::default()
                },
                // Painted, as the theme pairs every colour, so the switch in
                // `uilib/switch.fui` can say `theme.text_label` and draw this.
                theme::reflective(if s.on { theme::TEXT_ON_LIT } else { theme::TEXT_LABEL }, material::PAINT),
            ));
        },
    )
}

/// A [`ConfigSlider`] with its name and readout on a line of their own.
pub struct StackedSlider {
    pub id: Id,
    pub label: Str,
    pub unit: Str,
    /// Position in range, 0 to 1, as every control's `value` is. `min` and
    /// `max` label it for the readout and nothing more.
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub scale: f32,
}

/// The same control as [`config_slider`], stacked rather than in a row.
///
/// `config_slider` gives the name thirty pixels beside the track, which is
/// right in a cell on a showcase page and holds about four characters. A
/// column narrow enough to want this form is narrow enough that the name needs
/// the whole width -- "BLOOM THRESHOLD" fits nowhere else -- and the track then
/// keeps all of it too, which is what a slider wants anyway.
///
/// The readout sits on the name's line, right-aligned, because that is the
/// pairing the eye is looking for and it costs no height.
pub fn stacked_slider(b: Build<'_>, s: StackedSlider) -> NodeId {
    let k = s.scale;
    let track_row = 12.0 * k;
    let track_h = 3.0 * k;
    let thumb = 9.0 * k;
    let frac = s.value.clamp(0.0, 1.0);
    let shown = s.min + frac * (s.max - s.min);
    let readout = format!("{}{}", (shown * 10.0).round() / 10.0, s.unit);

    b.child(Node::new(Style::column().gap(2.0 * k)), |b| {
        b.child(Node::new(Style::row().h(9.0 * k).gap(4.0 * k).align(Align::Center)), |b| {
            b.leaf(Node::text(
                Style::stack().grow(1.0).shrink(1.0),
                TextSpec {
                    text: s.label.clone(),
                    font: theme::label_font(7.0 * k).weight(700).tracking(0.4 * k),
                    valign: TextValign::Center,
                    overflow: Overflow::Elide,
                    ..Default::default()
                },
                theme::TEXT_LABEL,
            ));
            // A point larger than the name, and not by accident: this is the
            // number being read while the thumb moves, and a minus sign at
            // seven points is two pixels of hairline that a negative value
            // cannot afford to lose.
            b.leaf(Node::text(
                Style::stack().w(48.0 * k),
                TextSpec {
                    text: readout.clone().into(),
                    font: theme::label_font(8.0 * k),
                    align: TextAlign::Right,
                    valign: TextValign::Center,
                    ..Default::default()
                },
                theme::TEXT_LABEL,
            ));
        });

        b.child(Node::new(Style::stack().h(track_row)), |b| {
            b.leaf(
                Node::rounded(
                    Style::stack()
                        .pin_x(thumb / 2.0, thumb / 2.0)
                        .h(track_h)
                        .at_y((track_row - track_h) / 2.0),
                    theme::BG_INSET,
                    track_h / 2.0,
                )
                .material(MaterialId::DEFAULT)
                .relief(Relief {
                    elevation: elevation::TRACK,
                    profile: Profile::Groove(1.0),
                    ..Relief::FLAT
                }),
            );

            travelling_thumb(
                b,
                ThumbSpec {
                    id: s.id,
                    frac,
                    size: thumb,
                    row_h: track_row,
                    color: theme::indicator(theme::ACCENT_INPUT),
                    semantics: Semantics::new(Role::Slider)
                        .label(s.label.clone())
                        .value(frac, readout)
                        .actions(Actions::ADJUSTABLE)
                        .control(Control::SLIDER),
                },
            );
        });
    })
}

/// A small labelled button, lit while `active`.
pub fn button(
    b: Build<'_>,
    id: Id,
    text: impl Into<Str>,
    active: bool,
    pressed: bool,
    scale: f32,
) -> NodeId {
    let text: Str = text.into();
    let s = scale;
    // One branch on `active`, not two: the colour and the surface are the same
    // decision, and they used to be taken separately at opposite ends of the
    // call.
    let face: Finish = if active {
        theme::indicator(theme::ACCENT_INPUT.scaled(0.35))
    } else {
        theme::reflective(theme::BG_INSET, material::PLASTIC)
    };
    // Held down, it sits just below the panel. Flush would be the obvious
    // choice, but a face at no height has nothing for its bevel to catch and
    // all but disappears; half a pixel down reads as pushed, and stays clear
    // of the full pixel a well is sunk.
    let relief = Relief {
        elevation: if pressed { elevation::BUTTON_HELD } else { elevation::BUTTON },
        profile: Profile::Bevel(1.5),
        ..Relief::FLAT
    };
    // Painted, as the theme pairs every colour, so the button in
    // `uilib/button.fui` can say `theme.text_label` and draw this.
    let fg = theme::reflective(if active { theme::TEXT_ON_LIT } else { theme::TEXT_LABEL }, material::PAINT);
    b.child(
        Node::rounded(Style::stack().size(60.0 * s, 28.0 * s), face, 4.0 * s)
            .id(id)
            .relief(relief)
            .semantics(Semantics::new(Role::Button).label(text.clone()).actions(Actions::ACTIVATE)),
        |b| {
            b.leaf(Node::text(
                Style::inset_fill(0.0),
                TextSpec {
                    text: text.clone(),
                    font: theme::label_font(8.0 * s).weight(700).tracking(0.5 * s),
                    align: TextAlign::Center,
                    valign: TextValign::Center,
                    ..Default::default()
                },
                fg,
            ));
        },
    )
}

/// A centered section heading.
pub fn heading(b: Build<'_>, text: impl Into<Str>, size: f32, finish: impl Into<Finish>, tracking: f32) {
    b.leaf(Node::text(
        Style::stack(),
        TextSpec {
            text: text.into(),
            font: theme::label_font(size).weight(700).tracking(tracking),
            align: TextAlign::Center,
            ..Default::default()
        },
        finish,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::display::Cmd;

    fn flatten_of(f: impl FnOnce(&mut Builder), w: f32, h: f32) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), f);
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(w, h), &mut m);
        display::flatten(tree, &l)
    }

    #[test]
    fn knob_is_three_nodes_not_eight() {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            knob(
                b,
                Knob {
                    id: Id::new("k"),
                    label: "INPUT".into(),
                    accent: theme::indicator(theme::ACCENT_INPUT),
                    value: 0.5,
                    size: 100.0,
                    min_db: -36.0,
                    max_db: 36.0,
                },
            );
        });
        let list = {
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(200.0, 200.0), &mut m);
            display::flatten(tree, &l)
        };
        // Readout text, body circle, pointer path, label text. The Slint
        // original drew the body plus six rim circles as well.
        assert_eq!(list.len(), 4, "{}", list.snapshot());
    }

    #[test]
    fn knob_body_is_a_dome_on_aluminium() {
        let list = flatten_of(
            |b| {
                knob(
                    b,
                    Knob {
                        id: Id::new("k"),
                        label: "INPUT".into(),
                        accent: theme::indicator(theme::ACCENT_INPUT),
                        value: 0.0,
                        size: 100.0,
                        min_db: -36.0,
                        max_db: 36.0,
                    },
                );
            },
            200.0,
            200.0,
        );
        let (body, finish) = list
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Rect { physical, finish, radius, .. } if !radius.is_zero() => {
                    Some((*physical, *finish))
                }
                _ => None,
            })
            .expect("knob body");
        assert_eq!(body.profile, Profile::Dome(None));
        assert_eq!(finish.material, material::ANODISED);
        assert_eq!(body.elevation, elevation::KNOB);
    }

    #[test]
    fn knob_pointer_tracks_the_value() {
        let a = pointer_path(0.0);
        let b = pointer_path(1.0);
        assert_ne!(a[1], b[1], "the indicator must move with the value");
        // At value 0 the pointer sits 240 degrees back from +x. Screen y grows
        // downward, so that is down and to the left: roughly seven o'clock,
        // which is where a knob's minimum belongs.
        let PathCmd::LineTo(x, y) = a[1] else { panic!() };
        assert!(x < 0.5 && y > 0.5, "value 0 should point down-left, got ({x}, {y})");
        // At value 1 the sweep has run 300 degrees to five o'clock.
        let PathCmd::LineTo(x, y) = b[1] else { panic!() };
        assert!(x > 0.5 && y > 0.5, "value 1 should point down-right, got ({x}, {y})");
    }

    #[test]
    fn meter_fill_is_a_fraction_of_the_track() {
        // A meter is always inside a stretching row, which is what gives the
        // track its height; on its own a Stack child would have none.
        let list = flatten_of(
            |b| {
                b.child(Node::new(Style::row().at(0.0, 0.0).size(24.0, 100.0)), |b| {
                    meter_bar(b, theme::indicator(theme::ACCENT_INPUT), 0.25, false, 24.0);
                });
            },
            100.0,
            200.0,
        );
        let rects: Vec<_> = list
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect();
        // Track then fill; the fill is a quarter of the height, at the bottom.
        assert_eq!(rects[0].h, 100.0, "the track should stretch to the row");
        assert_eq!(rects[1].h, 25.0);
        assert_eq!(rects[1].max_y(), rects[0].max_y());
    }

    #[test]
    fn top_down_meter_grows_from_the_top() {
        let list = flatten_of(
            |b| {
                b.child(Node::new(Style::row().at(0.0, 0.0).size(24.0, 100.0)), |b| {
                    meter_bar(b, theme::indicator(theme::ACCENT_GR), 0.25, true, 24.0);
                });
            },
            100.0,
            200.0,
        );
        let rects: Vec<_> = list
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { rect, .. } => Some(*rect),
                _ => None,
            })
            .collect();
        assert_eq!(rects[1].y, rects[0].y);
        assert_eq!(rects[1].h, 25.0);
    }

    #[test]
    fn detent_dots_get_distinct_ids() {
        let mut b = Builder::new();
        let base = Id::new("resp");
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            response_slider(
                b,
                ResponseSlider { id: base, value: 0.5, scale: 1.0 },
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(400.0, 100.0), &mut m);
        let list = display::flatten(tree, &l);
        let ids: Vec<Id> = list.cmds.iter().filter_map(|c| c.id()).collect();
        for i in 0..5 {
            assert!(ids.contains(&base.indexed(i)), "dot {i} missing an id");
        }
        assert!(ids.contains(&base), "thumb missing its id");
    }

    #[test]
    fn active_button_uses_the_backlit_material() {
        let list = flatten_of(
            |b| {
                button(b, Id::new("main"), "MAIN", true, false, 1.0);
            },
            200.0,
            100.0,
        );
        let m = list
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Rect { finish, .. } => Some(finish.material),
                _ => None,
            })
            .unwrap();
        assert_eq!(m, material::LENS);
    }

    #[test]
    fn a_switch_is_lit_when_it_is_on_and_a_plain_surface_when_it_is_not() {
        // The whole of what the two states are: a lens with a lamp behind it,
        // or plastic. Not a colour chosen twice at opposite ends of the call.
        let face = |on: bool| {
            let list = flatten_of(
                |b| {
                    switch(
                        b,
                        Switch {
                            id: Id::new("k"),
                            text: "KEY".into(),
                            on,
                            pressed: false,
                            style: Style::stack().size(58.0, 20.0),
                            scale: 1.0,
                        },
                    );
                },
                200.0,
                100.0,
            );
            list.cmds
                .iter()
                .find_map(|c| match c {
                    Cmd::Rect { finish, .. } => Some(*finish),
                    _ => None,
                })
                .expect("the switch's face")
        };
        assert_eq!(face(true).material, material::LENS);
        assert_eq!(face(false).material, material::PLASTIC);
        assert_eq!(face(false).emission, Color::BLACK, "an off switch makes no light");
    }

    #[test]
    fn a_switch_is_quieter_than_a_button() {
        // Six of these sit in a row, and at a button's strength they
        // wash the top of the frame and read as the subject rather than as
        // chrome. The claim is about the light, so it is asserted about the
        // light rather than about a hex literal.
        let lit = |list: DisplayList| {
            list.cmds
                .iter()
                .find_map(|c| match c {
                    Cmd::Rect { finish, .. } => Some(finish.emission.luminance()),
                    _ => None,
                })
                .expect("a face")
        };
        let sw = lit(flatten_of(
            |b| {
                switch(
                    b,
                    Switch {
                        id: Id::new("k"),
                        text: "KEY".into(),
                        on: true,
                        pressed: false,
                        style: Style::stack().size(58.0, 20.0),
                        scale: 1.0,
                    },
                );
            },
            200.0,
            100.0,
        ));
        let lit_button =
            lit(flatten_of(
                |b| {
                    button(b, Id::new("m"), "MAIN", true, false, 1.0);
                },
                200.0,
                100.0,
            ));
        assert!(sw > 0.0, "an on switch is lit at all");
        assert!(sw < lit_button, "the switch is not quieter: {sw} against {lit_button}");
    }

    #[test]
    fn a_stacked_slider_gives_the_track_the_whole_width() {
        // The reason it exists. `config_slider` spends 30 pixels of the row on
        // the name and 40 on the readout; stacked, both are on the line above
        // and the track keeps everything but the thumb's overhang.
        let list = flatten_of(
            |b| {
                b.child(Node::new(Style::column().at(0.0, 0.0).size(200.0, 40.0)), |b| {
                    stacked_slider(
                        b,
                        StackedSlider {
                            id: Id::new("s"),
                            label: "BLOOM THRESHOLD".into(),
                            unit: "".into(),
                            value: 0.5,
                            min: 0.0,
                            max: 4.0,
                            scale: 1.0,
                        },
                    );
                });
            },
            300.0,
            100.0,
        );
        let track = list
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Rect { rect, physical, .. }
                    if matches!(physical.profile, Profile::Groove(_)) =>
                {
                    Some(*rect)
                }
                _ => None,
            })
            .expect("the track");
        assert!(track.w > 185.0, "the track only got {} of 200", track.w);
    }

    #[test]
    fn a_stacked_sliders_readout_is_its_value_in_the_range_it_labels() {
        // The value a slider carries is normalized and `min`/`max` only label
        // it. Scaling by `max` before handing it over is what clamped four
        // sliders to the top of their range and drew four full tracks.
        let readout = |value: f32| {
            let list = flatten_of(
                |b| {
                    b.child(Node::new(Style::column().at(0.0, 0.0).size(200.0, 40.0)), |b| {
                        stacked_slider(
                            b,
                            StackedSlider {
                                id: Id::new("s"),
                                label: "AO RADIUS".into(),
                                unit: "px".into(),
                                value,
                                min: 0.0,
                                max: 12.0,
                                scale: 1.0,
                            },
                        );
                    });
                },
                300.0,
                100.0,
            );
            list.semantics
                .iter()
                .find_map(|e| e.semantics.value.as_ref().map(|v| v.display.to_string()))
                .expect("a declared value")
        };
        assert_eq!(readout(0.0), "0px");
        assert_eq!(readout(0.5), "6px");
        assert_eq!(readout(1.0), "12px");
    }

    #[test]
    fn a_stacked_slider_is_grabbed_by_its_track_and_not_by_its_thumb() {
        // The rule `travelling_thumb` exists for: a slider declares
        // `Extent::Own`, so its sensitivity is the width of the rect that
        // declared it, and a 9px dot would make nine pixels of mouse sweep the
        // whole parameter.
        let list = flatten_of(
            |b| {
                b.child(Node::new(Style::column().at(0.0, 0.0).size(200.0, 40.0)), |b| {
                    stacked_slider(
                        b,
                        StackedSlider {
                            id: Id::new("s"),
                            label: "AMBIENT".into(),
                            unit: "".into(),
                            value: 0.5,
                            min: 0.0,
                            max: 1.0,
                            scale: 1.0,
                        },
                    );
                });
            },
            300.0,
            100.0,
        );
        let e = list
            .semantics
            .iter()
            .find(|e| e.id == Some(Id::new("s")))
            .expect("the slider's own entry");
        assert!(e.rect.w > 180.0, "the grab target is only {} wide", e.rect.w);
    }

    #[test]
    fn panel_is_one_rect_not_three() {
        let list = flatten_of(
            |b| {
                panel(b, Style::stack().at(0.0, 0.0).size(100.0, 50.0), false);
            },
            200.0,
            100.0,
        );
        assert_eq!(list.len(), 1);
        match &list.cmds[0] {
            Cmd::Rect { physical, .. } => {
                assert!(matches!(physical.profile, Profile::Bevel(_)));
                assert_eq!(physical.elevation, elevation::PANEL);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn an_inset_panel_is_recessed() {
        let list = flatten_of(
            |b| {
                panel(b, Style::stack().at(0.0, 0.0).size(100.0, 50.0), true);
            },
            200.0,
            100.0,
        );
        match &list.cmds[0] {
            Cmd::Rect { physical, .. } => assert!(physical.elevation < 0.0),
            other => panic!("{other:?}"),
        }
    }
}
