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
//! Nothing reads this yet. It is asserted against `build.rs` by the tests
//! below, which is the whole of its job until the readers are moved onto it.
//! See `botdocs/proposal-static-check.md`.

use crate::unit::Unit;

/// What a property accepts.
///
/// Not a type: several of these admit more than one, and `Edges` admits one,
/// two or four of a type. It is what the author is told when they get it
/// wrong, so it is spelled in the language's terms rather than in `Value`'s.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Want {
    /// A number with no unit: a share, a ratio, a weight, a multiplier.
    Ratio,
    /// A length in pixels, and only pixels.
    Length,
    /// A length the layout resolves: pixels or a percentage of the parent.
    Dim,
    /// An angle, however it is written: `55deg` or `1.5rad`.
    Angle,
    /// One or two of [`Want::Dim`], for `size`, `at` and `pin_x`.
    Pair,
    /// One, two or four lengths.
    Edges,
    Str,
    Bool,
    /// A quantity of light, and nothing about what it is for. Legal only
    /// inside a finish, which is the thing that says which term it is.
    Colour,
    /// A name from the material table.
    Material,
    /// `radial` or `linear(angle)`.
    Grain,
    /// A range, as `0.01 .. 200` or `-36db .. 36db`.
    Range,
    /// One drawn surface. A bare colour is not one; see `props::opt_finish`.
    Finish,
    /// A width and a finish, which is how a border and a stroke are written.
    Outline,
    /// An identifier, used as an identity rather than read as a word.
    Ident,
    /// A name from a closed set.
    OneOf(&'static [&'static str]),
    /// `flat`, `dome`, `bevel(len)` or `groove(len)`.
    Profile,
    /// `vertical(len | own)` or `horizontal(len | own)`.
    Travel,
    /// A list of anything; what of is the element's business.
    List,
    /// A list of records of a declared shape, as a meter's scale marks are.
    Records(&'static [PropSpec]),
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
    Str(&'static str),
    Range(f32, f32),
    /// A name from the property's own set.
    Name(&'static str),
    /// The layout decides, which is what an unwritten `w` means.
    Layout,
    /// The value the control's `bind` resolved to.
    Binding,
    /// The theme's, which is what an unwritten `accent` or `finish` takes.
    Theme,
}

/// One property.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PropSpec {
    pub name: &'static str,
    pub want: Want,
    pub default: Default_,
}

const fn prop(name: &'static str, want: Want, default: Default_) -> PropSpec {
    PropSpec { name, want, default }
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
    Without(&'static [&'static str]),
    /// Only these. A widget's own properties are nearly all of it.
    Only(&'static [&'static str]),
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

/// One entry on a meter's scale.
pub const MARK: &[PropSpec] = &[
    prop("text", Want::Str, Default_::Required { say: "needs a `text`", because: "" }),
    prop("at", Want::Ratio, Default_::Required { say: "needs an `at`", because: "" }),
];

pub const ALIGNS: &[&str] = &["stretch", "start", "center", "end"];
pub const JUSTIFIES: &[&str] = &["start", "center", "end", "space_between"];
pub const TEXT_ALIGNS: &[&str] = &["left", "center", "right"];
pub const VALIGNS: &[&str] = &["top", "center", "bottom"];
pub const CAPS: &[&str] = &["butt", "round", "square"];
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
pub const COMMON: &[PropSpec] = &[
    prop("w", Want::Dim, Default_::Layout),
    prop("h", Want::Dim, Default_::Layout),
    prop("size", Want::Pair, Default_::Layout),
    prop("min_w", Want::Dim, Default_::Layout),
    prop("min_h", Want::Dim, Default_::Layout),
    prop("max_w", Want::Dim, Default_::Layout),
    prop("max_h", Want::Dim, Default_::Layout),
    prop("at", Want::Pair, Default_::None),
    prop("pin", Want::Edges, Default_::None),
    prop("pin_x", Want::Pair, Default_::None),
    prop("margin", Want::Edges, Default_::None),
    prop("padding", Want::Edges, Default_::None),
    prop("gap", Want::Length, Default_::Length(0.0)),
    prop("align", Want::OneOf(ALIGNS), Default_::Name("stretch")),
    prop("justify", Want::OneOf(JUSTIFIES), Default_::Name("start")),
    prop("grow", Want::Ratio, Default_::Ratio(0.0)),
    prop("shrink", Want::Ratio, Default_::Ratio(0.0)),
    prop("wrap", Want::Bool, Default_::Bool(false)),
    prop("aspect", Want::Ratio, Default_::None),
    prop("square", Want::Bool, Default_::Bool(false)),
    prop("place_x", Want::Ratio, Default_::None),
    prop("place_y", Want::Ratio, Default_::None),
    prop("clip", Want::Bool, Default_::Bool(false)),
    prop("visible", Want::Bool, Default_::Bool(true)),
    prop("finish", Want::Finish, Default_::None),
    prop("radius", Want::Length, Default_::Length(0.0)),
    prop("border", Want::Outline, Default_::None),
    prop("elevation", Want::Length, Default_::Length(0.0)),
    prop("profile", Want::Profile, Default_::Name("flat")),
    prop("dim", Want::Ratio, Default_::Ratio(1.0)),
    prop("role", Want::OneOf(ROLES), Default_::Name("none")),
    prop("label", Want::Str, Default_::None),
    prop("travel", Want::Travel, Default_::None),
    prop("wheel", Want::Ratio, Default_::Ratio(0.0)),
    prop("id", Want::Ident, Default_::None),
    prop("bind", Want::Slot, Default_::None),
];

// ---------------------------------------------------------------------------
// The elements
// ---------------------------------------------------------------------------

/// `build.rs`'s `ELEMENTS`, in the same order.
pub const ELEMENTS: &[ElementSpec] = &[
    element("row", Reads::All, &[], &[]),
    element("column", Reads::All, &[], &[]),
    element("stack", Reads::All, &[], &[]),
    element(
        "text",
        Reads::Without(&["radius", "border"]),
        &[
            prop("content", Want::Str, Default_::Required { say: "needs something to say", because: "" }),
            prop("weight", Want::Ratio, Default_::Ratio(400.0)),
            prop("tracking", Want::Length, Default_::Length(0.0)),
            prop("valign", Want::OneOf(VALIGNS), Default_::Name("top")),
        ],
        &[
            // The type size, not the box: a `text` that wants a box says `w`.
            prop("size", Want::Length, Default_::Length(12.0)),
            // Where the glyphs sit, a leaf having no children to place.
            prop("align", Want::OneOf(TEXT_ALIGNS), Default_::Name("left")),
        ],
    ),
    element(
        "path",
        Reads::Without(&["radius", "border"]),
        &[
            prop("d", Want::Str, Default_::Required { say: "needs a `d`", because: "" }),
            prop("fill", Want::Finish, Default_::None),
            prop("stroke", Want::Outline, Default_::None),
            prop("cap", Want::OneOf(CAPS), Default_::Name("butt")),
        ],
        &[prop(
            "finish",
            Want::Refused("a `path` is painted by `fill` and `stroke`, not `finish`"),
            Default_::None,
        )],
    ),
    element("columns", Reads::Without(&["radius", "border"]), &[prop("data", Want::List, Default_::Required { say: "needs `data`", because: "" })], &[]),
    element("panel", Reads::Without(&[
            "finish", "radius", "border", "elevation", "profile", "dim",
            "role", "label", "travel", "wheel", "id",
        ]), &[prop("inset", Want::Bool, Default_::Bool(false))], &[]),
    element(
        "knob",
        Reads::Only(&["size", "label", "id", "bind"]),
        &[
            prop("accent", Want::Finish, Default_::Theme),
            prop("value", Want::Ratio, Default_::Binding),
            prop("range", Want::Range, Default_::Range(0.0, 1.0)),
        ],
        &[
            prop("id", Want::Ident, Default_::Required { say: "needs an `id`", because: "the id is what a gesture holds onto while the display list is rebuilt" }),
            prop("label", Want::Str, Default_::Str("")),
            prop("size", Want::Length, Default_::Length(100.0)),
        ],
    ),
    element(
        "slider",
        Reads::Only(&["label", "id", "bind"]),
        &[
            prop("unit", Want::Str, Default_::Str("")),
            prop("value", Want::Ratio, Default_::Binding),
            prop("range", Want::Range, Default_::Range(0.0, 1.0)),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[
            prop("id", Want::Ident, Default_::Required { say: "needs an `id`", because: "the id is what a gesture holds onto while the display list is rebuilt" }),
            prop("label", Want::Str, Default_::Str("")),
        ],
    ),
    element(
        "response_slider",
        Reads::Only(&["id", "bind"]),
        &[
            prop("value", Want::Ratio, Default_::Binding),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[prop("id", Want::Ident, Default_::Required { say: "needs an `id`", because: "the id is what a gesture holds onto while the display list is rebuilt" })],
    ),
    element(
        "meter",
        Reads::Only(&["bind"]),
        &[
            prop("accent", Want::Finish, Default_::Theme),
            prop("level", Want::Ratio, Default_::Ratio(0.0)),
            prop("top_down", Want::Bool, Default_::Bool(false)),
            prop("width", Want::Length, Default_::Length(24.0)),
        ],
        &[],
    ),
    element(
        "stereo_meter",
        Reads::Only(&["label", "bind"]),
        &[
            prop("accent", Want::Finish, Default_::Theme),
            prop("left", Want::Ratio, Default_::Ratio(0.0)),
            prop("right", Want::Ratio, Default_::Ratio(0.0)),
            prop("top_down", Want::Bool, Default_::Bool(false)),
            prop("marks", Want::Records(MARK), Default_::None),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[prop("label", Want::Str, Default_::Str(""))],
    ),
    element(
        "button",
        Reads::Only(&["label", "id", "bind"]),
        &[
            prop("value", Want::Payload, Default_::None),
            prop("active", Want::Bool, Default_::None),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[
            prop("id", Want::Ident, Default_::Required { say: "needs an `id`", because: "the id is what a gesture holds onto while the display list is rebuilt" }),
            prop("label", Want::Str, Default_::Str("")),
        ],
    ),
    element(
        "heading",
        Reads::Only(&["size", "finish", "bind"]),
        &[
            prop("content", Want::Str, Default_::Required { say: "needs something to say", because: "" }),
            prop("tracking", Want::Length, Default_::Length(1.0)),
        ],
        &[prop("size", Want::Length, Default_::Length(9.0))],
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
pub const LIGHTING: &[PropSpec] = &[
    prop("key_azimuth", Want::Angle, Default_::Angle(-25.0, Unit::Deg)),
    prop("key_elevation", Want::Angle, Default_::Angle(55.0, Unit::Deg)),
    prop("key_intensity", Want::Ratio, Default_::Ratio(1.0509038)),
    prop("ambient", Want::Ratio, Default_::Ratio(0.14)),
    prop("exposure", Want::Ratio, Default_::Ratio(1.0)),
    prop("specular", Want::Ratio, Default_::Ratio(1.0)),
    prop("relief", Want::Ratio, Default_::Ratio(1.0)),
    prop("ao_strength", Want::Ratio, Default_::Ratio(0.7)),
    prop("ao_radius", Want::Length, Default_::Length(2.3)),
    prop("bloom_strength", Want::Ratio, Default_::Ratio(0.11)),
    prop("bloom_threshold", Want::Ratio, Default_::Ratio(1.0)),
    prop("bloom_radius", Want::Length, Default_::Length(16.0)),
    prop("normalize", Want::Bool, Default_::Bool(false)),
];

/// A material's fields. `doc.rs::prepare` reads these with a `match` today.
pub const MATERIAL: &[PropSpec] = &[
    prop("roughness", Want::Ratio, Default_::Ratio(0.5)),
    prop("metallic", Want::Ratio, Default_::Ratio(0.0)),
    prop("specular", Want::Ratio, Default_::Ratio(0.5)),
    prop("anisotropy", Want::Ratio, Default_::Ratio(0.0)),
    prop("grain", Want::Grain, Default_::Name("none")),
];

/// A finish's three fields.
///
/// `props::finish_record` matches these by hand, and `Value::field` answers to
/// two of the three -- `theme.bg_panel.material` is an error today while
/// `finish = { material = ... }` is not. Written down once, that asymmetry has
/// nowhere to hide.
pub const FINISH: &[PropSpec] = &[
    prop("albedo", Want::Colour, Default_::None),
    prop("emission", Want::Colour, Default_::None),
    prop("material", Want::Material, Default_::None),
];

/// The scene, which is a block rather than an element and has a vocabulary
/// all the same.
///
/// It lays out and it paints, so it reads what a `stack` reads bar the two a
/// root has nowhere to put: it is not a rounded rect, and nothing routes a
/// gesture to it. `size` is required, being the viewport the host opens at.
///
/// Nothing checked this bag at all before it was written down -- the primer's
/// "a typo on the `scene` block is silent", which was true because `unused`
/// was never called on it.
pub const SCENE: ElementSpec = ElementSpec {
    name: "scene",
    reads: Reads::Without(&["radius", "border", "role", "label", "travel", "wheel", "id", "bind"]),
    own: &[],
    overrides: &[prop("size", Want::Pair, Default_::Required { say: "declares its `size`", because: "`scene { size = (840px, 340px) }`" })],
};

/// The spec for an element, by name, or for the scene.
pub fn element_spec(name: &str) -> Option<&'static ElementSpec> {
    match name {
        "scene" => Some(&SCENE),
        _ => ELEMENTS.iter().find(|e| e.name == name),
    }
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

    fn understands(&self, name: &str) -> bool {
        match self.reads {
            Reads::All => true,
            Reads::Without(names) => !names.contains(&name),
            Reads::Only(names) => names.contains(&name),
        }
    }

    /// Every name this element accepts, sorted, for an error's `available:`.
    pub fn names(&self) -> Vec<&'static str> {
        let mut out: Vec<&'static str> = self.props().iter().map(|p| p.name).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    pub fn prop(&self, name: &str) -> Option<PropSpec> {
        if self.understands(name)
            && let Some(c) = COMMON.iter().find(|c| c.name == name)
        {
            return Some(*self.overrides.iter().find(|o| o.name == name).unwrap_or(c));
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
            Want::Length | Want::Dim | Want::Edges => "4px",
            Want::Angle => "30deg",
            Want::Pair => "(4px, 4px)",
            Want::Str => "\"x\"",
            Want::Bool => "true",
            Want::Colour => "#3f3f3f",
            Want::Material => "matte_plastic",
            Want::Grain => "radial",
            Want::Range => "0 .. 1",
            Want::Finish => "theme.bg_panel",
            Want::Outline => "(1px, theme.bg_panel)",
            Want::Ident => "thing",
            Want::OneOf(names) => names[0],
            Want::Profile => "dome",
            Want::Travel => "vertical(20px)",
            Want::List => "[0.5]",
            Want::Records(_) => "[{ text = \"0\", at = 0.5 }]",
            Want::Slot | Want::Refused(_) => "model.x",
        }
    }

    fn literal(p: &PropSpec) -> &'static str {
        match p.name {
            "d" => "\"M 0,0 L 1,1\"",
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
            if matches!(p.default, Default_::Required { .. }) && written != p.name {
                props.push_str(&format!("{} = {}; ", p.name, literal(&p)));
            }
        }
        // A `path` draws with a fill or a stroke and needs one of them.
        if spec.name == "path" && !extra.contains("stroke") && !extra.contains("fill") {
            props.push_str("fill = theme.bg_panel; ");
        }
        // A container gets two children, so that `gap`, `align`, `justify`
        // and `padding` have something to act on: with an empty body they all
        // draw the same whatever they are set to, and a test comparing two
        // pictures would be comparing two blank ones.
        let kids = match spec.name {
            "row" | "column" | "stack" | "panel" => {
                "\n    stack { w = 10px; h = 10px; finish = theme.bg_panel }\n    \
                 stack { w = 10px; h = 10px; finish = theme.bg_panel }\n  "
            }
            _ => "",
        };
        format!(
            "model {{ x = 0.5 }}\nscene {{ size = (100px, 100px)\n  \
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
            let mut all: Vec<&str> = spec.props().iter().map(|p| p.name).collect();
            all.sort_unstable();
            assert_eq!(all.len(), names.len(), "`{}` declares a name twice", spec.name);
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
        assert_eq!(text.prop("size").unwrap().want, Want::Length);
        assert_eq!(COMMON.iter().find(|p| p.name == "size").unwrap().want, Want::Pair);
        // The glyphs on a leaf, the children on a container.
        assert_eq!(text.prop("align").unwrap().want, Want::OneOf(TEXT_ALIGNS));
        assert_eq!(element_spec("row").unwrap().prop("align").unwrap().want, Want::OneOf(ALIGNS));
    }

    /// A control's `id` is required and nothing else's is.
    ///
    /// `build.rs` says this by calling `control_id` in four constructors and
    /// `opt_id` in the rest, which is a fact about four call sites rather
    /// than something a reader can look up.
    #[test]
    fn the_four_controls_require_an_id() {
        let required: Vec<&str> = ELEMENTS
            .iter()
            .filter(|e| matches!(e.prop("id").map(|p| p.default), Some(Default_::Required { .. })))
            .map(|e| e.name)
            .collect();
        assert_eq!(required, ["knob", "slider", "response_slider", "button"]);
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
                    matches!(p.name, "id" | "content" | "d" | "data"),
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
        let declared: Vec<&str> = FINISH.iter().map(|p| p.name).collect();
        assert_eq!(declared, ["albedo", "emission", "material"]);
    }

    /// The rig and a material declare what they read.
    ///
    /// Nothing exposes these lists yet -- `doc.rs` matches on them inline --
    /// so this pins the count and the names against the note each error
    /// prints, which is the only form they take today.
    #[test]
    fn the_rig_and_a_material_declare_their_fields() {
        let rig: Vec<&str> = LIGHTING.iter().map(|p| p.name).collect();
        assert_eq!(rig.len(), 13);
        assert_eq!(rig[0], "key_azimuth");
        assert_eq!(rig[rig.len() - 1], "normalize");

        let mat: Vec<&str> = MATERIAL.iter().map(|p| p.name).collect();
        assert_eq!(mat, ["roughness", "metallic", "specular", "anisotropy", "grain"]);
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
                let src = document_for(spec, &format!("{} = {}", p.name, literal(&p)));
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
                    Default_::Range(a, b) => format!(
                        "{} .. {}",
                        crate::value::format_num(a),
                        crate::value::format_num(b)
                    ),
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
        assert_eq!(
            blind.len(),
            72,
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
            Default_::Range(a, b) => format!(
                "{} .. {}",
                crate::value::format_num(a - 1.0),
                crate::value::format_num(b + 1.0)
            ),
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
        let of = |name: &str| match LIGHTING.iter().find(|p| p.name == name).map(|p| p.default) {
            Some(Default_::Ratio(v)) | Some(Default_::Length(v)) => v,
            Some(Default_::Angle(v, _)) => v,
            other => panic!("`{name}` is declared {other:?}"),
        };
        assert_eq!(of("key_azimuth"), studio.key_azimuth_deg);
        assert_eq!(of("key_elevation"), studio.key_elevation_deg);
        assert_eq!(of("key_intensity"), studio.key_intensity);
        assert_eq!(of("ambient"), studio.ambient);
        assert_eq!(of("exposure"), studio.exposure);
        assert_eq!(of("specular"), studio.specular);
        assert_eq!(of("relief"), studio.relief);
        assert_eq!(of("ao_strength"), studio.ao_strength);
        assert_eq!(of("ao_radius"), studio.ao_radius);
        assert_eq!(of("bloom_strength"), studio.bloom_strength);
        assert_eq!(of("bloom_threshold"), studio.bloom_threshold);
        assert_eq!(of("bloom_radius"), studio.bloom_radius);
    }
}
