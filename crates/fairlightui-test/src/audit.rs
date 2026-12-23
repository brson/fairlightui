//! UX audit over a display list.
//!
//! Replaces the reflection-based audit that walked Slint's element tree with
//! `ElementHandle`. Everything it needs is already in the display list: the
//! semantics entries give roles and rectangles, and the commands give font
//! sizes. The thresholds are [`Thresholds::default`]'s: the floors synth4's
//! Slint editors were audited against, carried over unchanged, with the
//! source of each where it has one.

use fairlightui_core::display::{Cmd, DisplayList};
use fairlightui_core::geom::Rect;
use fairlightui_core::semantics::Role;
use fairlightui_core::text::{Available, Overflow, TextMeasure};

/// The smallest a control or a label may be, in logical pixels.
#[derive(Clone, Copy, Debug)]
pub struct Thresholds {
    /// WCAG 2.5.5 and the Apple HIG floor for a clickable target.
    pub min_touch_target: f32,
    /// Inline row controls in dense audio UIs sit below the touch floor; the
    /// row itself is expected to provide the vertical target.
    pub min_inline_control: f32,
    pub min_button_height: f32,
    pub min_knob_diameter: f32,
    pub min_label_font: f32,
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds {
            min_touch_target: 44.0,
            min_inline_control: 28.0,
            min_button_height: 32.0,
            min_knob_diameter: 44.0,
            min_label_font: 10.0,
        }
    }
}

/// One threshold violation.
#[derive(Clone, PartialEq, Debug)]
pub struct Finding {
    pub what: String,
    pub rect: Rect,
    pub detail: String,
}

impl std::fmt::Display for Finding {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} at ({:.0}, {:.0}) {:.0}x{:.0}: {}",
            self.what, self.rect.x, self.rect.y, self.rect.w, self.rect.h, self.detail
        )
    }
}

/// Runs the checklist over a display list.
#[derive(Clone, Copy, Debug, Default)]
pub struct Audit {
    pub thresholds: Thresholds,
}

impl Audit {
    pub fn new() -> Self {
        Audit::default()
    }

    /// Every violation, in display-list order.
    pub fn run(&self, list: &DisplayList) -> Vec<Finding> {
        let t = self.thresholds;
        let mut out = Vec::new();

        for e in &list.semantics {
            // What a scroll can bring into view is measured whole: only the
            // clips inside what scrolls cut it down.
            let r = match e.scroll {
                Some(s) => e.rect.intersect(&s.clip),
                None => e.visible_rect(),
            };
            let name = e
                .semantics
                .label
                .as_ref()
                .map(|l| format!("{:?} {:?}", e.semantics.role, l.as_str()))
                .unwrap_or_else(|| format!("{:?}", e.semantics.role));

            match e.semantics.role {
                Role::Button => {
                    if r.h < t.min_button_height {
                        out.push(Finding {
                            what: name.clone(),
                            rect: r,
                            detail: format!(
                                "height {:.1} is below the {:.0} button minimum",
                                r.h, t.min_button_height
                            ),
                        });
                    }
                }
                Role::Knob => {
                    let d = r.w.min(r.h);
                    if d < t.min_knob_diameter {
                        out.push(Finding {
                            what: name.clone(),
                            rect: r,
                            detail: format!(
                                "diameter {d:.1} is below the {:.0} minimum",
                                t.min_knob_diameter
                            ),
                        });
                    }
                }
                Role::Slider
                    if r.h < t.min_inline_control && r.w < t.min_inline_control =>
                {
                    out.push(Finding {
                        what: name.clone(),
                        rect: r,
                        detail: format!(
                            "no dimension reaches the {:.0} inline-control minimum",
                            t.min_inline_control
                        ),
                    });
                }
                _ => {}
            }

            if e.semantics.accepts_pointer()
                && r.w.min(r.h) < t.min_inline_control
                && !matches!(e.semantics.role, Role::Slider)
            {
                out.push(Finding {
                    what: name,
                    rect: r,
                    detail: format!(
                        "clickable target {:.1}x{:.1} is below the {:.0} inline minimum",
                        r.w, r.h, t.min_inline_control
                    ),
                });
            }
        }

        for cmd in &list.cmds {
            if let Cmd::Text { rect, spec, .. } = cmd
                && spec.font.size < t.min_label_font
            {
                out.push(Finding {
                    what: format!("label {:?}", spec.text.as_str()),
                    rect: *rect,
                    detail: format!(
                        "font size {:.1} is below the {:.0} minimum",
                        spec.font.size, t.min_label_font
                    ),
                });
            }
        }

        out
    }

    /// Every text in `list` that does not fit the box it was given, as
    /// `metrics` sets it: taller than its box, or wider without eliding.
    ///
    /// What a box fixed in pixels around a line of type does at a larger
    /// text scale, so it is how a library is held to following one.
    pub fn spills(list: &DisplayList, metrics: &mut dyn TextMeasure) -> Vec<Finding> {
        // Less than this is rounding, not a word running out of its box.
        const SLACK: f32 = 0.5;
        let mut out = Vec::new();
        for c in &list.cmds {
            let Cmd::Text { rect, spec, .. } = c else { continue };
            if spec.text.is_empty() {
                continue;
            }
            let offered = if spec.wrap { Available::Definite(rect.w) } else { Available::MaxContent };
            let set = metrics.measure(spec, offered);
            let tall = set.h > rect.h + SLACK;
            let wide = spec.overflow != Overflow::Elide && set.w > rect.w + SLACK;
            if tall || wide {
                out.push(Finding {
                    what: format!("text {:?}", &*spec.text),
                    rect: *rect,
                    detail: format!("at {:.1}px it is set {:.1}x{:.1}", spec.font.size, set.w, set.h),
                });
            }
        }
        out
    }

    /// A human-readable report, one finding per line.
    pub fn report(&self, list: &DisplayList) -> String {
        let findings = self.run(list);
        if findings.is_empty() {
            return "no findings\n".to_string();
        }
        let mut s = String::new();
        for f in &findings {
            s.push_str(&format!("{f}\n"));
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::prelude::*;

    fn list_of(f: impl FnOnce(&mut Builder), w: f32, h: f32) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), f);
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(w, h), &mut m);
        display::flatten(tree, &l)
    }

    #[test]
    fn a_small_button_is_reported() {
        let list = list_of(
            |b| {
                b.leaf(
                    Node::fill(Style::stack().at(0.0, 0.0).size(60.0, 20.0), Color::WHITE)
                        .id(Id::new("btn"))
                        .semantics(
                            Semantics::new(Role::Button).label("MAIN").actions(Actions::ACTIVATE),
                        ),
                );
            },
            200.0,
            100.0,
        );
        let findings = Audit::new().run(&list);
        assert!(
            findings.iter().any(|f| f.detail.contains("button minimum")),
            "{:?}",
            findings
        );
    }

    #[test]
    fn a_large_enough_button_passes() {
        let list = list_of(
            |b| {
                b.leaf(
                    Node::fill(Style::stack().at(0.0, 0.0).size(60.0, 44.0), Color::WHITE)
                        .id(Id::new("btn"))
                        .semantics(
                            Semantics::new(Role::Button).label("MAIN").actions(Actions::ACTIVATE),
                        ),
                );
            },
            200.0,
            100.0,
        );
        assert_eq!(Audit::new().run(&list), vec![]);
    }

    #[test]
    fn a_tiny_font_is_reported() {
        let list = list_of(
            |b| {
                b.leaf(Node::text(
                    Style::stack().at(0.0, 0.0),
                    TextSpec::new("tiny", Font::new(6.0)),
                    Color::WHITE,
                ));
            },
            200.0,
            100.0,
        );
        let findings = Audit::new().run(&list);
        assert!(findings.iter().any(|f| f.detail.contains("font size")), "{findings:?}");
    }

    #[test]
    fn report_says_so_when_clean() {
        let list = list_of(|_| {}, 100.0, 100.0);
        assert_eq!(Audit::new().report(&list), "no findings\n");
    }
}
