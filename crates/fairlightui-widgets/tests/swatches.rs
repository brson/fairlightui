//! What the palette actually looks like, resolved through the whole pipeline.
//!
//! This is the answer to "how do I know what I'll get". Rather than reasoning
//! about irradiance and tone curves, read the sheet: it takes every authored
//! value, runs it through the rig, the tone curve and the sRGB encode, and
//! prints what a display receives.
//!
//! Regenerate after a palette or rig change with
//! `UPDATE_SNAPSHOTS=1 cargo test -p fairlightui-widgets --test swatches`.

use std::fmt::Write as _;

use fairlightui_core::prelude::*;
use fairlightui_core::material::{Material, MaterialTable};
use fairlightui_test::assert_snapshot;
use fairlightui_widgets::theme::{self, material};

fn srgb_hex(c: Color) -> String {
    let [r, g, b, _] = c.to_srgb8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Author's value, then what the display gets, for both output transforms.
///
/// One [`Finish`] rather than a colour and a surface: the three things this
/// row reports -- paint, material, light -- are the three a finish is.
fn row(name: &str, fin: Finish, table: &MaterialTable) -> String {
    let authored = fin.solid();
    let mat: &Material = table.get(fin.material);
    let hdr_t = OutputTransform::Hdr { headroom: 4.0 };
    let sdr_t = OutputTransform::Sdr;

    // Each display grants the emitter what it can actually show.
    let for_sdr = shade_flat(authored, mat, sdr_t.grant_emission_color(fin.emission), &Lighting::STUDIO);
    let for_hdr = shade_flat(authored, mat, hdr_t.grant_emission_color(fin.emission), &Lighting::STUDIO);
    let sdr = sdr_t.apply(for_sdr);
    let hdr = hdr_t.apply(for_hdr);

    let peak = fin.emission.r.max(fin.emission.g).max(fin.emission.b);
    let granted = hdr_t.grant_emission_color(fin.emission);
    let over = if peak > 1.0 {
        format!("{peak:.1} -> {:.1}", granted.r.max(granted.g).max(granted.b))
    } else {
        "-".to_string()
    };
    let mut s = String::new();
    let _ = write!(
        s,
        "{:<16} {:<9} {:<9} {:<9} {:<11} {}",
        name,
        srgb_hex(authored),
        srgb_hex(sdr),
        srgb_hex(hdr),
        over,
        mat.name.as_str(),
    );
    s
}

fn sheet() -> String {
    let t = theme::standard_materials();
    let mut s = String::new();
    let _ = writeln!(
        s,
        "Lighting::STUDIO, flat irradiance {:.3}\n",
        Lighting::STUDIO.flat_irradiance()
    );
    let _ = writeln!(
        s,
        "{:<16} {:<9} {:<9} {:<9} {:<11} material",
        "name", "authored", "sdr", "hdr(4x)", "drive"
    );
    let _ = writeln!(s, "{}", "-".repeat(72));

    let _ = writeln!(s, "reflective");
    for (name, a, m) in [
        ("bg-backdrop", theme::BG_BACKDROP, material::PLASTIC),
        ("bg-inset", theme::BG_INSET, material::PLASTIC),
        ("bg", theme::BG, material::PLASTIC),
        ("bg-panel", theme::BG_PANEL, material::PLASTIC),
        ("knob-surface", theme::KNOB_SURFACE, material::ANODISED),
        ("text-label", theme::TEXT_LABEL, material::PAINT),
        ("text-on-lit", theme::TEXT_ON_LIT, material::PAINT),
    ] {
        let _ = writeln!(s, "  {}", row(name, theme::reflective(a, m), &t));
    }

    let _ = writeln!(s, "\nemissive, at their default drive");
    for (name, e) in [
        ("accent-input", theme::ACCENT_INPUT),
        ("accent-gr", theme::ACCENT_GR),
        ("accent-output", theme::ACCENT_OUTPUT),
    ] {
        let _ = writeln!(s, "  {}", row(name, theme::emissive(e.chroma, e), &t));
    }

    let _ = writeln!(s, "\nthe input accent across its drive range");
    for (label, k) in [
        ("dim", Emission::DIM / Emission::INDICATOR),
        ("quarter", 0.25),
        ("half", 0.5),
        ("indicator", 1.0),
        ("alarm", Emission::ALARM / Emission::INDICATOR),
    ] {
        let e = theme::ACCENT_INPUT.scaled(k);
        let _ = writeln!(s, "  {}", row(label, theme::emissive(e.chroma, e), &t));
    }

    s
}

#[test]
fn palette_swatch_sheet() {
    assert_snapshot!("swatches", &sheet());
}

#[test]
fn an_authored_albedo_arrives_recognisably_itself() {
    // Not identically itself. The rig is normalized so the *diffuse* response
    // is the albedo, and on top of that a dielectric reflects a few percent
    // specularly whatever it is made of. That lift is additive, so it is a
    // level or two on a light colour and rather more on a dark one; the sheet
    // above shows exactly how much for every entry in the palette.
    let t = theme::standard_materials();
    for a in [
        theme::BG_BACKDROP,
        theme::BG_INSET,
        theme::BG,
        theme::BG_PANEL,
        theme::KNOB_SURFACE,
        theme::TEXT_LABEL,
    ] {
        let lit = shade_flat(a.color(), t.get(material::PLASTIC), Color::BLACK, &Lighting::STUDIO);
        let got = OutputTransform::Sdr.apply(lit).to_srgb8();
        let want = a.color().to_srgb8();
        let delta = (0..3).map(|i| (got[i] as i32 - want[i] as i32).abs()).max().unwrap();
        assert!(
            delta <= 8,
            "authored {} arrived {} levels away as #{:02x}{:02x}{:02x}",
            srgb_hex(a.color()),
            delta,
            got[0],
            got[1],
            got[2]
        );
    }
}

#[test]
fn every_emitter_reads_as_lit_against_the_panel() {
    // "Lit" on an SDR display cannot mean "above diffuse white" -- a green
    // indicator whose chroma peaks at 0.66 has no way to get there. What it
    // can mean, and what actually reads, is far brighter than the surface it
    // sits on.
    let t = theme::standard_materials();
    let panel = shade_flat(theme::BG_PANEL.color(), t.get(material::PLASTIC), Color::BLACK, &Lighting::STUDIO);
    for out in [OutputTransform::Sdr, OutputTransform::Hdr { headroom: 4.0 }] {
        let panel_out = out.apply(panel).luminance();
        for (name, e) in [
            ("input", theme::ACCENT_INPUT),
            ("gr", theme::ACCENT_GR),
            ("output", theme::ACCENT_OUTPUT),
        ] {
            let g = out.grant_emission(e.strength);
            let lit = out.apply(shade_flat(theme::lens(e), t.get(material::LENS), e.chroma.scale(g), &Lighting::STUDIO));
            assert!(
                lit.luminance() > panel_out * 5.0,
                "{name} does not read as lit on {out:?}: {:.3} against a panel at {panel_out:.3}",
                lit.luminance()
            );
        }
    }

    // And on a display with headroom, the brightest of them genuinely exceeds
    // diffuse white rather than merely approaching it.
    let hdr = OutputTransform::Hdr { headroom: 4.0 };
    let g = hdr.grant_emission(theme::ACCENT_INPUT.strength);
    let lit = shade_flat(theme::lens(theme::ACCENT_INPUT), t.get(material::LENS), theme::ACCENT_INPUT.chroma.scale(g), &Lighting::STUDIO);
    assert!(lit.is_over_white(), "{lit:?}");
}

#[test]
fn an_sdr_indicator_keeps_most_of_its_colour() {
    // The reason emission is rationed. At the authored 6x an SDR display can
    // only pay in saturation, and the accent arrives as a pale wash. Measured:
    // rationing keeps 0.595 of the authored 0.680, against 0.30 without it.
    let t = theme::standard_materials();
    let e = theme::ACCENT_INPUT;
    let sat = |c: Color| {
        let [r, g, b, _] = c.to_srgb8();
        let (mx, mn) = (r.max(g).max(b) as f32, r.min(g).min(b) as f32);
        if mx == 0.0 { 0.0 } else { (mx - mn) / mx }
    };
    let authored = sat(e.chroma);

    let granted = OutputTransform::Sdr.grant_emission(e.strength);
    let rationed = sat(OutputTransform::Sdr
        .apply(shade_flat(theme::lens(e), t.get(material::LENS), e.chroma.scale(granted), &Lighting::STUDIO)));
    let ungranted = sat(OutputTransform::Sdr
        .apply(shade_flat(theme::lens(e), t.get(material::LENS), e.radiance(), &Lighting::STUDIO)));

    assert!(
        rationed > ungranted * 1.5,
        "rationing should buy back colour: {rationed} against {ungranted} ungranted"
    );
    assert!(
        rationed > authored * 0.85,
        "and most of the authored colour survives: {rationed} against {authored} authored"
    );
}

#[test]
fn a_dimmed_emitter_stays_below_white() {
    // An idle indicator should be tinted, not glowing, or nothing else can
    // stand out against it.
    let t = theme::standard_materials();
    let e = theme::ACCENT_INPUT.at(Emission::DIM);
    for out in [OutputTransform::Sdr, OutputTransform::Hdr { headroom: 4.0 }] {
        let g = out.grant_emission(e.strength);
        let lit = shade_flat(theme::lens(e), t.get(material::LENS), e.chroma.scale(g), &Lighting::STUDIO);
        assert!(!lit.is_over_white(), "{lit:?} on {out:?}");
    }
}
