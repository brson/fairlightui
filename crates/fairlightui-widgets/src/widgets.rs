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
        Node::fill(style, theme::BG_PANEL).surface(Surface {
            elevation: elev,
            profile: Profile::Bevel(2.0),
            material: material::PLASTIC,
            ..Surface::FLAT
        }),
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
        Node::fill(style, theme::BG_PANEL).surface(Surface {
            elevation: elev,
            profile: Profile::Bevel(2.0),
            material: material::PLASTIC,
            ..Surface::FLAT
        }),
        f,
    )
}

/// Everything a [`knob`] needs.
pub struct Knob {
    pub id: Id,
    pub label: Str,
    pub accent: Emission,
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
    let readout_lamp = theme::indicator(k.accent.scaled(0.5), 0.0, Profile::Flat);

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
                readout_lamp.window,
            )
            .surface(readout_lamp.surface));

            b.child(Node::new(Style::row().justify(Justify::Center)), |b| {
                b.child(
                    Node::rounded(Style::stack().size(size, size), theme::KNOB_SURFACE, size / 2.0)
                        .id(k.id)
                        .surface(Surface {
                            elevation: elevation::KNOB,
                            profile: Profile::Dome,
                            material: material::ANODISED,
                            ..Surface::FLAT
                        })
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
                            Stroke::new(Color::WHITE, size * 0.02).cap(LineCap::Round),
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
                theme::TEXT_LABEL,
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
    accent: Emission,
    level: f32,
    top_down: bool,
    width: f32,
) -> NodeId {
    let level = level.clamp(0.0, 1.0);
    b.child(
        Node::fill(Style::stack().w(width).grow(0.0), theme::BG.darker(0.5)).surface(Surface {
            elevation: elevation::TRACK,
            profile: Profile::Groove(1.0),
            material: MaterialId::DEFAULT,
            ..Surface::FLAT
        }),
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
            let lamp = theme::indicator(
                accent.scaled(0.25 + level * 0.75),
                elevation::TRACK,
                Profile::Flat,
            );
            b.leaf(Node::fill(style, lamp.window).surface(lamp.surface));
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
        theme::TEXT_LABEL,
    ));
}

/// A stereo pair of meters with a tick scale between them.
pub struct StereoMeter {
    pub label: Str,
    pub accent: Emission,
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
                theme::TEXT_LABEL,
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
                    .surface(Surface {
                        elevation: elevation::TRACK,
                        profile: Profile::Groove(1.0),
                        material: MaterialId::DEFAULT,
                        ..Surface::FLAT
                    }),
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
                                    .surface(Surface {
                                        elevation: elevation::DETENT_DOT,
                                        profile: Profile::Dome,
                                        material: material::PLASTIC,
                                        ..Surface::FLAT
                                    }),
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
                        color: theme::ACCENT_INPUT,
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
                    theme::TEXT_LABEL,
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
                    theme::TEXT_LABEL,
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
    /// it belongs to, so it is emissive rather than painted.
    color: Emission,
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
            let lamp =
                theme::indicator(t.color.scaled(0.4), elevation::SLIDER_THUMB, Profile::Dome);
            b.leaf(Node::rounded(style, lamp.window, t.size / 2.0).surface(lamp.surface));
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
            theme::TEXT_LABEL,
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
                .surface(Surface {
                    elevation: elevation::TRACK,
                    profile: Profile::Groove(1.0),
                    material: MaterialId::DEFAULT,
                    ..Surface::FLAT
                }),
            );

            travelling_thumb(
                b,
                ThumbSpec {
                    id: c.id,
                    frac,
                    size: thumb,
                    row_h,
                    color: theme::ACCENT_INPUT,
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
            theme::TEXT_LABEL,
        ));
    })
}

/// A toolbar mode button.
pub fn toolbar_button(
    b: Build<'_>,
    id: Id,
    text: impl Into<Str>,
    active: bool,
    scale: f32,
) -> NodeId {
    let text: Str = text.into();
    let s = scale;
    // One branch on `active`, not two: the colour and the surface are the same
    // decision, and they used to be taken separately at opposite ends of the
    // call.
    let (bg, surf): (Brush, Surface) = if active {
        let lamp =
            theme::indicator(theme::ACCENT_INPUT.scaled(0.35), elevation::BUTTON, Profile::Bevel(1.5));
        (lamp.window.into(), lamp.surface)
    } else {
        (
            theme::BG_INSET.into(),
            theme::reflective(material::PLASTIC, elevation::BUTTON, Profile::Bevel(1.5)),
        )
    };
    let fg = if active { theme::TEXT_ON_LIT } else { theme::TEXT_LABEL };
    b.child(
        Node::rounded(Style::stack().size(60.0 * s, 28.0 * s), bg, 4.0 * s)
            .id(id)
            .surface(surf)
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
pub fn heading(b: Build<'_>, text: impl Into<Str>, size: f32, color: impl Into<Color>, tracking: f32) {
    b.leaf(Node::text(
        Style::stack(),
        TextSpec {
            text: text.into(),
            font: theme::label_font(size).weight(700).tracking(tracking),
            align: TextAlign::Center,
            ..Default::default()
        },
        color,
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
                    accent: theme::ACCENT_INPUT,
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
                        accent: theme::ACCENT_INPUT,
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
        let body = list
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Rect { physical, radius, .. } if !radius.is_zero() => Some(*physical),
                _ => None,
            })
            .expect("knob body");
        assert_eq!(body.profile, Profile::Dome);
        assert_eq!(body.material, material::ANODISED);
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
                    meter_bar(b, theme::ACCENT_INPUT, 0.25, false, 24.0);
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
                    meter_bar(b, theme::ACCENT_GR, 0.25, true, 24.0);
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
    fn active_toolbar_button_uses_the_backlit_material() {
        let list = flatten_of(
            |b| {
                toolbar_button(b, Id::new("main"), "MAIN", true, 1.0);
            },
            200.0,
            100.0,
        );
        let m = list
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Rect { physical, .. } => Some(physical.material),
                _ => None,
            })
            .unwrap();
        assert_eq!(m, material::LENS);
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
