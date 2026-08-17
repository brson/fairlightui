# fairlightui — Progress

Status against the milestones in `botdocs/fairlightui-design.md`.

## M0 — core, layout, display list, harnesses

**Done.** No GPU, no window, no font, no synth4 dependency.

| Crate | Lines | Contents |
| --- | --- | --- |
| `fairlightui-core` | 4100 | geometry, color, `Surface`, `Semantics`, text seam, node arena, builder, taffy layout, display list, hit-testing, interaction FSMs |
| `fairlightui-widgets` | 1377 | theme, materials, knob, meters, sliders, panel, button, plus the compressor port |
| `fairlightui-test` | 392 | snapshot harness, UX audit |

137 tests, clippy clean. `fairlightui-core`'s entire dependency tree is one
crate: taffy.

### Exit criterion

The compressor UI's main view and toolbar are ported and snapshotted. At a
840x340 viewport the scale resolves to exactly 1.0, so every number in
`compressor_main.txt` is a reference number and can be checked by hand against
`compressor.slint`. Spot-checked and matching:

- Device 800x300 centered at (20, 20).
- Input panel 200x203.20 — the 4:1 vertical stretch of 254px of usable height.
- Knob body 100x100 at (70, 72.80) — 128px column centered in a 200px panel,
  then the column's own content centered in 203.20.
- Meter inset 398 wide — 800 less two 200px panels and two 1px gaps.
- Meter bar fill 94.56 tall for -12 dB in a -60..20 range over a 157.60 track.
- Tick labels clamped to the track ends at y=36 and y=184.
- Knob body elevation 5.0 = panel 1.0 + knob 4.0, accumulated down the tree.

### What the port removed

- **Knob**: 8 nodes to 3. The body is one circle with `Profile::Dome` on a
  brushed-aluminium material instead of six nested gradient rings.
- **Panel**: 3 nodes to 1, `Profile::Bevel(2.0)` instead of two rim gradients
  plus a surface.
- **Theme**: 24 colors to 10. The 14 rim-gradient stops are gone; what a rim
  looks like is now computed.
- **`HeightEntry`**: gone entirely. Elevation is a field on every command.
- **Detent dots**: were unaddressable in Slint, so their positions were
  recomputed in Rust from six exported geometry properties. They are now nodes
  with ids like anything else.

### Bugs the harness caught

Both found by reading snapshots rather than by a failing assertion, which is
the argument for the format being readable:

- Every `config_slider` thumb sat at the same x regardless of value, and both
  track and thumb were vertically mispositioned. Fixed by adding percentage
  insets to `Position::Absolute` and a travelling-thumb idiom (a box pinned
  half a thumb in from each edge, plus a negative margin to center on the
  fraction).
- The response slider's thumb and detent dots were off by one to two pixels,
  because the caller passed a computed track width that disagreed with the
  resolved one. The travel box removed the caller-computed width entirely.

## Open questions

Parity with Slint is explicitly **not** a goal — the UIs are being redone —
which retires two questions this file previously carried. Whether a panel
overflows the same way Slint's does no longer matters, and neither does the
`Stack` in-flow rule differing from a bare `Rectangle`'s. Both are now just
fairlightui semantics, documented where they are defined.

1. **Post-layout geometry.** `area-height: marks.height` in Slint is a binding
   resolved after layout. Without a reactive graph the caller computes it —
   see `marks_height` in `tests/compressor.rs`, guarded by a test so the
   duplication cannot drift silently. This is the one real ergonomic
   regression against Slint so far. Options: leave it to the caller, run
   layout twice, or add a post-layout hook that can feed the next frame.
   **Needs a decision before the widget set grows.**

2. **Overflow has no policy.** The RESPONSE heading lands 4.4px above its
   panel because the column's content (59.6) exceeds the panel's inner height
   (38.8) and `justify: center` overflows symmetrically. That is CSS
   behaviour inherited from taffy. Whether fairlightui should clamp instead,
   or warn, or leave it, is now a design choice rather than a fidelity
   question — and the redesign may simply give the panel more room.

3. **Text metrics are a stub.** `FixedMetrics` gives a deterministic advance
   of half the font size, which is what makes snapshots hermetic. Every
   text-driven dimension is therefore self-consistent but not typographically
   real. Parley lands in M2 and the snapshots move with it.

## HDR

Added as a hard requirement after M0; see §3A of the design document. The
parts that reach into M0 are done:

- `Color` is unbounded linear light. `Color::hex` converts sRGB literals
  through a 256-entry const table, so themes stay constants and nothing
  downstream sees an encoded value.
- `darker`/`brighter` scale light rather than an HSV value, so `darker(1.0)`
  is half.
- `Material::emissive` is an unbounded multiple of diffuse white; the backlit
  material sits at 6.0. `Surface::emissive` is a per-node multiplier, so one
  material serves controls driven to different brightnesses.
- Meter fills are backlit and driven by signal level, which is the showcase
  case. A hot meter asks for roughly 6x diffuse white; a quiet one 1.5x.
- Snapshots print an sRGB hue plus an explicit `x2.50` factor above white, so
  an HDR value can never be mistaken for a clamped one in a diff.

### Authoring model

Two rules, both enforced by the compiler rather than remembered:

1. A surface's colour is an `Albedo`. `Albedo::hex` of a value outside the
   physical range (0.02 coal to 0.9 snow) **fails to build**, with a message
   pointing at `Emission`.
2. Anything brighter or more saturated than paint is an `Emission`: a hue plus
   a strength in multiples of diffuse white.

What an author does *not* have to know is the scaling, because there is none.
The rig is normalized so a flat, non-emissive surface returns its albedo, and
the SDR tone curve is the identity below its knee, so an authored `#3f3f3f`
reaches the display as `#3f3f3f`. First byte of drift is around `#e8e8e8`,
which is snow. `authored_albedo_reaches_the_display_unchanged` asserts it.

Materials are fixed ids (`theme::material::ALUMINIUM`), so no widget takes a
`&Materials` parameter any more.

`tests/snapshots/swatches.txt` is the contact sheet: every authored value with
what SDR and a 4x HDR display actually receive. It is how you answer "what
will I get" without a GPU.

### What an author writes

Per element, three things:

| | what it is | example |
| --- | --- | --- |
| **colour** | `Albedo` for a surface, `Emission` for something that glows | `Albedo::hex(0x3f3f3f)` |
| **material** | one const; how the surface responds to light | `material::ANODISED` |
| **relief** | how proud it sits, and the shape of that | `elevation::KNOB`, `Profile::Dome` |

Once, globally: the lighting rig and the material table.

A `Material` is three numbers and nothing else. `roughness` does most of the
visible work. `metallic` is 0 or 1 and is not a style knob — it changes what
the base colour *means*. `specular` is dielectric reflectance on the usual
0-to-1 remapping where 0.5 is the 4% almost everything has; leave it there.

Emission is **not** on the material. A material says how a surface responds to
light; emission is light it makes. It was on both and getting multiplied,
which is why there was a "backlit" pseudo-material. Now `Surface::emissive` is
the whole story, an indicator's lens is the glossy plastic it actually is, and
one lens serves every brightness. An indicator's "off" state is
`Emission::DIM` rather than zero, because a lens is still a lens when unlit.

### Metals are a separate case

`metallic` changes what a base colour *means*, and checking albedo alone
misses it. A dielectric returns light twice: a few percent bounces off the
surface colourlessly, and the rest enters, scatters and comes back out
coloured — that second path is diffuse albedo. A metal's free electrons
absorb transmitted light within a fraction of a wavelength, so there is no
second path at all: no diffuse, and the base colour is the *specular*
reflectance instead. Real metals sit at 0.5 to 1.0 — aluminium 0.92, silver
0.97, gold 1.0 red falling to 0.34 blue.

Our knob was flagged `metallic: 1.0` with a base colour of 0.055, describing
a metal seventeen times too dark to exist. It is anodised aluminium, and
anodising grows an oxide layer that is a dielectric, so it is now
`metallic: 0.0` with the same dark albedo. A genuine `bare-aluminium` with
the correct F0 exists alongside it for anything that should read as raw
metal.

`is_plausible_pairing` checks the two together and is asserted over the
theme, so an impossible surface cannot be reintroduced.

### Emission is rationed to the display

Building the sheet exposed a real problem. An emitter asking for 6x diffuse
white on an SDR panel has to be brought under 1.0 by the tone curve, and the
only currency it has is saturation: `#4fc3f7` arrived as `#b3e0fe`, saturation
0.30 against the authored 0.68.

So an author writes *intent* and `OutputTransform::grant_emission` decides
what the display can pay: as much over-white as there is headroom, plus a
small allowance so an SDR indicator still reads as lit. The accent now arrives
at `#64c7f7` on SDR, keeping 0.60 of its 0.68, and at `#9fffff` on a 4x
display where it genuinely glows.

An emitter's lens is also dark when undriven (`LENS_REFLECTANCE`), because a
lens that reflects as brightly as it glows has nowhere to go when it lights
up.

### The palette is albedo now

A node's color is **reflectance**, not the finished pixel:
`radiance = albedo * irradiance + albedo * emission`. The rig
(`Lighting::STUDIO`) is normalized so a flat front-facing surface returns its
albedo unchanged, which keeps a palette pickable by eye.

This came out of measuring the tone mapper. Khronos PBR Neutral subtracts an
assumed ambient lift before compressing, and three of the original theme
values were darker than any real material, so there was nothing to subtract
and they crushed to near-black. Dropping the toe was the immediate fix;
authoring albedo is the real one.

Two of the accents were impossible as albedo — `#ff8a65` has a red channel of
exactly 1.0, a surface returning every red photon that lands on it. They are
indicators, and are now emissive, which is also what lets them exceed diffuse
white.

| | before | after | why |
| --- | --- | --- | --- |
| backdrop | `#101014` | `#27272d` | was 0.005 linear, below the 0.02 floor |
| inset | `#141418` | `#2b2b31` | was 0.007 |
| chassis | `#262626` | `#343434` | was 0.019, darker than coal |
| panel | `#323232` | `#3f3f3f` | legal, moved to keep its spacing |
| knob | `#393c3e` | `#424648` | legal, moved to keep its spacing |
| legend | `#9898a8` | unchanged | already legal |
| accents | unchanged | unchanged | now emission chromaticity, not paint |

`is_plausible_albedo` is asserted over every reflective theme color, so a
future palette cannot silently reintroduce an impossible surface. The values
above are a starting point chosen to preserve the original ordering, not a
finished design.

The consequential finding is that **OpenGL cannot deliver HDR output on any
target we care about**, so M1 moves to wgpu. That forces the baseview upgrade
commit `2436a6d` deferred, and makes `sluggrs` directly relevant to M2.

## Not started

M1 (wgpu backend, MRT G-buffer, deferred lighting, output transforms), M2
(parley, Slug, glyph coverage), M3 (input routing, CLAP gestures), M4 (ship
the plugin). The config and FX views of the compressor are also unported;
they are further grids of `config_slider`, which is covered by its own
snapshot.
