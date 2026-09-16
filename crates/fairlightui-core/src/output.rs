//! Display capability and the output transform.
//!
//! The pipeline composites in unbounded linear light. This module is the last
//! stage: it decides what the display can actually show and maps the scene
//! into it. Keeping the decision and the tone curve here, on the CPU and under
//! test, means the shader is a transliteration rather than the specification.
//!
//! HDR output is conditional everywhere and absent on some platforms, so the
//! SDR transform is the common case and has to look right on its own merits.

use crate::color::Color;

/// What the display reports about itself.
///
/// One variant per platform, each holding what that platform actually reports
/// and nothing more. The alternative -- one struct of headroom numbers that
/// every platform fills in somehow -- was tried and abandoned: it forces a
/// meaning onto fields the platform has no concept of, and there is nowhere in
/// it for the scRGB anchor, which is a real quantity on exactly one platform.
/// See `botdocs/hdr-primer.md` §5.
///
/// The common currency is [`headrooms`](Self::headrooms), a pair of multiples
/// of diffuse white. Each variant derives it differently.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum DisplayInfo {
    /// An ordinary display with no headroom, and what we assume until asked.
    #[default]
    Sdr,
    /// Apple EDR, which reports relative multipliers and no absolute nits.
    ///
    /// The pair is not redundant. `current` only rises once EDR content is
    /// already on screen, so a capable display reads 1.0 until something asks
    /// for headroom -- gate on it and nothing ever asks. `potential` is the
    /// capability and is what the decision is made on.
    Edr {
        /// `NSScreen.maximumPotentialExtendedDynamicRangeColorComponentValue`.
        potential: f32,
        /// `NSScreen.maximumExtendedDynamicRangeColorComponentValue`.
        current: f32,
    },
    /// Windows, which reports absolute nits and whether HDR is live.
    ///
    /// Everything here comes from DXGI: the three luminances from
    /// `IDXGIOutput6::GetDesc1`, and `sdr_white_nits` from
    /// `DISPLAYCONFIG_SDR_WHITE_LEVEL`, which is the user's "SDR content
    /// brightness" slider and moves while the program runs.
    Windows {
        /// `MaxLuminance`: peak on a small patch.
        max_nits: f32,
        /// `MaxFullFrameLuminance`: what the panel sustains lit edge to edge.
        /// Power and thermal limits can put this far below the peak.
        max_full_frame_nits: f32,
        /// What the OS renders diffuse white at, in nits.
        sdr_white_nits: f32,
        /// Whether the output is in an HDR colour space *right now*.
        ///
        /// Not "is capable". In SDR mode the panel still reports a peak above
        /// its white, but that ratio is not headroom anything can drive.
        hdr_active: bool,
    },
}

/// What scRGB puts diffuse white at, in nits, by definition.
///
/// Windows fixes this: on an extended-linear surface in HDR mode, `1.0` is 80
/// nits whatever the user has chosen, so content anchored at diffuse white has
/// to be scaled up to meet them. Microsoft names the same number
/// `D2D1_SCENE_REFERRED_SDR_WHITE_LEVEL`.
pub const SCRGB_WHITE_NITS: f32 = 80.0;

impl DisplayInfo {
    /// Headroom as `(potential, current)`, in multiples of diffuse white.
    ///
    /// Windows reports no such pair, so it is derived: the small-patch peak is
    /// the capability the HDR decision is made on, and the sustained full-frame
    /// figure is what a UI can actually hold, since a UI is a large lit area
    /// rather than a scattering of highlights. In SDR mode there is no headroom
    /// to drive whatever the panel could do in principle.
    ///
    /// The nits come from the OS and are advisory, often EDID-sourced. A
    /// nonsense `sdr_white_nits` would otherwise divide into a nonsense ratio,
    /// so a non-positive or non-finite one reads as no headroom.
    pub fn headrooms(&self) -> (f32, f32) {
        match *self {
            DisplayInfo::Sdr => (1.0, 1.0),
            DisplayInfo::Edr { potential, current } => (potential, current),
            DisplayInfo::Windows { hdr_active: false, .. } => (1.0, 1.0),
            DisplayInfo::Windows { max_nits, max_full_frame_nits, sdr_white_nits, .. } => {
                // Finite first, and then positive, which is the order the doc
                // comment says it in. The other way round needs `!(x > 0.0)`
                // rather than `x <= 0.0` to catch a NaN, and a negated
                // comparison on a partial order is a thing to read twice.
                if !sdr_white_nits.is_finite() || sdr_white_nits <= 0.0 {
                    return (1.0, 1.0);
                }
                (max_nits / sdr_white_nits, max_full_frame_nits / sdr_white_nits)
            }
        }
    }

    /// Whether the display is capable of HDR at all, whatever it is doing now.
    pub fn is_hdr_capable(&self) -> bool {
        self.headrooms().0 > 1.0
    }

    /// Whether headroom is available right now.
    pub fn has_headroom_now(&self) -> bool {
        self.headrooms().1 > 1.0
    }

    /// What one unit of diffuse white is, in the units of an scRGB surface.
    ///
    /// **Only applies when presenting to an extended-linear surface.** On an
    /// `*Srgb` surface 1.0 already means the display's white and the OS scales
    /// SDR content itself; multiplying there would correct twice.
    ///
    /// Everywhere but Windows-in-HDR-mode this is 1. macOS EDR anchors 1.0 at
    /// whatever the display currently calls white, so diffuse white is already
    /// in the right place, and Windows in SDR mode does the same.
    pub fn scrgb_white_scale(&self) -> f32 {
        match *self {
            DisplayInfo::Windows { hdr_active: true, sdr_white_nits, .. }
                if sdr_white_nits > 0.0 && sdr_white_nits.is_finite() =>
            {
                sdr_white_nits / SCRGB_WHITE_NITS
            }
            _ => 1.0,
        }
    }
}

/// How the composited scene is mapped to the display.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum OutputTransform {
    /// Pass linear light through, scaled to the available headroom, with a
    /// rolloff approaching peak. Emissive surfaces exceed diffuse white
    /// because the display can show it.
    Hdr { headroom: f32 },
    /// Khronos PBR Neutral without its black toe. Chosen because our colors
    /// are authored in sRGB and must land exactly; ACES and AgX both
    /// desaturate, and with Rec.709-bounded inputs they make bright yellows,
    /// greens and blues unreachable, which would come out as the wrong theme
    /// color. The toe is dropped for the reason measured in
    /// [`pbr_neutral_toe_offset`].
    Sdr,
    /// No transform. For tests and for the snapshot harness, where a tone
    /// curve would only obscure what changed.
    Linear,
}

/// How much headroom must be available before HDR is worth switching on.
///
/// Below this the difference is invisible and the switch costs a mode change
/// that, on macOS, alters compositing for every other application on the
/// screen.
pub const MIN_USEFUL_HEADROOM: f32 = 1.2;

/// How far past diffuse white an emitter may go with no headroom at all.
///
/// Small on purpose: it buys the tone curve's gentlest, most saturation-
/// preserving stretch, and everything beyond it is paid for in colour.
pub const SDR_EMISSION_ALLOWANCE: f32 = 0.3;

impl OutputTransform {
    /// Choose a transform for a display.
    ///
    /// The two-value rule matters. A display that *could* do HDR but reports
    /// no headroom right now has either not been given EDR content yet, or the
    /// user has raised SDR brightness until the headroom vanished. Selecting on
    /// the potential value and clamping to the current one covers both: we ask
    /// for HDR, and tone map to whatever we actually get.
    ///
    /// It reads differently on Windows and means the same thing. There the pair
    /// is peak against sustained, so the decision is made on what the panel can
    /// do and the curve is aimed at what it can hold.
    pub fn select(info: &DisplayInfo) -> OutputTransform {
        let (potential, current) = info.headrooms();
        if potential < MIN_USEFUL_HEADROOM {
            return OutputTransform::Sdr;
        }
        let headroom = current.max(1.0).min(potential);
        if headroom < MIN_USEFUL_HEADROOM {
            // Capable, but nothing to spend right now. Stay SDR rather than
            // producing a washed-out near-unity HDR image.
            OutputTransform::Sdr
        } else {
            OutputTransform::Hdr { headroom }
        }
    }

    pub fn is_hdr(&self) -> bool {
        matches!(self, OutputTransform::Hdr { .. })
    }

    /// Available headroom, in multiples of diffuse white.
    pub fn headroom(&self) -> f32 {
        match *self {
            OutputTransform::Hdr { headroom } => headroom,
            OutputTransform::Sdr | OutputTransform::Linear => 1.0,
        }
    }

    /// How much of an emitter's requested drive this display can actually give.
    ///
    /// An author writes what an element *is* — an indicator at six times
    /// diffuse white — and this decides what that becomes on the display in
    /// front of them. It is not a nicety. An emitter asking for 6x on an SDR
    /// panel has to be brought back under 1.0 by the tone curve, and the only
    /// currency it has to pay with is saturation: `#4fc3f7` at 6x arrives as
    /// `#b3e0fe`, a pale wash with saturation 0.30 against the authored 0.68.
    /// Granting 1.3x instead keeps 0.61 and is still the brightest thing on
    /// screen, which is all "lit" can mean without headroom.
    ///
    /// The rule is simply: grant as much over-white as the display has, plus a
    /// small allowance so an SDR indicator still reads as lit rather than
    /// painted. Emitters below white are left alone.
    pub fn grant_emission(&self, strength: f32) -> f32 {
        let over = strength - 1.0;
        if over <= 0.0 {
            return strength;
        }
        let budget = (self.headroom() - 1.0) + SDR_EMISSION_ALLOWANCE;
        1.0 + over.min(budget)
    }

    /// The same, for an emission colour rather than a bare drive.
    ///
    /// The grant is decided on the peak channel and applied to all three, so a
    /// hue survives being turned down. Deciding per channel instead would
    /// grant the dim channels in full and the bright one partly, which is a
    /// desaturation — the exact thing `grant_emission` exists to avoid.
    pub fn grant_emission_color(&self, c: Color) -> Color {
        let peak = c.r.max(c.g).max(c.b);
        if peak <= 0.0 {
            return c;
        }
        c.scale(self.grant_emission(peak) / peak)
    }

    /// Map one composited color to display-referred linear light.
    ///
    /// The result is in 0 to 1 for [`OutputTransform::Sdr`], and in 0 to
    /// `headroom` for [`OutputTransform::Hdr`]. Encoding to the surface format
    /// happens after this, in the backend.
    pub fn apply(&self, c: Color) -> Color {
        match *self {
            OutputTransform::Linear => c,
            OutputTransform::Sdr => {
                let [r, g, b] = pbr_neutral_no_toe([c.r, c.g, c.b]);
                Color { r, g, b, a: c.a }
            }
            OutputTransform::Hdr { headroom } => {
                let [r, g, b] = hdr_rolloff([c.r, c.g, c.b], headroom);
                Color { r, g, b, a: c.a }
            }
        }
    }
}

/// The Khronos PBR Neutral tone mapper, on linear input.
///
/// Below `START_COMPRESSION` the color passes through untouched, which is the
/// property we are buying: a theme color renders as itself. Above it, the peak
/// channel is compressed toward 1 and the color is desaturated toward that
/// peak, so highlights roll off to white instead of clipping per channel and
/// skewing hue.
///
/// Known limitation: no Abney compensation, so very bright reds tend pink and
/// very bright blues tend purple. AgX compensates but over-rotates blue toward
/// cyan even when nothing is desaturating, which is the worse trade here.
pub fn pbr_neutral(c: [f32; 3]) -> [f32; 3] {
    let offset = pbr_neutral_toe_offset(c);
    pbr_neutral_no_toe([c[0] - offset, c[1] - offset, c[2] - offset])
}

/// The black offset PBR Neutral subtracts before compressing.
///
/// **We do not use this**, and the measurement is why. It is a filmic toe
/// meant for captured HDR content with a real black point. Our UI is
/// synthetic, authored directly in sRGB, and dark, so the toe eats it:
///
/// | theme color | published PBR Neutral |
/// | --- | --- |
/// | `#101014` backdrop | `#010107` |
/// | `#141418` inset | `#010108` |
/// | `#262626` background | `#080808` |
/// | `#323232` panel | `#131313` |
///
/// The compression above the knee is what the operator was chosen for and is
/// kept; see [`pbr_neutral_no_toe`].
pub fn pbr_neutral_toe_offset(c: [f32; 3]) -> f32 {
    let x = c[0].min(c[1]).min(c[2]);
    if x < 0.08 { x - 6.25 * x * x } else { 0.04 }
}

/// Where PBR Neutral's compression starts, below which it is the identity.
///
/// Public because the renderer needs the same number: see `fairlightui-gpu`'s
/// shader preamble.
pub const START_COMPRESSION: f32 = 0.8 - 0.04;

/// How hard PBR Neutral desaturates toward the peak channel above the knee.
pub const DESATURATION: f32 = 0.15;

/// PBR Neutral's compression and desaturation, without the black toe.
///
/// This is the transform the SDR path uses. Below the knee it is the exact
/// identity, so a theme color renders as itself. Above it, the peak channel is
/// compressed toward 1 and the color desaturates toward that peak, so
/// highlights roll off to white instead of clipping per channel and skewing
/// hue.
///
/// Note that diffuse white maps to 0.88, not 1.0. That is deliberate and is
/// what the reserved range is for: white is the brightest *diffuse* surface,
/// and an emissive one goes above it. A UI whose white already sits at the top
/// of the range has nowhere to put a glow.
///
/// Known limitation, inherited: no Abney compensation, so very bright reds
/// tend pink and very bright blues tend purple. AgX compensates but
/// over-rotates blue toward cyan even when nothing is desaturating, which is
/// the worse trade here.
pub fn pbr_neutral_no_toe(c: [f32; 3]) -> [f32; 3] {
    let peak = c[0].max(c[1]).max(c[2]);
    if peak < START_COMPRESSION {
        return c;
    }

    let d = 1.0 - START_COMPRESSION;
    let new_peak = 1.0 - d * d / (peak + d - START_COMPRESSION);
    let scale = new_peak / peak;
    let c = [c[0] * scale, c[1] * scale, c[2] * scale];

    let g = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
    [
        c[0] + (new_peak - c[0]) * g,
        c[1] + (new_peak - c[1]) * g,
        c[2] + (new_peak - c[2]) * g,
    ]
}

/// The OOTF exponent that changes nothing, which is what sRGB assumes.
///
/// Unity is the right default and not merely the safe one. sRGB's encoding and
/// a display's decoding are near enough inverses that graphics on this platform
/// has no rendering step between scene and display; every other application on
/// the desktop is drawn that way. A UI that departs from it is deliberately
/// unlike its neighbours, which may be right for a studio and is not something
/// to impose.
pub const OOTF_UNITY: f32 = 1.0;

/// The opto-optical transfer function: scene light to display light.
///
/// The third of the three transfer functions, and the one with no fixed
/// convention. An OETF encodes scene light into code values, an EOTF turns
/// code values back into display light, and the *composition* of the two is
/// the OOTF — what the viewer's eye receives relative to what the scene
/// contained. Making it unity gives a colorimetrically exact reproduction and
/// a perceptually flat one, because appearance depends on viewing conditions
/// and not on luminance alone: an image in a dim surround reads as lower in
/// contrast than the same image in a bright one. Broadcast compensates with
/// about 1.2 (BT.1886, and explicitly in BT.2100 HLG), cinema with about 1.5
/// for its darker room. sRGB graphics compensates not at all.
///
/// So this is a viewing-condition control, which is why it is a parameter and
/// not a constant, and why it sits beside `white_scale` rather than in the
/// document: it describes the desk, not the design. A `.fui` cannot set it. If
/// it could, a document would carry its author's room to every other machine.
///
/// Above 1 it deepens the image and expands tonal ratios; below 1 it lifts the
/// shadows and flattens them. Both endpoints are fixed — `0^g` is 0 and `1^g`
/// is 1 — so black stays black and diffuse white stays put, which is what lets
/// this run *before* the tone curve without moving the knee out from under it.
/// Everything between moves, so raising it for contrast darkens the midtones;
/// the two effects are one operation seen from two sides and cannot be
/// separated by an exponent alone.
pub fn ootf(c: [f32; 3], gamma: f32) -> [f32; 3] {
    // Not an optimization. `powf(x, 1.0)` is exact in Rust, but the GPU
    // spelling of `pow` is `exp2(y * log2(x))` on several drivers and is not,
    // so unity has to be a branch in both places or the default would move
    // pixels on some machines and not others.
    if gamma == OOTF_UNITY {
        return c;
    }
    // `pow` has no meaning for a negative base at a fractional exponent, and
    // would hand back a NaN that spreads over the whole pixel. This is the
    // function's domain rather than a guard against a bug upstream.
    c.map(|v| v.max(0.0).powf(gamma))
}

/// Scale into the available headroom with a soft shoulder near the top.
///
/// Content below diffuse white is untouched, so the bulk of a UI is
/// unaffected by how much headroom happens to be available; only the part
/// that asked to exceed white is affected, and it never hard-clips.
pub fn hdr_rolloff(c: [f32; 3], headroom: f32) -> [f32; 3] {
    let headroom = headroom.max(1.0);
    let soft = |v: f32| {
        if v <= 1.0 {
            v
        } else {
            // Reinhard-style shoulder over the range above white, asymptotic
            // to the headroom so nothing ever clips.
            let over = v - 1.0;
            let range = headroom - 1.0;
            if range <= 0.0 { 1.0 } else { 1.0 + range * (over / (over + range)) }
        }
    };
    [soft(c[0]), soft(c[1]), soft(c[2])]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn an_sdr_display_gets_the_sdr_transform() {
        assert_eq!(OutputTransform::select(&DisplayInfo::Sdr), OutputTransform::Sdr);
    }

    #[test]
    fn a_capable_display_with_headroom_gets_hdr() {
        let info = DisplayInfo::Edr { potential: 4.0, current: 3.0 };
        assert_eq!(OutputTransform::select(&info), OutputTransform::Hdr { headroom: 3.0 });
    }

    #[test]
    fn a_capable_display_with_no_headroom_right_now_falls_back() {
        // The macOS case the fallback exists for: the panel can do EDR, but
        // SDR brightness is high enough that nothing is left to spend.
        let info = DisplayInfo::Edr { potential: 4.0, current: 1.0 };
        assert_eq!(OutputTransform::select(&info), OutputTransform::Sdr);
    }

    #[test]
    fn trivial_headroom_is_not_worth_a_mode_change() {
        let info = DisplayInfo::Edr { potential: 1.05, current: 1.05 };
        assert_eq!(OutputTransform::select(&info), OutputTransform::Sdr);
    }

    /// A 1000-nit panel that sustains 400, with the slider at 200.
    ///
    /// Peak says HDR is worth it; sustained says how much of it a lit UI can
    /// actually hold. Aiming the curve at 5.0 here would promise brightness
    /// this panel gives up on as soon as the screen fills.
    #[test]
    fn windows_decides_on_peak_and_tone_maps_to_what_the_panel_sustains() {
        let info = DisplayInfo::Windows {
            max_nits: 1000.0,
            max_full_frame_nits: 400.0,
            sdr_white_nits: 200.0,
            hdr_active: true,
        };
        assert_eq!(info.headrooms(), (5.0, 2.0));
        assert_eq!(OutputTransform::select(&info), OutputTransform::Hdr { headroom: 2.0 });
    }

    /// The same panel with HDR switched off in Settings.
    ///
    /// It still reports a peak far above its white, and none of it is
    /// reachable: the compositor is not in an HDR colour space.
    #[test]
    fn windows_in_sdr_mode_has_no_headroom_however_bright_the_panel_is() {
        let info = DisplayInfo::Windows {
            max_nits: 1000.0,
            max_full_frame_nits: 400.0,
            sdr_white_nits: 200.0,
            hdr_active: false,
        };
        assert_eq!(info.headrooms(), (1.0, 1.0));
        assert_eq!(OutputTransform::select(&info), OutputTransform::Sdr);
        assert!(close(info.scrgb_white_scale(), 1.0));
    }

    /// scRGB anchors 1.0 at 80 nits, so meeting a 200-nit desktop is 2.5x.
    #[test]
    fn the_scrgb_anchor_lifts_diffuse_white_to_the_users_setting() {
        let info = DisplayInfo::Windows {
            max_nits: 1000.0,
            max_full_frame_nits: 400.0,
            sdr_white_nits: 200.0,
            hdr_active: true,
        };
        assert!(close(info.scrgb_white_scale(), 2.5));
    }

    /// Nothing else has the anchor: EDR is already relative to current white.
    #[test]
    fn only_windows_needs_the_anchor() {
        assert!(close(DisplayInfo::Sdr.scrgb_white_scale(), 1.0));
        assert!(close(DisplayInfo::Edr { potential: 4.0, current: 3.0 }.scrgb_white_scale(), 1.0));
    }

    /// These numbers come from EDID by way of the OS and are advisory. A zero
    /// white level would divide into infinite headroom and a scale of infinity.
    #[test]
    fn a_nonsense_white_level_is_not_treated_as_infinite_headroom() {
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let info = DisplayInfo::Windows {
                max_nits: 1000.0,
                max_full_frame_nits: 400.0,
                sdr_white_nits: bad,
                hdr_active: true,
            };
            assert_eq!(info.headrooms(), (1.0, 1.0), "{bad}");
            assert!(close(info.scrgb_white_scale(), 1.0), "{bad}");
            assert_eq!(OutputTransform::select(&info), OutputTransform::Sdr, "{bad}");
        }
    }

    #[test]
    fn current_headroom_is_clamped_to_potential() {
        // Reported values disagree in practice; never ask for more than the
        // display claims it could ever do.
        let info = DisplayInfo::Edr { potential: 2.0, current: 9.0 };
        assert_eq!(OutputTransform::select(&info), OutputTransform::Hdr { headroom: 2.0 });
    }

    // -- the OOTF ---------------------------------------------------------

    #[test]
    fn the_default_ootf_changes_nothing_at_all() {
        // The whole promise of the default. Bit-exact, not merely close: a
        // knob nobody turned must not cost a least significant bit anywhere.
        for c in [[0.0f32, 0.0, 0.0], [0.02, 0.02, 0.02], [0.3, 0.5, 0.6], [1.0, 1.0, 1.0], [6.0, 6.0, 6.0]] {
            assert_eq!(ootf(c, OOTF_UNITY), c, "unity moved {c:?}");
        }
    }

    #[test]
    fn black_and_diffuse_white_are_fixed_for_any_exponent() {
        // Why this can run before the tone curve: the knee and the headroom
        // are stated in multiples of diffuse white, and white does not move.
        for g in [0.5f32, 0.8, 1.0, 1.2, 1.5, 2.2] {
            assert_eq!(ootf([0.0, 0.0, 0.0], g), [0.0, 0.0, 0.0], "black moved at {g}");
            assert_eq!(ootf([1.0, 1.0, 1.0], g), [1.0, 1.0, 1.0], "white moved at {g}");
        }
    }

    #[test]
    fn above_one_darkens_the_midtones_and_below_one_lifts_them() {
        let mid = [0.18f32, 0.18, 0.18];
        assert!(ootf(mid, 1.2)[0] < mid[0], "1.2 should darken");
        assert!(ootf(mid, 1.5)[0] < ootf(mid, 1.2)[0], "more exponent, more darkening");
        assert!(ootf(mid, 0.8)[0] > mid[0], "0.8 should lift");
    }

    #[test]
    fn above_one_expands_tonal_ratios_and_below_one_compresses_them() {
        // The contrast half of the same operation. Raising the exponent
        // multiplies every log-distance, so ratios grow.
        let ratio = |g: f32| ootf([0.5, 0.5, 0.5], g)[0] / ootf([0.05, 0.05, 0.05], g)[0];
        assert!(ratio(1.2) > ratio(1.0), "1.2 should expand: {} vs {}", ratio(1.2), ratio(1.0));
        assert!(ratio(1.5) > ratio(1.2), "1.5 should expand further");
        assert!(ratio(0.8) < ratio(1.0), "0.8 should compress");
        // And that ratio is exactly the input ratio raised to the exponent.
        assert!((ratio(1.2) - 10.0f32.powf(1.2)).abs() < 1e-3, "{}", ratio(1.2));
    }

    #[test]
    fn the_ootf_is_monotonic_so_nothing_changes_places() {
        // Contrast may move, but a lighter surface must stay the lighter one.
        for g in [0.8f32, 1.0, 1.2, 1.5] {
            let mut last = -1.0;
            for i in 0..=64 {
                let v = i as f32 / 64.0;
                let out = ootf([v, v, v], g)[0];
                assert!(out > last, "not monotonic at {v} with gamma {g}");
                last = out;
            }
        }
    }

    #[test]
    fn an_emitter_stays_above_white_under_any_exponent() {
        // The two-kind colour model has to survive this: a lit indicator is
        // defined as exceeding diffuse white, and an exponent with a fixed
        // point at white cannot take that away.
        for g in [0.8f32, 1.0, 1.2, 1.5] {
            assert!(ootf([6.0, 6.0, 6.0], g)[0] > 1.0, "an emitter fell to white at {g}");
        }
    }

    #[test]
    fn a_negative_channel_does_not_become_a_nan() {
        // `pow` has no value for a negative base at a fractional exponent, and
        // one NaN would take the whole pixel with it.
        let out = ootf([-0.01, 0.2, 0.0], 1.2);
        assert!(out.iter().all(|v| v.is_finite()), "{out:?}");
        assert_eq!(out[0], 0.0);
    }

    #[test]
    fn the_ootf_composes_with_the_tone_curve_without_moving_its_knee() {
        // Below the knee the transform is the identity, so at unity the whole
        // chain is, and at any exponent the knee is still where it was.
        let below = [0.3f32, 0.3, 0.3];
        assert_eq!(pbr_neutral_no_toe(ootf(below, OOTF_UNITY)), below);
        // 1.2 darkens it, and it is still below the knee afterwards, so the
        // curve passes it through rather than compressing something it should
        // not have.
        let darkened = ootf(below, 1.2);
        assert!(darkened[0] < below[0]);
        assert_eq!(pbr_neutral_no_toe(darkened), darkened);
    }

    #[test]
    fn below_the_knee_the_sdr_transform_is_the_identity() {
        // The property we are buying: a theme color renders as itself.
        for c in [[0.05f32, 0.1, 0.2], [0.2, 0.2, 0.2], [0.3, 0.5, 0.6]] {
            assert_eq!(pbr_neutral_no_toe(c), c);
        }
    }

    #[test]
    fn diffuse_white_leaves_room_above_it() {
        // White is the brightest diffuse surface, not the top of the range.
        let w = pbr_neutral_no_toe([1.0, 1.0, 1.0])[0];
        assert!(w > 0.85 && w < 0.9, "white mapped to {w}");
        // And an emissive gets that reserved space.
        assert!(pbr_neutral_no_toe([6.0, 6.0, 6.0])[0] > w);
    }

    #[test]
    fn the_black_toe_crushes_a_dark_theme() {
        // Measured, because it matters and it is not obvious. PBR Neutral
        // subtracts a black offset of up to 0.04 linear, which is a filmic toe
        // meant for captured HDR content. Our UI is synthetic, authored
        // directly in sRGB, and very dark: the backdrop is #101014.
        //
        // This test records what the published operator does to it. If the
        // crush is unacceptable on a real screen, the fix is to drop the toe,
        // not to abandon the operator -- everything above the knee is what we
        // actually chose it for.
        let srgb = |v: f32| {
            let l = v.clamp(0.0, 1.0);
            let e = if l <= 0.003_130_8 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            (e * 255.0 + 0.5) as u8
        };
        let through = |hex: u32| {
            let c = Color::hex(hex);
            let out = pbr_neutral([c.r, c.g, c.b]);
            [srgb(out[0]), srgb(out[1]), srgb(out[2])]
        };

        // Measured, and the reason `OutputTransform::Sdr` does not use it.
        assert_eq!(through(0x101014), [1, 1, 7]);
        assert_eq!(through(0x141418), [1, 1, 8]);
        assert_eq!(through(0x262626), [8, 8, 8]);
        assert_eq!(through(0x323232), [19, 19, 19]);

        // Without the toe the same colors are untouched, which is what ships.
        let no_toe = |hex: u32| {
            let c = Color::hex(hex);
            let out = pbr_neutral_no_toe([c.r, c.g, c.b]);
            [srgb(out[0]), srgb(out[1]), srgb(out[2])]
        };
        assert_eq!(no_toe(0x101014), [0x10, 0x10, 0x14]);
        assert_eq!(no_toe(0x262626), [0x26, 0x26, 0x26]);
        assert_eq!(no_toe(0x323232), [0x32, 0x32, 0x32]);

        // The accent does move slightly, because its blue channel sits above
        // the compression knee: that is the cost of reserving range for
        // emissives, and at roughly three percent on one channel it is a far
        // better trade than the toe. Hue ordering is preserved.
        let accent = no_toe(0x4fc3f7);
        assert_eq!(accent, [80, 189, 239]);
        assert!(accent[2] > accent[1] && accent[1] > accent[0], "hue order lost: {accent:?}");
    }

    #[test]
    fn pbr_neutral_never_exceeds_white() {
        for v in [1.0f32, 2.0, 6.0, 50.0, 1000.0] {
            let out = pbr_neutral_no_toe([v, v * 0.5, v * 0.25]);
            for ch in out {
                assert!(ch <= 1.0 + 1e-4, "{v} produced {out:?}");
            }
        }
    }

    #[test]
    fn pbr_neutral_desaturates_toward_white_rather_than_clipping_per_channel() {
        // A very bright saturated blue: clipping would leave it pure blue and
        // skew the hue; the tone mapper pulls it toward white instead.
        let out = pbr_neutral_no_toe([0.2, 0.4, 12.0]);
        assert!(out[0] > 0.5, "red should rise as the color desaturates: {out:?}");
        assert!(out[2] <= 1.0 + 1e-4);
    }

    #[test]
    fn pbr_neutral_is_monotonic() {
        let mut prev = -1.0f32;
        let mut v = 0.0f32;
        while v < 20.0 {
            let out = pbr_neutral_no_toe([v, v, v])[0];
            assert!(out >= prev - 1e-6, "not monotonic at {v}: {out} after {prev}");
            prev = out;
            v += 0.01;
        }
    }

    #[test]
    fn hdr_rolloff_leaves_everything_below_white_untouched() {
        // Most of a UI is below white, and must not change with headroom.
        for v in [0.0f32, 0.1, 0.5, 0.99, 1.0] {
            assert!(close(hdr_rolloff([v, v, v], 4.0)[0], v));
        }
    }

    #[test]
    fn hdr_rolloff_is_asymptotic_to_the_headroom() {
        let h = 4.0;
        assert!(hdr_rolloff([6.0, 6.0, 6.0], h)[0] < h);
        assert!(hdr_rolloff([1000.0, 1000.0, 1000.0], h)[0] < h);
        // Approaches it rather than stopping short.
        assert!(hdr_rolloff([1000.0, 1000.0, 1000.0], h)[0] > 3.9);
    }

    #[test]
    fn hdr_rolloff_with_no_headroom_is_a_clamp() {
        assert!(close(hdr_rolloff([5.0, 5.0, 5.0], 1.0)[0], 1.0));
    }

    #[test]
    fn a_hot_emissive_survives_both_transforms_differently() {
        // Six times diffuse white, the backlit material's setting.
        let c = Color::linear(6.0, 6.0, 6.0, 1.0);
        let sdr = OutputTransform::Sdr.apply(c);
        let hdr = OutputTransform::Hdr { headroom: 4.0 }.apply(c);
        assert!(sdr.r <= 1.0 + 1e-4, "SDR must fit the display: {}", sdr.r);
        assert!(hdr.r > 1.0, "HDR must actually exceed white: {}", hdr.r);
        assert!(hdr.r < 4.0);
    }

    #[test]
    fn sdr_grants_an_emitter_only_a_token_of_over_white() {
        let sdr = OutputTransform::Sdr;
        assert!((sdr.grant_emission(6.0) - 1.3).abs() < 1e-5);
        assert!((sdr.grant_emission(12.0) - 1.3).abs() < 1e-5);
    }

    #[test]
    fn headroom_is_spent_on_emitters() {
        let hdr = OutputTransform::Hdr { headroom: 4.0 };
        assert!((hdr.grant_emission(6.0) - 4.3).abs() < 1e-5);
        // A display with room to spare grants the full request and no more.
        let big = OutputTransform::Hdr { headroom: 8.0 };
        assert!((big.grant_emission(6.0) - 6.0).abs() < 1e-5);
        assert!((big.grant_emission(2.0) - 2.0).abs() < 1e-5);
    }

    #[test]
    fn granting_is_monotonic_in_both_arguments() {
        let mut prev = 0.0;
        for h in [1.0f32, 1.5, 2.0, 4.0, 8.0, 16.0] {
            let g = OutputTransform::Hdr { headroom: h }.grant_emission(6.0);
            assert!(g >= prev, "headroom {h} granted less than the one below it");
            prev = g;
        }
        let t = OutputTransform::Hdr { headroom: 4.0 };
        assert!(t.grant_emission(2.0) <= t.grant_emission(3.0));
    }

    #[test]
    fn a_dim_emitter_is_never_boosted() {
        // Below white there is nothing to ration.
        for t in [OutputTransform::Sdr, OutputTransform::Hdr { headroom: 8.0 }] {
            assert_eq!(t.grant_emission(0.5), 0.5);
            assert_eq!(t.grant_emission(1.0), 1.0);
        }
    }

    #[test]
    fn alpha_passes_through_every_transform() {
        let c = Color::linear(2.0, 2.0, 2.0, 0.25);
        for t in [
            OutputTransform::Linear,
            OutputTransform::Sdr,
            OutputTransform::Hdr { headroom: 2.0 },
        ] {
            assert_eq!(t.apply(c).a, 0.25);
        }
    }
}
