//! The element vocabulary: properties onto `Style`, `Paint`, `Relief` and
//! `Semantics`, and the widget registry on top of them.
//!
//! The property names map one-to-one onto the toolkit's own fields, which is
//! what keeps the language from inventing a second model of anything.

use std::sync::Arc;

use fairlightui_core::finish::Finish;
use fairlightui_core::geom::Corners;
use fairlightui_core::build::Builder;
use fairlightui_core::node::{
    Anchor, Border, Column, Dim, Layout, LineCap, Node, NodeId, Paint, PathCmd, Position, Stroke,
    Style,
};
use fairlightui_core::semantics::{Actions, Role, Semantics};
use fairlightui_core::relief::{Relief};
use fairlightui_core::text::{Font, Str, TextSpec};
use fairlightui_widgets::theme;
use fairlightui_widgets::{ConfigSlider, Knob, ResponseSlider, StereoMeter};

use crate::diag::{Diag, Span};
use crate::props::Props;
use crate::unit::Unit;
use crate::value::Value;

/// What a `bind` resolved to, plus the values that follow from it.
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
    "place_y", "clip", "visible", "finish", "radius", "border",
    "elevation", "profile", "dim", "role", "label", "travel", "wheel", "id", "bind",
];

// The properties each element has that the common ones do not cover. Module
// level rather than inside the constructor that reads them, so that
// [`accepted`] can hand the vocabulary to something other than an error
// message -- `schema.rs` asserts against it.
const OWN_TEXT: &[&str] = &["size", "weight", "tracking", "align", "valign", "content"];
const OWN_PATH: &[&str] = &["d", "stroke", "fill", "cap"];
const OWN_COLUMNS: &[&str] = &["data"];
const OWN_PANEL: &[&str] = &["inset"];
const OWN_KNOB: &[&str] = &["accent", "value", "range", "size"];
const OWN_SLIDER: &[&str] = &["unit", "value", "range", "scale"];
const OWN_RESPONSE_SLIDER: &[&str] = &["value", "scale"];
const OWN_METER: &[&str] = &["accent", "level", "top_down", "width"];
const OWN_STEREO_METER: &[&str] = &["accent", "left", "right", "top_down", "marks", "scale"];
const OWN_BUTTON: &[&str] = &["label", "value", "scale", "active"];
const OWN_HEADING: &[&str] = &["size", "tracking", "content"];

/// Every property name this element advertises, deduplicated.
///
/// What `unused` measures a document against, which is not quite what the
/// element *reads*: a property behind a condition is advertised and then
/// reported as unknown when the condition is false. See
/// `botdocs/proposal-static-check.md` §1.3.
pub fn accepted(element: &str) -> Option<Vec<&'static str>> {
    let own: &[&str] = match element {
        "row" | "column" | "stack" => &[],
        "text" => OWN_TEXT,
        "path" => OWN_PATH,
        "columns" => OWN_COLUMNS,
        "panel" => OWN_PANEL,
        "knob" => OWN_KNOB,
        "slider" => OWN_SLIDER,
        "response_slider" => OWN_RESPONSE_SLIDER,
        "meter" => OWN_METER,
        "stereo_meter" => OWN_STEREO_METER,
        "button" => OWN_BUTTON,
        "heading" => OWN_HEADING,
        _ => return None,
    };
    let mut out: Vec<&'static str> = COMMON.iter().chain(own).copied().collect();
    out.sort_unstable();
    out.dedup();
    Some(out)
}

pub fn style_of(p: &Props, layout: Layout) -> Result<Style, Diag> {
    style_inner(p, layout, true)
}

/// The same, for an element where `size` means the font rather than the box.
///
/// `text "RESPONSE" size:9px` is nine-point type, not a nine-pixel box. The
/// property is genuinely overloaded -- §3.3 lists `size` under Layout and then
/// uses it for type in every example -- and this is where the two readings are
/// separated. A `text` that wants a box says `w` and `h`.
///
/// `align` is overloaded the same way and settled the same way. On a container
/// it is how the children sit across the axis; on a `text` it is how the
/// glyphs sit in the box, and a leaf with no children has no other reading.
/// Left as a layout property it made `align = right` an error naming the four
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
    s.gap = p.len_or("gap", 0.0)?;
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

/// Where the element's box sits and how it is shaped.
///
/// The other half of what `Surface` used to be -- material and emission --
/// describes surfaces rather than boxes, and each surface settles its own.
pub fn relief_of(p: &Props) -> Result<Relief, Diag> {
    let mut s = Relief::FLAT;
    s.elevation = p.len_or("elevation", 0.0)?;
    if let Some(pr) = p.opt_profile("profile")? {
        s.profile = pr;
    }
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
    // Interactivity follows from bindability: a control with no `bind`
    // declares no SET_VALUE, so the router will not grab it.
    if b.slot.is_some() {
        sem.actions = if b.payload.is_some() { Actions::ACTIVATE } else { Actions::ADJUSTABLE };
        sem = sem.value(b.value, crate::value::format_num(b.value));
    }
    Ok(sem)
}

fn corners(p: &Props) -> Result<Corners, Diag> {
    Ok(match p.opt_len("radius")? {
        Some(r) => Corners::uniform(r),
        None => Corners::ZERO,
    })
}

/// A `(width, finish)` tuple, which is how a border and a stroke are both
/// written.
///
/// The width is not part of the surface, which is why this is a pair and not
/// one value: everything else about the band -- what it reflects, what it is
/// made of, what light it makes -- is the finish, exactly as it is for the
/// face the band rims.
fn outline_of(p: &Props, v: &Value, span: Span, name: &str) -> Result<(f32, Finish), Diag> {
    let bad = || {
        Diag::new(span, format!("`{name}` is a width and a finish, as `(1px, theme.bg_panel)`"))
            .note("written out, a finish is `{ albedo = #4a4a4a, emission = #4fc3f7, material = lens }`")
    };
    let Value::List(xs) = v else { return Err(bad()) };
    if xs.len() != 2 {
        return Err(bad());
    }
    let width = match &xs[0] {
        Value::Num(v, Unit::Px) => *v,
        Value::Num(..) => {
            return Err(Diag::new(span, format!("`{name}`'s width is a length"))
                .note(format!("write the unit: `{name} = (1px, theme.bg_panel)`")));
        }
        _ => return Err(bad()),
    };
    Ok((width, p.finish_value(&xs[1], span, name)?))
}

fn border_of(p: &Props) -> Result<Option<Border>, Diag> {
    let Some(v) = p.raw("border") else { return Ok(None) };
    let span = p.span_of("border").unwrap_or(p.span);
    let (width, finish) = outline_of(p, v, span, "border")?;
    Ok(Some(Border { width, finish }))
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
    let mut node = Node::new(style);
    // A `finish` is what makes a layout box a painted one, and a `border`
    // does too: a band with nothing inside it is a frame, which is a thing
    // people draw.
    let finish = p.opt_finish("finish")?;
    let border = border_of(p)?;
    if finish.is_some() || border.is_some() {
        node.paint = Paint::Fill {
            finish: finish.unwrap_or(Finish::NONE),
            radius: corners(p)?,
            border,
        };
    }
    node.relief = relief_of(p)?;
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
        size: p.len_or("size", default_size)?,
        weight: p.f32_or("weight", 400.0)? as u16,
        letter_spacing: p.len_or("tracking", 0.0)?,
    })
}

fn text(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = OWN_TEXT;
    let content = p
        .opt_str("content")?
        .ok_or_else(|| Diag::new(p.span, "`text` needs something to say"))?;

    let finish = p
        .opt_finish("finish")?
        .unwrap_or_else(|| theme::reflective(theme::TEXT_LABEL, theme::material::PAINT));

    let spec = TextSpec {
        text: content,
        font: font_of(p, 12.0)?,
        align: p.opt_text_align("align")?.unwrap_or_default(),
        valign: p.opt_valign("valign")?.unwrap_or_default(),
        ..Default::default()
    };
    let mut node = Node::text(style_of_typeset(p, Layout::Stack)?, spec, finish);
    node.relief = relief_of(p)?;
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
    const OWN: &[&str] = OWN_PATH;
    let span = p.span_of("d").unwrap_or(p.span);
    let d = p
        .opt_str("d")?
        .ok_or_else(|| Diag::new(p.span, "`path` needs a `d`"))?;
    let cmds = parse_path(d.as_str(), span)?;

    // Two surfaces, two finishes, written the same way as any other.
    let fill = p.opt_finish("fill")?;
    let stroke = match p.raw("stroke") {
        None => None,
        Some(v) => {
            let sspan = p.span_of("stroke").unwrap_or(p.span);
            let (width, finish) = outline_of(p, v, sspan, "stroke")?;
            let mut s = Stroke { finish, width, cap: LineCap::default() };
            if let Some(c) = p.opt_cap("cap")? {
                s = s.cap(c);
            }
            Some(s)
        }
    };

    if fill.is_none() && stroke.is_none() {
        return Err(Diag::new(p.span, "a `path` needs a `fill`, a `stroke`, or both"));
    }

    // A path's two surfaces are its `fill` and its `stroke`, so a `finish`
    // would have nowhere to go. It was accepted and silently discarded once,
    // which reads exactly like working.
    if p.has("finish") {
        return Err(Diag::new(
            p.span_of("finish").unwrap_or(p.span),
            "a `path` is painted by `fill` and `stroke`, not `finish`",
        )
        .note("each is a surface of its own: the interior, and the line around it"));
    }
    let mut node = Node::new(style_of(p, Layout::Stack)?);
    node.paint = Paint::Path { cmds, fill, stroke };
    node.relief = relief_of(p)?;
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
    const OWN: &[&str] = OWN_COLUMNS;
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

    let finish = p
        .opt_finish("finish")?
        .unwrap_or_else(|| theme::reflective(theme::TEXT_LABEL, theme::material::PAINT));
    let mut node = Node::columns(style_of(p, Layout::Stack)?, values, finish);
    node.relief = relief_of(p)?;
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
    const OWN: &[&str] = OWN_PANEL;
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
    const OWN: &[&str] = OWN_KNOB;
    let (min_db, max_db) = p.opt_range("range")?.unwrap_or((0.0, 1.0));
    let accent = p.opt_finish("accent")?.unwrap_or_else(|| theme::indicator(theme::ACCENT_INPUT));
    let value = p.opt_f32("value")?.unwrap_or(bound.value);
    let spec = Knob {
        id: control_id(p)?,
        label: p.str_or_default("label")?,
        accent,
        value,
        size: p.len_or("size", 100.0)?,
        min_db,
        max_db,
    };
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::knob(b, spec))
}

fn slider(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = OWN_SLIDER;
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
    const OWN: &[&str] = OWN_RESPONSE_SLIDER;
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
    const OWN: &[&str] = OWN_METER;
    let accent = p.opt_finish("accent")?.unwrap_or_else(|| theme::indicator(theme::ACCENT_INPUT));
    let level = p.f32_or("level", 0.0)?;
    let top_down = p.bool_or("top_down", false)?;
    let width = p.len_or("width", 24.0)?;
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    Ok(fairlightui_widgets::meter_bar(b, accent, level, top_down, width))
}

fn stereo_meter(b: &mut Builder, p: &Props, _bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    const OWN: &[&str] = OWN_STEREO_METER;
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
        accent: p
            .opt_finish("accent")?
            .unwrap_or_else(|| theme::indicator(theme::ACCENT_INPUT)),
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
    // `label`, as on every other control. It was `text` here and `label` on
    // the knob and the sliders, which is two names for a label.
    const OWN: &[&str] = OWN_BUTTON;
    // The payload was resolved from the AST by the document, since what it
    // writes is a slot's business rather than the widget's. Claiming it keeps
    // it from reading as a property the button does not have.
    p.claim("value");
    let text = p.opt_str("label")?.unwrap_or_default();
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
    const OWN: &[&str] = OWN_HEADING;
    let text = p
        .opt_str("content")?
        .ok_or_else(|| Diag::new(p.span, "`heading` needs something to say"))?;
    let finish = p
        .opt_finish("finish")?
        .unwrap_or_else(|| theme::reflective(theme::TEXT_LABEL, theme::material::PAINT));
    let size = p.len_or("size", 9.0)?;
    let tracking = p.len_or("tracking", 1.0)?;
    if let Some(d) = p.unused(&[COMMON, OWN].concat()) {
        return Err(d);
    }
    fairlightui_widgets::heading(b, text, size, finish, tracking);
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
