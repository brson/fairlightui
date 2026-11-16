# HDR, tone mapping, and the three operating systems

Written 2026-09-03, for someone who writes software but has not spent years in
colour. It explains the vocabulary, then the part that actually bites: every
platform hands you a number called "white" and they do not agree on what it
means. Revised 2026-09-04: the Linux section is now grounded in measurements
from the native machine rather than in what WSL could not do.

Companion documents: `botdocs/windows-cross.md` for building and running on
Windows, `botdocs/wsl-gpu.md` for why WSL renders in software,
`botdocs/fairlightui-authoring.md` for how colour and material are authored in
the toolkit.

## 1. HDR is not "brighter"

The intuition that HDR means a brighter picture is wrong in a way that leads to
bad decisions. HDR means there is room *above white*.

On an SDR display, the brightest thing you can draw is 1.0, and that is white.
A sheet of paper is white. The sun reflecting off a chrome knob is also white.
The display has one value for both, so the highlight and the paper are the same
brightness, and the only way to suggest "this is glowing" is to make everything
around it darker.

An HDR display shows white at the same comfortable brightness as before, and
then has *more range on top*. Paper still sits where paper sits. The highlight
goes above it. That extra range is called **headroom**, and it is the entire
point. Turning HDR on and making your whole UI brighter is the failure mode,
not the goal — it is why so much HDR content looks washed out or fatiguing.

Three terms for the rest of this document:

- **Diffuse white** (also *paper white*, *reference white*, *graphics white*):
  the brightness of an ordinary white surface. Where your background panels,
  your text, and most of a UI live.
- **Peak**: the brightest the display can physically go.
- **Headroom**: peak divided by diffuse white. A multiplier. 1.0 means no
  headroom at all — an SDR display. 4.0 means highlights can go four times
  brighter than paper.

Headroom is the number a renderer actually needs. Absolute brightness in nits
matters much less than the ratio, because human vision adapts to the overall
light level but reads *relative* brightness as "this thing is emitting".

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

Two of these are worth remembering because they cause specific bugs. **80 nits**
is the number Windows bakes into scRGB, and **203 nits** is the number the
broadcast world standardised on for diffuse white in HDR, including explicitly
for graphics and UI overlaid on video. They are not the same and neither is
what your display is actually doing.

## 3. Tone mapping, and the fact that you are already doing it

The renderer composites in **unbounded linear light**: a value of 6.0 means six
times diffuse white, and nothing clamps it. That is the right way to compute —
lighting maths is only correct in linear light with no ceiling — but a display
has a ceiling. **Tone mapping** is the function that squashes the unbounded
range into what the display can show.

This is not an HDR feature. `fairlightui` already tone maps: `OutputTransform::Sdr`
is Khronos PBR Neutral with the black toe removed, chosen (per the comment in
`output.rs`) because ACES and AgX desaturate, and with sRGB-authored theme
colours that means bright yellows and blues arrive as the wrong colour.

The choice of curve matters because the currency of tone mapping is
**saturation**. An emitter asking for 6× diffuse white on an SDR panel has to
come back under 1.0. The only way to signal "this is brighter than white" when
you cannot go brighter is to desaturate towards white — so `#4fc3f7` at 6× drive
arrives as a pale blue-white. That is a real loss of design intent, and it is
exactly what headroom buys back. `SDR_EMISSION_ALLOWANCE = 0.3` in `output.rs`
is the acknowledgement that a little of this is affordable and a lot is not.

So HDR is not a new capability bolted on. It is the same tone-mapping stage with
a larger output range, which means it throws away less.

## 4. The two ways to encode HDR

### scRGB — relative, linear, floating point

Values are linear light, 1.0 anchored to a reference white, and **values above
1.0 are legal**. Needs 16-bit float per channel (64 bits per pixel, double the
bandwidth of 8-bit). Negative values are legal too and encode colours outside
sRGB's gamut.

This is the natural fit for a renderer that already composites in linear fp16,
because the surface is then very nearly a passthrough of what you already have.

### PQ / HDR10 / BT.2100 — absolute, non-linear, 10-bit integer

Values are encoded through the **PQ** transfer function (SMPTE ST.2084), where a
code value means an absolute luminance in nits — 0.58 in PQ *is* 203 nits, on
every display, forever. Fits in 10 bits per channel, so it costs the same
bandwidth as ordinary 8-bit SDR.

The catch is that "absolute" means *you* decide what nit value everything gets,
which means you must know the display's real capability and tone map to it
yourself, and you must implement the PQ encoder.

**HLG** is a third encoding, relative like scRGB but log-shaped, designed for
broadcast so one signal serves SDR and HDR TVs. Not relevant to a desktop UI.

### Which one

For a desktop application: scRGB, essentially always. It works on both SDR and
HDR displays without a branch, it composites correctly with the rest of the
desktop, and it lets the OS do the final mapping to the panel. Microsoft's own
guidance says to use it for general-purpose apps and treats 10-bit HDR10 as a
bandwidth optimisation for fullscreen video players and games.

The exception is a platform that does not offer it, and on Linux that turns out
to be a per-compositor answer rather than a property of Linux — see §6.

## 5. The anchor problem

Here is the part that causes real bugs. Every platform gives you a surface where
you write floating-point linear values. **They disagree about what 1.0 means.**

| Platform / mode | What `1.0` means |
| --- | --- |
| Windows, display in **HDR** mode | Exactly **80 nits**, always, regardless of user settings |
| Windows, display in **SDR** or WCG mode | The display's white, whatever that is |
| macOS EDR | SDR white — whatever the display is currently showing as white |
| Wayland | Whatever you say it is — the image description you attach to the surface carries a `reference_lum` in nits |

Windows is the odd one, and the consequence is specific. In HDR mode, if you
write 1.0 for your UI background, it renders at 80 nits — noticeably dimmer than
the user's desktop, which sits at their chosen SDR brightness of maybe 200 nits.
Your app looks murky next to every other window. The fix is documented and
mandatory:

```
scale = sdr_white_level_nits / 80.0
```

Multiply your linear values by that before presenting. Microsoft names 80 as a
constant for it (`D2D1_SCENE_REFERRED_SDR_WHITE_LEVEL`). The value to read is
`DISPLAYCONFIG_SDR_WHITE_LEVEL` via `QueryDisplayConfig` — the "SDR content
brightness" slider in Settings — and it moves while your app is running.

And the asymmetry is the trap: in SDR mode, applying that same scale
**double-corrects**, because there the OS already interprets 1.0 as display
white. The scale is conditional on the display being in HDR mode.

macOS has no equivalent step. EDR is defined relative to current SDR white, so
1.0 is already paper white by construction. This is why the two platforms cannot
share a code path, only a concept.

## 6. What each OS gives you

### Windows

The mature one, and the only one where you get absolute numbers.

- `IDXGIOutput6::GetDesc1` gives ST.2086 static metadata: `MaxLuminance` (peak
  on a small patch), `MaxFullFrameLuminance` (sustained, whole screen),
  `MinLuminance`, and the panel's primaries. These describe the *panel*.
- `DISPLAYCONFIG_SDR_WHITE_LEVEL` gives the user's paper white. This describes
  the *user's preference* and moves with a slider.
- `DXGI_OUTPUT_DESC1::ColorSpace` says whether the display is currently in SDR
  or HDR mode. Note it cannot distinguish plain SDR from Advanced-Colour SDR.
- Headroom is not given. You compute it: `max_nits / sdr_white_nits`.
- Windows composites in fp16 scRGB (it calls this CCCS) whenever Advanced Colour
  is on, so an fp16 scRGB surface is exactly what the compositor wants.
- There is no event for capability changes in a Win32 app. The documented
  approach is to poll `IDXGIFactory1::IsCurrent` per frame and re-query when it
  goes false, and to handle window-move messages.

Two ceilings, not one. `MaxLuminance` is a small-patch peak; `MaxFullFrameLuminance`
is what the panel sustains when most of the screen is lit, and power and thermal
limits can put it far below the peak. For a UI — which is mostly large lit panels
rather than sparse specular highlights — the full-frame number is the honest one
to tone map against. Microsoft's docs say not to derive one from the other.

### macOS

Relative multipliers, no absolute nits at all.

- `maximumPotentialExtendedDynamicRangeColorComponentValue` — capability. Use it
  to decide *whether* to go HDR. 1.0 means the display cannot.
- `maximumExtendedDynamicRangeColorComponentValue` — headroom right now. Use it
  for tone mapping.
- The two differ for a reason peculiar to macOS: the current value only rises
  once EDR content is actually on screen. Gate on the current value and you
  never ask, so you never get any. The documented pattern is to fall back to the
  potential value when current is still 1.0.
- Headroom also moves with display brightness — *lowering* screen brightness
  increases headroom, because headroom is peak over current white.
- Requires opting the layer in: `wantsExtendedDynamicRangeContent`, an extended
  colour space, and a float pixel format. Miss the colour space and values above
  1.0 are silently clipped.
- Changes arrive via `NSApplicationDidChangeScreenParametersNotification`.

### Linux

Better than its reputation, and worse than it sounds.

The Wayland colour-management protocol is upstream (in wayland-protocols 1.41;
the interfaces are at version 3 in the copy vendored by `wayland-protocols`
0.32.13). Mesa's Vulkan WSI wired it up in 25.1, which lights up
`VK_EXT_swapchain_colorspace` and `VK_EXT_hdr_metadata`. KWin, GNOME, Hyprland
and Niri have support. X11 has none and never will.

Two caveats hold on every Linux configuration:

1. It is a **Vulkan** path. wgpu's GL backend reports `SurfaceColorSpaces::SRGB`
   and nothing else — verified in `wgpu-hal-30.0.1/src/gles/adapter.rs`. No GL
   path anywhere reaches HDR.
2. wgpu reports *nothing* about the display on Linux. `DisplayHdrInfo` is filled
   from `hdr_source`, which is an `Option<DxgiHdrSource>` constructed from an
   `hwnd` — see `wgpu-hal-30.0.1/src/vulkan/swapchain/native.rs`. Off Windows it
   is `None`, so every field comes back `None`: not only `luminance` but
   `headroom`, `chromaticity`, `coarse` and `bits_per_color` as well. You can
   request a colour space; you cannot ask what the display can do. The
   information exists on the wire — the colour-management protocol reports it
   per output — but wgpu does not plumb it through, so reading it means talking
   to Wayland directly.

#### The two Linux machines

Development happens on both a native Linux desktop and WSL2, so this is not a
choice between them. They fail differently, and neither can currently produce an
HDR frame.

**WSL2** — ruled out twice over. It composites through Weston and RDP, and we
reach the GPU through Mesa's d3d12 driver on the *GL* path (see
`botdocs/wsl-gpu.md`). Either fact alone is enough.

**Native — Fedora 42, GNOME/Mutter, AMD Radeon 780M (RADV), Mesa 25.2.8.**
Measured 2026-09-04. This machine has everything the general description
promises, and still cannot do it. Three findings, in increasing order of how
much they matter:

*The extensions are all there.* `VK_EXT_swapchain_colorspace`,
`VK_KHR_wayland_surface`, `VK_KHR_get_surface_capabilities2` and
`VK_EXT_surface_maintenance1` on the instance; `VK_EXT_hdr_metadata`,
`VK_EXT_swapchain_maintenance1`, `VK_KHR_present_id` and `VK_KHR_present_wait`
on the RADV device. wgpu-hal 30 pushes `VK_EXT_swapchain_colorspace`
unconditionally at instance creation, so nothing needs enabling on our side.

*The compositor support is real but thin.* Mutter advertises
`wp_color_manager_v1` at **version 1**, against a protocol that has since
reached version 3. It negotiates the `perceptual` intent only, and the features
`parametric`, `set_primaries`, `set_tf_power` and `set_luminances`. It does
*not* offer `set_mastering_display_primaries` or `extended_target_volume` — the
latter being the one that permits a target colour volume larger than the primary
volume, which is the HDR case. Named transfer functions include `ext_linear` and
`st2084_pq`; named primaries include `bt2020`.

*The display is SDR, and says so.* The built-in `eDP-1` panel's image
description comes back as sRGB primaries, sRGB transfer function, and
`luminances { min 0.2, max 80, reference 80 }` nits — **headroom exactly 1.0**.
The EDID is a bare 128 bytes with no CTA-861 extension block at all, so there is
no HDR static metadata block and the panel never advertises PQ or HLG. This is
an ordinary SDR laptop display, and no amount of protocol support changes that.

#### scRGB is missing here, and it is Mutter's doing

The Vulkan surface on the native machine offers `SRGB_NONLINEAR`,
`PASS_THROUGH_EXT`, `BT709_LINEAR_EXT`, `BT709_NONLINEAR_EXT`,
`BT2020_LINEAR_EXT` and `HDR10_ST2084_EXT`. There is no
`EXTENDED_SRGB_LINEAR_EXT`. Through wgpu 30 the picture is starker still: every
surface format including `Rgba16Float` reports
`SurfaceColorSpaces(SRGB | BT2100_PQ)` and nothing else, because
`map_vk_color_space` in `wgpu-hal-30.0.1/src/vulkan/conv.rs` has no wgpu variant
for the BT.709/BT.2020 linear spaces or for passthrough. So
`SurfaceColorSpace::ExtendedSrgbLinear` is unreachable and the only non-sRGB
space wgpu can reach is `Bt2100Pq`.

The tempting conclusion — Linux does not do scRGB — is wrong, and worth getting
right, because it changes what the Linux arm of this work costs. Mesa's Wayland
WSI has the mapping. `colorspace_mapping[]` in
`src/vulkan/wsi/wsi_common_wayland.c` lists `EXTENDED_SRGB_LINEAR_EXT` as sRGB
primaries plus the `ext_linear` transfer function, flagged
`needs_extended_range = true`. `wsi_wl_display_determine_colorspaces` then walks
that table against what the compositor advertised and skips exactly the
extended-range entries:

```c
if (!display->color_features.extended_target_volume &&
    colorspace_mapping[i].needs_extended_range)
   continue;
```

`extended_target_volume` is the feature Mutter does not send. That one line is
the whole reason scRGB is absent on this machine, and the rest of my measured
colour-space list falls out of the same table: `HDR10_ST2084` appears because
Mutter advertises `bt2020` and `st2084_pq` and PQ needs no extended range;
`DISPLAY_P3_NONLINEAR` and `ADOBERGB_LINEAR` are missing because Mutter (in the
version installed here) advertises neither primary.

Reading the compositors:

| Compositor | `extended_target_volume` | `windows_scrgb` |
| --- | --- | --- |
| Mutter | no | no |
| KWin | yes | yes |
| Hyprland | yes | yes |
| wlroots | compositor's choice | compositor's choice |

KWin and Hyprland both send the feature unconditionally at bind time — not
gated on HDR being enabled — so Mesa would hand them `ExtendedSrgbLinear`.
wlroots parameterises it and leaves the decision to the compositor built on it.
Mutter's list is a hardcoded sequence of `send_supported_feature` calls in
`color_manager_send_supported_events`, with no code path that ever sends
`extended_target_volume`; this is a known gap tracked as GNOME/mutter issue
#4083, not a design position. Note that the installed Mutter is older than
current `main`, which has since added `icc_v2_v4` and more named primaries —
but `main` still does not send `extended_target_volume`.

Two limits that *are* structural, for completeness. X11 never gets any of this:
`wsi_common_x11.c` hardcodes `SRGB_NONLINEAR` at both sites that set a colour
space. And the direct-to-KMS path (`VK_KHR_display`, no compositor) advertises
only `SRGB_NONLINEAR` and `HDR10_ST2084` in its `available_surface_formats[]`,
so it is PQ-only too. Whether NVIDIA's proprietary driver — which ships its own
WSI rather than Mesa's — exposes `EXTENDED_SRGB_LINEAR_EXT` on Wayland is not
something I could establish from source; it would have to be measured.

So the honest statement is narrower than "Linux is PQ-only". On this GNOME
machine we get PQ or nothing, and going scRGB would mean either a different
compositor or waiting on Mutter. A KDE session is the cheap way to test the
scRGB path on Linux if we want one. There is also an escape hatch worth
recording: `PASS_THROUGH_EXT` is advertised here unconditionally, and the Vulkan
spec sanctions it precisely so an application can opt out of WSI colour
management and drive `wp_color_management_surface_v1` itself — at the cost of
doing by hand everything wgpu would otherwise do, and of leaving wgpu's surface
abstraction behind.

So "Linux has no HDR" is out of date as a general statement, and the native
machine gets far closer than WSL does. But neither Linux machine can put an HDR
frame on screen today — WSL for structural reasons, the native one because
Mutter withholds the feature and the panel is SDR regardless — which is why
Windows is where this gets developed and tested first.

## 7. What is specific about a UI

Most HDR writing is about film and games. A control surface is a different
problem in three ways.

**Almost all of it is diffuse white or below.** Panels, text, borders, knob
bodies. These must sit at paper white and must not creep up when HDR turns on.
BT.2408 makes the same point for broadcast graphics: map them to graphics white,
not toward peak, or they overpower everything and make the rest look dull.

**The emitters are the whole reason to bother.** A lit meter segment, a channel
that is armed, an indicator at 6× drive. On SDR these desaturate towards white
and lose their identity as a colour. With headroom they stay saturated *and*
read as emitting. That is the actual, visible payoff, and it is a small
fraction of the pixels.

**It is a large-area image, not a sparse-highlight one.** A bright theme fills
the screen. This is where `MaxFullFrameLuminance` beats `MaxLuminance`, and
where a curve tuned on film highlights will misbehave.

There is also a plain ergonomic point: this is a tool someone stares at for
eight hours. Broadcast picked 203 nits for diffuse white after a lot of
argument about viewing comfort. Whatever we choose, "the user's existing SDR
brightness preference" is a better default than any number we invent, which is
another argument for reading the OS value rather than inventing one.

## 8. Where fairlightui sits today

The pipeline is already in the right shape. It composites in `Rgba16Float`
linear light, `OutputTransform` is a CPU-side decision under test with the
shader as a transliteration, and `DisplayInfo` is denominated in multiples of
diffuse white — which is exactly the unit headroom is measured in.

`OutputTransform::select` implements a two-value rule: decide *whether* to go
HDR from the potential headroom, then tone map to the current one clamped into
`[1.0, potential]`. That rule was written from the macOS ramp behaviour, and it
turns out to say something true on Windows too.

### What was built, 2026-09-05

`DisplayInfo` is an enum with one variant per platform, each holding what that
platform reports and nothing else:

```rust
pub enum DisplayInfo {
    Sdr,
    Edr { potential: f32, current: f32 },
    Windows { max_nits: f32, max_full_frame_nits: f32,
              sdr_white_nits: f32, hdr_active: bool },
}
```

The alternative — one struct of headroom numbers every platform fills in
somehow — was rejected because it forces a meaning onto fields the platform has
no concept of, and because there is nowhere in it for the scRGB anchor, which is
a real quantity on exactly one platform.

`headrooms()` is the common currency, a `(potential, current)` pair in multiples
of diffuse white. On Windows the pair is *peak against sustained*:
`max_nits / sdr_white_nits` decides whether HDR is worth having, and
`max_full_frame_nits / sdr_white_nits` is what the curve aims at, because a UI
is a large lit area rather than a scattering of highlights. In SDR mode the pair
is `(1.0, 1.0)` whatever the panel claims — the peak is real and none of it is
reachable.

`scrgb_white_scale()` is the anchor, and it is 1.0 everywhere but Windows in HDR
mode. **It applies only on an extended-linear surface**: on an `*Srgb` one the
OS already treats 1.0 as display white and lifts SDR content itself, so applying
it there would correct twice. The view therefore decides the surface and the
anchor together, in `Present::query`.

In the renderer it is `Frame::white_scale`, a uniform multiplied in `output_fs`
*after* the tone curve. That ordering is the point: the curve and the headroom
both work in multiples of diffuse white on every platform, and the anchor is the
one step that knows what the surface calls white. A test pins the ratio and
checks alpha does not move with it, which is what would break if the multiply
ever drifted ahead of the curve.

Surface selection is `fairlightui_gpu::surface_choice`, which prefers
`Rgba16Float` in `ExtendedSrgbLinear` and falls back to the `*Srgb` path. It
takes the headroom as an argument: sixteen bits per channel is twice the
bandwidth and buys nothing on a display that cannot exceed its own white, so an
SDR panel and `--sdr` both keep the cheaper surface. HDR10 is never chosen —
see §4.

The display is re-queried on resize, on move, and on a scale-factor change, and
the surface is reconfigured if the answer changed the format or colour space.
Turning HDR on in Settings while the window is open is a new swapchain, not a
new uniform. Microsoft's advice for a Win32 program is to poll
`IDXGIFactory1::IsCurrent` every frame, which wgpu does not expose; the gap that
leaves is the brightness slider moving with the window stationary.

`--sdr` forces the SDR path whatever the display offers. It exists because
comparing the two transforms on one panel in one sitting is otherwise
impossible, and because it separates "the colour is wrong" from "the surface is
wrong" in one run.

### What wgpu turned out to give us

More than expected, and it removed the need for a `windows` crate dependency
entirely. `Surface::display_hdr_info` on Windows fills `luminance` from
`IDXGIOutput6::GetDesc1` *and* `sdr_white_nits` from
`DISPLAYCONFIG_SDR_WHITE_LEVEL` — wgpu makes the `QueryDisplayConfig` call
itself. `coarse.high_dynamic_range` is derived from
`DXGI_OUTPUT_DESC1::ColorSpace`, so despite the conservative wording on the
field it is the *live* HDR mode on Windows and not merely capability, which is
exactly the bit the anchor branches on.

Off Windows and off Apple it reports nothing: on Linux `DisplayHdrInfo` is built
from an `Option<DxgiHdrSource>` that is `None`, so every field including
`headroom` and `coarse` comes back `None`. That maps to `DisplayInfo::Sdr`,
which is not the same statement as "this display is SDR" but leads to the same
place, and is the honest answer while nothing plumbs the Wayland protocol
through.

### Still open

The HDR path has been seen on a Windows HDR display -- by dragging the window
onto it, which is what `--display` was added to avoid -- but not judged. The
numbers, the branch and the multiply are all under test; whether the result
*looks* right — whether
`MIN_USEFUL_HEADROOM` is set sensibly, whether the rolloff shoulder suits a
control surface, whether emitters read as emitting rather than merely bright —
is not something a test can answer.

Linux remains a third shape. wgpu hands us nothing, so the numbers would have to
come from the colour-management protocol directly, and the anchor there is not
read but *declared*, in the `reference_lum` of the image description. On KWin or
Hyprland the scRGB surface exists and the Windows shape mostly carries over; on
Mutter the only reachable encoding is PQ, which needs an encoder we have not
written.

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
- **PQ / ST.2084** — the absolute HDR transfer function. Code value means nits.
- **scRGB** — linear extended-range sRGB. Values may exceed 1.0 and go negative.
- **ST.2086** — the static metadata standard describing a display's or content's
  colour volume: peak, minimum, primaries.
- **Tone mapping** — compressing unbounded rendered light into displayable
  range.
- **WCG** — wide colour gamut. Often travels with HDR, but a separate axis.

## Sources

Consulted 2026-09-03.

- [Use DirectX with Advanced Color on high/standard dynamic range displays](https://learn.microsoft.com/en-us/windows/win32/direct3darticles/high-dynamic-range) — Microsoft. The 80-nit anchor, the SDR/HDR interpretation table, the scale factor, swap chain setup, tone mapping guidance.
- [White level adjustment effect](https://learn.microsoft.com/en-us/windows/win32/direct2d/white-level-adjustment-effect) — Microsoft. `D2D1_SCENE_REFERRED_SDR_WHITE_LEVEL`.
- [Explore HDR rendering with EDR, WWDC21](https://developer.apple.com/videos/play/wwdc2021/10161/) — Apple. The potential/current distinction and the ramp behaviour.
- [Display EDR content with Core Image, Metal, and SwiftUI, WWDC22](https://developer.apple.com/videos/play/wwdc2022/10114/) — Apple.
- [Report ITU-R BT.2408-8 (11/2024)](https://www.itu.int/dms_pub/itu-r/opb/rep/R-REP-BT.2408-8-2024-PDF-E.pdf) — 203 nits, and the guidance to map graphics to graphics white.
- [Mesa's Vulkan WSI Now Supports Wayland Color Management](https://www.phoronix.com/news/Mesa-Vulkan-WSI-HDR-CM) — Phoronix. Mesa 25.1 timing.
- [HDR monitor support](https://wiki.archlinux.org/title/HDR_monitor_support) — ArchWiki. Compositor and driver status.
- [wgpu 30 surface colour spaces and HDR output](https://docs.rs/wgpu/30.0.1/wgpu/index.html) — the API we are targeting.
- wgpu-hal 30.0.1 source, read locally: `gles/adapter.rs` (sRGB only),
  `vulkan/conv.rs` (colour space map, and what it omits), `dx12/mod.rs`
  (`SetColorSpace1`), `vulkan/swapchain/native.rs` (`hdr_source` is DXGI-only).
- `color-management-v1.xml` as vendored by `wayland-protocols` 0.32.13 — feature
  and transfer-function enums, the units of the `luminances` event, and the
  `create_windows_scrgb` request.
- Mesa `main`, read 2026-09-04: `src/vulkan/wsi/wsi_common_wayland.c`
  (`colorspace_mapping[]` and `wsi_wl_display_determine_colorspaces`, where the
  `extended_target_volume` gate lives), `wsi_common_x11.c` (sRGB hardcoded),
  `wsi_common_display.c` (`available_surface_formats[]`, sRGB and PQ only).
- Compositor sources, read 2026-09-04, all in their advertise-features function:
  Mutter `src/wayland/meta-wayland-color-management.c`, KWin
  `src/wayland/colormanagement_v1.cpp`, Hyprland
  `src/protocols/ColorManagement.cpp`, wlroots `types/wlr_color_management_v1.c`.
- [GNOME/mutter issue #4083, "color management: support scRGB"](https://gitlab.gnome.org/GNOME/mutter/-/work_items/4083) — the tracking issue for the gap above.
- [GNOME 48 Mutter merges wp_color_management_v1 support](https://www.phoronix.com/news/GNOME-wp_color_management_v1) — Phoronix, for when the protocol landed in Mutter.
- [Color management on the Vulkan Wayland platform](https://github.com/KhronosGroup/Vulkan-Docs/issues/2307) — Khronos, on `PASS_THROUGH_EXT` as the documented opt-out from WSI colour management.

The Linux section's measurements were taken 2026-09-04 on the native machine
(Fedora 42, GNOME/Mutter, AMD Radeon 780M, Mesa 25.2.8) with three throwaway
probes: a Wayland client that binds `wp_color_manager_v1` and dumps the
negotiated features plus each output's image description, an `ash` program that
lists instance and device extensions and the surface's `VkColorSpaceKHR` set,
and a wgpu 30 program that reports `SurfaceCapabilities::format_capabilities`
and `Surface::display_hdr_info`. None are checked in; they are a few dozen lines
each and easier to rewrite than to maintain.
