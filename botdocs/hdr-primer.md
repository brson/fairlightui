# HDR, tone mapping, and the three operating systems

For someone who writes software but has not spent years in colour. It explains
the vocabulary, then the part that actually bites: every platform hands you a
number called "white" and they do not agree on what it means. The last
sections say where fairlightui sits.

Companion documents: `botdocs/windows-cross.md` for building and running on
Windows, `botdocs/wsl-gpu.md` for the GPU on WSL,
`botdocs/fairlightui-authoring.md` for how colour and material are authored.

**Contents**

- [1. HDR is not "brighter"](#user-content-1-hdr-is-not-brighter)
- [2. Nits, and why the numbers feel arbitrary](#user-content-2-nits-and-why-the-numbers-feel-arbitrary)
- [3. Tone mapping, and the fact that you are already doing it](#user-content-3-tone-mapping-and-the-fact-that-you-are-already-doing-it)
- [4. The two ways to encode HDR](#user-content-4-the-two-ways-to-encode-hdr)
  - [scRGB — relative, linear, floating point](#user-content-scrgb--relative-linear-floating-point)
  - [PQ / HDR10 / BT.2100 — absolute, non-linear, 10-bit integer](#user-content-pq--hdr10--bt2100--absolute-non-linear-10-bit-integer)
  - [Which one](#user-content-which-one)
- [5. The anchor problem](#user-content-5-the-anchor-problem)
- [6. What each OS gives you](#user-content-6-what-each-os-gives-you)
  - [Windows](#user-content-windows)
  - [macOS](#user-content-macos)
  - [Linux](#user-content-linux)
- [7. What is specific about a UI](#user-content-7-what-is-specific-about-a-ui)
- [8. Where fairlightui sits](#user-content-8-where-fairlightui-sits)
  - [What the display reports](#user-content-what-the-display-reports)
  - [The transform](#user-content-the-transform)
  - [The surface](#user-content-the-surface)
  - [Still open](#user-content-still-open)
- [9. Glossary](#user-content-9-glossary)
- [Sources](#user-content-sources)

## 1. HDR is not "brighter"

The intuition that HDR means a brighter picture is wrong in a way that leads to
bad decisions. HDR means there is room *above white*.

On an SDR display, the brightest thing you can draw is 1.0, and that is white.
A sheet of paper is white. The sun reflecting off a chrome knob is also white.
The display has one value for both, so the only way to suggest "this is
glowing" is to make everything around it darker.

An HDR display shows white at the same comfortable brightness as before, and
then has *more range on top*. Paper still sits where paper sits; the highlight
goes above it. That extra range is **headroom**, and it is the entire point.
Turning HDR on and making the whole UI brighter is the failure mode, not the
goal — it is why so much HDR content looks washed out or fatiguing.

Three terms for the rest of this document:

- **Diffuse white** (also *paper white*, *reference white*, *graphics white*):
  the brightness of an ordinary white surface. Where background panels, text,
  and most of a UI live.
- **Peak**: the brightest the display can physically go.
- **Headroom**: peak divided by diffuse white. A multiplier. 1.0 means none —
  an SDR display. 4.0 means highlights can go four times brighter than paper.

Headroom is the number a renderer actually needs. Absolute brightness matters
much less than the ratio, because vision adapts to the overall light level but
reads *relative* brightness as "this thing is emitting".

## 2. Nits, and why the numbers feel arbitrary

A **nit** (cd/m²) is a unit of luminance — light per unit area coming off the
screen. Rough anchors:

| | nits |
| --- | --- |
| sRGB reference white, the old standard | 80–100 |
| A typical desktop monitor in a lit room | 200–350 |
| Windows default "SDR content brightness" on an HDR monitor | ~200 |
| Broadcast HDR diffuse white (ITU-R BT.2408) | 203 |
| Decent HDR monitor peak | 600–1000 |
| High-end HDR peak | 1500–4000 |

Two are worth remembering because they cause specific bugs. **80 nits** is the
number Windows bakes into scRGB, and **203 nits** is what the broadcast world
standardised on for diffuse white in HDR, explicitly including graphics
overlaid on video. They are not the same, and neither is what your display is
actually doing.

## 3. Tone mapping, and the fact that you are already doing it

The renderer composites in **unbounded linear light**: 6.0 means six times
diffuse white, and nothing clamps it. That is the right way to compute —
lighting maths is only correct in linear light with no ceiling — but a display
has a ceiling. **Tone mapping** squashes the unbounded range into what the
display can show.

This is not an HDR feature. fairlightui tone maps on every display:
`OutputTransform::Sdr` is Khronos PBR Neutral with its black toe removed (the
toe crushed the dark themes), chosen because ACES and AgX desaturate, and with
sRGB-authored theme colours that makes bright yellows and blues arrive as the
wrong colour. Below its knee it is the identity, so a theme colour renders as
itself; diffuse white lands at 0.88, leaving room above it for a glow.

The currency of tone mapping is **saturation**. An emitter asking for 6×
diffuse white on an SDR panel has to come back under 1.0, and the only way to
say "brighter than white" without going brighter is to desaturate towards
white — `#4fc3f7` at 6× arrives as a pale blue-white. That is a real loss of
design intent, and it is exactly what headroom buys back.

So HDR is not a new capability bolted on. It is the same tone-mapping stage with
a larger output range, which means it throws away less.

## 4. The two ways to encode HDR

### scRGB — relative, linear, floating point

Values are linear light, 1.0 anchored to a reference white, and **values above
1.0 are legal**. Needs 16-bit float per channel, double the bandwidth of 8-bit.
Negative values are legal too and encode colours outside sRGB's gamut.

The natural fit for a renderer that already composites in linear fp16: the
surface is then very nearly a passthrough of what you already have.

### PQ / HDR10 / BT.2100 — absolute, non-linear, 10-bit integer

Values are encoded through the **PQ** transfer function (SMPTE ST.2084), where a
code value means an absolute luminance — 0.58 in PQ *is* 203 nits, on every
display. Fits in 10 bits per channel, the bandwidth of ordinary 8-bit SDR.

The catch is that "absolute" means *you* decide what nit value everything gets:
you must know the display's real capability, tone map to it yourself, and
implement the PQ encoder.

**HLG** is a third encoding, relative like scRGB but log-shaped, designed for
broadcast so one signal serves SDR and HDR TVs. Not relevant to a desktop UI.

### Which one

For a desktop application, scRGB, essentially always. It works on SDR and HDR
displays without a branch, composites correctly with the rest of the desktop,
and leaves the final mapping to the panel to the OS. Microsoft's guidance says
to use it for general-purpose apps and treats HDR10 as a bandwidth optimisation
for fullscreen video and games.

The exception is a platform that does not offer it, and on Linux that is a
per-compositor answer rather than a property of Linux — see §6.

## 5. The anchor problem

Every platform gives you a surface where you write floating-point linear
values. **They disagree about what 1.0 means.**

| Platform / mode | What `1.0` means |
| --- | --- |
| Windows, display in **HDR** mode | Exactly **80 nits**, always, regardless of user settings |
| Windows, display in **SDR** or WCG mode | The display's white, whatever that is |
| macOS EDR | SDR white — whatever the display is currently showing as white |
| Wayland | Whatever you say — the image description attached to the surface carries a `reference_lum` in nits |

Windows is the odd one. In HDR mode, 1.0 for a UI background renders at 80
nits — noticeably dimmer than the rest of the desktop, which sits at the user's
chosen SDR brightness of maybe 200. The fix is documented and mandatory:

```
scale = sdr_white_level_nits / 80.0
```

Multiply linear values by that before presenting. Microsoft names the 80
(`D2D1_SCENE_REFERRED_SDR_WHITE_LEVEL`). The value to read is
`DISPLAYCONFIG_SDR_WHITE_LEVEL` via `QueryDisplayConfig` — the "SDR content
brightness" slider in Settings — and it moves while your app is running.

The trap is the asymmetry: in SDR mode the same scale **double-corrects**,
because there the OS already reads 1.0 as display white. The scale is
conditional on the display being in HDR mode.

macOS has no equivalent step: EDR is defined relative to current SDR white, so
1.0 is already paper white. This is why the platforms can share a concept but
not a code path, and why fairlightui's `DisplayInfo` has one variant per
platform rather than one struct of numbers every platform fills in somehow
(§8).

## 6. What each OS gives you

| | Windows | macOS | Linux (Wayland) |
| --- | --- | --- | --- |
| Reports | absolute nits | relative multipliers | per output, over the protocol |
| Headroom | computed: peak / SDR white | given, potential and current | computed from `luminances` |
| Anchor of 1.0 | 80 nits in HDR mode | current SDR white | declared by the client |
| Through wgpu 30 | yes, via DXGI | yes, via `NSScreen` | nothing |

### Windows

The mature one, and the only one with absolute numbers.

- `IDXGIOutput6::GetDesc1` gives ST.2086 static metadata: `MaxLuminance` (peak
  on a small patch), `MaxFullFrameLuminance` (sustained, whole screen),
  `MinLuminance`, and the panel's primaries. These describe the *panel*.
- `DISPLAYCONFIG_SDR_WHITE_LEVEL` gives the user's paper white. This describes
  the *user's preference* and moves with a slider.
- `DXGI_OUTPUT_DESC1::ColorSpace` says whether the display is in SDR or HDR
  mode right now. It cannot distinguish plain SDR from Advanced-Colour SDR.
- Headroom is not given; it is `max_nits / sdr_white_nits`, and it moves with
  the slider.
- Windows composites in fp16 scRGB (CCCS) whenever Advanced Colour is on, so an
  fp16 scRGB surface is exactly what the compositor wants.
- There is no capability-change event for a Win32 app. The documented approach
  is to poll `IDXGIFactory1::IsCurrent` per frame and re-query when it goes
  false, and to handle window moves.

Two ceilings, not one. Power and thermal limits can put `MaxFullFrameLuminance`
far below `MaxLuminance`. For a UI — mostly large lit panels rather than sparse
highlights — the full-frame number is the honest one to tone map against.
Microsoft's docs say not to derive one from the other.

### macOS

Relative multipliers, no absolute nits.

- `maximumPotentialExtendedDynamicRangeColorComponentValue` — capability. Use it
  to decide *whether* to go HDR. 1.0 means the display cannot.
- `maximumExtendedDynamicRangeColorComponentValue` — headroom right now. Use it
  for tone mapping.
- They differ for a reason peculiar to macOS: the current value only rises once
  EDR content is on screen. Gate on it and you never ask, so you never get any.
  The documented pattern is to fall back to the potential value while current
  is still 1.0.
- Headroom moves with display brightness — *lowering* brightness increases
  it, because headroom is peak over current white.
- The layer has to opt in: `wantsExtendedDynamicRangeContent`, an extended
  colour space, and a float format. Miss the colour space and values above 1.0
  are silently clipped. wgpu 30 does this when the surface is configured
  `ExtendedSrgbLinear`.
- Changes arrive via `NSApplicationDidChangeScreenParametersNotification`.

### Linux

Better than its reputation, and worse than it sounds.

The Wayland colour-management protocol is in wayland-protocols' staging set
(`wp_color_manager_v1`, version 3 in the copy `wayland-protocols` 0.32.13
vendors). Mesa's Vulkan WSI implements it from 25.1, which lights up
`VK_EXT_swapchain_colorspace` and `VK_EXT_hdr_metadata`. KWin, GNOME, Hyprland
and Niri support it. X11 has none and never will.

Two caveats hold on every Linux configuration:

1. It is a **Vulkan** path. wgpu's GL backend reports
   `SurfaceColorSpaces::SRGB` and nothing else (`wgpu-hal` 30.0.1,
   `gles/adapter.rs`). No GL path reaches HDR — which rules out WSL, where the
   GPU is reached through GL (`botdocs/wsl-gpu.md`), as well as WSLg's
   compositor, which implements none of the protocol.
2. wgpu reports *nothing* about the display. `DisplayHdrInfo` comes from an
   `Option<DxgiHdrSource>` built from an `hwnd`
   (`vulkan/swapchain/native.rs`); off Windows it is `None`, so every field —
   `luminance`, `headroom`, `coarse` and the rest — is `None`. You can request a
   colour space; you cannot ask what the display can do. The protocol reports
   it per output, so reading it means talking to Wayland directly.

#### What a GNOME machine actually offers

Measured 2026-09-04 on the native development machine: Fedora 42, GNOME/Mutter,
AMD Radeon 780M (RADV), Mesa 25.2.8.

*The extensions are all there.* `VK_EXT_swapchain_colorspace`,
`VK_KHR_get_surface_capabilities2` and `VK_EXT_surface_maintenance1` on the
instance; `VK_EXT_hdr_metadata`, `VK_EXT_swapchain_maintenance1`,
`VK_KHR_present_id` and `VK_KHR_present_wait` on the device. wgpu-hal 30
enables `VK_EXT_swapchain_colorspace` unconditionally.

*The compositor support is thin.* Mutter advertised `wp_color_manager_v1` at
version 1, the `perceptual` intent only, and the features `parametric`,
`set_primaries`, `set_tf_power` and `set_luminances` — not
`set_mastering_display_primaries`, and not `extended_target_volume`, the one
that permits a target volume larger than the primary volume, which is the HDR
case.

*The panel is SDR.* The built-in `eDP-1` reports sRGB primaries, sRGB transfer,
and `luminances { min 0.2, max 80, reference 80 }` — headroom exactly 1.0. Its
EDID has no CTA-861 block, so no HDR metadata at all.

#### scRGB is missing on GNOME, and it is Mutter's doing

The Vulkan surface there offers `SRGB_NONLINEAR`, `PASS_THROUGH_EXT`,
`BT709_LINEAR_EXT`, `BT709_NONLINEAR_EXT`, `BT2020_LINEAR_EXT` and
`HDR10_ST2084_EXT` — no `EXTENDED_SRGB_LINEAR_EXT`. Through wgpu it is starker:
`map_vk_color_space` (`vulkan/conv.rs`) has no variant for the BT.709/BT.2020
linear spaces or passthrough, so every format, `Rgba16Float` included, reports
`SRGB | BT2100_PQ`. The only non-sRGB space reachable is `Bt2100Pq`.

That is not "Linux does not do scRGB". Mesa's Wayland WSI
(`src/vulkan/wsi/wsi_common_wayland.c`) maps `EXTENDED_SRGB_LINEAR_EXT` to sRGB
primaries plus `ext_linear`, flagged `needs_extended_range`, and
`wsi_wl_display_determine_colorspaces` skips exactly those entries when the
compositor did not advertise the feature:

```c
if (!display->color_features.extended_target_volume &&
    colorspace_mapping[i].needs_extended_range)
   continue;
```

| Compositor | `extended_target_volume` | `windows_scrgb` |
| --- | --- | --- |
| Mutter | no | no |
| KWin | yes | yes |
| Hyprland | yes | yes |
| wlroots | compositor's choice | compositor's choice |

KWin and Hyprland send it unconditionally at bind time, so Mesa would hand them
`ExtendedSrgbLinear`. Mutter never sends it — a known gap, GNOME/mutter #4083,
not a design position.

Structural limits, for completeness: Mesa's X11 WSI hardcodes
`SRGB_NONLINEAR`, and direct-to-KMS (`VK_KHR_display`) offers only sRGB and
`HDR10_ST2084`. Whether NVIDIA's proprietary WSI exposes
`EXTENDED_SRGB_LINEAR_EXT` on Wayland would have to be measured.

So on GNOME it is PQ or nothing; on KDE or Hyprland the Windows shape mostly
carries over, which makes a KDE session the cheap way to try scRGB on Linux.
`PASS_THROUGH_EXT` is an escape hatch: the Vulkan spec sanctions it so an
application can drive `wp_color_management_surface_v1` itself — at the cost of
leaving wgpu's surface abstraction behind.

## 7. What is specific about a UI

Most HDR writing is about film and games. A control surface differs in three
ways.

**Almost all of it is diffuse white or below.** Panels, text, borders, knob
bodies. These must sit at paper white and must not creep up when HDR turns on.
BT.2408 says the same for broadcast graphics: map them to graphics white, not
toward peak.

**The emitters are the whole reason to bother.** A lit meter segment, an armed
channel, an indicator at 6× drive. On SDR they desaturate towards white and
lose their identity as a colour. With headroom they stay saturated *and* read as
emitting. That is the visible payoff, and it is a small fraction of the pixels.

**It is a large-area image, not a sparse-highlight one.** A bright theme fills
the screen, which is where `MaxFullFrameLuminance` beats `MaxLuminance`, and
where a curve tuned on film highlights misbehaves.

And it is a tool someone stares at for eight hours. The user's existing SDR
brightness preference is a better diffuse white than any number we could
invent, which is another argument for reading the OS value.

## 8. Where fairlightui sits

The decision and the curves live in `fairlightui_core::output`, on the CPU and
under test; `output_fs` in `fairlightui-gpu`'s `shaders.wgsl` is their
transliteration. The pipeline composites in `Rgba16Float` linear light, so the
only HDR-specific work is at the very end.

### What the display reports

`DisplayInfo` holds what each platform reports and nothing else:

```rust
pub enum DisplayInfo {
    Sdr,
    Edr { potential: f32, current: f32 },
    Windows { max_nits: f32, max_full_frame_nits: f32,
              sdr_white_nits: f32, hdr_active: bool },
}
```

`display_info` in `fairlightui-view` fills it from `Surface::display_hdr_info`:
`Edr` from wgpu's `headroom`, `Windows` from its `luminance`, and `Sdr` for
everything else — every Linux and WSL configuration included, which is not the
statement "this display is SDR" but leads to the same place. On Windows wgpu
makes the `GetDesc1` and `QueryDisplayConfig` calls itself, so the toolkit
needs no `windows` crate. `hdr_active` is wgpu's `coarse.high_dynamic_range`,
which on Windows is derived from the output's current colour space: the live
mode, not mere capability.

`headrooms()` is the common currency, a `(potential, current)` pair in
multiples of diffuse white:

| `DisplayInfo` | potential | current |
| --- | --- | --- |
| `Sdr` | 1.0 | 1.0 |
| `Edr` | `potential` | `current` |
| `Windows`, HDR mode | `max_nits / sdr_white_nits` | `max_full_frame_nits / sdr_white_nits` |
| `Windows`, SDR mode, or a non-finite or non-positive white | 1.0 | 1.0 |

So `DisplayInfo` itself is in nits on Windows; only the pair is in multiples of
white. On Windows the pair is *peak against sustained*: peak decides whether HDR is
worth having, sustained is what the curve aims at, because a UI is a large lit
area.

### The transform

`OutputTransform::select` takes the pair. Below `MIN_USEFUL_HEADROOM` (1.2) of
potential it is `Sdr`; otherwise the headroom is the current value clamped into
`[1.0, potential]`, and if that is still under 1.2 it is `Sdr` too, else
`Hdr { headroom }`. `Hdr` leaves everything at or below diffuse white alone and
rolls off what is above it with a Reinhard-style shoulder asymptotic to the
headroom (`hdr_rolloff`), so nothing hard-clips.

Emitters are granted drive before any of that. `grant_emission` gives an
emitter as much over-white as the headroom allows plus `SDR_EMISSION_ALLOWANCE`
(0.3), decided on the peak channel so the hue survives; on SDR every request
above 1.3× arrives as 1.3×. What the display refused is not lost: the bloom
pass spends it as area, so a 6× indicator and a 12× alarm still differ on a
panel with no headroom. Bloom is added before the output transform, so glow is
tone mapped like any other light.

`output_fs` then runs, in order:

1. the OOTF, `--gamma` (default 1.0, the identity) — a viewing-condition
   control, set by the viewer and never by a document;
2. the curve: `pbr_neutral` for `Sdr`, `hdr_rolloff` for `Hdr`, nothing for
   `Linear` (tests and snapshots);
3. `white_scale`, the anchor.

The anchor goes last so the curve and the headroom work in multiples of diffuse
white on every platform; `white_scale` is the one step that knows what the
surface calls white. `the_white_anchor_scales_the_output_and_leaves_the_curve_alone`
in `fairlightui-gpu`'s render tests pins that ordering.

### The surface

`fairlightui_gpu::surface_choice` prefers `Rgba16Float` in
`ExtendedSrgbLinear`, where the output pass's linear values are a passthrough,
and otherwise an `*Srgb` format in `Srgb`, where the hardware encodes on write.
HDR10 is never chosen (§4): it needs an encoder we have not written and a
ceiling Linux does not report. The extended surface is only asked for when
`is_hdr_capable()` — potential above 1.0 — since sixteen bits a channel is
twice the bandwidth and buys nothing on a display that cannot exceed its white.

`Present::query` in `fairlightui-view` decides the surface, the transform and
the anchor together. `white_scale` is `scrgb_white_scale()` on an
extended-linear surface and 1.0 on an `*Srgb` one, where the OS already lifts
SDR content and applying it would correct twice. `scrgb_white_scale()` is
`sdr_white_nits / 80` on Windows in HDR mode and 1.0 everywhere else.

The display is re-queried on resize, move and scale-factor change, and the
swapchain is reconfigured if the format or colour space changed — turning HDR
on in Settings is a new swapchain, not a new uniform. The brightness slider
moving while the window is still goes unnoticed: Microsoft's answer is
polling `IDXGIFactory1::IsCurrent`, which wgpu does not expose.

`--sdr` forces `DisplayInfo::Sdr`, which separates "the colour is wrong" from
"the surface is wrong" in one run.

| Host | Display query | Surface |
| --- | --- | --- |
| `fairlightui-view` window | yes | as above |
| `fairlightui-baseview` plugin window | no | `*Srgb`, `Sdr` transform |
| `--png` | no | `Rgba8UnormSrgb` image, `Sdr` transform, `white_scale` 1.0 |

The plugin window stays SDR because it is a child of a host's window, and what
that host's compositing does with a wide-gamut child is unanswered. `--caps`
lists adapters but has no surface, so it reports no display.

### Still open

- **Nobody has judged it.** The HDR path has been seen on a Windows HDR panel,
  not evaluated: whether 1.2 is the right threshold, whether the shoulder suits
  a control surface, whether emitters read as emitting rather than merely
  bright. macOS has not been run at all.
- **The macOS ramp.** `select` clamps current headroom up to 1.0 rather than
  falling back to potential, so a capable Mac reporting current 1.0 gets the
  extended surface but the `Sdr` transform, and is only re-queried on a
  resize or move.
- **Linux.** wgpu hands us nothing, so numbers would come from the protocol
  directly, and the anchor there is not read but *declared* in the image
  description's `reference_lum`. On KWin or Hyprland the scRGB surface exists;
  on Mutter only PQ is reachable.
- **Metadata.** wgpu writes no HDR metadata (`SetHDRMetaData`,
  `vkSetHdrMetadataEXT`).

## 9. Glossary

- **CCCS** — Windows' canonical composition colour space: scRGB primaries,
  linear, fp16. What the DWM blends in when Advanced Colour is on.
- **Diffuse white / paper white / reference white / graphics white** — the
  brightness of an ordinary white surface. Four names, one idea.
- **EDR** — Apple's Extended Dynamic Range. Relative headroom over SDR white.
- **EOTF / transfer function** — the mapping between stored code values and
  emitted light. sRGB's ~2.2 gamma and PQ are both transfer functions.
- **Gamut** — the range of *colours* (chromaticities) reproducible, as opposed
  to the range of brightnesses. sRGB, Display P3, BT.2020, widening.
- **Headroom** — peak over diffuse white, as a multiplier.
- **HLG** — Hybrid Log-Gamma. Relative HDR encoding for broadcast.
- **MaxCLL** — maximum content light level. The brightest pixel in the content,
  as opposed to what the display can do.
- **Nit** — cd/m². Unit of luminance.
- **OOTF** — scene light to display light, the composition of encoding and
  decoding. Unity for sRGB graphics, about 1.2 for broadcast.
- **PQ / ST.2084** — the absolute HDR transfer function. Code value means nits.
- **scRGB** — linear extended-range sRGB. Values may exceed 1.0 and go negative.
- **ST.2086** — the static metadata standard describing a display's or content's
  colour volume: peak, minimum, primaries.
- **Tone mapping** — compressing unbounded rendered light into displayable
  range.
- **WCG** — wide colour gamut. Often travels with HDR, but a separate axis.

## Sources

- [Use DirectX with Advanced Color on high/standard dynamic range displays](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range) — Microsoft. The 80-nit anchor, the SDR/HDR interpretation table, the scale factor, swap chain setup, tone mapping guidance.
- [White level adjustment effect](https://learn.microsoft.com/en-us/windows/win32/direct2d/white-level-adjustment-effect) — Microsoft. `D2D1_SCENE_REFERRED_SDR_WHITE_LEVEL`.
- [Explore HDR rendering with EDR, WWDC21](https://developer.apple.com/videos/play/wwdc2021/10161/) — Apple. The potential/current distinction and the ramp behaviour.
- [Display EDR content with Core Image, Metal, and SwiftUI, WWDC22](https://developer.apple.com/videos/play/wwdc2022/10114/) — Apple.
- [Report ITU-R BT.2408-8 (11/2024)](https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BT.2408-8-2024-PDF-E.pdf) — 203 nits, and the guidance to map graphics to graphics white.
- [Mesa's Vulkan WSI Now Supports Wayland Color Management](https://www.phoronix.com/news/Mesa-Vulkan-WSI-HDR-CM) — Phoronix. Mesa 25.1 timing.
- [HDR monitor support](https://wiki.archlinux.org/title/HDR_monitor_support) — ArchWiki. Compositor and driver status.
- [wgpu 30](https://docs.rs/wgpu/30.0.1/wgpu/index.html) — `SurfaceConfiguration::color_space`, `SurfaceCapabilities::format_capabilities`, `Surface::display_hdr_info`.
- wgpu-hal 30.0.1 source: `gles/adapter.rs` (sRGB only), `vulkan/conv.rs`
  (the colour-space map and what it omits), `dx12/mod.rs` (`SetColorSpace1`),
  `vulkan/swapchain/native.rs` (`hdr_source` is DXGI-only),
  `auxil/dxgi/hdr.rs` (the luminances, SDR white and HDR mode),
  `metal/surface.rs` (EDR).
- `color-management-v1.xml` as vendored by `wayland-protocols` 0.32.13 — feature
  and transfer-function enums, the units of `luminances`, `create_windows_scrgb`.
- Mesa `main`, read 2026-09-04: `src/vulkan/wsi/wsi_common_wayland.c`
  (`colorspace_mapping[]`, `wsi_wl_display_determine_colorspaces`),
  `wsi_common_x11.c`, `wsi_common_display.c`.
- Compositor sources, read 2026-09-04, in their advertise-features functions:
  Mutter `src/wayland/meta-wayland-color-management.c`, KWin
  `src/wayland/colormanagement_v1.cpp`, Hyprland
  `src/protocols/ColorManagement.cpp`, wlroots `types/wlr_color_management_v1.c`.
- [GNOME/mutter issue #4083, "color management: support scRGB"](https://gitlab.gnome.org/GNOME/mutter/-/work_items/4083).
- [GNOME 48 Mutter merges wp_color_management_v1 support](https://www.phoronix.com/news/GNOME-wp_color_management_v1) — Phoronix.
- [Color management on the Vulkan Wayland platform](https://github.com/KhronosGroup/Vulkan-Docs/issues/2307) — Khronos, on `PASS_THROUGH_EXT` as the opt-out from WSI colour management.

The GNOME measurements came from three throwaway probes — a Wayland client
dumping `wp_color_manager_v1` features and output image descriptions, an `ash`
program listing extensions and the surface's `VkColorSpaceKHR` set, and a
wgpu 30 program reporting `format_capabilities` and `display_hdr_info`. None
are checked in.
