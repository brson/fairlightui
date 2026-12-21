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
    Anchor, Border, Column, Dim, Layout, LineCap, Node, NodeId, Paint, PathCmd, Position, ScrollAxis,
    Stroke, Style,
};
use fairlightui_core::semantics::{Actions, Role, Semantics, TextField};
use fairlightui_core::color::{Brush, Color};
use fairlightui_core::relief::{Profile, Relief};
use fairlightui_core::text::{Font, Overflow, Str, TextAlign, TextSpec, TextValign};

use crate::diag::{Diag, Span};
use crate::props::Props;
use crate::schema::Prop;
use crate::unit::Unit;
use crate::value::Value;

/// What a `bind` resolved to, plus the values that follow from it.
#[derive(Clone, Debug, Default)]
pub struct Bound {
    /// The model slot this control reads and writes.
    pub slot: Option<String>,
    /// The element of the slot it is bound to, when the slot is a list.
    pub index: Option<usize>,
    /// The control's position in its range, 0 to 1, when its slot holds a
    /// number. Always, for a control that is adjusted rather than activated.
    pub value: Option<f32>,
    /// What an activation writes, for a button.
    pub payload: Option<Value>,
    /// What a right click writes, for a button that has a second meaning.
    pub alt_payload: Option<Value>,
    /// What a press says to the controller, for a button that writes
    /// nothing: `says`.
    pub says: Option<Value>,
    /// Whether a press flips the slot, for a `checkbox`.
    pub toggles: bool,
    /// Whether the bound slot already equals the payload, which is what makes
    /// one button in a tab row look pressed.
    pub active: bool,
    /// Whether the pointer is holding the control down.
    pub pressed: bool,
    /// Whether it is turned off, by its own `enabled` or by what it is in.
    pub disabled: bool,
    /// What the slot holds, when that is text: what a `field` shows.
    pub text: Option<Str>,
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
        "row" | "column" | "stack" => structural,
        "text" => text,
        "field" => field,
        "path" => path,
        "columns" => columns,
        "icon" => icon,
        _ => return None,
    })
}

pub const ELEMENTS: &[&str] = &[
    "row",
    "column",
    "stack",
    "text",
    "field",
    "path",
    "columns",
    "icon",
];

// ---------------------------------------------------------------------------
// Style, paint, surface, semantics
// ---------------------------------------------------------------------------

/// What is drawn where an element could not be built.
///
/// Element-scope damage, and the reason it is a node rather than a hole: a
/// `text` whose `content` is half-typed still has a `w`, a `pin` and a place
/// in a `column`, and those read perfectly well. Building the placeholder from
/// the properties that *did* read puts it exactly where the element would have
/// been, so its siblings do not shuffle on every keystroke and the picture does
/// not jump when the content arrives.
///
/// `None` is for the two failures that happen before there is a bag to read:
/// an element nobody knows, and a property whose expression will not evaluate.
///
/// Marked, and visibly. A missing property leaves a box that is still a box,
/// and marking every one of those would paint a document under edit end to end
/// -- but an element that could not be built is *not there*, and nothing else
/// on screen says so. It is drawn as what it is: a recess, in a red dark enough
/// to be a surface that could exist. The reporter obeys the language it
/// reports on.
pub fn placeholder(p: Option<&Props>) -> Node {
    let spec = p.map(|p| p.spec());
    let mut style = match (p, spec) {
        // A widget lays itself out and declares none of the box vocabulary,
        // so there is nothing of its own to inherit -- and reading `w` off it
        // would be reading a property its schema says it does not have.
        (Some(p), Some(spec)) if spec.prop(Prop::W).is_some() => {
            // `size` and `align` mean one thing on a box and another on a leaf
            // whose whole job is a string, and the schema is where that is
            // written down -- so ask it, rather than reading a `text`'s
            // `align` as though it placed children.
            let boxy = matches!(
                spec.prop(Prop::Size),
                Some(size) if size.want == crate::schema::Want::Pair
            );
            let style = match boxy {
                true => style_of(p, Layout::Stack),
                false => style_of_typeset(p, Layout::Stack),
            };
            style.unwrap_or_else(|_| Style::new(Layout::Stack))
        }
        _ => Style::new(Layout::Stack),
    };
    // Always findable. An element with no box of its own -- a widget, or one
    // whose properties never evaluated -- would otherwise shrink to nothing
    // and mark the damage with an invisible hole.
    if style.min_width == Dim::Auto {
        style.min_width = Dim::Px(8.0);
    }
    if style.min_height == Dim::Auto {
        style.min_height = Dim::Px(8.0);
    }
    let mut node = Node::fill(style, Finish::new(Brush::Solid(Color::hex(0x3a2020))));
    node.relief = Relief { elevation: -1.0, profile: Profile::Groove(1.0), dim: 1.0 };
    // No id and no role: a hole is not a control, and a gesture that landed on
    // one would be routed to something the author did not write.
    node
}

pub fn style_of(p: &Props, layout: Layout) -> Result<Style, Diag> {
    style_inner(p, layout, true)
}

/// The same, for an element where `size` means the font rather than the box.
///
/// `text "RESPONSE" size:9px` is nine-point type, not a nine-pixel box. The
/// property is genuinely overloaded -- a box's size on every other element,
/// the type's on a `text` -- and this is where the two readings are separated. A `text` that wants a box says `w` and `h`.
///
/// `align` is overloaded the same way and settled the same way. On a container
/// it is how the children sit across the axis; on a `text` it is how the
/// glyphs sit in the box, and a leaf with no children has no other reading.
/// Left as a layout property it made `align = right` an error naming the four
/// settings a *row* has, on an element that cannot be a row.
pub fn style_of_typeset(p: &Props, layout: Layout) -> Result<Style, Diag> {
    style_inner(p, layout, false)
}

/// The scene's root, which fills the viewport and has no siblings to be
/// placed among, so it reads how it lays out its children and nothing else.
pub fn scene_style(p: &Props) -> Style {
    let mut s = Style::new(Layout::Stack);
    arrangement(p, &mut s, true);
    s.fill()
}

fn style_inner(p: &Props, layout: Layout, boxy: bool) -> Result<Style, Diag> {
    let mut s = Style::new(layout);
    placement(p, &mut s, boxy);
    arrangement(p, &mut s, boxy);
    Ok(s)
}

/// How a box lays out its own children.
fn arrangement(p: &Props, s: &mut Style, boxy: bool) {
    if let Some(pad) = p.opt_edges(Prop::Padding) {
        s.padding = pad;
    }
    s.gap = p.length(Prop::Gap);
    if boxy {
        s.align = p.align(Prop::Align);
    }
    s.justify = p.justify(Prop::Justify);
    s.wrap = p.flag(Prop::Wrap);
    s.clip = p.flag(Prop::Clip);
}

/// Place a component instance's root as its caller says: each of the
/// [`PLACEMENT`](crate::schema::PLACEMENT) properties the caller wrote
/// replaces what the root said for that field, and the rest stay the root's.
/// `dim` multiplies, as it does down the tree.
pub fn place(p: &Props, node: &mut Node) {
    placement(p, &mut node.style, true);
    if p.has(Prop::Dim) {
        node.relief.dim *= p.ratio(Prop::Dim);
    }
}

/// The placement fields of `s` that `p` writes, and only those.
///
/// For an element this runs over a fresh `Style`, whose defaults are the
/// schema's, so writing nothing leaves what not writing means.
fn placement(p: &Props, s: &mut Style, boxy: bool) {
    if boxy
        && let Some((w, h)) = p.opt_pair(Prop::Size)
    {
        s.width = w;
        s.height = h;
    }
    if let Some(w) = p.opt_dim(Prop::W) {
        s.width = w;
    }
    if let Some(h) = p.opt_dim(Prop::H) {
        s.height = h;
    }
    if let Some(d) = p.opt_dim(Prop::MinW) {
        s.min_width = d;
    }
    if let Some(d) = p.opt_dim(Prop::MinH) {
        s.min_height = d;
    }
    if let Some(d) = p.opt_dim(Prop::MaxW) {
        s.max_width = d;
    }
    if let Some(d) = p.opt_dim(Prop::MaxH) {
        s.max_height = d;
    }

    // Positioning. Each of `pin`, `pin_x` and `at` replaces the last, so `at`
    // wins if several are given, which no document should do; the property
    // bag reports none of them as unused either way.
    if let Some(e) = p.opt_edges(Prop::Pin) {
        s.position = Position::Absolute {
            left: Some(Dim::Px(e.left)),
            top: Some(Dim::Px(e.top)),
            right: Some(Dim::Px(e.right)),
            bottom: Some(Dim::Px(e.bottom)),
        };
    }
    if let Some((l, r)) = p.opt_pair(Prop::PinX) {
        s.position = Position::Absolute { left: Some(l), top: None, right: Some(r), bottom: None };
    }
    if let Some((x, y)) = p.opt_pair(Prop::At) {
        s.position = Position::Absolute { left: Some(x), top: Some(y), right: None, bottom: None };
    }

    if let Some(m) = p.opt_edges(Prop::Margin) {
        s.margin = m;
    }
    if p.has(Prop::Grow) {
        s.grow = p.ratio(Prop::Grow);
    }
    if p.has(Prop::Shrink) {
        s.shrink = p.ratio(Prop::Shrink);
    }
    if let Some(d) = p.opt_dim(Prop::Basis) {
        s.basis = d;
    }
    if let Some(a) = p.opt_align(Prop::AlignSelf) {
        s.align_self = Some(a);
    }
    if let Some(r) = p.opt_f32(Prop::Aspect) {
        s.aspect = Some(r);
    }
    if p.flag(Prop::Square) {
        s.aspect = Some(1.0);
    }
    if let Some(f) = p.opt_f32(Prop::PlaceX) {
        s.place.x = Some(Anchor::at(f).clamped());
    }
    if let Some(f) = p.opt_f32(Prop::PlaceY) {
        s.place.y = Some(Anchor::at(f).clamped());
    }
    if p.has(Prop::Visible) {
        s.visible = p.flag(Prop::Visible);
    }
}

/// Where the element's box sits and how it is shaped.
///
/// The other half of what `Surface` used to be -- material and emission --
/// describes surfaces rather than boxes, and each surface settles its own.
pub fn relief_of(p: &Props) -> Result<Relief, Diag> {
    let mut s = Relief::FLAT;
    s.elevation = p.length(Prop::Elevation);
    if let Some(pr) = p.opt_profile(Prop::Profile) {
        s.profile = pr;
    }
    s.dim = p.ratio(Prop::Dim);
    Ok(s)
}

/// What a control is, as its `role` says: pressed, as a button is, toggled,
/// as a checkbox is, or dragged, as a knob is.
///
/// A box is a control by `bind` or `says`, and its role decides which kind:
/// what it writes when acted on, and so what else it may be written with.
/// How a drag feels is not the role's to say, but `travel`'s and `wheel`'s:
/// a `knob` may be dragged sideways.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Writes its `value` to its slot, or its `alt_value` on a right click,
    /// or says its event and writes nothing.
    Pressed,
    /// Flips the true-or-false slot it is bound to.
    Toggled,
    /// Writes a number from 0 to 1, from where it was dragged to.
    Dragged,
}

impl Kind {
    /// What `role` says a control is; `None` for a role that is no control.
    pub fn of(role: Role) -> Option<Kind> {
        match role {
            Role::Button | Role::ListItem => Some(Kind::Pressed),
            Role::Checkbox => Some(Kind::Toggled),
            Role::Knob | Role::Slider => Some(Kind::Dragged),
            Role::None
            | Role::Group
            | Role::Label
            | Role::Meter
            | Role::TextField
            | Role::ScrollArea
            | Role::List => None,
        }
    }

    /// The word for it: `pressed`, `toggled` or `dragged`.
    pub fn said(self) -> &'static str {
        match self {
            Kind::Pressed => "pressed",
            Kind::Toggled => "toggled",
            Kind::Dragged => "dragged",
        }
    }
}

/// What a box written as a control has beside its `role`.
#[derive(Clone, Copy, Debug)]
pub struct Writes {
    /// A `value` or an `alt_value`.
    pub value: bool,
    /// An event in `says`.
    pub says: bool,
}

/// Which of a control's properties a complaint about its kind is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At {
    Element,
    Role,
    Value,
    Says,
}

/// The kind of control a box is, from the `role` named `name`: `None` for
/// none written. Or what is wrong: what the role and what else the box has
/// disagree on, what to write instead, and which property to point at.
pub fn kind_for(element: &str, name: Option<&str>, w: Writes) -> Result<Kind, (String, String, At)> {
    let roles = match (w.says, w.value) {
        (true, _) => "`role = button` or `list_item`, which says its event when pressed",
        (false, true) => "`role = button` or `list_item`, which writes its `value` when pressed",
        (false, false) => "`role = checkbox` to flip a true-or-false slot, or `slider` or `knob` to be dragged",
    };
    let Some(name) = name else {
        return Err((format!("`{element}` is a control, and its `role` says which kind"), roles.to_string(), At::Element));
    };
    let Some(kind) = crate::props::role_named(name).and_then(Kind::of) else {
        return Err((format!("a `{name}` is no control, and this `{element}` is one"), roles.to_string(), At::Role));
    };
    let wrong = |said: String, help: &str, at| Err((said, help.to_string(), at));
    match kind {
        Kind::Pressed if !w.value && !w.says => wrong(
            format!("a `{name}` is pressed, and writes a `value` or says an event, and this `{element}` does neither"),
            "`value = ...` to write it to the slot, or `says = undo()` to say an event its file declares",
            At::Role,
        ),
        Kind::Toggled | Kind::Dragged if w.says => wrong(
            format!("a `{name}` is {}, and says no event", kind.said()),
            "`role = button` to say it when pressed",
            At::Says,
        ),
        Kind::Toggled if w.value => wrong(
            format!("a `{name}` flips its slot, and writes no `value` of its own"),
            "leave the `value` out, or `role = button` to write it",
            At::Value,
        ),
        Kind::Dragged if w.value => wrong(
            format!("a `{name}` is dragged, and writes no `value`"),
            "leave the `value` out, or `role = button` to write it when pressed",
            At::Value,
        ),
        kind => Ok(kind),
    }
}

pub fn semantics_of(p: &Props, b: &Bound) -> Result<Semantics, Diag> {
    let mut sem = Semantics::new(p.role(Prop::Role));
    if let Some(l) = p.opt_str(Prop::Label) {
        sem.label = Some(l);
    }
    let mut control = p.control()?;
    // A stepped control's wheel moves it a step: a notch smaller than half a
    // step would be rounded back to where it was, and the wheel would do
    // nothing at all.
    if let Some(n) = steps_of(p)? {
        control.wheel = 1.0 / (n - 1) as f32;
    }
    sem.control = control;
    sem.cursor = p.cursor(Prop::Cursor);
    // Interactivity follows from bindability: a control with no `bind`
    // declares no SET_VALUE, so the router will not grab it. One with a
    // `bind` and no `id` would declare it and could still not be held.
    let control = b.slot.is_some() || b.says.is_some();
    if control && !p.has(Prop::Id) {
        return Err(match b.slot {
            Some(_) => Diag::new(p.span, format!("`{}` is bound, and needs an `id`", p.element))
                .note("the id is what a gesture holds onto while the display list is rebuilt"),
            None => Diag::new(p.span, format!("`{}` says an event, and needs an `id`", p.element))
                .note("the id is what a press is routed to while the display list is rebuilt"),
        });
    }
    if control {
        let activated = b.payload.is_some() || b.alt_payload.is_some() || b.says.is_some() || b.toggles;
        sem.actions = if activated { Actions::ACTIVATE } else { Actions::ADJUSTABLE };
        sem.disabled = b.disabled;
        // What is announced is the value as the control shows it, where the
        // document says; otherwise, for a control that is adjusted, the bare
        // position, which is all it knows. A button has no position: what it
        // holds is the payload it writes, so it says a value only if told to,
        // as the widget says none.
        match (p.opt_str(Prop::Readout), b.value) {
            (Some(text), Some(v)) => sem = sem.value(v, text.to_string()),
            (Some(_), None) => {
                return Err(Diag::new(
                    p.span_of(Prop::Readout).unwrap_or(p.span),
                    "a `readout` says where a control is, and this one's slot holds no number",
                ));
            }
            (None, Some(v)) if !activated => sem = sem.value(v, crate::value::format_num(v)),
            (None, _) => {}
        }
    }
    Ok(sem)
}

/// How many positions a control stops at, from `steps`: `None` for a
/// continuous one, which `steps = 0` also says.
///
/// Two or more, whole: a gesture on the control writes only `k / (steps - 1)`,
/// so a slider over 34 pages stops on each page and nowhere between.
pub fn steps_of(p: &Props) -> Result<Option<u32>, Diag> {
    match p.opt_int(Prop::Steps) {
        None => Ok(None),
        Some(n) => steps_count(n, p.span_of(Prop::Steps).unwrap_or(p.span)),
    }
}

/// What a `steps` of `n`, written at `span`, stops at, which the check pass
/// asks of a literal too.
pub fn steps_count(n: i64, span: Span) -> Result<Option<u32>, Diag> {
    match n {
        0 => Ok(None),
        n if n >= 2 && let Ok(n) = u32::try_from(n) => Ok(Some(n)),
        n => Err(Diag::new(span, format!("`steps` is how many positions a control stops at, and {n} is not one"))
            .note("a whole number, 2 or more; 0 for a control that does not step")),
    }
}

/// The cap a `lines` of `n`, written at `span`, puts on wrapped text, which
/// the check pass asks of a literal too.
pub fn lines_count(n: i64, span: Span) -> Result<u16, Diag> {
    if n >= 1 && let Ok(n) = u16::try_from(n) {
        return Ok(n);
    }
    Err(Diag::new(span, format!("`lines` is a count of lines, and {n} is not one")).note("a whole number, 1 or more"))
}

/// The texture seed a `seed` of `n` restarts from, written at `span`.
///
/// Any whole number, 0 or more: it is hashed into a variant rather than
/// read as an amount.
pub fn seed_of(n: i64, span: Span) -> Result<u64, Diag> {
    if let Ok(n) = u64::try_from(n) {
        return Ok(n);
    }
    Err(Diag::new(span, format!("`seed` picks a texture's variant, and {n} is not one"))
        .note("a whole number, 0 or more"))
}

fn corners(p: &Props) -> Result<Corners, Diag> {
    Ok(p.opt_corners(Prop::Radius).unwrap_or(Corners::ZERO))
}

/// A `(width, finish)` tuple, which is how a border and a stroke are both
/// written.
///
/// The width is not part of the surface, which is why this is a pair and not
/// one value: everything else about the band -- what it reflects, what it is
/// made of, what light it makes -- is the finish, exactly as it is for the
/// face the band rims.
pub(crate) fn outline_of(p: &Props, v: &Value, span: Span, name: Prop) -> Result<(f32, Finish), Diag> {
    let bad = || {
        Diag::new(span, format!("`{name}` is a width and a finish, as `(1px, theme.bg_panel)`"))
            .note("written out, a finish is `{ albedo = #4a4a4a, emission = #4fc3f7, material = lens }`")
    };
    let Value::Tuple(xs) = v else { return Err(bad()) };
    if xs.len() != 2 {
        return Err(bad());
    }
    let width = match &xs[0] {
        Value::Num(v, Unit::Px) => *v,
        Value::Num(..) | Value::Int(_) => {
            return Err(Diag::new(span, format!("`{name}`'s width is a length"))
                .note(format!("write the unit: `{name} = (1px, theme.bg_panel)`")));
        }
        _ => return Err(bad()),
    };
    Ok((width, p.finish_value(&xs[1], span, name.name())?))
}

fn border_of(p: &Props) -> Result<Option<Border>, Diag> {
    let Some(v) = p.raw(Prop::Border) else { return Ok(None) };
    let span = p.span_of(Prop::Border).unwrap_or(p.span);
    let (width, finish) = outline_of(p, v, span, Prop::Border)?;
    Ok(Some(Border { width, finish }))
}

// ---------------------------------------------------------------------------
// Structural elements and drawing leaves
// ---------------------------------------------------------------------------

fn structural(b: &mut Builder, p: &Props, bound: &Bound, kids: Kids<'_>) -> Result<NodeId, Diag> {
    // A row or a column runs as its name says unless its `direction` says
    // otherwise; a stack has no direction to say.
    let line = matches!(p.element, "row" | "column");
    let written = if line { p.opt_setting(Prop::Direction) } else { None };
    let direction = written.unwrap_or(p.element);
    let layout = match direction {
        "row" => Layout::Row,
        "column" => Layout::Column,
        _ => Layout::Stack,
    };
    let mut style = style_of(p, layout)?;
    style.scroll = match p.setting(Prop::Scroll) {
        "vertical" => Some(ScrollAxis::Vertical),
        "horizontal" => Some(ScrollAxis::Horizontal),
        _ => None,
    };
    let mut node = Node::new(style);
    // A `finish` is what makes a layout box a painted one, and a `border`
    // does too: a band with nothing inside it is a frame, which is a thing
    // people draw.
    paint_box(p, &mut node)?;
    node.carve = p.carves(Prop::Carve)?.into();
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id(Prop::Id) {
        node.id = Some(id);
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

/// A box's paint, relief and motion, as a `stack` has them.
fn paint_box(p: &Props, node: &mut Node) -> Result<(), Diag> {
    let finish = p.opt_finish(Prop::Finish);
    let border = border_of(p)?;
    // Read whether or not it is used. A `radius` on a box that paints nothing
    // rounds nothing, but it is still a property a `stack` has -- read only
    // inside the `if`, it came back as a property the element did not have,
    // in an error whose own list of available names included it.
    let radius = corners(p)?;
    if finish.is_some() || border.is_some() {
        node.paint = Paint::Fill { finish: finish.unwrap_or(Finish::NONE), radius, border };
    }
    node.relief = relief_of(p)?;
    node.motion = p.opt_motion(Prop::Transition);
    node.appear = p.opt_appear(Prop::Appear);
    Ok(())
}

/// A line of text typed into, bound to a slot that holds a string.
///
/// A box, painted as a `stack` is, holding its text, which takes the room
/// inside the box's padding and is cut at its edges. The text is what the
/// slot holds, or the `placeholder` while that is empty. What it holds
/// while it is being typed into, where the caret is and what is selected
/// are the router's, and the document draws them over this after layout,
/// when the text can be measured; see `Document::fields`.
fn field(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    if bound.slot.is_none() {
        return Err(Diag::new(p.span, "a `field` is typed into, and needs a `bind`")
            .note("`bind = model.name`, a slot that holds a string"));
    }
    let id = p.opt_id(Prop::Id).ok_or_else(|| {
        Diag::new(p.span, "a `field` is bound, and needs an `id`")
            .note("the id is what holds the keyboard while the display list is rebuilt")
    })?;
    let text = bound.text.clone().ok_or_else(|| {
        Diag::new(p.span, "a `field` is bound to a slot that holds a number")
            .note("a field holds text: start the slot as a string, `name = \"\"`")
    })?;

    // Read, as the builder reads no other, so that one written is refused
    // at every frame as it is at load.
    p.read(crate::schema::Want::Refused(crate::schema::FIELD_ROLE), Prop::Role)?;
    let mut style = style_of_typeset(p, Layout::Row)?;
    style.clip = true;
    let mut node = Node::new(style);
    paint_box(p, &mut node)?;
    let mut sem = Semantics::new(Role::TextField)
        .field(TextField { text: text.clone(), stops: Arc::from([]), live: p.flag(Prop::Live) })
        .disabled(bound.disabled);
    if let Some(l) = p.opt_str(Prop::Label) {
        sem.label = Some(l);
    }
    node.semantics = sem;
    node.id = Some(id);

    let label = p.theme_finish("text_label")?;
    let (shown, finish) = match p.opt_str(Prop::Placeholder) {
        Some(hint) if text.is_empty() => (hint, label.dimmed(0.5)),
        // An empty text draws nothing, and the document finds where the
        // typing goes by the text it drew; a space draws nothing and is
        // drawn.
        _ if text.is_empty() => (Str::from(" "), label),
        _ => (text, label),
    };
    let spec = TextSpec {
        text: shown,
        font: font_of(p)?,
        align: TextAlign::Left,
        valign: TextValign::Center,
        wrap: false,
        max_lines: None,
        overflow: Overflow::Clip,
        tints: Default::default(),
    };
    // Its share of the line from nothing, and no floor at its text's width,
    // so a long text is cut rather than widening the field.
    let mut along = Style::stack().grow(1.0).basis(Dim::Px(0.0));
    along.min_width = Dim::Px(0.0);
    Ok(b.child(node, |b| {
        b.leaf(Node::text(along, spec, finish));
    }))
}

fn font_of(p: &Props) -> Result<Font, Diag> {
    Ok(Font {
        face: p.face(Prop::Face),
        size: p.length(Prop::Size),
        weight: p.ratio(Prop::Weight) as u16,
        letter_spacing: p.length(Prop::Tracking),
    })
}

fn text(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    let content = p
        .opt_str(Prop::Content)
        .ok_or_else(|| Diag::new(p.span, "`text` needs something to say"))?;

    let finish = p
        .opt_finish(Prop::Finish)
        .map_or_else(|| p.theme_finish("text_label"), Ok)?;

    // `lines` is a cap on wrapped lines, and a cap is only worth having if the
    // reader can tell something was cut: it always ends in an ellipsis.
    let max_lines = match p.opt_int(Prop::Lines) {
        None => None,
        Some(n) => Some(lines_count(n, p.span_of(Prop::Lines).unwrap_or(p.span))?),
    };
    // `wrap` is the flag every element has; on a container it lets the row
    // wrap, and on `text` it lets the text. A cap on lines says the text has
    // lines, so `lines` alone wraps it too.
    let wrap = p.flag(Prop::Wrap) || max_lines.is_some();
    let spec = TextSpec {
        text: content,
        font: font_of(p)?,
        align: p.text_align(Prop::Align),
        valign: p.valign(Prop::Valign),
        wrap,
        max_lines,
        // Said, or else a capped text elides, so the cut shows, and an
        // uncapped one clips at its box.
        overflow: p.opt_overflow(Prop::Overflow).unwrap_or(if max_lines.is_some() { Overflow::Elide } else { Overflow::Clip }),
        tints: Default::default(),
    };
    let mut node = Node::text(style_of_typeset(p, Layout::Stack)?, spec, finish);
    node.relief = relief_of(p)?;
    node.motion = p.opt_motion(Prop::Transition);
    node.appear = p.opt_appear(Prop::Appear);
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id(Prop::Id) {
        node.id = Some(id);
    }
    Ok(b.leaf(node))
}

fn path(b: &mut Builder, p: &Props, bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    let span = p.span_of(Prop::D).unwrap_or(p.span);
    let d = p
        .opt_str(Prop::D)
        .ok_or_else(|| Diag::new(p.span, "`path` needs a `d`"))?;
    let cmds = parse_path(d.as_str(), span)?;

    // Two surfaces, two finishes, written the same way as any other.
    let fill = p.opt_finish(Prop::Fill);
    let stroke = match p.raw(Prop::Stroke) {
        None => None,
        Some(v) => {
            let sspan = p.span_of(Prop::Stroke).unwrap_or(p.span);
            let (width, finish) = outline_of(p, v, sspan, Prop::Stroke)?;
            Some(Stroke { finish, width, cap: LineCap::default() })
        }
    };
    // Read outside the match, for the same reason as `radius` above: a `cap`
    // on a path with no stroke caps nothing, and is still a `path`'s property.
    let cap = p.cap(Prop::Cap);
    let stroke = stroke.map(|s| s.cap(cap));

    if fill.is_none() && stroke.is_none() {
        return Err(Diag::new(p.span, "a `path` needs a `fill`, a `stroke`, or both"));
    }

    // A path's two surfaces are its `fill` and its `stroke`, so a `finish`
    // would have nowhere to go. It was accepted and silently discarded once,
    // which reads exactly like working.
    if p.has(Prop::Finish) {
        return Err(Diag::new(
            p.span_of(Prop::Finish).unwrap_or(p.span),
            "a `path` is painted by `fill` and `stroke`, not `finish`",
        )
        .note("each is a surface of its own: the interior, and the line around it"));
    }
    let mut node = Node::new(style_of(p, Layout::Stack)?);
    node.paint = Paint::Path { cmds, fill, stroke };
    node.relief = relief_of(p)?;
    node.motion = p.opt_motion(Prop::Transition);
    node.appear = p.opt_appear(Prop::Appear);
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id(Prop::Id) {
        node.id = Some(id);
    }
    Ok(b.leaf(node))
}

/// `M`, `L`, `Q`, `C` and `Z`, in a normalized 0-to-1 viewbox.
pub(crate) fn parse_path(d: &str, span: Span) -> Result<Arc<[PathCmd]>, Diag> {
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
    let span = p.span_of(Prop::Data).unwrap_or(p.span);
    let data = p
        .opt_list(Prop::Data)
        .ok_or_else(|| Diag::new(p.span, "`columns` needs `data`"))?;

    let mut values = Vec::with_capacity(data.len());
    for v in &data {
        // A flat list is a baseline series; a list of `{ lo = …, hi = … }` is
        // an envelope.
        //
        // A column is drawn from `lo` to `hi` and a sample either side of the
        // baseline puts them either way round, so they are ordered here. Left
        // unordered, every positive sample asked for a negative height and
        // collapsed to `MIN_COLUMN_SPAN`: half of a waveform was a hairline.
        match v {
            Value::Num(..) | Value::Int(_) => {
                let n = v.as_num().expect("a number");
                let far = 0.5 - n / 2.0;
                values.push(Column::new(0.5f32.min(far), 0.5f32.max(far)))
            }
            Value::Record(_) => {
                let lo = v.field("lo").and_then(|x| x.as_num());
                let hi = v.field("hi").and_then(|x| x.as_num());
                match (lo, hi) {
                    (Some(lo), Some(hi)) => values.push(Column::new(lo, hi)),
                    _ => {
                        return Err(Diag::new(span, "an envelope column is a record of two numbers, `lo` and `hi`")
                            .help("`{ lo = 0.2, hi = 0.8 }`"));
                    }
                }
            }
            other => {
                return Err(Diag::new(
                    span,
                    format!("`data` is numbers or `{{ lo = …, hi = … }}` records, found {}", other.kind()),
                ));
            }
        }
    }

    let finish = p
        .opt_finish(Prop::Finish)
        .map_or_else(|| p.theme_finish("text_label"), Ok)?;
    let mut node = Node::columns(style_of(p, Layout::Stack)?, values, finish);
    node.relief = relief_of(p)?;
    node.motion = p.opt_motion(Prop::Transition);
    node.appear = p.opt_appear(Prop::Appear);
    node.semantics = semantics_of(p, bound)?;
    if let Some(id) = p.opt_id(Prop::Id) {
        node.id = Some(id);
    }
    Ok(b.leaf(node))
}

// ---------------------------------------------------------------------------
// Icons
// ---------------------------------------------------------------------------

/// One of the Lucide icons, `size` square.
///
/// `weight` is the line: a bare number is units of the icon's 24-unit grid,
/// so the line grows with the icon, and a length is pixels whatever its size.
/// Lucide's own is 2. The relief is the element's, so an icon engraves into a
/// panel as text does.
fn icon(b: &mut Builder, p: &Props, _bound: &Bound, _kids: Kids<'_>) -> Result<NodeId, Diag> {
    let name = p.opt_str(Prop::Name).ok_or_else(|| Diag::new(p.span, "`icon` needs a `name`"))?;
    let span = p.span_of(Prop::Name).unwrap_or(p.span);
    let icon = fairlightui_icons::get(name.as_str()).ok_or_else(|| {
        Diag::new(span, format!("there is no icon called `{name}`"))
            .about("not a Lucide icon")
            .did_you_mean(name.as_str(), fairlightui_icons::all().iter().map(|i| i.name))
    })?;
    let finish = p
        .opt_finish(Prop::Finish)
        .map_or_else(|| p.theme_finish("text_label"), Ok)?;
    let mut look = fairlightui_icons::Look::new(finish).relief(relief_of(p)?);
    match p.raw(Prop::Weight) {
        None => {}
        Some(Value::Num(w, Unit::None)) => look = look.weight(*w),
        Some(Value::Int(w)) => look = look.weight(*w as f32),
        Some(Value::Num(w, Unit::Px)) => look = look.pixels(*w),
        Some(_) => {
            return Err(Diag::new(
                p.span_of(Prop::Weight).unwrap_or(p.span),
                crate::check::LINE_WEIGHT,
            ));
        }
    }
    Ok(icon.draw(b, p.length(Prop::Size), &look))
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
        // A `scene` is a block and not an element: it cannot be nested, and
        // resolving it here sent one through `structural`, which asks for a
        // `radius` the scene's own schema does not declare.
        assert!(lookup("scene").is_none());
        assert!(lookup("knobb").is_none());
    }
}
