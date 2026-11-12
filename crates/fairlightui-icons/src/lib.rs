//! The Lucide icon set, as paths fairlightui can stroke.
//!
//! 2356 icons on a 24-unit grid, drawn as round-capped strokes two units wide.
//! That is the shape the stroke shader already draws: it takes the distance to
//! the nearest segment, which makes every cap and join round, so an icon is a
//! [`Paint::Path`] node and nothing new reaches the renderer.
//!
//! Because the strokes are strokes and not outlines, the weight is a
//! parameter. [`Look::weight`] is in grid units and scales with the icon;
//! [`Look::pixels`] holds it at a fixed width in pixels whatever the size.
//!
//! The table is `data/lucide.txt`, generated from the upstream SVGs by
//! `tools/lucide.py`. See `data/README.md` for provenance and licensing.
//!
//! ```
//! use fairlightui_core::prelude::*;
//! use fairlightui_icons::{Look, icon};
//!
//! let mut b = Builder::new();
//! b.build(Node::new(Style::row()), |b| {
//!     icon("play").draw(b, 24.0, &Look::new(Color::WHITE));
//! });
//! ```

use std::sync::{Arc, OnceLock};

use fairlightui_core::build::Builder;
use fairlightui_core::finish::Finish;
use fairlightui_core::node::{LineCap, Node, NodeId, Paint, PathCmd, Stroke, Style};
use fairlightui_core::relief::Relief;

/// The table, one icon per line. See `data/README.md` for the format.
const LUCIDE: &str = include_str!("../data/lucide.txt");

/// The licence notices the table is distributed under, for an about box.
pub const LICENSE: &str = include_str!("../data/LUCIDE-LICENSE.txt");

/// The side of the square every icon is drawn on, in its own units.
pub const GRID: f32 = 24.0;

/// Lucide's stroke width, in grid units.
pub const WEIGHT: f32 = 2.0;

/// One icon's geometry, in a 0-to-1 viewbox like every [`PathCmd`].
#[derive(Clone, Debug)]
pub struct Icon {
    pub name: &'static str,
    /// The elements that are only stroked. Every icon has some.
    pub stroke: Arc<[PathCmd]>,
    /// The few elements that are filled as well as stroked, mostly dots.
    pub fill: Option<Arc<[PathCmd]>>,
}

/// How an icon is drawn.
#[derive(Clone, Debug)]
pub struct Look {
    pub finish: Finish,
    pub weight: Weight,
    pub relief: Relief,
}

/// How wide the line is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Weight {
    /// In grid units, so the line grows with the icon. Lucide's default.
    Grid(f32),
    /// In pixels, whatever size the icon is drawn at.
    Pixels(f32),
}

impl Look {
    /// Lucide's own weight, two grid units, flat on its parent.
    pub fn new(finish: impl Into<Finish>) -> Self {
        Look {
            finish: finish.into(),
            weight: Weight::Grid(WEIGHT),
            relief: Relief::default(),
        }
    }

    /// A line `units` of the 24-unit grid wide.
    pub fn weight(mut self, units: f32) -> Self {
        self.weight = Weight::Grid(units);
        self
    }

    /// A line `px` wide at any size.
    pub fn pixels(mut self, px: f32) -> Self {
        self.weight = Weight::Pixels(px);
        self
    }

    pub fn relief(mut self, relief: Relief) -> Self {
        self.relief = relief;
        self
    }

    /// The line width in pixels for an icon `size` pixels square.
    pub fn width_at(&self, size: f32) -> f32 {
        match self.weight {
            Weight::Grid(units) => units / GRID * size,
            Weight::Pixels(px) => px,
        }
    }
}

impl Icon {
    /// Append this icon as a `size`-pixel square.
    ///
    /// One path node, or for the icons with filled dots a stack of two: a
    /// path's fill and stroke share its commands, and here only some of the
    /// elements are filled.
    pub fn draw(&self, b: &mut Builder, size: f32, look: &Look) -> NodeId {
        let style = Style::stack().size(size, size);
        let stroke = Stroke::new(look.finish.clone(), look.width_at(size)).cap(LineCap::Round);
        let lines =
            |style| Node::path(style, self.stroke.clone(), stroke.clone()).relief(look.relief);
        let Some(fill) = &self.fill else {
            return b.leaf(lines(style));
        };
        let dots = Node {
            style: Style::inset_fill(0.0),
            paint: Paint::Path {
                cmds: fill.clone(),
                fill: Some(look.finish.clone()),
                stroke: Some(stroke.clone()),
            },
            ..Default::default()
        }
        .relief(look.relief);
        b.child(Node::new(style), |b| {
            if !self.stroke.is_empty() {
                b.leaf(lines(Style::inset_fill(0.0)));
            }
            b.leaf(dots);
        })
    }
}

/// Every icon, sorted by name.
pub fn all() -> &'static [Icon] {
    static ICONS: OnceLock<Vec<Icon>> = OnceLock::new();
    ICONS.get_or_init(|| LUCIDE.lines().map(parse_line).collect())
}

/// The icon called `name`, if there is one.
pub fn get(name: &str) -> Option<&'static Icon> {
    let icons = all();
    icons
        .binary_search_by(|i| i.name.cmp(name))
        .ok()
        .map(|k| &icons[k])
}

/// The icon called `name`.
///
/// Panics when there is no such icon. For names written in source, where a
/// typo is a bug rather than an input; use [`get`] for names from elsewhere.
pub fn icon(name: &str) -> &'static Icon {
    get(name).unwrap_or_else(|| panic!("no icon named `{name}`"))
}

fn parse_line(line: &'static str) -> Icon {
    let mut cols = line.split('\t');
    let (Some(name), Some(stroke), Some(fill), None) =
        (cols.next(), cols.next(), cols.next(), cols.next())
    else {
        panic!("malformed icon table line: {line:?}");
    };
    let fill = (!fill.is_empty()).then(|| parse_path(name, fill));
    Icon {
        name,
        stroke: parse_path(name, stroke),
        fill,
    }
}

/// Absolute `M`, `L`, `C` and `Z`, space-separated, in grid units.
fn parse_path(name: &str, d: &str) -> Arc<[PathCmd]> {
    let mut toks = d.split(' ').filter(|t| !t.is_empty());
    let mut out = Vec::new();
    while let Some(op) = toks.next() {
        let mut num = || -> f32 {
            let t = toks
                .next()
                .unwrap_or_else(|| panic!("`{name}`: path ends mid-command"));
            let v: f32 = t
                .parse()
                .unwrap_or_else(|_| panic!("`{name}`: `{t}` is not a number"));
            v / GRID
        };
        out.push(match op {
            "M" => PathCmd::MoveTo(num(), num()),
            "L" => PathCmd::LineTo(num(), num()),
            "C" => PathCmd::CubicTo(num(), num(), num(), num(), num(), num()),
            "Z" => PathCmd::Close,
            other => panic!("`{name}`: `{other}` is not M, L, C or Z"),
        });
    }
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_table_parses() {
        assert_eq!(all().len(), 2356);
    }

    #[test]
    fn names_are_sorted_and_unique_so_lookup_can_bisect() {
        for w in all().windows(2) {
            assert!(w[0].name < w[1].name, "{} then {}", w[0].name, w[1].name);
        }
    }

    #[test]
    fn every_icon_is_found_by_its_own_name() {
        for i in all() {
            assert_eq!(get(i.name).map(|g| g.name), Some(i.name));
        }
        assert!(get("no-such-icon").is_none());
    }

    #[test]
    fn every_path_starts_by_moving_and_stays_on_the_grid() {
        // A stroke reaches one unit past its centreline, so geometry may sit
        // right on the grid's edge but never past it.
        for i in all() {
            for cmds in std::iter::once(&i.stroke).chain(i.fill.as_ref()) {
                if cmds.is_empty() {
                    continue;
                }
                assert!(
                    matches!(cmds[0], PathCmd::MoveTo(..)),
                    "{} starts with {:?}",
                    i.name,
                    cmds[0]
                );
                for c in cmds.iter() {
                    let pts: &[f32] = match c {
                        PathCmd::MoveTo(x, y) | PathCmd::LineTo(x, y) => &[*x, *y],
                        PathCmd::CubicTo(a, b, c, d, e, f) => &[*a, *b, *c, *d, *e, *f],
                        PathCmd::QuadTo(..) => panic!("{}: the table has no quadratics", i.name),
                        PathCmd::Close => &[],
                    };
                    for v in pts {
                        assert!((-0.01..=1.01).contains(v), "{} has a point at {v}", i.name);
                    }
                }
            }
        }
    }

    #[test]
    fn every_icon_has_something_to_draw() {
        for i in all() {
            assert!(
                !i.stroke.is_empty() || i.fill.is_some(),
                "{} is empty",
                i.name
            );
        }
    }

    #[test]
    fn a_circle_is_four_quarter_cubics() {
        // The generator splits arcs by quarter turn. svgelements' default is
        // twelve to a circle, which tripled the table.
        let c = icon("circle");
        let cubics = c
            .stroke
            .iter()
            .filter(|c| matches!(c, PathCmd::CubicTo(..)))
            .count();
        assert_eq!(cubics, 4);
    }

    #[test]
    fn dots_are_filled() {
        let s = icon("chart-scatter");
        assert!(
            s.fill.is_some(),
            "the scatter plot's points are filled circles"
        );
        assert!(icon("play").fill.is_none());
    }

    #[test]
    fn the_weight_scales_with_the_icon_unless_it_is_in_pixels() {
        let look = Look::new(fairlightui_core::color::Color::WHITE);
        assert_eq!(look.width_at(24.0), 2.0);
        assert_eq!(look.width_at(48.0), 4.0);
        let fixed = look.pixels(1.5);
        assert_eq!(fixed.width_at(24.0), 1.5);
        assert_eq!(fixed.width_at(96.0), 1.5);
    }

    #[test]
    fn an_icon_with_dots_draws_as_two_paths_in_one_box() {
        use fairlightui_core::prelude::*;
        let look = Look::new(Color::WHITE);
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row()), |b| {
            icon("chart-scatter").draw(b, 24.0, &look);
            icon("play").draw(b, 24.0, &look);
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(100.0, 40.0), &mut m);
        let list = display::flatten(tree, &l);
        let paths = list
            .cmds
            .iter()
            .filter(|c| matches!(c, display::Cmd::Path { .. }))
            .count();
        assert_eq!(paths, 3);
    }
}
