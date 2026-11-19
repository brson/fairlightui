//! What the prelude's theme actually looks like, resolved through the whole
//! pipeline.
//!
//! This is the answer to "how do I know what I'll get". Rather than reasoning
//! about irradiance and tone curves, read the sheet: it takes every role the
//! prelude's theme declares, runs it through the prelude's rig, the tone curve
//! and the sRGB encode, and prints what a display receives.
//!
//! Regenerate after a theme or rig change with
//! `UPDATE_SNAPSHOTS=1 cargo test -p fairlightui-lang --test swatches`.

use std::fmt::Write as _;

use fairlightui_core::display::Cmd;
use fairlightui_core::material::{Material, MaterialTable};
use fairlightui_core::prelude::*;
use fairlightui_lang::{Document, Scheme};
use fairlightui_test::assert_snapshot;

/// The roles, in the order the prelude declares the reflective ones and then
/// the accent.
const SURFACES: [&str; 7] = ["bg_backdrop", "bg_inset", "bg_panel", "knob_surface", "knob_pointer", "text_label", "text_on_lit"];
const ACCENTS: [&str; 1] = ["accent"];

/// How hard the prelude drives its accents: six times diffuse white, the
/// reference drive for a lit indicator.
const DRIVE: f32 = 6.0;

/// A document with nothing in it, which is the prelude and nothing else.
fn prelude(scheme: Scheme) -> Document {
    in_scheme(scheme, "scene { size = (10px, 10px) }".into())
}

fn in_scheme(scheme: Scheme, src: String) -> Document {
    let mut d = Document::parse_strict("t.fui", src).unwrap_or_else(|e| panic!("{e}"));
    d.set_scheme(scheme).unwrap_or_else(|e| panic!("{e}"));
    d
}

/// The finish of each named theme role, as a document draws it.
fn roles(scheme: Scheme, names: &[&str]) -> Vec<Finish> {
    let body: String = names.iter().map(|n| format!("stack {{ size = 1px; finish = theme.{n} }}\n")).collect();
    let d = in_scheme(scheme, format!("scene {{ size = (10px, 10px)\n column {{\n{body} }} }}"));
    let s = d.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("{e}"));
    s.display
        .cmds
        .iter()
        .filter_map(|c| match c {
            Cmd::Rect { finish, .. } => Some(*finish),
            _ => None,
        })
        .collect()
}

fn srgb_hex(c: Color) -> String {
    let [r, g, b, _] = c.to_srgb8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// The flat shading of `fin` under `rig`, with the emission a display that
/// shows `out` grants it.
fn lit(fin: Finish, table: &MaterialTable, rig: &Lighting, out: OutputTransform) -> Color {
    shade_flat(fin.solid(), table.get(fin.material), out.grant_emission_color(fin.emission), rig)
}

/// Author's value, then what the display gets, for both output transforms.
///
/// One [`Finish`] rather than a colour and a surface: the three things this
/// row reports -- paint, material, light -- are the three a finish is.
fn row(name: &str, fin: Finish, table: &MaterialTable, rig: &Lighting) -> String {
    let mat: &Material = table.get(fin.material);
    let hdr_t = OutputTransform::Hdr { headroom: 4.0 };
    let sdr = OutputTransform::Sdr.apply(lit(fin, table, rig, OutputTransform::Sdr));
    let hdr = hdr_t.apply(lit(fin, table, rig, hdr_t));

    let peak = fin.emission.r.max(fin.emission.g).max(fin.emission.b);
    let granted = hdr_t.grant_emission_color(fin.emission);
    let over = if peak > 1.0 {
        format!("{peak:.1} -> {:.1}", granted.r.max(granted.g).max(granted.b))
    } else {
        "-".to_string()
    };
    format!(
        "{:<16} {:<9} {:<9} {:<9} {:<11} {}",
        name,
        srgb_hex(fin.solid()),
        srgb_hex(sdr),
        srgb_hex(hdr),
        over,
        mat.name.as_str(),
    )
}

fn sheet(scheme: Scheme) -> String {
    let doc = prelude(scheme);
    let roles = |names: &[&str]| roles(scheme, names);
    let (t, rig) = (doc.materials(), doc.lighting());
    let mut s = String::new();
    let _ = writeln!(s, "the prelude's {scheme} rig, flat irradiance {:.3}\n", rig.flat_irradiance());
    let _ = writeln!(s, "{:<16} {:<9} {:<9} {:<9} {:<11} material", "name", "authored", "sdr", "hdr(4x)", "drive");
    let _ = writeln!(s, "{}", "-".repeat(72));

    let _ = writeln!(s, "reflective");
    for (name, f) in SURFACES.iter().zip(roles(&SURFACES)) {
        let _ = writeln!(s, "  {}", row(name, f, t, rig));
    }

    // The authored column is the window: a lens of the hue, which is what is
    // seen when the lamp is out.
    let _ = writeln!(s, "\nemissive, at their default drive");
    for (name, f) in ACCENTS.iter().zip(roles(&ACCENTS)) {
        let _ = writeln!(s, "  {}", row(name, f, t, rig));
    }

    let _ = writeln!(s, "\nthe accent across its drive range");
    let input = roles(&["accent"])[0];
    for (label, drive) in [("dim", 0.5), ("quarter", 1.5), ("half", 3.0), ("indicator", 6.0), ("alarm", 12.0)] {
        let _ = writeln!(s, "  {}", row(label, input.dimmed(drive / DRIVE), t, rig));
    }
    s
}

#[test]
fn palette_swatch_sheet() {
    assert_snapshot!("swatches", &sheet(Scheme::Dark));
    assert_snapshot!("swatches_light", &sheet(Scheme::Light));
}

#[test]
fn an_authored_albedo_arrives_recognisably_itself() {
    for scheme in Scheme::ALL {
        // Not identically itself. The rig is normalized so the *diffuse* response
        // is the albedo, and on top of that a dielectric reflects a few percent
        // specularly whatever it is made of -- of the key and of the studio's card
        // behind the camera. That lift is additive, so it is a level or two on a
        // light colour and rather more on a dark one: nine on `text_on_lit`, three
        // of them the studio's. The sheet above shows exactly how much for every
        // entry in the theme.
        let doc = prelude(scheme);
        let roles = |names: &[&str]| roles(scheme, names);
        for (name, f) in SURFACES.iter().zip(roles(&SURFACES)) {
            let got = OutputTransform::Sdr.apply(lit(f, doc.materials(), doc.lighting(), OutputTransform::Sdr)).to_srgb8();
            let want = f.solid().to_srgb8();
            let delta = (0..3).map(|i| (got[i] as i32 - want[i] as i32).abs()).max().unwrap();
            assert!(delta <= 10, "{name}: authored {} arrived {delta} levels away", srgb_hex(f.solid()));
        }
    }
}

#[test]
fn every_emitter_reads_as_lit_against_the_panel() {
    // "Lit" on an SDR display cannot mean "above diffuse white" -- a green
    // indicator whose chroma peaks at 0.66 has no way to get there. What it
    // can mean, and what actually reads, is far brighter than the surface it
    // sits on.
    let doc = prelude(Scheme::Dark);
    let roles = |names: &[&str]| roles(Scheme::Dark, names);
    let (t, rig) = (doc.materials(), doc.lighting());
    let panel = roles(&["bg_panel"])[0];
    for out in [OutputTransform::Sdr, OutputTransform::Hdr { headroom: 4.0 }] {
        let panel_out = out.apply(lit(panel, t, rig, out)).luminance();
        for (name, f) in ACCENTS.iter().zip(roles(&ACCENTS)) {
            let l = out.apply(lit(f, t, rig, out));
            assert!(
                l.luminance() > panel_out * 5.0,
                "{name} does not read as lit on {out:?}: {:.3} against a panel at {panel_out:.3}",
                l.luminance()
            );
        }
    }

    // And on a display with headroom, the brightest of them genuinely exceeds
    // diffuse white rather than merely approaching it.
    let hdr = OutputTransform::Hdr { headroom: 4.0 };
    assert!(lit(roles(&["accent"])[0], t, rig, hdr).is_over_white());
}

#[test]
fn a_light_scheme_emitter_reads_as_lit_against_its_own_window() {
    // A light panel is already most of the way to white, and SDR has nothing
    // above white, so "far brighter than the panel" cannot be had: the
    // studio-lit cyan accent arrives darker than the panel it sits on. What a
    // lamp on light hardware reads against is its own window, the dark lens
    // it shows when it is out, and that is what is held here.
    let doc = prelude(Scheme::Light);
    let roles = |names: &[&str]| roles(Scheme::Light, names);
    let (t, rig) = (doc.materials(), doc.lighting());
    for out in [OutputTransform::Sdr, OutputTransform::Hdr { headroom: 4.0 }] {
        for (name, f) in ACCENTS.iter().zip(roles(&ACCENTS)) {
            let on = out.apply(lit(f, t, rig, out)).luminance();
            let off = out.apply(lit(f.dimmed(0.0), t, rig, out)).luminance();
            assert!(on > off * 5.0, "{name} does not read as lit on {out:?}: {on:.3} against its window at {off:.3}");
        }
    }
}

#[test]
fn an_sdr_indicator_keeps_most_of_its_colour() {
    for scheme in Scheme::ALL {
        // The reason emission is rationed. At the authored 6x an SDR display can
        // only pay in saturation, and the accent arrives as a pale wash.
        let doc = prelude(scheme);
        let roles = |names: &[&str]| roles(scheme, names);
        let (t, rig) = (doc.materials(), doc.lighting());
        let f = roles(&["accent"])[0];
        let sat = |c: Color| {
            let [r, g, b, _] = c.to_srgb8();
            let (mx, mn) = (r.max(g).max(b) as f32, r.min(g).min(b) as f32);
            if mx == 0.0 { 0.0 } else { (mx - mn) / mx }
        };
        let authored = sat(f.emission.scale(1.0 / DRIVE));
        let rationed = sat(OutputTransform::Sdr.apply(lit(f, t, rig, OutputTransform::Sdr)));
        let ungranted = sat(OutputTransform::Sdr.apply(shade_flat(f.solid(), t.get(f.material), f.emission, rig)));
        assert!(rationed > ungranted * 1.5, "rationing should buy back colour: {rationed} against {ungranted} ungranted");
        // 84%: the window is a glossy lens, and the little of the studio's card
        // it reflects is neutral, which costs a point of saturation.
        assert!(rationed > authored * 0.82, "and most of the authored colour survives: {rationed} against {authored} authored");
    }
}

#[test]
fn a_dimmed_emitter_stays_below_white() {
    for scheme in Scheme::ALL {
        // An idle indicator should be tinted, not glowing, or nothing else can
        // stand out against it.
        let doc = prelude(scheme);
        let roles = |names: &[&str]| roles(scheme, names);
        let idle = roles(&["accent"])[0].dimmed(0.5 / DRIVE);
        for out in [OutputTransform::Sdr, OutputTransform::Hdr { headroom: 4.0 }] {
            let l = lit(idle, doc.materials(), doc.lighting(), out);
            assert!(!l.is_over_white(), "{l:?} on {out:?}");
        }
    }
}
