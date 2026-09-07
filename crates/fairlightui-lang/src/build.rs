//! The element vocabulary: properties onto `Style`, `Paint`, `Surface` and
//! `Semantics`, and the widget registry on top of them.
//!
//! The property names map one-to-one onto the toolkit's own fields, which is
//! what keeps the language from inventing a second model of anything.

use std::sync::Arc;

use fairlightui_core::color::{Brush, Color};
use fairlightui_core::geom::Corners;
use fairlightui_core::build::Builder;
use fairlightui_core::node::{
    Anchor, Border, Column, Dim, Layout, Node, NodeId, Paint, PathCmd, Position, Stroke, Style,
};
use fairlightui_core::semantics::{Actions, Role, Semantics};
use fairlightui_core::surface::Surface;
use fairlightui_core::text::{Font, Str, TextSpec};
use fairlightui_widgets::theme;
use fairlightui_widgets::{ConfigSlider, Knob, ResponseSlider, StereoMeter};

use crate::diag::{Diag, Span};
use crate::props::Props;
use crate::value::Value;

/// What a `bind:` resolved to, plus the values that follow from it.
#[derive(Clone, Debug, Default)]
pub struct Bound {
    /// The model slot this control reads and writes.
    pub slot: Option<String>,
    /// The control's position in its range, 0 to 1.
    pub value: f32,
    /// What an activation writes, for a button.
    pub payload: Option<Value>,
    /// Whether the bound slot already equals the payload, which is what makes
    /// one button in a tab row look pressed.
    pub active: bool,
}

/// A widget constructor.
///
/// A function pointer and nothing else, which works because a widget is
/// already `fn(Build, Spec) -> NodeId` with no state of its own.
pub type Ctor = fn(&mut Builder, &Props, &Bound, Kids<'_>) -> Result<NodeId, Diag>;

/// The element's children, built by the caller's evaluator.
pub type Kids<'a> = &'a mut dyn FnMut(&mut Builder) -> Result<(), Diag>;

/// Look up an element by name. Structural elements and drawing leaves come
/// first because they are what everything else is made of.
pub fn lookup(name: &str) -> Option<Ctor> {
    Some(match name {
        "row" | "column" | "stack" | "scene" => structural,
        "text" => text,
        "path" => path,
        "columns" => columns,
        "panel" => panel,
        "knob" => knob,
        "slider" => slider,
        "response_slider" => response_slider,
        "meter" => meter,
        "stereo_meter" => stereo_meter,
        "button" => button,
        "heading" => heading,
        _ => return None,
    })
}

pub const ELEMENTS: &[&str] = &[
    "row",
    "column",
    "stack",
    "text",
    "path",
    "columns",
    "panel",
    "knob",
    "slider",
    "response_slider",
    "meter",
    "stereo_meter",
    "button",
    "heading",
];

// ---------------------------------------------------------------------------
// Style, paint, surface, semantics
// ---------------------------------------------------------------------------

/// Property names every element understands.
const COMMON: &[&str] = &[
    "w", "h", "size", "min_w", "min_h", "max_w", "max_h", "at", "pin", "pin_x", "margin",
    "padding", "gap", "align", "justify", "grow", "shrink", "wrap", "aspect", "square", "place_x",
    "place_y", "clip", "visible", "albedo", "emission", "radius", "border", "material",
    "elevation", "profile", "dim", "role", "label", "travel", "wheel", "id", "bind",
];

pub fn style_of(p: &Props, layout: Layout) -> Result<Style, Diag> {
    style_inner(p, layout, true)
}

/// The same, for an element where `size` means the font rather than the box.
///
/// `text "RESPONSE" size:9px` is nine-point type, not a nine-pixel box. The
/// property is genuinely overloaded -- §3.3 lists `size` under Layout and then
/// uses it for type in every example -- and this is where the two readings are
/// separated. A `text` that wants a box says `w:` and `h:`.
///
/// `align` is overloaded the same way and settled the same way. On a container
/// it is how the children sit across the axis; on a `text` it is how the
/// glyphs sit in the box, and a leaf with no children has no other reading.
/// Left as a layout property it made `align:right` an error naming the four
/// settings a *row* has, on an element that cannot be a row.
pub fn style_of_typeset(p: &Props, layout: Layout) -> Result<Style, Diag> {
    style_inner(p, layout, false)
}

fn style_inner(p: &Props, layout: Layout, boxy: bool) -> Result<Style, Diag> {
    let mut s = Style::new(layout);

    if boxy
        && let Some((w, h)) = p.opt_pair("size")?
    {
        s.width = w;
        s.height = h;
    }
    if let Some(w) = p.opt_dim("w")? {
        s.width = w;
    }
    if let Some(h) = p.opt_dim("h")? {
        s.height = h;
    }
    if let Some(d) = p.opt_dim("min_w")? {
        s.min_width = d;
    }
    if let Some(d) = p.opt_dim("min_h")? {
        s.min_height = d;
    }
    if let Some(d) = p.opt_dim("max_w")? {
        s.max_width = d;
    }
    if let Some(d) = p.opt_dim("max_h")? {
        s.max_height = d;
    }

    // Positioning. `pin` wins over `at` if both are given, which no document
    // should do; the property bag reports neither as unused either way.
    if let Some(e) = p.opt_edges("pin")? {
        s.position = Position::Absolute {
            left: Some(Dim::Px(e.left)),
            top: Some(Dim::Px(e.top)),
            right: Some(Dim::Px(e.right)),
            bottom: Some(Dim::Px(e.bottom)),
        };
    }
    if let Some((l, r)) = p.opt_pair("pin_x")? {
        s.position = Position::Absolute { left: Some(l), top: None, right: Some(r), bottom: None };
    }
    if let Some((x, y)) = p.opt_pair("at")? {
        s.position = Position::Absolute { left: Some(x), top: Some(y), right: None, bottom: None };
    }

    if let Some(m) = p.opt_edges("margin")? {
        s.margin = m;
    }
    if let Some(pad) = p.opt_edges("padding")? {
        s.padding = pad;
    }
    s.gap = p.f32_or("gap", 0.0)?;
    if boxy
        && let Some(a) = p.opt_align("align")?
    {
        s.align = a;
    }
    if let Some(j) = p.opt_justify("justify")? {
        s.justify = j;
    }
    s.grow = p.f32_or("grow", 0.0)?;
    s.shrink = p.f32_or("shrink", 0.0)?;
    s.wrap = p.bool_or("wrap", false)?;
    if let Some(r) = p.opt_f32("aspect")? {
        s.aspect = Some(r);
    }
    if p.bool_or("square", false)? {
        s.aspect = Some(1.0);
    }
    if let Some(f) = p.opt_f32("place_x")? {
        s.place.x = Some(Anchor::at(f).clamped());
    }
    if let Some(f) = p.opt_f32("place_y")? {
        s.place.y = Some(Anchor::at(f).clamped());
    }
    s.clip = p.bool_or("clip", false)?;
    s.visible = p.bool_or("visible", true)?;
    Ok(s)
}

/// The node's colour, and whether it is light the surface makes.
///
/// Returns the brush plus the emission strength, which travels on the surface
/// rather than in the colour: a node's colour is a chromaticity either way.
fn paint_colour(p: &Props) -> Result<Option<(Brush, f32)>, Diag> {
    // A surface is one or the other, and saying so here is the point. Without
    // this the emission simply won and the albedo went unread, which `unused`
    // then reported as a property the element does not have -- naming a
    // property that is on its own list of available ones, and suggesting the
    // author might have meant the word they had just written.
    if p.has("emission") && p.has("albedo") {
        return Err(Diag::new(
            p.span_of("albedo").unwrap_or(p.span),
            "a surface is paint or light, and this one is declared as both",
        )
        .note(
            "`albedo:` is the fraction of light a surface returns and `emission:` is \
             light it makes; which of the two a colour is decides how it shades, what \
             material it defaults to and whether it blooms",
        )
        .note("a lit face on a painted body is two elements, one inside the other"));
    }
    if let Some(e) = p.opt_emission("emission")? {
        return Ok(Some((Brush::Solid(e.chroma), e.strength)));
    }
    if let Some(a) = p.opt_albedo("albedo")? {
        return Ok(Some((Brush::Solid(a.color()), 0.0)));
    }
    Ok(None)
}

pub fn surface_of(p: &Props, emissive: f32) -> Result<Surface, Diag> {
    let mut s = Surface::FLAT;
    s.elevation = p.f32_or("elevation", 0.0)?;
    if let Some(pr) = p.opt_profile("profile")? {
        s.profile = pr;
    }
    // An emitter's default material is the lens, which is what makes an idle
    // indicator a dark tinted window rather than a flat colour.
    s.material = match p.opt_material("material")? {
        Some(m) => m,
        None if emissive > 0.0 => theme::material::LENS,
        None => Surface::FLAT.material,
    };
    s.emissive = emissive;
    s.dim = p.f32_or("dim", 1.0)?;
    Ok(s)
}

pub fn semantics_of(p: &Props, b: &Bound) -> Result<Semantics, Diag> {
    let mut sem = Semantics::new(p.opt_role("role")?.unwrap_or(Role::None));
    if let Some(l) = p.opt_str("label")? {
        sem.label = Some(l);
    }
    let control = p.control()?;
    sem.control = control;
    // Interactivity follows from bindability: a control with no `bind:`
    // declares no SET_VALUE, so the router will not grab it.
    if b.slot.is_some() {
        sem.actions = if b.payload.is_some() { Actions::ACTIVATE } else { Actions::ADJUSTABLE };
        sem = sem.value(b.value, crate::value::format_num(b.value));
    }
    Ok(sem)
}

/// A bare hex in a paint position, pulled into the physical range and reported
/// if it had to move.
///
/// The same treatment `albedo:` gets, for the properties that take a colour
/// inside a tuple and so never reach [`Props::opt_albedo`].
fn coerced(p: &Props, span: Span, hex: u32, name: &str) -> fairlightui_core::paint_kind::Albedo {
    let (a, bad) = fairlightui_core::paint_kind::Albedo::coerced_hex(hex);
    if let Some(bad) = bad {
        p.warn(crate::props::out_of_range(span, hex, bad).note(format!(
            "the colour in `{name}` is reflectance, and there is no `emission` form of it"
        )));
    }
    a
}

fn corners(p: &Props) -> Result<Corners, Diag> {
    Ok(match p.opt_f32("radius")? {
        Some(r) => Corners::uniform(r),
        None => Corners::ZERO,
    })
}

fn border_of(p: &Props) -> Result<Option<Border>, Diag> {
    let Some(v) = p.raw("border") else { return Ok(None) };
    let span = p.span_of("border").unwrap_or(p.span);
    let bad = || Diag::new(span, "`border` is a width and a colour, as `(1px, #4a4a4a)`");
    let Value::List(xs) = v else { return Err(bad()) };
    if xs.len() != 2 {
        return Err(bad());
    }
    let width = xs[0].as_num().ok_or_else(bad)?;
    let brush = match &xs[1] {
        Value::Albedo(a) => Brush::Solid(a.color()),
        Value::Emission(e) => Brush::Solid(e.chroma),
        Value::Hex(h) => Brush::Solid(coerced(p, span, *h, "border").color()),
        _ => return Err(bad()),
    };
    Ok(Some(Border { width, brush }))
}

// ---------------------------------------------------------------------------
// Structural elements and drawing leaves
// ---------------------------------------------------------------------------

fn structural(b: &mut Builder, p: &Props, bound: &Bound, kids: Kids<'_>) -> Result<NodeId, Diag> {
    let layout = match p.element.as_str() {
        "row" => Layout::Row,
        "column" => Layout::Column,
        _ => Layout::Stack,
    };
    let style = style_of(p, layout)?;
    let colour = paint_colour(p)?;
    let emissive = colour.as_ref().map(|(_, e)| *e).unwrap_or(0.0);

    let mut node = Node::new(style);
    if let Some((brush, _)) = colour {
        node.paint = Paint::Fill { brush, radius: corners(p)?, border: border_of(p)? };
    }
    node.surface = surface_of(p, emissive)?;
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id("id")? {
        node.id = Some(id);
    }
    if let Some(d) = p.unused(COMMON) {
        return Err(d);
    }
    let mut err = None;
    let id = b.child(node, |b| {
        if let Err(e) = kids(b) {
            err = Some(e);
        }
    });
    match err {
        Some(e) => Err(e),
        None => Ok(id),
    }
}

fn font_of(p: &Props, default_size: f32) -> Result<Font, Diag> {
    Ok(Font {
        family: Str::Static("Inter"),
        size: p.f32_or("size", default_size)?,
        weight: p.f32_or("weight", 400.0)? as u16,
        letter_spacing: p.f32_or("tracking", 0.0)?,
    })
}

fn text(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["size", "weight", "tracking", "align", "valign", "text"];
    let content = p
        .arg_str()
        .or(p.opt_str("text")?)
        .ok_or_else(|| Diag::new(p.span, "`text` needs something to say"))?;

    let colour = paint_colour(p)?;
    let (brush, emissive) = colour.unwrap_or((Brush::Solid(theme::TEXT_LABEL.color()), 0.0));
    let Brush::Solid(color) = brush else { unreachable!("paint_colour makes solids") };

    let spec = TextSpec {
        text: content,
        font: font_of(p, 12.0)?,
        align: p.opt_text_align("align")?.unwrap_or_default(),
        valign: p.opt_valign("valign")?.unwrap_or_default(),
        ..Default::default()
    };
    let mut node = Node::text(style_of_typeset(p, Layout::Stack)?, spec, color);
    node.surface = surface_of(p, emissive)?;
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id("id")? {
        node.id = Some(id);
    }
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(b.leaf(node))
}

fn path(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["d", "stroke", "fill", "cap"];
    let span = p.span_of("d").unwrap_or(p.span);
    let d = p
        .opt_str("d")?
        .ok_or_else(|| Diag::new(p.span, "`path` needs a `d`"))?;
    let cmds = parse_path(d.as_str(), span)?;

    let fill = match p.raw("fill") {
        Some(Value::Albedo(a)) => Some(Brush::Solid(a.color())),
        Some(Value::Emission(e)) => Some(Brush::Solid(e.chroma)),
        Some(Value::Hex(h)) => {
            let span = p.span_of("fill").unwrap_or(p.span);
            Some(Brush::Solid(coerced(p, span, *h, "fill").color()))
        }
        Some(_) => return Err(Diag::new(p.span_of("fill").unwrap_or(p.span), "`fill` is a colour")),
        None => None,
    };

    let stroke = match p.raw("stroke") {
        None => None,
        Some(v) => {
            let sspan = p.span_of("stroke").unwrap_or(p.span);
            let bad = || {
                Diag::new(sspan, "`stroke` is a width and a colour, as `(1.5px, #ffffff)`")
            };
            let Value::List(xs) = v else { return Err(bad()) };
            if xs.len() != 2 {
                return Err(bad());
            }
            let width = xs[0].as_num().ok_or_else(bad)?;
            let color = match &xs[1] {
                Value::Albedo(a) => a.color(),
                Value::Emission(e) => e.chroma,
                Value::Hex(h) => Color::hex(*h),
                _ => return Err(bad()),
            };
            let mut s = Stroke::new(color, width);
            if let Some(c) = p.opt_cap("cap")? {
                s = s.cap(c);
            }
            Some(s)
        }
    };

    if fill.is_none() && stroke.is_none() {
        return Err(Diag::new(p.span, "a `path` needs a `fill`, a `stroke`, or both"));
    }

    // A path is coloured by `fill:` and `stroke:`, so there is nowhere for a
    // paint colour to go. `albedo:` was accepted and then silently discarded,
    // which reads exactly like working; refusing it is the only honest answer,
    // because which of the two an author meant is not something to guess at.
    if p.has("albedo") {
        return Err(Diag::new(
            p.span_of("albedo").unwrap_or(p.span),
            "a `path` takes its colour from `fill:` and `stroke:`, not `albedo:`",
        )
        .note("`fill:#3f3f3f` paints the interior, `stroke:(1.5px, #3f3f3f)` the outline"));
    }
    let mut node = Node::new(style_of(p, Layout::Stack)?);
    node.paint = Paint::Path { cmds, fill, stroke };
    // Only the strength survives: `emission:` on a path says *that* it glows,
    // and `fill:`/`stroke:` say in what colour. The hue written here is not
    // read, which `an_emission_hue_on_a_path_is_not_the_colour_it_glows`
    // pins so the next reader finds it stated rather than measured.
    let emissive = p.opt_emission("emission")?.map(|e| e.strength).unwrap_or(0.0);
    node.surface = surface_of(p, emissive)?;
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id("id")? {
        node.id = Some(id);
    }
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(b.leaf(node))
}

/// `M`, `L`, `Q`, `C` and `Z`, in a normalized 0-to-1 viewbox.
fn parse_path(d: &str, span: Span) -> Result<Arc<[PathCmd]>, Diag> {
    let mut nums: Vec<f32> = Vec::new();
    let mut out: Vec<PathCmd> = Vec::new();
    let mut op: Option<char> = None;

    let flush = |op: Option<char>, nums: &mut Vec<f32>, out: &mut Vec<PathCmd>| -> Result<(), Diag> {
        let Some(op) = op else {
            if nums.is_empty() {
                return Ok(());
            }
            return Err(Diag::new(span, "a path starts with a command letter"));
        };
        let want = match op {
            'M' | 'L' => 2,
            'Q' => 4,
            'C' => 6,
            'Z' => 0,
            _ => unreachable!("checked at the call site"),
        };
        if nums.len() != want {
            return Err(Diag::new(
                span,
                format!("`{op}` takes {want} numbers, given {}", nums.len()),
            ));
        }
        out.push(match op {
            'M' => PathCmd::MoveTo(nums[0], nums[1]),
            'L' => PathCmd::LineTo(nums[0], nums[1]),
            'Q' => PathCmd::QuadTo(nums[0], nums[1], nums[2], nums[3]),
            'C' => PathCmd::CubicTo(nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]),
            _ => PathCmd::Close,
        });
        nums.clear();
        Ok(())
    };

    for tok in d.split([' ', ',', '\n', '\t']).filter(|s| !s.is_empty()) {
        let first = tok.chars().next().expect("non-empty");
        if first.is_ascii_alphabetic() {
            flush(op, &mut nums, &mut out)?;
            let up = first.to_ascii_uppercase();
            if !"MLQCZ".contains(up) {
                return Err(Diag::new(span, format!("`{first}` is not a path command"))
                    .note("supported commands are M, L, Q, C and Z"));
            }
            op = Some(up);
            // `M 0,1` and `M0,1` are both written in the wild.
            let rest = &tok[first.len_utf8()..];
            if !rest.is_empty() {
                nums.push(rest.parse().map_err(|_| {
                    Diag::new(span, format!("`{rest}` is not a number"))
                })?);
            }
            continue;
        }
        nums.push(
            tok.parse().map_err(|_| Diag::new(span, format!("`{tok}` is not a number")))?,
        );
    }
    flush(op, &mut nums, &mut out)?;
    if out.is_empty() {
        return Err(Diag::new(span, "`d` describes no path"));
    }
    Ok(Arc::from(out))
}

fn columns(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["data"];
    let span = p.span_of("data").unwrap_or(p.span);
    let data = p
        .opt_list("data")?
        .ok_or_else(|| Diag::new(p.span, "`columns` needs `data`"))?;

    let mut values = Vec::with_capacity(data.len());
    for v in &data {
        // A flat list is a baseline series; a list of `{lo hi}` is an envelope.
        //
        // A column is drawn from `lo` to `hi` and a sample either side of the
        // baseline puts them either way round, so they are ordered here. Left
        // unordered, every positive sample asked for a negative height and
        // collapsed to `MIN_COLUMN_SPAN`: half of a waveform was a hairline.
        match v {
            Value::Num(n, _) => {
                let far = 0.5 - n / 2.0;
                values.push(Column::new(0.5f32.min(far), 0.5f32.max(far)))
            }
            Value::Record(_) => {
                let lo = v.field("lo").and_then(|x| x.as_num());
                let hi = v.field("hi").and_then(|x| x.as_num());
                match (lo, hi) {
                    (Some(lo), Some(hi)) => values.push(Column::new(lo, hi)),
                    _ => return Err(Diag::new(span, "an envelope column is `{ lo: .. hi: .. }`")),
                }
            }
            other => {
                return Err(Diag::new(
                    span,
                    format!("`data` is numbers or `{{ lo hi }}` records, found {}", other.kind()),
                ));
            }
        }
    }

    let colour = paint_colour(p)?;
    let (brush, emissive) = colour.unwrap_or((Brush::Solid(theme::TEXT_LABEL.color()), 0.0));
    let mut node = Node::columns(style_of(p, Layout::Stack)?, values, brush);
    node.surface = surface_of(p, emissive)?;
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id("id")? {
        node.id = Some(id);
    }
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(b.leaf(node))
}

// ---------------------------------------------------------------------------
// The widget registry
// ---------------------------------------------------------------------------

fn panel(b: &mut Builder, p: &Props, _bound: &Bound, kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["inset"];
    let style = style_of(p, Layout::Stack)?;
    let inset = p.bool_or("inset", false)?;
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    let mut err = None;
    let id = fairlightui_widgets::panel_with(b, style, inset, |b| {
        if let Err(e) = kids(b) {
            err = Some(e);
        }
    });
    match err {
        Some(e) => Err(e),
        None => Ok(id),
    }
}

/// Every control needs an id, because a gesture holds onto one across frames.
fn control_id(p: &Props) -> Result<fairlightui_core::node::Id, Diag> {
    p.opt_id("id")?.ok_or_else(|| {
        Diag::new(p.span, format!("`{}` needs an `id`", p.element))
            .note("the id is what a gesture holds onto while the display list is rebuilt")
    })
}

fn knob(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["accent", "value", "range"];
    let (min_db, max_db) = p.opt_range("range")?.unwrap_or((0.0, 1.0));
    let accent = p.opt_emission("accent")?.unwrap_or(theme::ACCENT_INPUT);
    let value = p.opt_f32("value")?.unwrap_or(bound.value);
    let spec = Knob {
        id: control_id(p)?,
        label: p.str_or_default("label")?,
        accent,
        value,
        size: p.f32_or("size", 100.0)?,
        min_db,
        max_db,
    };
    if let Some(d) = p.unused(&[COMMON, OWN, &["size"]].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::knob(b, spec))
}

fn slider(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["unit", "value", "range", "scale"];
    let (min, max) = p.opt_range("range")?.unwrap_or((0.0, 1.0));
    let spec = ConfigSlider {
        id: control_id(p)?,
        label: p.str_or_default("label")?,
        unit: p.str_or_default("unit")?,
        value: p.opt_f32("value")?.unwrap_or(bound.value),
        min,
        max,
        scale: p.f32_or("scale", 1.0)?,
    };
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::config_slider(b, spec))
}

fn response_slider(
    b: &mut Builder,
    p: &Props,
    bound: &Bound,
    _kids: Kids<'_>,
) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["value", "scale"];
    let spec = ResponseSlider {
        id: control_id(p)?,
        value: p.opt_f32("value")?.unwrap_or(bound.value),
        scale: p.f32_or("scale", 1.0)?,
    };
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::response_slider(b, spec))
}

fn meter(b: &mut Builder, p: &Props, _bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["accent", "level", "top_down", "width"];
    let accent = p.opt_emission("accent")?.unwrap_or(theme::ACCENT_INPUT);
    let level = p.f32_or("level", 0.0)?;
    let top_down = p.bool_or("top_down", false)?;
    let width = p.f32_or("width", 24.0)?;
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::meter_bar(b, accent, level, top_down, width))
}

fn stereo_meter(b: &mut Builder, p: &Props, _bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["accent", "left", "right", "top_down", "marks", "scale"];
    let span = p.span_of("marks").unwrap_or(p.span);
    let marks = match p.opt_list("marks")? {
        None => Vec::new(),
        Some(xs) => {
            let mut out = Vec::with_capacity(xs.len());
            for x in &xs {
                let text = x.field("text").ok_or_else(|| {
                    Diag::new(span, "a mark is `{ text: \"..\" at: 0.5 }`")
                })?;
                let at = x
                    .field("at")
                    .and_then(|v| v.as_num())
                    .ok_or_else(|| Diag::new(span, "a mark is `{ text: \"..\" at: 0.5 }`"))?;
                out.push((Str::from(text.display()), at));
            }
            out
        }
    };
    let spec = StereoMeter {
        label: p.str_or_default("label")?,
        accent: p.opt_emission("accent")?.unwrap_or(theme::ACCENT_INPUT),
        left: p.f32_or("left", 0.0)?,
        right: p.f32_or("right", 0.0)?,
        top_down: p.bool_or("top_down", false)?,
        marks,
        scale: p.f32_or("scale", 1.0)?,
    };
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::stereo_meter(b, spec))
}

fn button(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    // `value` here is what an activation *writes*, not what the control shows:
    // "activate" carries no value of its own. That is what makes a tab row
    // three buttons bound to one slot, each writing its own index.
    const OWN: &[&str] = &["text", "value", "scale", "active"];
    // The payload was resolved from the AST by the document, since what it
    // writes is a slot's business rather than the widget's. Claiming it keeps
    // it from reading as a property the button does not have.
    p.claim("value");
    let text = p.arg_str().or(p.opt_str("text")?).unwrap_or_default();
    let active = match p.raw("active") {
        Some(Value::Bool(v)) => *v,
        Some(_) => return Err(Diag::new(p.span_of("active").unwrap_or(p.span), "`active` is true or false")),
        None => bound.active,
    };
    let id = control_id(p)?;
    let scale = p.f32_or("scale", 1.0)?;
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::toolbar_button(b, id, text, active, scale))
}

fn heading(b: &mut Builder, p: &Props, _bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = &["size", "tracking", "text"];
    let text = p
        .arg_str()
        .or(p.opt_str("text")?)
        .ok_or_else(|| Diag::new(p.span, "`heading` needs something to say"))?;
    let colour = p.opt_albedo("albedo")?.unwrap_or(theme::TEXT_LABEL);
    let size = p.f32_or("size", 9.0)?;
    let tracking = p.f32_or("tracking", 1.0)?;
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    fairlightui_widgets::heading(b, text, size, colour, tracking);
    Ok(NodeId(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_parses_the_five_supported_commands() {
        let p = parse_path("M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1 Z", Span::default()).unwrap();
        assert_eq!(p.len(), 4);
        assert!(matches!(p[0], PathCmd::MoveTo(0.0, 1.0)));
        assert!(matches!(p[1], PathCmd::CubicTo(..)));
        assert!(matches!(p[2], PathCmd::LineTo(1.0, 0.1)));
        assert!(matches!(p[3], PathCmd::Close));
    }

    #[test]
    fn a_command_with_the_wrong_arity_says_so() {
        let e = parse_path("M 0,1 L 1", Span::default()).unwrap_err();
        assert!(e.message.contains("`L` takes 2 numbers, given 1"), "{}", e.message);
    }

    #[test]
    fn an_unsupported_command_lists_the_supported_ones() {
        let e = parse_path("M 0,0 A 1 1 0 0 1 1 1", Span::default()).unwrap_err();
        assert!(e.notes.iter().any(|n| n.contains("M, L, Q, C and Z")), "{:?}", e.notes);
    }

    #[test]
    fn the_registry_covers_the_documented_vocabulary() {
        for name in ELEMENTS {
            assert!(lookup(name).is_some(), "{name} is documented but not registered");
        }
        assert!(lookup("scene").is_some());
        assert!(lookup("knobb").is_none());
    }
}
