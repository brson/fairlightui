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
    Required,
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

/// One element: the properties it adds, and the common ones it reads
/// differently from everything else.
#[derive(Clone, Copy, Debug)]
pub struct ElementSpec {
    pub name: &'static str,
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
    own: &'static [PropSpec],
    overrides: &'static [PropSpec],
) -> ElementSpec {
    ElementSpec { name, own, overrides }
}

// ---------------------------------------------------------------------------
// The closed sets a name may come from
// ---------------------------------------------------------------------------

/// One entry on a meter's scale.
pub const MARK: &[PropSpec] = &[
    prop("text", Want::Str, Default_::Required),
    prop("at", Want::Ratio, Default_::Required),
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
    prop("wheel", Want::Ratio, Default_::None),
    prop("id", Want::Ident, Default_::None),
    prop("bind", Want::Slot, Default_::None),
];

// ---------------------------------------------------------------------------
// The elements
// ---------------------------------------------------------------------------

/// `build.rs`'s `ELEMENTS`, in the same order.
pub const ELEMENTS: &[ElementSpec] = &[
    element("row", &[], &[]),
    element("column", &[], &[]),
    element("stack", &[], &[]),
    element(
        "text",
        &[
            prop("content", Want::Str, Default_::Required),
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
        &[
            prop("d", Want::Str, Default_::Required),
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
    element("columns", &[prop("data", Want::List, Default_::Required)], &[]),
    element("panel", &[prop("inset", Want::Bool, Default_::Bool(false))], &[]),
    element(
        "knob",
        &[
            prop("accent", Want::Finish, Default_::Theme),
            prop("value", Want::Ratio, Default_::Binding),
            prop("range", Want::Range, Default_::Range(0.0, 1.0)),
        ],
        &[
            prop("id", Want::Ident, Default_::Required),
            prop("label", Want::Str, Default_::Str("")),
            prop("size", Want::Length, Default_::Length(100.0)),
        ],
    ),
    element(
        "slider",
        &[
            prop("unit", Want::Str, Default_::Str("")),
            prop("value", Want::Ratio, Default_::Binding),
            prop("range", Want::Range, Default_::Range(0.0, 1.0)),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[
            prop("id", Want::Ident, Default_::Required),
            prop("label", Want::Str, Default_::Str("")),
        ],
    ),
    element(
        "response_slider",
        &[
            prop("value", Want::Ratio, Default_::Binding),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[prop("id", Want::Ident, Default_::Required)],
    ),
    element(
        "meter",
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
        &[
            prop("accent", Want::Finish, Default_::Theme),
            prop("left", Want::Ratio, Default_::Ratio(0.0)),
            prop("right", Want::Ratio, Default_::Ratio(0.0)),
            prop("top_down", Want::Bool, Default_::Bool(false)),
            prop("marks", Want::Records(MARK), Default_::None),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[],
    ),
    element(
        "button",
        &[
            prop("value", Want::Payload, Default_::None),
            prop("active", Want::Bool, Default_::None),
            prop("scale", Want::Ratio, Default_::Ratio(1.0)),
        ],
        &[
            prop("id", Want::Ident, Default_::Required),
            prop("label", Want::Str, Default_::Str("")),
        ],
    ),
    element(
        "heading",
        &[
            prop("content", Want::Str, Default_::Required),
            prop("tracking", Want::Length, Default_::Length(1.0)),
        ],
        &[prop("size", Want::Length, Default_::Length(9.0))],
    ),
];

// ---------------------------------------------------------------------------
// The blocks that are not elements
// ---------------------------------------------------------------------------

/// The rig. `doc.rs::rig` reads these with three closures of its own today.
pub const LIGHTING: &[PropSpec] = &[
    prop("key_azimuth", Want::Angle, Default_::Angle(-25.0, Unit::Deg)),
    prop("key_elevation", Want::Angle, Default_::Angle(55.0, Unit::Deg)),
    prop("key_intensity", Want::Ratio, Default_::Ratio(1.0509)),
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

/// The spec for an element, by name.
pub fn element_spec(name: &str) -> Option<&'static ElementSpec> {
    ELEMENTS.iter().find(|e| e.name == name)
}

impl ElementSpec {
    /// Every property this element understands: the common ones, with its own
    /// overrides applied, plus the ones only it has.
    pub fn props(&self) -> Vec<PropSpec> {
        let mut out: Vec<PropSpec> = COMMON
            .iter()
            .map(|c| *self.overrides.iter().find(|o| o.name == c.name).unwrap_or(c))
            .collect();
        out.extend(self.own.iter().copied());
        out
    }

    pub fn prop(&self, name: &str) -> Option<PropSpec> {
        self.props().into_iter().find(|p| p.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build;

    /// Every element `build.rs` dispatches to has a spec, in the same order.
    #[test]
    fn the_elements_are_the_same_elements() {
        let declared: Vec<&str> = ELEMENTS.iter().map(|e| e.name).collect();
        assert_eq!(declared, build::ELEMENTS, "the two lists have drifted");
    }

    /// The schema declares exactly the vocabulary `build.rs` advertises.
    ///
    /// Against `build::accepted`, which is the list `unused` measures a
    /// document against, so this cannot pass by agreeing with a copy.
    #[test]
    fn every_element_declares_the_vocabulary_it_advertises() {
        for spec in ELEMENTS {
            let mut declared: Vec<&str> = spec.props().iter().map(|p| p.name).collect();
            declared.sort_unstable();
            let before = declared.len();
            declared.dedup();
            assert_eq!(before, declared.len(), "`{}` declares a name twice", spec.name);

            let advertised = build::accepted(spec.name).expect("an element in the registry");
            assert_eq!(declared, advertised, "`{}`'s vocabulary has drifted", spec.name);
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
            .filter(|e| matches!(e.prop("id").map(|p| p.default), Some(Default_::Required)))
            .map(|e| e.name)
            .collect();
        assert_eq!(required, ["knob", "slider", "response_slider", "button"]);
    }

    /// Only a property with nowhere to fall back to is required.
    #[test]
    fn a_required_property_has_no_default_to_take() {
        for spec in ELEMENTS {
            for p in spec.props() {
                if !matches!(p.default, Default_::Required) {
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

    /// Properties an element advertises and never reads.
    ///
    /// `unused` reports the names no getter touched, which is the wrong
    /// question whenever a getter sits behind a condition: `row { radius }`
    /// is refused as a property `row` does not have, and the error's own
    /// `available:` note lists it. This is the inventory of that bug, pinned
    /// so it cannot grow quietly, and it is what the check pass in
    /// `botdocs/proposal-static-check.md` §1.3 exists to fix.
    ///
    /// The list shrinks to nothing when the readers move onto the schema.
    #[test]
    fn the_properties_that_are_advertised_and_ignored() {
        use crate::Document;
        use fairlightui_core::text::FixedMetrics;

        let sample = |w: Want| match w {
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
        };

        let mut ignored = Vec::new();
        for spec in ELEMENTS {
            for p in spec.props() {
                if matches!(p.want, Want::Slot | Want::Payload | Want::Refused(_)) {
                    continue;
                }
                let mut required = String::new();
                for q in spec.props() {
                    if matches!(q.default, Default_::Required) && q.name != p.name {
                        let v = if q.name == "d" { "\"M 0,0 L 1,1\"" } else { sample(q.want) };
                        required.push_str(&format!("{} = {v}; ", q.name));
                    }
                }
                if spec.name == "path" && p.name != "fill" && p.name != "stroke" {
                    required.push_str("fill = theme.bg_panel; ");
                }
                let v = if p.name == "d" { "\"M 0,0 L 1,1\"" } else { sample(p.want) };
                let src = format!(
                    "model {{ x = 0.5 }}\nscene {{ size = (100px, 100px)\n  \
                     {} {{ {required}{} = {v} }} }}\n",
                    spec.name, p.name
                );
                let complaint = match Document::parse("t.fui", &src) {
                    Err(e) => Some(e),
                    Ok(doc) => {
                        let mut m = FixedMetrics::default();
                        doc.scene(0.0, &mut m).err()
                    }
                };
                if let Some(e) = complaint {
                    assert!(
                        e.contains("has no property"),
                        "`{}`.`{}` failed for another reason:\n{e}\n{src}",
                        spec.name,
                        p.name
                    );
                    ignored.push(format!("{}.{}", spec.name, p.name));
                }
            }
        }

        // Two causes, and they want different fixes.
        //
        // A widget builds its own subtree and reads only its own properties,
        // so it advertises the whole common vocabulary and uses almost none
        // of it: `knob { w = 40px }` is refused by an error that then lists
        // `w` among the available ones. That is the primer's "a widget takes
        // none of the layout properties", and here it is counted.
        //
        // And a property behind a condition is advertised and then reported
        // as unknown when the condition is false: `stack { radius = 4px }`
        // with no `finish` never reaches `corners`.
        assert_eq!(ignored.len(), 255, "the inventory moved:\n{ignored:#?}");

        let has = |s: &str| ignored.iter().any(|x| x == s);

        // Behind a condition, on an element that does read it when painting.
        assert!(has("row.radius") && has("stack.radius"));
        assert!(has("text.border") && has("path.border"));

        // Advertised by a widget that reads none of the layout vocabulary.
        assert!(has("knob.w") && has("meter.padding") && has("button.gap"));

        // And the control that has the fewest of its own reads the fewest.
        assert!(has("response_slider.label"));

        // Properties that really are read, so the count above is not simply
        // every property there is.
        assert!(!has("row.gap") && !has("stack.finish") && !has("knob.size"));
    }
}
