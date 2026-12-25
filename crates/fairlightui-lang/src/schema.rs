//! What every property is called, what it accepts, and what it falls back to.
//!
//! One table, and it is the only declaration of a property's type there is.
//! Before this, the type was implied by which getter `build.rs` happened to
//! call -- `p.len_or("gap", 0.0)` was the whole of "`gap` is a length
//! defaulting to zero pixels" -- and the *names* were listed separately in
//! `COMMON` and `OWN` so that `unused` could report the ones nobody read.
//! Those are the same knowledge written twice, in two forms neither of which
//! can be checked before the frame that needs it.
//!
//! The readers are on it now: `props.rs` asks this table what a property is
//! before it reads one, and [`Prop`] is the name it asks with, so a reader and
//! the schema can no longer disagree about a name without failing to compile.

use crate::unit::Unit;
use fairlightui_core::color::Color;

/// Every property name the language has, as one closed set.
///
/// A property name used to be a `&'static str` in the tables and a literal at
/// every reader, which made "does this element have a `gap`" a string search
/// over [`COMMON`] -- run twice for each of the thirty-odd properties every
/// element is asked for, so a scene of a few thousand nodes spent most of its
/// time comparing short strings it had already compared. Interning them turns
/// that into an array index, and it turns a reader asking for a name no
/// element has from a panic at frame time into a name that does not compile.
///
/// The set is closed on purpose: a document cannot invent a property, so a
/// name from one is either in here or it is the error that says so.
macro_rules! props {
    ($($variant:ident = $name:literal,)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[repr(u8)]
        pub enum Prop { $($variant,)* }

        impl Prop {
            /// Every property, in declaration order, which is also id order.
            pub const ALL: &'static [Prop] = &[$(Prop::$variant,)*];

            /// The name a document writes.
            pub const fn name(self) -> &'static str {
                match self { $(Prop::$variant => $name,)* }
            }

            /// The property a document's name means, where it means one.
            pub fn from_name(s: &str) -> Option<Prop> {
                Some(match s { $($name => Prop::$variant,)* _ => return None })
            }
        }
    };
}

props! {
    Albedo = "albedo",
    Align = "align",
    Animates = "animates",
    Appear = "appear",
    AlignSelf = "align_self",
    AltValue = "alt_value",
    Ambient = "ambient",
    Anisotropy = "anisotropy",
    AoRadius = "ao_radius",
    AoStrength = "ao_strength",
    Aspect = "aspect",
    At = "at",
    Basis = "basis",
    Bind = "bind",
    BloomRadius = "bloom_radius",
    BloomStrength = "bloom_strength",
    BloomThreshold = "bloom_threshold",
    Border = "border",
    Cap = "cap",
    Carve = "carve",
    Clearcoat = "clearcoat",
    ClearcoatRoughness = "clearcoat_roughness",
    Clip = "clip",
    Cursor = "cursor",
    Content = "content",
    D = "d",
    Data = "data",
    Dim = "dim",
    Direction = "direction",
    Elevation = "elevation",
    Emission = "emission",
    Enabled = "enabled",
    Exposure = "exposure",
    Face = "face",
    Fill = "fill",
    Finish = "finish",
    Gap = "gap",
    Grain = "grain",
    Grow = "grow",
    H = "h",
    Id = "id",
    Justify = "justify",
    KeyAzimuth = "key_azimuth",
    KeyColor = "key_color",
    KeyElevation = "key_elevation",
    KeyIntensity = "key_intensity",
    KeySoftness = "key_softness",
    Label = "label",
    Lines = "lines",
    Live = "live",
    Margin = "margin",
    Name = "name",
    Overflow = "overflow",
    Material = "material",
    MaxH = "max_h",
    MaxW = "max_w",
    Metallic = "metallic",
    MinH = "min_h",
    MinW = "min_w",
    Normalize = "normalize",
    Padding = "padding",
    Pin = "pin",
    PinX = "pin_x",
    PlaceX = "place_x",
    PlaceY = "place_y",
    Placeholder = "placeholder",
    Profile = "profile",
    Radius = "radius",
    Readout = "readout",
    Steps = "steps",
    Relief = "relief",
    Role = "role",
    Roughness = "roughness",
    ShadowStrength = "shadow_strength",
    Sheen = "sheen",
    SheenRoughness = "sheen_roughness",
    Scroll = "scroll",
    Says = "says",
    Seed = "seed",
    Shrink = "shrink",
    Size = "size",
    Specular = "specular",
    Square = "square",
    Stroke = "stroke",
    Strokable = "strokable",
    StudioCard = "studio_card",
    StudioFloor = "studio_floor",
    StudioHorizon = "studio_horizon",
    StudioSweep = "studio_sweep",
    Texture = "texture",
    Transition = "transition",
    TextureDetail = "texture_detail",
    TextureGloss = "texture_gloss",
    TextureRelief = "texture_relief",
    TextureScale = "texture_scale",
    TextureSeed = "texture_seed",
    TextureStretch = "texture_stretch",
    TextureTone = "texture_tone",
    Tracking = "tracking",
    Travel = "travel",
    Valign = "valign",
    Value = "value",
    Visible = "visible",
    W = "w",
    Weight = "weight",
    Wheel = "wheel",
    Wrap = "wrap",
}

/// A property prints as the name a document writes, which is what every
/// message about one has always said.
impl std::fmt::Display for Prop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// What a property accepts.
///
/// Not a type: several of these admit more than one, and `Edges` admits one,
/// two or four of a type. It is what the author is told when they get it
/// wrong, so it is spelled in the language's terms rather than in `Value`'s.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Want {
    /// A number with no unit: a share, a ratio, a weight, a multiplier.
    Ratio,
    /// A whole number: a count, a seed.
    Int,
    /// A length in pixels, and only pixels.
    Length,
    /// A length the layout resolves: pixels or a percentage of the parent.
    Dim,
    /// An angle, in degrees: `55deg`.
    Angle,
    /// A time, in milliseconds: `150ms`.
    Duration,
    /// An icon's line: grid units, `2`, which grow with the icon, or pixels,
    /// `1.5px`, which do not.
    LineWeight,
    /// `none`, `spring(time)` or `spring(time, bounce)`.
    Motion,
    /// A list of what the `transition` beside it moves: `layout`, `shape`,
    /// `elevation`, `dim` and `finish`.
    Animates,
    /// One or two of [`Want::Dim`], for `size`, `at` and `pin_x`.
    Pair,
    /// One, two or four lengths.
    Edges,
    /// One length, or four in CSS order: top left, top right, bottom right,
    /// bottom left.
    Corners,
    Str,
    Bool,
    /// A quantity of light, and nothing about what it is for. Legal only
    /// inside a finish, which is the thing that says which term it is.
    Colour,
    /// A name from the material table.
    Material,
    /// A finish's albedo: a colour, or `linear(angle, from, to)`.
    Albedo,
    /// `radial` or `linear(angle)`.
    Grain,
    /// One drawn surface. A bare colour is not one; see `props::opt_finish`.
    Finish,
    /// A width and a finish, which is how a border and a stroke are written.
    Outline,
    /// An identifier, used as an identity rather than read as a word.
    Ident,
    /// A name from a closed set.
    OneOf(&'static [&'static str]),
    /// `flat`, `dome`, `dome(angle)`, `bevel(len)`, `groove(len)`,
    /// `cylinder(horizontal | vertical)`, `cylinder(horizontal | vertical, angle)`,
    /// or `edge` of one side or four.
    Profile,
    /// One side of an `edge` profile: `none`, or a record of `cove`, `round`,
    /// `meet` and `angle`.
    Edge,
    /// Another node's outline to cut out of this one: a record of `by`, the
    /// node's id, and an optional `gap` and `edge`, or a list of them.
    Carve,
    /// `vertical(len | own)` or `horizontal(len | own)`.
    Travel,
    /// A travel's distance: a length, `own` for the control's own size, or
    /// `own` less a length, `own - 48px`. No property is one; a travel's
    /// argument is.
    Extent,
    /// A list of anything; what of is the element's business.
    List,
    /// The slot a control reads and writes. Resolved from the AST rather than
    /// from the value, since what is wanted is the slot's name.
    Slot,
    /// Whatever the control's slot holds. A payload has no shape of its own.
    Payload,
    /// A common property this element does not have, and what to say instead.
    ///
    /// `path` advertises `finish` -- it is common, so `unused` accepts it --
    /// and then refuses it, because a path's two surfaces are its `fill` and
    /// its `stroke` and a finish had nowhere to go. Better than silence, and
    /// better than "no such property", so it is a reading of its own.
    Refused(&'static str),
}

/// What an absent -- or a refused -- property leaves behind.
///
/// Three of these are not constants, and saying so is the point: a default
/// that only the layout, the binding or the element itself can supply is still
/// a default, and hiding it behind an `unwrap_or` at one call site is how it
/// stopped being written down.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Default_ {
    /// There is none; the property is required and its absence is
    /// element-scope damage.
    ///
    /// Carries what to say about it, as a fragment the element's own name goes
    /// in front of: "needs something to say" is `` `text` needs something to
    /// say ``. The sentence lives here because two things say it -- the check
    /// pass, at load, which is where a missing property is decidable, and the
    /// reader that would have read it -- and a complaint spelled two ways is
    /// reported twice.
    Required {
        /// The sentence, after the element's own name: "needs a `d`" is
        /// `` `path` needs a `d` ``.
        say: &'static str,
        /// Why it is needed, or empty. A note rather than part of the
        /// sentence, so the sentence stays the thing two reporters must agree
        /// on word for word.
        because: &'static str,
    },
    /// Absent means absent: the element does without.
    None,
    Ratio(f32),
    Length(f32),
    /// The number and the unit it was written in, since a rig's angles are
    /// degrees and its arithmetic is radians.
    Angle(f32, Unit),
    Bool(bool),
    Colour(Color),
    Str(&'static str),
    /// A name from the property's own set.
    Name(&'static str),
    /// The layout decides, which is what an unwritten `w` means.
    Layout,
}

/// One property.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PropSpec {
    pub name: Prop,
    pub want: Want,
    pub default: Default_,
    /// Where a number given for it goes, beyond what its want says.
    pub bounds: Option<Bounds>,
}

const fn prop(name: Prop, want: Want, default: Default_) -> PropSpec {
    PropSpec { name, want, default, bounds: None }
}

/// Where a number goes, which its want does not say and the checker does
/// not hold: one past it is drawn as written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bounds {
    /// From 0 to 1, and meaningless past either: a roughness, a lightness,
    /// how much of a mix. A literal written for one is placed as a fraction
    /// ([`crate::literal::placed`]), so a whole `1` may become `0.75`.
    Fraction,
    /// Where it is useful to move it, from the first to the second, and not
    /// a limit: an exposure of 4 is a lot, not a mistake. Deliberately wide,
    /// since a control that cannot be pushed past what is sensible cannot
    /// show what sensible was protecting against.
    Span(f32, f32),
}

impl Bounds {
    /// From where to where a slider over it runs.
    pub fn span(self) -> (f32, f32) {
        match self {
            Bounds::Fraction => (0.0, 1.0),
            Bounds::Span(lo, hi) => (lo, hi),
        }
    }
}

impl PropSpec {
    /// This, from 0 to 1 and meaningless past either.
    const fn fraction(self) -> PropSpec {
        PropSpec { bounds: Some(Bounds::Fraction), ..self }
    }

    /// This, usefully moved from `lo` to `hi`.
    const fn spanned(self, lo: f32, hi: f32) -> PropSpec {
        PropSpec { bounds: Some(Bounds::Span(lo, hi)), ..self }
    }
}

/// Which of [`COMMON`] an element understands.
///
/// Not every element understands all of it, and saying which was the whole of
/// what `unused` got wrong. It asked "did any getter touch this name", so a
/// name the element advertised and never read came back as a name it did not
/// have -- in an error whose own `available:` list contained it. A widget
/// builds its own subtree and lays itself out, so `knob { w = 40px }` is not a
/// knob with a width and never was; what changes here is that the message
/// stops arguing with itself.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reads {
    /// The whole vocabulary. A layout box is what the vocabulary is for.
    All,
    /// All but these. A `text` paints, but not a rounded rect.
    Without(&'static [Prop]),
    /// Only these. A widget's own properties are nearly all of it.
    Only(&'static [Prop]),
}

/// One element: the properties it adds, and the common ones it reads
/// differently from everything else.
#[derive(Clone, Copy, Debug)]
pub struct ElementSpec {
    pub name: &'static str,
    /// Which of [`COMMON`] this element reads.
    pub reads: Reads,
    /// Properties this element has and others do not.
    pub own: &'static [PropSpec],
    /// Common properties this element reads its own way.
    ///
    /// Two names are genuinely overloaded and settled per element rather than
    /// globally. `size` is a box on a container and the type size on anything
    /// whose whole job is a string; `align` places the children on a container
    /// and the glyphs on a leaf that cannot have any.
    pub overrides: &'static [PropSpec],
}

const fn element(
    name: &'static str,
    reads: Reads,
    own: &'static [PropSpec],
    overrides: &'static [PropSpec],
) -> ElementSpec {
    ElementSpec { name, reads, own, overrides }
}

// ---------------------------------------------------------------------------
// The closed sets a name may come from
// ---------------------------------------------------------------------------

pub const ALIGNS: &[&str] = &["stretch", "start", "center", "end"];
pub const DIRECTIONS: &[&str] = &["row", "column"];
pub const SCROLLS: &[&str] = &["none", "vertical", "horizontal"];
pub const JUSTIFIES: &[&str] = &["start", "center", "end", "space_between"];
pub const TEXT_ALIGNS: &[&str] = &["left", "center", "right"];
pub const VALIGNS: &[&str] = &["top", "center", "bottom"];
/// A material's texture patterns, as `fairlightui_core::texture::Pattern`.
pub const PATTERNS: &[&str] = &["none", "noise", "streaks", "dimples", "pebbles"];
pub const FACES: &[&str] = &["sans", "mono", "emoji"];
pub const CAPS: &[&str] = &["butt", "round", "square"];
/// How an element comes and goes: see `fairlightui_core::motion::Appear`.
pub const APPEARS: &[&str] = &["none", "fade", "rise", "grow"];
/// What a `text` does with what does not fit: cut it at the box, or end the
/// last line that fits with an ellipsis.
pub const OVERFLOWS: &[&str] = &["clip", "elide"];
/// What the pointer looks like over a control: see
/// `fairlightui_core::semantics::Cursor`.
pub const CURSORS: &[&str] = &["arrow", "pointer", "text", "resize_x", "resize_y"];
/// Why a `field` takes no `role`.
pub const FIELD_ROLE: &str = "a `field` is typed into, and is a `text_field` without being told";

pub const ROLES: &[&str] = &[
    "none",
    "group",
    "label",
    "button",
    "knob",
    "slider",
    "meter",
    "checkbox",
    "text_field",
    "scroll_area",
    "list",
    "list_item",
];

// ---------------------------------------------------------------------------
// Properties every element understands
// ---------------------------------------------------------------------------

/// In `build.rs`'s order, which is layout, paint, relief, semantics.
///
/// A number that is one length or ratio has a span, where an editor's slider
/// over it runs; one that is a pixel count or a share of the parent, `w`,
/// has none, since a span says nothing of which.
pub const COMMON: &[PropSpec] = &[
    prop(Prop::W, Want::Dim, Default_::Layout),
    prop(Prop::H, Want::Dim, Default_::Layout),
    prop(Prop::Size, Want::Pair, Default_::Layout),
    prop(Prop::MinW, Want::Dim, Default_::Layout),
    prop(Prop::MinH, Want::Dim, Default_::Layout),
    prop(Prop::MaxW, Want::Dim, Default_::Layout),
    prop(Prop::MaxH, Want::Dim, Default_::Layout),
    prop(Prop::At, Want::Pair, Default_::None),
    prop(Prop::Pin, Want::Edges, Default_::None).spanned(0.0, 48.0),
    prop(Prop::PinX, Want::Pair, Default_::None),
    prop(Prop::Margin, Want::Edges, Default_::None).spanned(0.0, 48.0),
    prop(Prop::Padding, Want::Edges, Default_::None).spanned(0.0, 48.0),
    prop(Prop::Gap, Want::Length, Default_::Length(0.0)).spanned(0.0, 48.0),
    prop(Prop::Align, Want::OneOf(ALIGNS), Default_::Name("stretch")),
    prop(Prop::Justify, Want::OneOf(JUSTIFIES), Default_::Name("start")),
    prop(Prop::Grow, Want::Ratio, Default_::Ratio(0.0)).spanned(0.0, 4.0),
    prop(Prop::Shrink, Want::Ratio, Default_::Ratio(0.0)).spanned(0.0, 4.0),
    prop(Prop::Basis, Want::Dim, Default_::Layout),
    prop(Prop::AlignSelf, Want::OneOf(ALIGNS), Default_::Layout),
    prop(Prop::Wrap, Want::Bool, Default_::Bool(false)),
    prop(Prop::Aspect, Want::Ratio, Default_::None).spanned(0.25, 4.0),
    prop(Prop::Square, Want::Bool, Default_::Bool(false)),
    prop(Prop::PlaceX, Want::Ratio, Default_::None).spanned(0.0, 1.0),
    prop(Prop::PlaceY, Want::Ratio, Default_::None).spanned(0.0, 1.0),
    prop(Prop::Clip, Want::Bool, Default_::Bool(false)),
    prop(Prop::Visible, Want::Bool, Default_::Bool(true)),
    prop(Prop::Finish, Want::Finish, Default_::None),
    prop(Prop::Radius, Want::Corners, Default_::Length(0.0)).spanned(0.0, 32.0),
    prop(Prop::Border, Want::Outline, Default_::None),
    prop(Prop::Elevation, Want::Length, Default_::Length(0.0)).spanned(-8.0, 8.0),
    prop(Prop::Profile, Want::Profile, Default_::Name("flat")),
    prop(Prop::Dim, Want::Ratio, Default_::Ratio(1.0)).spanned(0.0, 1.0),
    prop(Prop::Seed, Want::Int, Default_::None),
    prop(Prop::Transition, Want::Motion, Default_::None),
    // No default: everything the transition beside it moves.
    prop(Prop::Animates, Want::Animates, Default_::None),
    // No default, which is "as its parent does", as `transition`'s is.
    prop(Prop::Appear, Want::OneOf(APPEARS), Default_::None),
    prop(Prop::Role, Want::OneOf(ROLES), Default_::Name("none")),
    prop(Prop::Label, Want::Str, Default_::None),
    prop(Prop::Readout, Want::Str, Default_::None),
    prop(Prop::Steps, Want::Int, Default_::None),
    prop(Prop::Travel, Want::Travel, Default_::None),
    prop(Prop::Wheel, Want::Ratio, Default_::Ratio(0.0)),
    prop(Prop::Strokable, Want::Bool, Default_::Bool(false)),
    prop(Prop::Cursor, Want::OneOf(CURSORS), Default_::Name("arrow")),
    // Read before the rest, which may ask for it as `enabled`; see
    // `doc::build_element`.
    prop(Prop::Enabled, Want::Bool, Default_::Bool(true)),
    prop(Prop::Id, Want::Ident, Default_::None),
    prop(Prop::Bind, Want::Slot, Default_::None),
];

/// The properties that say how a box takes part in the layout around it:
/// its size, its share of the line, the space outside it and where it is
/// pinned, and whether it is shown and how far it is turned down.
///
/// A component's caller owns these, and an instance takes them and applies
/// them to the component's root, field by field over what the root says.
/// Everything else in `COMMON` -- how a box lays out its own children, and
/// what it looks like -- is the component's.
pub const PLACEMENT: &[Prop] = &[
    Prop::W,
    Prop::H,
    Prop::Size,
    Prop::MinW,
    Prop::MinH,
    Prop::MaxW,
    Prop::MaxH,
    Prop::Aspect,
    Prop::Square,
    Prop::Grow,
    Prop::Shrink,
    Prop::Basis,
    Prop::AlignSelf,
    Prop::Margin,
    Prop::At,
    Prop::Pin,
    Prop::PinX,
    Prop::PlaceX,
    Prop::PlaceY,
    Prop::Visible,
    Prop::Dim,
];

/// Whether `name` is one of the [`PLACEMENT`] properties.
pub fn places(name: &str) -> bool {
    Prop::from_name(name).is_some_and(|p| PLACEMENT.contains(&p))
}

// ---------------------------------------------------------------------------
// The elements
// ---------------------------------------------------------------------------

/// What a layout box has beyond the common set.
///
/// A box assembled into a control by hand is a button when it carries a
/// payload, exactly as the `button` widget is: `value` is what an activation
/// writes to the bound slot, and `alt_value` what a right click writes. One
/// with `says` is a button that writes nothing, and says its event to the
/// controller instead.
/// `scroll` is the axis its content scrolls along, if it does.
const BOX: &[PropSpec] = &[
    prop(Prop::Value, Want::Payload, Default_::None),
    prop(Prop::AltValue, Want::Payload, Default_::None),
    prop(Prop::Says, Want::Payload, Default_::None),
    prop(Prop::Carve, Want::Carve, Default_::None),
    prop(Prop::Scroll, Want::OneOf(SCROLLS), Default_::Name("none")),
];

/// What a row or a column has beyond a box: which way it runs, when that is
/// not the way its name says, so one written once can turn.
const LINE: &[PropSpec] = &[
    prop(Prop::Value, Want::Payload, Default_::None),
    prop(Prop::AltValue, Want::Payload, Default_::None),
    prop(Prop::Says, Want::Payload, Default_::None),
    prop(Prop::Carve, Want::Carve, Default_::None),
    prop(Prop::Scroll, Want::OneOf(SCROLLS), Default_::Name("none")),
    prop(Prop::Direction, Want::OneOf(DIRECTIONS), Default_::Layout),
];

/// `build.rs`'s `ELEMENTS`, in the same order.
pub const ELEMENTS: &[ElementSpec] = &[
    element("row", Reads::All, LINE, &[]),
    element("column", Reads::All, LINE, &[]),
    element("stack", Reads::All, BOX, &[]),
    element(
        "text",
        Reads::Without(&[Prop::Radius, Prop::Border]),
        &[
            prop(Prop::Content, Want::Str, Default_::Required { say: "needs something to say", because: "" }),
            prop(Prop::Weight, Want::Ratio, Default_::Ratio(400.0)).spanned(100.0, 900.0),
            prop(Prop::Tracking, Want::Length, Default_::Length(0.0)).spanned(-2.0, 8.0),
            prop(Prop::Valign, Want::OneOf(VALIGNS), Default_::Name("top")),
            prop(Prop::Face, Want::OneOf(FACES), Default_::Name("sans")),
            prop(Prop::Lines, Want::Int, Default_::None),
            prop(Prop::Overflow, Want::OneOf(OVERFLOWS), Default_::None),
        ],
        &[
            // The type size, not the box: a `text` that wants a box says `w`.
            prop(Prop::Size, Want::Length, Default_::Length(12.0)).spanned(6.0, 72.0),
            // Where the glyphs sit, a leaf having no children to place.
            prop(Prop::Align, Want::OneOf(TEXT_ALIGNS), Default_::Name("left")),
        ],
    ),
    element(
        "field",
        Reads::All,
        &[
            prop(Prop::Placeholder, Want::Str, Default_::None),
            prop(Prop::Live, Want::Bool, Default_::Bool(true)),
            prop(Prop::Weight, Want::Ratio, Default_::Ratio(400.0)).spanned(100.0, 900.0),
            prop(Prop::Tracking, Want::Length, Default_::Length(0.0)).spanned(-2.0, 8.0),
            prop(Prop::Face, Want::OneOf(FACES), Default_::Name("sans")),
        ],
        &[
            // The type size, as a `text`'s: the box is `w` and `h`.
            prop(Prop::Size, Want::Length, Default_::Length(12.0)).spanned(6.0, 72.0),
            // What it is is the element's to say, as a box's is its role's.
            prop(Prop::Role, Want::Refused(FIELD_ROLE), Default_::None),
        ],
    ),
    element(
        "path",
        Reads::Without(&[Prop::Radius, Prop::Border]),
        &[
            prop(Prop::D, Want::Str, Default_::Required { say: "needs a `d`", because: "" }),
            prop(Prop::Fill, Want::Finish, Default_::None),
            prop(Prop::Stroke, Want::Outline, Default_::None),
            prop(Prop::Cap, Want::OneOf(CAPS), Default_::Name("butt")),
        ],
        &[prop(
            Prop::Finish,
            Want::Refused("a `path` is painted by `fill` and `stroke`, not `finish`"),
            Default_::None,
        )],
    ),
    element("columns", Reads::Without(&[Prop::Radius, Prop::Border]), &[prop(Prop::Data, Want::List, Default_::Required { say: "needs `data`", because: "" })], &[]),
    element(
        "icon",
        Reads::Only(&[Prop::Size, Prop::Finish, Prop::Elevation, Prop::Profile, Prop::Dim, Prop::Seed]),
        &[
            prop(Prop::Name, Want::Str, Default_::Required { say: "needs a `name`", because: "the name is which of the Lucide icons it draws" }),
            // A bare number is grid units, of the icon's 24; a length is
            // pixels whatever size it is drawn. The element tells them apart.
            prop(Prop::Weight, Want::LineWeight, Default_::None).spanned(0.0, 4.0),
        ],
        &[prop(Prop::Size, Want::Length, Default_::Length(24.0)).spanned(8.0, 96.0)],
    ),
];

// ---------------------------------------------------------------------------
// The blocks that are not elements
// ---------------------------------------------------------------------------

/// The rig.
///
/// The defaults are `Lighting::STUDIO`'s, and a test holds them to it: a
/// document that omits `lighting` gets the studio rig, so a default here that
/// disagreed would describe a rig nobody has. `key_intensity` did.
///
/// Each number's span is where the viewer's rig sliders run, which read it
/// from here.
pub const LIGHTING: &[PropSpec] = &[
    // The whole circle. An azimuth near zero throws every shadow straight
    // down the screen and reads as a uniform darkening rather than as
    // relief, which is what the studio rig's -15 is off-axis to avoid.
    prop(Prop::KeyAzimuth, Want::Angle, Default_::Angle(-15.0, Unit::Deg)).spanned(-180.0, 180.0),
    // 90 is head-on, which flattens every bevel and casts no shadow at all:
    // a thing worth being able to see rather than a range to guard.
    prop(Prop::KeyElevation, Want::Angle, Default_::Angle(55.0, Unit::Deg)).spanned(0.0, 90.0),
    prop(Prop::KeyIntensity, Want::Ratio, Default_::Ratio(1.0498662)).spanned(0.0, 4.0),
    prop(Prop::KeyColor, Want::Colour, Default_::Colour(Color::WHITE)),
    // The sun is half a degree; a softbox close to the subject is tens.
    prop(Prop::KeySoftness, Want::Angle, Default_::Angle(30.0, Unit::Deg)).spanned(0.0, 30.0),
    prop(Prop::ShadowStrength, Want::Ratio, Default_::Ratio(0.4)).spanned(0.0, 1.0),
    // Past 1 the fill exceeds the key and nothing reads as lit from
    // anywhere.
    prop(Prop::Ambient, Want::Ratio, Default_::Ratio(0.14)).spanned(0.0, 1.0),
    prop(Prop::Exposure, Want::Ratio, Default_::Ratio(1.0)).spanned(0.0, 4.0),
    // 1 is the material's own response; above it is a diagnostic rather
    // than a look.
    prop(Prop::Specular, Want::Ratio, Default_::Ratio(1.0)).spanned(0.0, 2.0),
    // 0 is the toolkit's central claim switched off: every normal faces
    // front and what is left is what a painted UI would have had.
    prop(Prop::Relief, Want::Ratio, Default_::Ratio(1.0)).spanned(0.0, 2.0),
    prop(Prop::AoStrength, Want::Ratio, Default_::Ratio(1.4)).spanned(0.0, 2.0),
    prop(Prop::AoRadius, Want::Length, Default_::Length(5.0)).spanned(0.0, 12.0),
    prop(Prop::BloomStrength, Want::Ratio, Default_::Ratio(0.05)).spanned(0.0, 1.0),
    // 1 is where no ordinary albedo can reach, so only emitters and
    // glints bloom. Below it, paint does.
    prop(Prop::BloomThreshold, Want::Ratio, Default_::Ratio(1.0)).spanned(0.0, 4.0),
    prop(Prop::BloomRadius, Want::Length, Default_::Length(4.0)).spanned(0.0, 64.0),
    // Multiples of the ambient. Past about 8 a glossy surface's
    // reflection of the room rivals the key's own highlight.
    prop(Prop::StudioSweep, Want::Ratio, Default_::Ratio(3.0)).spanned(0.0, 8.0),
    prop(Prop::StudioFloor, Want::Ratio, Default_::Ratio(0.2)).spanned(0.0, 4.0),
    // 0 is a black flag behind the camera, and a polished flat face
    // goes black with it.
    prop(Prop::StudioCard, Want::Ratio, Default_::Ratio(1.0)).spanned(0.0, 4.0),
    // Negative brings the sweep over the camera, and every flat face
    // into it.
    prop(Prop::StudioHorizon, Want::Angle, Default_::Angle(12.0, Unit::Deg)).spanned(-45.0, 45.0),
    prop(Prop::Normalize, Want::Bool, Default_::Bool(false)),
];

/// The words a place wanting `want` takes, as words rather than names
/// bound to something: a closed set's, and those of a place that takes a
/// word or a form, `radial` or `linear(30deg)`. None for any other.
pub fn words(want: Want) -> &'static [&'static str] {
    match want {
        Want::OneOf(words) => words,
        Want::Profile => &["flat", "dome"],
        Want::Grain => &["radial", "linear"],
        Want::Motion | Want::Edge => &["none"],
        _ => &[],
    }
}

/// A material's fields. `doc.rs::prepare` reads these with a `match` today.
///
/// Each number is a fraction or has a span, which the element page's
/// material sliders run over: a fraction's want, a ratio, does not say it
/// is one, as a colour function's (`env::colour_function`) does not.
pub const MATERIAL: &[PropSpec] = &[
    prop(Prop::Roughness, Want::Ratio, Default_::Ratio(0.5)).fraction(),
    prop(Prop::Metallic, Want::Ratio, Default_::Ratio(0.0)).fraction(),
    prop(Prop::Specular, Want::Ratio, Default_::Ratio(0.5)).fraction(),
    prop(Prop::Anisotropy, Want::Ratio, Default_::Ratio(0.0)).fraction(),
    prop(Prop::Grain, Want::Grain, Default_::Name("linear")),
    prop(Prop::Clearcoat, Want::Ratio, Default_::Ratio(0.0)).fraction(),
    prop(Prop::ClearcoatRoughness, Want::Ratio, Default_::Ratio(0.08)).fraction(),
    prop(Prop::Sheen, Want::Ratio, Default_::Ratio(0.0)).fraction(),
    prop(Prop::SheenRoughness, Want::Ratio, Default_::Ratio(0.5)).fraction(),
    prop(Prop::Texture, Want::OneOf(PATTERNS), Default_::Name("none")),
    prop(Prop::TextureScale, Want::Length, Default_::Length(4.0)).spanned(1.0, 24.0),
    prop(Prop::TextureRelief, Want::Length, Default_::Length(0.0)).spanned(0.0, 2.0),
    prop(Prop::TextureTone, Want::Ratio, Default_::Ratio(0.0)).spanned(0.0, 0.5),
    prop(Prop::TextureGloss, Want::Ratio, Default_::Ratio(0.0)).spanned(0.0, 0.5),
    prop(Prop::TextureStretch, Want::Ratio, Default_::Ratio(24.0)).spanned(1.0, 64.0),
    prop(Prop::TextureDetail, Want::Ratio, Default_::Ratio(0.5)).fraction(),
    prop(Prop::TextureSeed, Want::Int, Default_::Ratio(0.0)).spanned(0.0, 64.0),
];

/// A finish's three fields.
///
/// `props::finish_record` matches these by hand, and `Value::field` answers to
/// two of the three -- `theme.bg_panel.material` is an error today while
/// `finish = { material = ... }` is not. Written down once, that asymmetry has
/// nowhere to hide.
pub const FINISH: &[PropSpec] = &[
    prop(Prop::Albedo, Want::Albedo, Default_::None),
    prop(Prop::Emission, Want::Colour, Default_::None),
    prop(Prop::Material, Want::Material, Default_::None),
];

/// The scene, which is a block rather than an element and has a vocabulary
/// all the same.
///
/// It lays out its children and it paints, so it reads what a `stack` reads
/// bar what a root has nowhere to put. It fills the viewport, so nothing
/// sizes or places it among siblings it does not have; it is not a rounded
/// rect; it is always shown; and nothing routes a gesture to it or announces
/// it. `dim` it keeps, turning the whole picture down. `size` is required, being the viewport the host opens at.
/// `fill` is its own: laid out in the host's window rather than at `size`,
/// which is then the size where there is no window.
pub const SCENE: ElementSpec = ElementSpec {
    name: "scene",
    reads: Reads::Without(&[
        Prop::W,
        Prop::H,
        Prop::MinW,
        Prop::MinH,
        Prop::MaxW,
        Prop::MaxH,
        Prop::At,
        Prop::Pin,
        Prop::PinX,
        Prop::Margin,
        Prop::Grow,
        Prop::Shrink,
        Prop::Basis,
        Prop::AlignSelf,
        Prop::Aspect,
        Prop::Square,
        Prop::PlaceX,
        Prop::PlaceY,
        Prop::Visible,
        Prop::Radius,
        Prop::Border,
        Prop::Role,
        Prop::Label,
        Prop::Readout,
        Prop::Steps,
        Prop::Travel,
        Prop::Wheel,
        Prop::Strokable,
        Prop::Cursor,
        Prop::Enabled,
        Prop::Id,
        Prop::Bind,
        Prop::Seed,
    ]),
    own: &[prop(Prop::Fill, Want::Bool, Default_::Bool(false))],
    overrides: &[prop(Prop::Size, Want::Pair, Default_::Required { say: "declares its `size`", because: "`scene { size = (840px, 340px) }`" })],
};

/// Where a [`Prop`] sits in [`COMMON`], or [`NOT_COMMON`].
///
/// The whole point of interning: "is this one of the common properties, and
/// which" is an indexed load rather than a walk down a table of names.
const NOT_COMMON: u8 = u8::MAX;

const COMMON_INDEX: [u8; Prop::ALL.len()] = {
    let mut table = [NOT_COMMON; Prop::ALL.len()];
    let mut i = 0;
    while i < COMMON.len() {
        table[COMMON[i].name as usize] = i as u8;
        i += 1;
    }
    table
};

/// The spec for an element, by name, or for the scene.
pub fn element_spec(name: &str) -> Option<&'static ElementSpec> {
    match name {
        "scene" => Some(&SCENE),
        _ => ELEMENTS.iter().find(|e| e.name == name),
    }
}

/// One element's answers to [`ElementSpec::prop`], worked out once.
///
/// A builder asks its element some forty properties a frame, and each
/// question walks the element's `reads` and `overrides`; this makes each
/// answer one indexed load instead.
pub struct Table {
    pub spec: &'static ElementSpec,
    /// Where each [`Prop`] sits in `props`, or [`NOT_COMMON`] where the
    /// element does not have it.
    at: [u8; Prop::ALL.len()],
    props: Vec<PropSpec>,
}

impl Table {
    fn of(spec: &'static ElementSpec) -> Table {
        let props = spec.props();
        let mut at = [NOT_COMMON; Prop::ALL.len()];
        // The first wins, as in `ElementSpec::prop`, where a common property
        // shadows an own one of the same name.
        for (i, p) in props.iter().enumerate().rev() {
            at[p.name as usize] = u8::try_from(i).expect("an element has fewer than 255 properties");
        }
        Table { spec, at, props }
    }

    /// What the schema says one property of this element is.
    pub fn prop(&self, name: Prop) -> Option<PropSpec> {
        let i = self.at[name as usize];
        (i != NOT_COMMON).then(|| self.props[i as usize])
    }
}

static TABLES: std::sync::LazyLock<Vec<Table>> =
    std::sync::LazyLock::new(|| std::iter::once(&SCENE).chain(ELEMENTS).map(Table::of).collect());

/// The table for an element, by name, or for the scene.
pub fn element_table(name: &str) -> Option<&'static Table> {
    TABLES.iter().find(|t| t.spec.name == name)
}

impl ElementSpec {
    /// Every property this element understands: the common ones, with its own
    /// overrides applied, plus the ones only it has.
    pub fn props(&self) -> Vec<PropSpec> {
        let mut out: Vec<PropSpec> = COMMON
            .iter()
            .filter(|c| self.understands(c.name))
            .map(|c| *self.overrides.iter().find(|o| o.name == c.name).unwrap_or(c))
            .collect();
        out.extend(self.own.iter().copied());
        out
    }

    fn understands(&self, name: Prop) -> bool {
        match self.reads {
            Reads::All => true,
            Reads::Without(names) => !names.contains(&name),
            Reads::Only(names) => names.contains(&name),
        }
    }

    /// Every name this element accepts, sorted, for an error's `available:`.
    pub fn names(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = self.props().iter().map(|p| p.name.name()).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    /// What the schema says one property of this element is.
    ///
    /// This runs some fifty times per element built, so it is an index into
    /// [`COMMON`] and two walks over slices that are usually empty, rather
    /// than the search over every name it was when a name was a string.
    pub fn prop(&self, name: Prop) -> Option<PropSpec> {
        if self.understands(name) {
            let i = COMMON_INDEX[name as usize];
            if i != NOT_COMMON {
                return match self.overrides.iter().find(|o| o.name == name) {
                    Some(o) => Some(*o),
                    None => Some(COMMON[i as usize]),
                };
            }
        }
        self.own.iter().find(|p| p.name == name).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Document;
    use fairlightui_core::text::FixedMetrics;

    /// A literal this `Want` accepts, for generating a document to try.
    fn sample(w: Want) -> &'static str {
        match w {
            Want::Ratio | Want::Payload => "0.5",
            Want::LineWeight | Want::Int => "2",
            Want::Length | Want::Dim | Want::Edges | Want::Corners => "4px",
            Want::Angle => "30deg",
            Want::Duration => "150ms",
            Want::Motion => "spring(150ms)",
            Want::Pair => "(4px, 4px)",
            Want::Str => "\"x\"",
            Want::Bool => "true",
            Want::Colour | Want::Albedo => "#3f3f3f",
            Want::Material => "matte_plastic",
            Want::Grain => "radial",
            Want::Finish => "theme.bg_panel",
            Want::Outline => "(1px, theme.bg_panel)",
            Want::Ident => "thing",
            Want::OneOf(names) => names[0],
            Want::Profile => "dome",
            Want::Edge => "none",
            // The first of the children `document_for` gives a container.
            Want::Carve => "{ by = kid }",
            Want::Travel => "vertical(20px)",
            Want::Extent => "own",
            Want::List => "[0.5]",
            Want::Animates => "[elevation]",
            Want::Slot | Want::Refused(_) => "model.x",
        }
    }

    fn literal(p: &PropSpec) -> &'static str {
        match p.name {
            Prop::D => "\"M 0,0 L 1,1\"",
            Prop::Lines | Prop::Steps | Prop::Seed => "2",
            Prop::Name => "\"rocket\"",
            _ => sample(p.want),
        }
    }

    /// A document holding one element, with `extra` written into it.
    ///
    /// The required properties are always supplied, since their absence is a
    /// different complaint and would mask the one being looked for.
    fn document_for(spec: &ElementSpec, extra: &str) -> String {
        let mut props = String::new();
        for p in spec.props() {
            // `d` is a prefix of `dim`, so the name is compared whole.
            let written = extra.split(' ').next().unwrap_or("");
            if matches!(p.default, Default_::Required { .. }) && written != p.name.name() {
                props.push_str(&format!("{} = {}; ", p.name, literal(&p)));
            }
        }
        // A `path` draws with a fill or a stroke and needs one of them.
        if spec.name == "path" && !extra.contains("stroke") && !extra.contains("fill") {
            props.push_str("fill = theme.bg_panel; ");
        }
        // A field is bound, to a slot that holds text, and needs an id.
        if spec.name == "field" {
            if !extra.starts_with("id ") {
                props.push_str("id = f; ");
            }
            props.push_str("bind = model.s; ");
        }
        // A container gets two children, so that `gap`, `align`, `justify`
        // and `padding` have something to act on: with an empty body they all
        // draw the same whatever they are set to, and a test comparing two
        // pictures would be comparing two blank ones. The first has an id for
        // a `carve` to name.
        let kids = match spec.name {
            "row" | "column" | "stack" => {
                "\n    stack { id = kid; w = 10px; h = 10px; finish = theme.bg_panel }\n    \
                 stack { w = 10px; h = 10px; finish = theme.bg_panel }\n  "
            }
            _ => "",
        };
        format!(
            "model {{ x: number = 0.5\n s: str = \"\" }}\nscene {{ size = (100px, 100px)\n  \
             {} {{ {props}{extra}{kids} }} }}\n",
            spec.name
        )
    }

    /// Parse and evaluate strictly, returning whatever went wrong.
    ///
    /// Strict because most of what these tests are about is now repaired and
    /// reported rather than refused: a property the element does not have is
    /// dropped and drawn without, which is the right answer for a viewer and
    /// no answer at all for a test asking whether it was noticed.
    fn complaint(src: &str) -> Option<String> {
        let doc = match Document::parse_strict("t.fui", src) {
            Ok(d) => d,
            Err(e) => return Some(e),
        };
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).err()
    }

    /// Every element `build.rs` dispatches to has a spec, in the same order.
    #[test]
    fn the_elements_are_the_same_elements() {
        let declared: Vec<&str> = ELEMENTS.iter().map(|e| e.name).collect();
        assert_eq!(declared, crate::build::ELEMENTS, "the two lists have drifted");
    }

    /// No element declares a name twice.
    #[test]
    fn a_vocabulary_holds_each_name_once() {
        for spec in ELEMENTS {
            let names = spec.names();
            let mut all: Vec<&str> = spec.props().iter().map(|p| p.name.name()).collect();
            all.sort_unstable();
            assert_eq!(all.len(), names.len(), "`{}` declares a name twice", spec.name);
        }
    }

    /// A name and its id are the same thing written two ways.
    #[test]
    fn a_property_round_trips_through_its_name() {
        for p in Prop::ALL {
            assert_eq!(Prop::from_name(p.name()), Some(*p), "`{p}` does not read back");
        }
    }

    /// The table the whole interning rests on.
    ///
    /// A duplicate in [`COMMON`] would not fail to compile: the later entry
    /// would take the earlier one's slot and the earlier one would be
    /// unreachable, which is a property silently reading as something else.
    #[test]
    fn every_common_property_is_at_its_own_index() {
        for (i, p) in COMMON.iter().enumerate() {
            assert_eq!(
                COMMON_INDEX[p.name as usize], i as u8,
                "`{}` is not at its own index, so it is in `COMMON` twice",
                p.name
            );
        }
        for p in Prop::ALL {
            let i = COMMON_INDEX[*p as usize];
            assert!(
                i == NOT_COMMON || COMMON[i as usize].name == *p,
                "`{p}` indexes a different property"
            );
        }
    }

    #[test]
    fn an_elements_table_answers_as_its_spec_does() {
        for spec in std::iter::once(&SCENE).chain(ELEMENTS) {
            let table = element_table(spec.name).expect("every element has a table");
            for p in Prop::ALL {
                assert_eq!(table.prop(*p), spec.prop(*p), "`{}` and `{p}`", spec.name);
            }
        }
    }

    /// The enum is the vocabulary, not a second one beside it.
    ///
    /// A name here that no table declares is a name no document can write and
    /// no reader can read -- the same knowledge written twice, which is what
    /// this file exists to stop.
    #[test]
    fn every_property_is_declared_by_some_table() {
        let declared: Vec<Prop> = COMMON
            .iter()
            .chain(LIGHTING)
            .chain(MATERIAL)
            .chain(FINISH)
            .chain(SCENE.own.iter().chain(SCENE.overrides))
            .chain(ELEMENTS.iter().flat_map(|e| e.own.iter().chain(e.overrides)))
            .map(|p| p.name)
            .collect();
        for p in Prop::ALL {
            assert!(declared.contains(p), "`{p}` is a name no table declares");
        }
    }

    /// A name the schema does not declare is refused, and the refusal lists
    /// the names it does.
    #[test]
    fn a_name_the_schema_does_not_declare_is_refused() {
        for spec in ELEMENTS {
            let src = document_for(spec, "nonesuch = 1");
            let e = complaint(&src)
                .unwrap_or_else(|| panic!("`{}` accepted `nonesuch`:\n{src}", spec.name));
            assert!(e.contains("has no property `nonesuch`"), "`{}`: {e}", spec.name);
            // And the available list is the schema's, so it cannot contain the
            // name it just refused.
            assert!(!e.contains("available: nonesuch"), "{e}");
        }
    }

    /// An override replaces a common property rather than adding one.
    #[test]
    fn an_override_names_a_common_property() {
        for spec in ELEMENTS {
            for o in spec.overrides {
                assert!(
                    COMMON.iter().any(|c| c.name == o.name),
                    "`{}` overrides `{}`, which is not common",
                    spec.name,
                    o.name
                );
                assert!(
                    !spec.own.iter().any(|p| p.name == o.name),
                    "`{}` both owns and overrides `{}`",
                    spec.name,
                    o.name
                );
            }
        }
    }

    /// `props()` applies the overrides, which is the only reason it exists.
    #[test]
    fn an_override_wins_over_the_common_reading() {
        let text = element_spec("text").expect("`text`");
        // A box on a container, the type size on a `text`.
        assert_eq!(text.prop(Prop::Size).unwrap().want, Want::Length);
        assert_eq!(COMMON.iter().find(|p| p.name == Prop::Size).unwrap().want, Want::Pair);
        // The glyphs on a leaf, the children on a container.
        assert_eq!(text.prop(Prop::Align).unwrap().want, Want::OneOf(TEXT_ALIGNS));
        assert_eq!(element_spec("row").unwrap().prop(Prop::Align).unwrap().want, Want::OneOf(ALIGNS));
    }

    /// No element requires an `id`.
    ///
    /// The four that did were the Rust controls, which are components now:
    /// a box made a control by `bind` takes an id or not, and a component
    /// with state of its own is what must have one, which is `doc.rs`'s rule
    /// rather than this table's.
    #[test]
    fn no_element_requires_an_id() {
        let required: Vec<&str> = ELEMENTS
            .iter()
            .filter(|e| matches!(e.prop(Prop::Id).map(|p| p.default), Some(Default_::Required { .. })))
            .map(|e| e.name)
            .collect();
        assert!(required.is_empty(), "{required:?}");
    }

    /// Only a property with nowhere to fall back to is required.
    #[test]
    fn a_required_property_has_no_default_to_take() {
        for spec in ELEMENTS {
            for p in spec.props() {
                if !matches!(p.default, Default_::Required { .. }) {
                    continue;
                }
                assert!(
                    // An icon's name is which icon it is; there is no icon to
                    // draw by default.
                    matches!(p.name, Prop::Id | Prop::Content | Prop::D | Prop::Data | Prop::Name),
                    "`{}`.`{}` is required; is there really no default?",
                    spec.name,
                    p.name
                );
            }
        }
    }

    /// A finish is three fields, and two of them are readable off one.
    ///
    /// `Value::field` answers to `albedo` and `emission` and not to
    /// `material`, which is an asymmetry with `finish = { material = ... }`
    /// and has nowhere to hide once the three are written down together.
    #[test]
    fn a_finish_is_three_fields() {
        let declared: Vec<&str> = FINISH.iter().map(|p| p.name.name()).collect();
        assert_eq!(declared, ["albedo", "emission", "material"]);
    }

    /// The rig and a material declare what they read.
    ///
    /// Nothing exposes these lists yet -- `doc.rs` matches on them inline --
    /// so this pins the count and the names against the note each error
    /// prints, which is the only form they take today.
    #[test]
    fn the_rig_and_a_material_declare_their_fields() {
        let rig: Vec<&str> = LIGHTING.iter().map(|p| p.name.name()).collect();
        assert_eq!(rig.len(), 20);
        assert_eq!(rig[0], "key_azimuth");
        assert_eq!(rig[rig.len() - 1], "normalize");

        let mat: Vec<&str> = MATERIAL.iter().map(|p| p.name.name()).collect();
        assert_eq!(
            mat,
            [
                "roughness",
                "metallic",
                "specular",
                "anisotropy",
                "grain",
                "clearcoat",
                "clearcoat_roughness",
                "sheen",
                "sheen_roughness",
                "texture",
                "texture_scale",
                "texture_relief",
                "texture_tone",
                "texture_gloss",
                "texture_stretch",
                "texture_detail",
                "texture_seed",
            ]
        );
    }

    // -- what the schema found ---------------------------------------------

    /// Every property an element declares, it accepts.
    ///
    /// This was an inventory of 255 pairs that were advertised and silently
    /// ignored, because `unused` asked which names a getter had touched: a
    /// widget advertised the whole layout vocabulary and read four of it, and
    /// a `radius` behind an `if` came back as a property the element did not
    /// have. Both are gone -- the widgets declare what they read, and the two
    /// conditional reads happen whether or not the value is used -- so the
    /// number to assert is zero.
    #[test]
    fn every_declared_property_is_one_the_element_accepts() {
        let mut refused = Vec::new();
        for spec in ELEMENTS {
            for p in spec.props() {
                // `bind` and `value` are the document's business, not the
                // element's, and `Refused` is a name the element answers for
                // by saying it has none.
                if matches!(p.want, Want::Slot | Want::Payload | Want::Refused(_)) {
                    continue;
                }
                // `animates` qualifies the `transition` beside it, and alone is
                // a mistake of its own.
                let written = match p.name {
                    Prop::Animates => "transition = spring(100ms); animates = [elevation]".to_string(),
                    _ => format!("{} = {}", p.name, literal(&p)),
                };
                let src = document_for(spec, &written);
                if let Some(e) = complaint(&src) {
                    assert!(
                        e.contains("has no property"),
                        "`{}`.`{}` failed for another reason:\n{e}\n{src}",
                        spec.name,
                        p.name
                    );
                    refused.push(format!("{}.{}", spec.name, p.name));
                }
            }
        }
        assert_eq!(refused, Vec::<String>::new(), "declared and not accepted");
    }


    /// The declared default is the value the element takes when the property
    /// is absent.
    ///
    /// Writing the default out by hand and leaving it out must draw the same
    /// picture. Nothing checked this when the schema was transcribed from the
    /// `unwrap_or` at each call site, and nothing else can: a default lands in
    /// a `Style`, a `Relief` or a widget's own spec, so there is no one place
    /// to read it back from -- but the display list is downstream of all
    /// three.
    #[test]
    fn writing_a_default_is_the_same_as_leaving_it_out() {
        let mut checked = 0;
        // Properties this harness cannot see move, listed rather than counted
        // as covered. Shrinking it means a better harness, not a better
        // schema.
        let mut blind: Vec<String> = Vec::new();
        for spec in ELEMENTS {
            for p in spec.props() {
                let written = match p.default {
                    Default_::Ratio(v) => crate::value::format_num(v),
                    Default_::Length(v) => format!("{}px", crate::value::format_num(v)),
                    Default_::Bool(v) => v.to_string(),
                    Default_::Str(v) => format!("\"{v}\""),
                    Default_::Name(v) => v.to_string(),
                    // Not a constant, or absent means absent.
                    _ => continue,
                };
                let with = snapshot(&document_for(spec, &format!("{} = {written}", p.name)));
                let without = snapshot(&document_for(spec, ""));
                assert_eq!(
                    with, without,
                    "`{}`.`{}` defaults to `{written}` and does not draw like it",
                    spec.name, p.name
                );

                // The half that was missing: a default that draws like its
                // absence proves nothing unless a *different* value draws
                // differently. Sixty-nine of these pairs could not fail --
                // a `gap` on a stack that overlays, an `align` on the only
                // child of a fill root, a `top_down` on a meter whose level
                // is zero -- so the count above was counting comparisons
                // rather than discriminating ones.
                match other(&p) {
                    // Nothing else to try: the value is the only one there is.
                    None => blind.push(format!("{}.{}", spec.name, p.name)),
                    Some(other) => {
                        let changed =
                            snapshot(&document_for(spec, &format!("{} = {other}", p.name)));
                        match changed == without {
                            true => blind.push(format!("{}.{}", spec.name, p.name)),
                            false => checked += 1,
                        }
                    }
                }
            }
        }
        // Pinned, so the blind spots cannot grow without someone saying so.
        // Six of them are `strokable`, which like `wheel` changes how a
        // control is driven and nothing about how it is drawn. Twelve more
        // went with the widget elements, which are components now. `field`
        // brought fifteen: `text`'s, `live`, which is how it writes, and a
        // `radius` and a `profile` on a field the harness does not paint.
        // Seven are `cursor`, which is what the pointer looks like and not
        // what is drawn, and seven `enabled`, which turns a control off and
        // leaves how that looks to the document. A `field`'s `role` went
        // when it was refused, a field being what it is without one.
        assert_eq!(
            blind.len(),
            95,
            "the harness's blind spots moved:\n{blind:#?}"
        );
        assert!(checked >= 20, "only {checked} defaults were really exercised");
    }

    /// A value that is not the default, for checking the harness can see this
    /// property at all.
    fn other(p: &PropSpec) -> Option<String> {
        Some(match p.default {
            Default_::Ratio(v) => crate::value::format_num(v + 7.0),
            Default_::Length(v) => format!("{}px", crate::value::format_num(v + 7.0)),
            Default_::Bool(v) => (!v).to_string(),
            Default_::Str(_) => "\"zz\"".to_string(),
            Default_::Name(v) => match p.want {
                Want::OneOf(names) => (*names.iter().find(|n| **n != v)?).to_string(),
                Want::Profile => "groove(3px)".to_string(),
                _ => return None,
            },
            _ => return None,
        })
    }

    /// The picture a document draws, for comparing two of them.
    fn snapshot(src: &str) -> String {
        let doc = Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}\n{src}"));
        let mut m = FixedMetrics::default();
        doc.scene(0.0, &mut m).unwrap_or_else(|e| panic!("{e}\n{src}")).display.snapshot()
    }

    /// The rig's declared defaults are the rig a document without a `lighting`
    /// block gets.
    ///
    /// Two tables of the same numbers, so they drift: this one said
    /// `key_intensity` was `1.0509` where `Lighting::STUDIO` says
    /// `1.0509038`, and nothing noticed.
    #[test]
    fn the_rigs_defaults_are_the_studio_rig() {
        use fairlightui_core::lighting::Lighting;
        let studio = Lighting::STUDIO;
        let of = |name: &str| match LIGHTING.iter().find(|p| p.name.name() == name).map(|p| p.default) {
            Some(Default_::Ratio(v)) | Some(Default_::Length(v)) => v,
            Some(Default_::Angle(v, _)) => v,
            other => panic!("`{name}` is declared {other:?}"),
        };
        assert_eq!(of("key_azimuth"), studio.key_azimuth_deg);
        assert_eq!(of("key_elevation"), studio.key_elevation_deg);
        assert_eq!(of("key_intensity"), studio.key_intensity);
        let colour = LIGHTING.iter().find(|p| p.name == Prop::KeyColor).map(|p| p.default);
        assert_eq!(colour, Some(Default_::Colour(studio.key_color)));
        assert_eq!(of("key_softness"), studio.key_softness_deg);
        assert_eq!(of("shadow_strength"), studio.shadow_strength);
        assert_eq!(of("ambient"), studio.ambient);
        assert_eq!(of("exposure"), studio.exposure);
        assert_eq!(of("specular"), studio.specular);
        assert_eq!(of("relief"), studio.relief);
        assert_eq!(of("ao_strength"), studio.ao_strength);
        assert_eq!(of("ao_radius"), studio.ao_radius);
        assert_eq!(of("bloom_strength"), studio.bloom_strength);
        assert_eq!(of("bloom_threshold"), studio.bloom_threshold);
        assert_eq!(of("bloom_radius"), studio.bloom_radius);
        assert_eq!(of("studio_sweep"), studio.studio_sweep);
        assert_eq!(of("studio_floor"), studio.studio_floor);
        assert_eq!(of("studio_card"), studio.studio_card);
        assert_eq!(of("studio_horizon"), studio.studio_horizon_deg);
    }
}
