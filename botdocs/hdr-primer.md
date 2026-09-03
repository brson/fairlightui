# HDR, tone mapping, and the three operating systems

Written 2026-09-03, for someone who writes software but has not spent years in
colour. It explains the vocabulary, then the part that actually bites: every
platform hands you a number called "white" and they do not agree on what it
means.

Companion documents: `botdocs/windows-cross.md` for building and running on
Windows, `botdocs/fairlightui-authoring.md` for how colour and material are
authored in the toolkit.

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

For a desktop application: scRGB, essentially always. It is the only option that
works on every kind of display, it composites correctly with the rest of the
desktop, and it lets the OS do the final mapping to the panel. Microsoft's own
guidance says to use it for general-purpose apps and treats 10-bit HDR10 as a
bandwidth optimisation for fullscreen video players and games.

## 5. The anchor problem

Here is the part that causes real bugs. Every platform gives you a surface where
you write floating-point linear values. **They disagree about what 1.0 means.**

| Platform / mode | What `1.0` means |
| --- | --- |
| Windows, display in **HDR** mode | Exactly **80 nits**, always, regardless of user settings |
| Windows, display in **SDR** or WCG mode | The display's white, whatever that is |
| macOS EDR | SDR white — whatever the display is currently showing as white |
| Wayland | Per the colour-management protocol's description; compositor-dependent |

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

The Wayland colour-management protocol is upstream (in wayland-protocols 1.41,
since iterated to `wp_color_management` v2). Mesa's Vulkan WSI wired it up in
25.1, which lights up `VK_EXT_swapchain_colorspace` and `VK_EXT_hdr_metadata`.
KWin, GNOME, Hyprland and Niri have support. X11 has none and never will.

Three caveats that matter to us:

1. It is a **Vulkan** path. wgpu's GL backend reports `SurfaceColorSpaces::SRGB`
   and nothing else — verified in `wgpu-hal-30.0.1/src/gles/adapter.rs`. No GL
   path anywhere reaches HDR.
2. wgpu reports no luminance on Linux. `DisplayHdrInfo::luminance` is documented
   as populated only on Windows via DXGI; on Vulkan elsewhere you get `None`,
   so you can request a colour space but you cannot ask how much headroom you
   have.
3. **WSLg is not this.** It composites through Weston and RDP, and we reach the
   GPU through Mesa's d3d12 driver on the *GL* path (see `botdocs/wsl-gpu.md`).
   Both facts independently rule HDR out. The development machine cannot test
   HDR under Linux even in principle.

So "Linux has no HDR" is out of date as a general statement, but true for this
project's Linux configuration, and the reason we cross-compile to Windows.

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
HDR from `potential_headroom`, then tone map to `current_headroom` clamped into
`[1.0, potential]`. That rule is a direct encoding of the macOS ramp behaviour
described above.

What is not done: the surface is configured `SurfaceColorSpace::Auto`,
`Surface::display_hdr_info` is never called, and the render loop hardcodes
`OutputTransform::Sdr`. wgpu 30 (which we are now on) has the APIs; nothing
calls them.

### The decision that is open

`DisplayInfo`'s two fields are macOS's two fields. Windows does not have that
pair — it has a peak, a sustained peak, and a user preference, from which a
headroom is *computed*, and it additionally needs the 80-nit scale that macOS
has no concept of.

The direction chosen is to keep the platform metrics distinct rather than force
Windows into the macOS pair: store what each OS actually reports, and compute
the transform per platform. That costs a slightly larger type and a little
per-OS code, and it buys never having to ask what a field means on a platform
that does not have that concept — and it leaves room for the 80-nit scale,
which genuinely has nowhere to live in the current struct.

The concrete questions that follow are which ceiling feeds the tone curve, where
the scale factor is applied, how often the display is re-queried, and what the
type looks like. Those are next.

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
  `vulkan/conv.rs` (full colour space map), `dx12/mod.rs` (`SetColorSpace1`).
