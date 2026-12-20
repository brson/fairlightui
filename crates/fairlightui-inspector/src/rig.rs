//! The lighting rig as the viewer edits it: its fields, its layers, its key
//! colour, and the two ways it is written down.
//!
//! Every table here is the only declaration of what it lists. The sidebar's
//! switches, `--rig` and `--layers`, and what PRINT writes all read them, so
//! a field cannot be named two ways. Nothing here knows about the sidebar's state; that is
//! [`Inspector`](crate::inspector::Inspector).

use fairlightui_core::color::Color;
use fairlightui_core::lighting::Lighting;

/// One layer of the shading chain, switchable on its own.
///
/// Every one of them is a field of the rig rather than something invented
/// here, so this is a control surface for the renderer and not a set of hooks
/// put in for a screenshot. Zeroing is all a switch does, because every one of
/// them is already a magnitude.
pub struct Layer {
    pub label: &'static str,
    /// What the layer contributes, for the caption that says what is missing.
    pub what: &'static str,
    /// Zero what it contributes.
    pub off: fn(&mut Lighting),
}

/// The layers, in the order the switches and `--layers` list them.
///
/// With all six off the frame goes dark rather than flat, because with no key
/// and no ambient there is no light to return and only the things that make
/// their own are left.
pub const LAYERS: [Layer; 6] = [
    Layer { label: "KEY", what: "the directional light", off: |l| l.key_intensity = 0.0 },
    Layer { label: "AMB", what: "the fill that stops a face going black", off: |l| l.ambient = 0.0 },
    Layer { label: "SPEC", what: "the sheen every dielectric has", off: |l| l.specular = 0.0 },
    Layer { label: "RELIEF", what: "normals from the elevation field", off: |l| l.relief = 0.0 },
    Layer {
        label: "AO",
        what: "occlusion in the creases, and the key's shadows",
        off: |l| {
            l.ao_strength = 0.0;
            l.shadow_strength = 0.0;
        },
    },
    Layer { label: "BLOOM", what: "glow past diffuse white", off: |l| l.bloom_strength = 0.0 },
];

/// One flag per entry in [`LAYERS`], `true` for on.
pub type Layers = [bool; LAYERS.len()];

/// `rig` with the layers marked off in `layers` zeroed.
///
/// Zeroing what is in force rather than what the studio rig holds is what lets
/// a switch work without adopting the rig at all: AO off on a document asking
/// for 0.3 is zero, and on again is 0.3.
pub fn switched(layers: &Layers, mut rig: Lighting) -> Lighting {
    for (layer, on) in LAYERS.iter().zip(layers) {
        if !on {
            (layer.off)(&mut rig);
        }
    }
    rig
}

/// One numeric field of the rig, by name.
pub struct Param {
    /// As the `.fui` `lighting` block spells it, so what PRINT writes can be
    /// pasted into a document unedited.
    ///
    /// A test holds this to `fairlightui_lang::schema::LIGHTING`.
    pub name: &'static str,
    pub unit: &'static str,
    pub get: fn(&Lighting) -> f32,
    pub set: fn(&mut Lighting, f32),
}

/// Every numeric field of [`Lighting`], in the language's order.
pub const PARAMS: [Param; 18] = [
    Param {
        name: "key_azimuth",
        unit: "deg",
        get: |l| l.key_azimuth_deg,
        set: |l, v| l.key_azimuth_deg = v,
    },
    Param {
        name: "key_elevation",
        unit: "deg",
        get: |l| l.key_elevation_deg,
        set: |l, v| l.key_elevation_deg = v,
    },
    Param {
        name: "key_intensity",
        unit: "x",
        get: |l| l.key_intensity,
        set: |l, v| l.key_intensity = v,
    },
    Param {
        name: "key_softness",
        unit: "deg",
        get: |l| l.key_softness_deg,
        set: |l, v| l.key_softness_deg = v,
    },
    Param {
        name: "shadow_strength",
        unit: "x",
        get: |l| l.shadow_strength,
        set: |l, v| l.shadow_strength = v,
    },
    Param {
        name: "ambient",
        unit: "x",
        get: |l| l.ambient,
        set: |l, v| l.ambient = v,
    },
    Param {
        name: "exposure",
        unit: "x",
        get: |l| l.exposure,
        set: |l, v| l.exposure = v,
    },
    Param {
        name: "specular",
        unit: "x",
        get: |l| l.specular,
        set: |l, v| l.specular = v,
    },
    Param {
        name: "relief",
        unit: "x",
        get: |l| l.relief,
        set: |l, v| l.relief = v,
    },
    Param {
        name: "ao_strength",
        unit: "x",
        get: |l| l.ao_strength,
        set: |l, v| l.ao_strength = v,
    },
    Param {
        name: "ao_radius",
        unit: "px",
        get: |l| l.ao_radius,
        set: |l, v| l.ao_radius = v,
    },
    Param {
        name: "bloom_strength",
        unit: "x",
        get: |l| l.bloom_strength,
        set: |l, v| l.bloom_strength = v,
    },
    Param {
        name: "bloom_threshold",
        unit: "x",
        get: |l| l.bloom_threshold,
        set: |l, v| l.bloom_threshold = v,
    },
    Param {
        name: "bloom_radius",
        unit: "px",
        get: |l| l.bloom_radius,
        set: |l, v| l.bloom_radius = v,
    },
    Param {
        name: "studio_sweep",
        unit: "x",
        get: |l| l.studio_sweep,
        set: |l, v| l.studio_sweep = v,
    },
    Param {
        name: "studio_floor",
        unit: "x",
        get: |l| l.studio_floor,
        set: |l, v| l.studio_floor = v,
    },
    Param {
        name: "studio_card",
        unit: "x",
        get: |l| l.studio_card,
        set: |l, v| l.studio_card = v,
    },
    Param {
        name: "studio_horizon",
        unit: "deg",
        get: |l| l.studio_horizon_deg,
        set: |l, v| l.studio_horizon_deg = v,
    },
];

/// The index of the field PRINT and `--rig` call `name`.
pub fn param_named(name: &str) -> Option<usize> {
    PARAMS.iter().position(|p| p.name == name)
}

/// The key's colour at its brightest channel's full scale, which is the same
/// light, since only its hue is read, and always fits in a hex literal.
pub fn key_color_shown(rig: &Lighting) -> Color {
    let c = rig.key_color;
    c.scale(1.0 / c.r.max(c.g).max(c.b))
}

/// `#rrggbb`, for a colour already in the eight-bit range.
pub fn hex(c: Color) -> String {
    let [r, g, b, _] = c.to_srgb8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The rig as a `lighting` block, ready to paste into a `.fui`.
pub fn print(rig: &Lighting) -> String {
    let mut s = String::from("lighting {\n");
    for p in &PARAMS {
        // The multiplier `x` is how the table labels a bare number, and the
        // language writes none.
        let unit = if matches!(p.unit, "deg" | "px") { p.unit } else { "" };
        s.push_str(&format!("    {} = {}{}\n", p.name, round((p.get)(rig)), unit));
    }
    // Not a number, so not in the table.
    s.push_str(&format!("    key_color = {}\n", hex(key_color_shown(rig))));
    s.push_str("}\n");
    s
}

/// Three decimals, without the trailing zeros that make a block unreadable.
fn round(v: f32) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() || s == "-" || s == "-0" { "0".to_string() } else { s.to_string() }
}

/// What `--layers` and `--rig` asked for: a transform on whatever rig a scene
/// declares.
///
/// Separate from the inspector because it has to work where there is no
/// sidebar. That is the whole point of the flags: `--png` has no window to put
/// controls in, so a look dialled in by hand is only reproducible in CI if the
/// rig can be stated on a command line. A sidebar is seeded from one of these
/// and then owns the answer itself.
#[derive(Clone, Debug, Default)]
pub struct RigFlags {
    pub layers: Option<Layers>,
    /// An index into [`PARAMS`] and the value asked for, in order given, so a
    /// field named twice takes the last spelling as a shell would.
    pub fields: Vec<(usize, f32)>,
    /// The key's colour, which is not one of [`PARAMS`] because it is not a
    /// number.
    pub key_color: Option<Color>,
}

impl RigFlags {
    /// Read `--layers MASK` and `--rig K=V,...`.
    ///
    /// Returns what could not be understood, as lines for the host to print.
    /// Warnings rather than errors, which is the judgment `--display` already
    /// makes: the usual source of a long flag is a shell history, and a field
    /// renamed last week should not stop the program opening.
    pub fn parse(layers: Option<&str>, rig: Option<&str>) -> (RigFlags, Vec<String>) {
        let mut out = RigFlags::default();
        let mut say = Vec::new();
        if let Some(mask) = layers {
            // One character per switch, so a state can be captured without a
            // display: `--layers 100000` is the key light and nothing else.
            let mut flags = [true; LAYERS.len()];
            if mask.chars().count() != LAYERS.len() {
                say.push(format!(
                    "--layers wants {} characters, one per switch ({}); got {mask:?}",
                    LAYERS.len(),
                    LAYERS.map(|l| l.label).join(" "),
                ));
            }
            for (flag, c) in flags.iter_mut().zip(mask.chars()) {
                *flag = c != '0';
            }
            out.layers = Some(flags);
        }
        for pair in rig.unwrap_or("").split(',').filter(|s| !s.trim().is_empty()) {
            let Some((name, value)) = pair.split_once('=') else {
                say.push(format!("--rig wants name=value pairs; got {pair:?}"));
                continue;
            };
            let (name, value) = (name.trim(), value.trim());
            if name == "key_color" {
                let hex = value.strip_prefix('#').filter(|h| h.len() == 6);
                match hex.and_then(|h| u32::from_str_radix(h, 16).ok()) {
                    Some(0) => say.push("--rig: key_color #000000 is no light; ignoring it".to_string()),
                    Some(v) => out.key_color = Some(Color::hex(v)),
                    None => say.push(format!("--rig: key_color wants #rrggbb; got {value:?}")),
                }
                continue;
            }
            let Some(i) = param_named(name) else {
                say.push(format!("--rig: no rig field named {name:?}"));
                continue;
            };
            // A trailing unit is accepted because PRINT writes one, and what
            // PRINT writes has to be something a person can paste back.
            let digits = value
                .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+'))
                .unwrap_or(value.len());
            let (number, unit) = value.split_at(digits);
            let Ok(v) = number.parse::<f32>() else {
                say.push(format!("--rig: {name} wants a number; got {value:?}"));
                continue;
            };
            if !unit.is_empty() && unit != PARAMS[i].unit {
                say.push(format!("--rig: {name} is in {}, not {unit:?}; taking {v}", PARAMS[i].unit));
            }
            out.fields.push((i, v));
        }
        (out, say)
    }

    /// Whether the flags name any field of the rig, rather than only
    /// switching layers.
    pub fn writes(&self) -> bool {
        !self.fields.is_empty() || self.key_color.is_some()
    }

    /// `rig` with the named fields written.
    pub fn written(&self, mut rig: Lighting) -> Lighting {
        if let Some(c) = self.key_color {
            rig.key_color = c;
        }
        for (i, v) in &self.fields {
            (PARAMS[*i].set)(&mut rig, *v);
        }
        rig
    }

    /// `rig` with the named fields written and the switched layers zeroed.
    pub fn applied(&self, rig: Lighting) -> Lighting {
        let rig = self.written(rig);
        match self.layers {
            Some(layers) => switched(&layers, rig),
            None => rig,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_lang::schema;

    #[test]
    fn every_field_of_the_rig_is_reachable_and_spelled_as_the_language_spells_it() {
        // A field added to `Lighting` and to the language and forgotten here
        // fails, and so does one renamed in either place. That is the property
        // worth having: `--rig` and PRINT cannot drift from the rig they
        // name.
        let ours: Vec<&str> = PARAMS.iter().map(|p| p.name).collect();
        let theirs: Vec<&str> = schema::LIGHTING
            .iter()
            .map(|p| p.name.name())
            // Not a field of the rig: a one-shot rebalance, and a button.
            .filter(|n| *n != "normalize")
            // Not a number, so written apart from the table.
            .filter(|n| *n != "key_color")
            .collect();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn each_layer_switch_zeroes_only_its_own_fields() {
        let all = Lighting::STUDIO;
        let fields = |l: &Lighting| {
            [l.key_intensity, l.ambient, l.specular, l.relief, l.ao_strength, l.shadow_strength, l.bloom_strength]
        };
        // Which of `fields` each layer owns: AO takes the key's shadows too.
        let owns: [&[usize]; 6] = [&[0], &[1], &[2], &[3], &[4, 5], &[6]];
        for (i, own) in owns.iter().enumerate() {
            let mut layers = [true; LAYERS.len()];
            layers[i] = false;
            let after = fields(&switched(&layers, all));
            for (f, (was, now)) in fields(&all).into_iter().zip(after).enumerate() {
                if own.contains(&f) {
                    assert_eq!(now, 0.0, "{} left field {f} on", LAYERS[i].label);
                } else {
                    assert_eq!(now, was, "{} touched field {f}", LAYERS[i].label);
                }
            }
        }
        assert_eq!(switched(&[true; LAYERS.len()], all), all);
    }

    #[test]
    fn what_print_writes_is_a_lighting_block_naming_every_field() {
        let text = print(&Lighting::STUDIO);
        assert!(text.starts_with("lighting {\n"), "{text}");
        assert!(text.ends_with("}\n"), "{text}");
        for p in &PARAMS {
            assert!(text.contains(&format!("    {} = ", p.name)), "{} missing:\n{text}", p.name);
        }
        // The units are the ones the language writes, or none at all.
        assert!(text.contains("key_azimuth = -15deg"), "{text}");
        assert!(text.contains("bloom_radius = 4px"), "{text}");
        assert!(text.contains("exposure = 1\n"), "{text}");
        assert!(text.contains("key_color = #ffffff\n"), "{text}");
    }

    #[test]
    fn a_number_is_printed_without_trailing_zeros_or_a_negative_zero() {
        assert_eq!(round(1.0), "1");
        assert_eq!(round(0.25), "0.25");
        assert_eq!(round(-62.5), "-62.5");
        assert_eq!(round(0.12345), "0.123");
        assert_eq!(round(-0.0001), "0");
    }

    #[test]
    fn what_print_writes_parses_back_as_the_rig_it_printed() {
        // The strongest claim here, and the reason PRINT exists at all: what
        // it writes can be pasted into a document. Through the real parser, so
        // a spelling the language does not accept fails here rather than in a
        // text editor.
        let rig = Lighting {
            key_azimuth_deg: -62.5,
            key_elevation_deg: 18.0,
            ambient: 0.33,
            bloom_radius: 40.0,
            ao_radius: 4.25,
            ..Lighting::STUDIO
        };
        let src = format!("scene {{ size = (10px, 10px) }}\n{}", print(&rig));
        let doc = fairlightui_lang::Document::parse_strict("printed.fui", src.as_str())
            .unwrap_or_else(|e| panic!("{e}\n--- the block ---\n{src}"));
        let back = doc.lighting();
        for p in &PARAMS {
            let (want, got) = ((p.get)(&rig), (p.get)(back));
            assert!((want - got).abs() < 1e-3, "{} came back as {got} rather than {want}", p.name);
        }
    }

    #[test]
    fn the_rig_flag_reads_back_what_print_wrote() {
        // The other direction, and the reason the two share `PARAMS`: a block
        // pasted into `--rig` as name=value pairs is the same rig.
        let rig = Lighting {
            key_elevation_deg: 12.0,
            bloom_strength: 0.4,
            key_color: Color::hex(0xffc890),
            ..Lighting::STUDIO
        };
        let pairs: Vec<String> = print(&rig)
            .lines()
            .filter_map(|l| l.trim().split_once(" = ").map(|(k, v)| format!("{k}={v}")))
            .collect();
        let (flags, say) = RigFlags::parse(None, Some(&pairs.join(",")));
        assert!(say.is_empty(), "{say:?}");
        let back = flags.applied(Lighting::STUDIO);
        for p in &PARAMS {
            let (want, got) = ((p.get)(&rig), (p.get)(&back));
            assert!((want - got).abs() < 1e-3, "{} came back as {got}", p.name);
        }
        assert_eq!(back.key_color, rig.key_color);
    }

    #[test]
    fn a_printed_key_colour_is_the_same_light() {
        let rig = Lighting { key_color: Color::hex(0xffc890).scale(3.0), ..Lighting::STUDIO };
        assert!(print(&rig).contains("key_color = #ffc890\n"), "{}", print(&rig));
    }

    #[test]
    fn the_layers_flag_is_one_character_per_switch() {
        let (flags, say) = RigFlags::parse(Some("100000"), None);
        assert!(say.is_empty(), "{say:?}");
        let rig = flags.applied(Lighting::STUDIO);
        assert_eq!(rig.key_intensity, Lighting::STUDIO.key_intensity);
        assert_eq!(rig.ambient, 0.0);
        assert_eq!(rig.bloom_strength, 0.0);
        // A mask of the wrong length says so and takes what it can, rather
        // than refusing to open at all.
        let (flags, say) = RigFlags::parse(Some("10"), None);
        assert_eq!(say.len(), 1, "{say:?}");
        let rig = flags.applied(Lighting::STUDIO);
        assert_eq!(rig.ambient, 0.0);
        assert_eq!(rig.bloom_strength, Lighting::STUDIO.bloom_strength);
    }

    #[test]
    fn a_rig_flag_takes_a_unit_because_print_writes_one() {
        let (flags, say) = RigFlags::parse(None, Some("ao_radius=9px, key_elevation = -12deg"));
        assert!(say.is_empty(), "{say:?}");
        let rig = flags.applied(Lighting::STUDIO);
        assert_eq!(rig.ao_radius, 9.0);
        assert_eq!(rig.key_elevation_deg, -12.0);
        // A unit that disagrees is a warning and the number is still taken:
        // the value is what was meant and the suffix is a typo.
        let (flags, say) = RigFlags::parse(None, Some("ao_radius=9deg"));
        assert_eq!(say.len(), 1, "{say:?}");
        assert_eq!(flags.applied(Lighting::STUDIO).ao_radius, 9.0);
    }

    #[test]
    fn a_rig_flag_it_cannot_read_is_said_and_skipped() {
        let (flags, say) =
            RigFlags::parse(None, Some("nonsense, no_such=1, exposure=lots, key_color=#000000, key_color=red"));
        assert_eq!(say.len(), 5, "{say:?}");
        assert_eq!(flags.applied(Lighting::STUDIO), Lighting::STUDIO);
    }

    #[test]
    fn a_field_named_twice_takes_the_last_spelling() {
        let (flags, _) = RigFlags::parse(None, Some("exposure=2,exposure=3"));
        assert_eq!(flags.applied(Lighting::STUDIO).exposure, 3.0);
    }

    #[test]
    fn no_flags_is_no_change() {
        let (flags, say) = RigFlags::parse(None, None);
        assert!(say.is_empty());
        assert_eq!(flags.applied(Lighting::STUDIO), Lighting::STUDIO);
    }
}
