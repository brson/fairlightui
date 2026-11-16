> **The Rust theme is gone.** This guide was written against
> `fairlightui-widgets`' `theme` module -- `theme::reflective`,
> `theme::indicator`, `theme::material::*` -- which went with the crate. The
> model it explains holds unchanged: a finish of albedo, material and emission,
> and relief and dim on the box. Where the values live is
> `uilib/prelude.fui`, and the reference for writing them is
> `botdocs/fairlightui-language-primer.md` §5 to §8. The Rust below is the
> shape of the core API with the theme's constants in it, and those constants
> are the prelude's names now.

# fairlightui — Authoring Guide

How to specify colour, material and relief when building a UI on fairlightui.
The audience is someone writing a plugin front end, not someone working on the
toolkit; for why it is built this way see `botdocs/fairlightui-design.md`.

---

## 1. The short version

Three things per element:

| | what it is | example |
| --- | --- | --- |
| **finish** | one surface: what it returns, is made of, and makes | `theme::reflective(KNOB_SURFACE, material::ANODISED)` |
| **relief** | how proud it sits, and the shape of that | `Relief::dome(elevation::KNOB)` |
| **dim** | how far it and everything under it is turned down | `Relief::dimmed(0.4)`, default 1.0 |

```rust
Node::rounded(style, theme::reflective(theme::KNOB_SURFACE, material::ANODISED), size / 2.0)
    .relief(Relief::dome(elevation::KNOB))
```

Colour, material and light travel together in a `Finish`, because they describe
one *surface*; relief and dim go on the node's `Relief`, because they describe
its box and compose down the tree. A node with a border or a stroke draws two
surfaces and carries two finishes -- see §2.

Twice globally, once each: the lighting rig and the material table.

**Almost no scaling to reason about.** The rig is normalized so a flat,
front-facing, non-emissive surface's *diffuse* response is its albedo, and the
SDR tone curve is the exact identity below its knee. On top of that a
dielectric reflects a few percent of the key specularly whatever it is made
of, so a swatch arrives slightly lighter than authored:

| authored | rendered |
| --- | --- |
| `#c0c0c0` | `#bebebe` |
| `#9898a8` | `#9797a7` |
| `#3f3f3f` | `#424242` |
| `#343434` | `#383838` |
| `#27272d` | `#2d2d32` |

The lift is **additive**, so its share is larger the darker the colour: a
level or two at the top, six at the bottom. That is correct — a black plastic
panel really does have a sheen — but it means you should pick colours by eye
and then **check the swatch sheet** (§6) rather than assume a round trip.

What else departs from the authored value is what should: relief catching the
key light, occlusion in a crease, specular on metal, and emission. All of those
need *relief* to happen — a flat surface has no horizon, so ambient occlusion is
exactly zero on one and the swatch above holds.

---

## 2. Colour, and the surface it belongs to

Three numbers describe a surface, and they travel together in a `Finish`: what
it returns, what it is made of, and what light it makes. This section is the
first and third; §3 is the second.

```rust
Finish { albedo: Brush, material: MaterialId, emission: Color }
```

Most of the time you do not write one out. `theme::reflective(albedo, mat)`
pairs a colour with a substance, `theme::indicator(e)` returns the whole of a
lit indicator, and a bare `Color` converts to plain paint in the default
material.

### Albedo — the colour of a surface

Albedo is the fraction of incident light a surface returns. It is a ratio, not
a brightness: it does not change when you dim the lights.

```rust
pub const BG_PANEL: Albedo = Albedo::hex(0x3f3f3f);
```

It is an ordinary sRGB literal. The type only records what the number *means*,
and refuses to compile if it is not a possible surface:

```
error[E0080]: evaluation panicked: albedo is brighter than any real material
(above 0.9 linear, about fresh snow); this element wants Emission, not paint
```

**The bound is one-sided.** Nothing returns more light than fell on it, so 0.9
is a real limit. Nothing stops a surface returning very little, so there is no
floor: `Albedo::hex(0x000000)` compiles, and is piano black. For reference, in
sRGB:

```
coal            0.04   #383838        desert sand     0.36   #a2a2a2
fresh asphalt   0.05   #3f3f3f        new concrete    0.55   #c4c4c4
worn asphalt    0.12   #616161        fresh snow      0.81   #e8e8e8
green grass     0.21   #7e7e7e
```

There was a floor at 0.02, and removing it is worth explaining because the
argument for it sounded right. Real materials do bottom out around coal, so a
darker albedo does describe a surface that does not exist — but the SDR
transform is the identity below its knee, so authored albedo *is* the
displayed pixel, and a claim about materials had quietly become a rule about
the darkest pixel a UI may contain. Nothing chose that rule, and it put the
most common finish in audio hardware out of reach.

If `Albedo::hex` rejects your value, the element almost certainly wants to be
emissive. That is not a workaround: a saturated cyan indicator genuinely is
not paint.

**Very dark surfaces read entirely in specular, and that is correct.** Diffuse
shading, relief and ambient occlusion all scale with albedo, so they fade out
as it approaches zero. A dielectric's specular does not — `f0` is
`DIELECTRIC_F0 * specular` regardless of the base colour — so a black glossy
surface still catches its highlight, and its shape reads in that highlight
alone. That is what piano black looks like in life. A black *matte* surface
has no shape, in the renderer and on a workbench alike; if you want a dark
panel whose relief reads, give it a glossy material rather than a lighter
colour.

### Emission — the colour of something that glows

```rust
pub const ACCENT_INPUT: Emission = Emission::hex(0x4fc3f7);
```

A hue plus a strength in multiples of diffuse white. `Emission::hex` uses
`INDICATOR` (6.0); the named levels are:

| | value | reads as |
| --- | --- | --- |
| `DIM` | 0.5 | tinted, idle. **This is an indicator's "off"**, not zero |
| `INDICATOR` | 6.0 | lit |
| `ALARM` | 12.0 | hard driven: clipping, peak hold |

Drive it from a signal with `.scaled(k)` or set it outright with `.at(n)`. Once
it is part of a surface, driving it is `Finish::dimmed(k)`, which scales the
light and leaves the window: a lens is as dark as it is whatever sits behind
it, so a driven indicator and an idle one differ in exactly one term.

Two things worth knowing:

- **Emission is added to reflectance, not chosen instead of it.** A surface has
  both: `radiance = albedo * irradiance + emission`. So an indicator is a dark
  window *and* a lamp —
  `Finish::new(Color::hex(0x0a0a0a)).with_emission(ACCENT_INPUT.radiance())` —
  and turning the lamp off leaves the window exactly as it was. That is what
  `theme::indicator` returns, and why it returns one value.

  This used to be one colour and a strength, and the renderer applied a 15%
  `LENS_REFLECTANCE` to every emitter to synthesise a plausible dark albedo,
  because there was none to read. That is gone. `theme::lens(e)` is the same
  0.15 kept as an *authoring* convenience, so a theme can still say "the window
  is a fifteenth of the lit hue" without the renderer believing it.
- **Strength is intent, not a promise.** An SDR display cannot show 6× white,
  and forcing it through the tone curve costs saturation — `#4fc3f7` at 6×
  arrives as a pale `#b3e0fe`. So the display grants what it can pay: about
  1.3× on SDR (arriving as `#62c6f7`, keeping its colour; `#81d0fb` as a whole
  indicator, window and sheen included, which is the row the swatch sheet
  shows) and up to the
  authored value where there is headroom. You write what the thing *is*; the
  pipeline decides what that becomes.

### An element that draws two surfaces

A rect with a border draws a face and a band; a path with a fill and a stroke
draws an interior and an outline. Each is a surface, so each carries its own
`Finish` -- a lit ring around an unlit panel, a matte pointer over a dial that
glows, a brushed rim on a plastic face:

```rust
Node::fill(style, theme::BG_PANEL)
    .bordered(Border::new(1.0, theme::indicator(theme::ACCENT_INPUT)))

Node::filled_path(style, cmds, theme::BG_PANEL)
    .stroked(Stroke::new(theme::indicator(theme::ACCENT_OUTPUT), 1.5))
```

`Node::emission(c)` and `Node::material(m)` write *every* surface the node
draws, which is what a lamp lit all over wants and what the node's single
emission used to mean. Give an outline a light of its own after them, since
they write over what it holds.

---

## 3. Material

Three numbers do the work, and a fourth for surfaces with a grain.

```rust
Material { name: Str::Static("anodised_aluminium"), roughness: 0.4, metallic: 0.0, specular: 0.5,
           ..Default::default() }
```

- **`roughness`** — 0 is a mirror, 1 is fully diffuse. This is the dial that
  does most of the visible work and the one worth tuning.
- **`metallic`** — 0 or 1, and nothing in between for a real surface. **Not a
  style knob**: it changes what the base colour means. See below.
- **`specular`** — dielectric reflectance on the usual 0-to-1 remapping, where
  0.5 gives the 4% that almost every non-metal has. Leave it at 0.5 unless
  there is a reason. Ignored entirely for metals.
- **`anisotropy` and `grain`** — brushed and turned metal. See below.

Emission is *not* here. A material describes how a surface responds to light
that arrives; emission is light it makes. The two sit side by side in a
`Finish` rather than one inside the other, which is what lets one lens serve
every brightness.

### Brushed and turned: the grain

`roughness` says how big the highlight is; `anisotropy` says how much of that
size is spent *along* the grain instead of across it. It moves light without
adding any, so a brushed surface has a streak where a bead-blasted one has a
blob, and neither is brighter than the other.

```rust
Material { name: Str::Static("brushed_metal"), roughness: 0.3, metallic: 1.0, specular: 0.5,
           anisotropy: 0.85, grain: Grain::Linear(0.0) }
```

- **`anisotropy`** — 0 to 1. 0.85 reads as strongly brushed and is the practical
  ceiling; the last of the range thins the streak to a line and the surface
  stops reading as metal. A machined faceplate is nearer 0.6.
- **`grain`** — `Linear(radians)` for a brush that went one way, `Radial` for
  something turned on a lathe. Radial is resolved per fragment about the
  primitive's centre, so the streak closes into the ring a knob cap has.

`theme::material::BRUSHED_METAL` and `TURNED_METAL` are both there. Two things
worth knowing before reaching for it:

- **It is only visible where the normal sweeps.** On a flat plate every
  fragment shares one normal, so a grain changes the whole surface's brightness
  and nothing else. On a dome the highlight has somewhere to stretch to. Put it
  on caps, domes and bevels rather than on a flat backdrop.
- **Direction interacts with the key.** With the key overhead a dome's highlight
  is already a band across the top, so a horizontal grain lengthens something
  the eye has nothing to compare against, while one at right angles pulls the
  highlight down the face and is unmistakable. The showcase's SURFACE page has
  the whole axis side by side.

### Metals are a different kind of thing

A dielectric — plastic, paint, anodising, skin — returns light two ways. A few
percent bounces straight off the surface as a colourless highlight. The rest
*enters* the material, scatters, and comes back out carrying the colour. That
second path is diffuse albedo.

A metal's free electrons absorb transmitted light within a fraction of a
wavelength. There is no second path: **metals have no diffuse reflection**, and
the base colour is the *specular* reflectance instead.

So metal base colours are bright. Aluminium is 0.913/0.922/0.925, silver
0.972/0.960/0.915, gold 1.0 in red falling to 0.336 in blue. Reference values
live in `lighting::metal_f0`.

**A dark metal is not a material.** If you want a dark surface that reads as
metal, it is anodised, painted or powder-coated — all dielectric coatings over
the metal — so model it as a dielectric with a dark albedo. That is what the
knob is. `is_plausible_pairing` checks a colour against its material and is
asserted over the theme, so getting this wrong is a test failure rather than a
slightly odd highlight.

---

## 4. Relief

```rust
Node::rounded(style, theme::reflective(theme::KNOB_SURFACE, material::ANODISED), r)
    .relief(Relief::dome(elevation::KNOB))

Node::fill(style, theme::indicator(theme::ACCENT_INPUT))
    .relief(Relief { elevation: elevation::TRACK, profile: Profile::Groove(1.0),
                     ..Relief::FLAT })
```

- **`elevation`** — logical pixels above the parent's plane. It *accumulates*
  down the tree, so a panel raises its whole group and a knob inside it raises
  further. Negative recesses.
- **`profile`** — how elevation varies across the shape: `Flat`, `Dome(None)`,
  `Dome(Some(radians))`, `Bevel(w)`, `Groove(w)`. A profile ramps between two
  heights — the plane the shape is sitting on and its own elevation above that —
  so `elevation` means the same thing whether or not a profile is set, and
  whatever the parent is doing. A dome with `elevation: -6.0` dishes six pixels
  into whatever it is on.

`Dome(None)` is a half-ellipsoid, whose rim is vertical whatever its height:
free edge definition on a shallow dome, and a hard dark band on a tall one that
no elevation will soften. `Dome(Some(a))` — `Relief::capped(elevation, a)` —
gives the rim the angle you ask for and shapes the curve to suit.

`Profile::Dome` is what collapses a knob from eight nodes to three: one circle
with a dome replaces six nested gradient rings that were faking the same
shading, and unlike them it moves when the light does.

A control held down sits lower, and not flush. `button(b, id, text,
active, pressed, scale)` puts its face at `elevation::BUTTON_HELD`, -0.5, while
`pressed` is true, against `elevation::BUTTON`'s 1.0: a face at no height has
nothing for its bevel to catch and all but disappears, and a full pixel down is
as deep as a well is sunk. Which control is held is the router's knowledge,
`Ui::pressed()`, and an application hears it through `App::pointer` -- see
`botdocs/fairlightui-demos.md` §2.

---

## 5. The lighting rig

Set once, globally.

```rust
Lighting {
    key_azimuth_deg: -15.0,   // 0 lights from above, 90 from the right
    key_elevation_deg: 55.0,  // 90 is head-on and flattens every bevel
    key_intensity: 1.051,
    ambient: 0.14,            // keeps surfaces facing away from the key off black
    exposure: 1.0,
    ..Lighting::STUDIO        // specular, relief, occlusion and bloom
}
```

The five fields shown are the ones a palette depends on. The other nine --
`key_softness` and `shadow_strength`, the `specular` and `relief`
multipliers, `ao_strength` and `ao_radius`, `bloom_strength`,
`bloom_threshold` and `bloom_radius` -- shape the shading around it, and are
what the viewer's sidebar puts on sliders.

`Lighting::STUDIO` is normalized so flat irradiance is 1.0 (1.001, as the
swatch sheet's header prints it), which is
what makes the palette pickable by eye. If you change the rig, call
`.normalized()` to keep that property, or accept that every palette shifts.

To make the whole UI darker, **dim the rig rather than darkening the paint**.
Those are now different operations, which is the point of authoring albedo.

---

## 6. Seeing what you get

```sh
cargo test -p fairlightui-lang --test swatches
cat crates/fairlightui-lang/tests/snapshots/swatches.txt
```

Every authored value beside what an SDR display and a 4× HDR display actually
receive, generated with no GPU and no font. Regenerate after a palette or rig
change with `UPDATE_SNAPSHOTS=1`.

```
name             authored  sdr       hdr(4x)   drive       material
------------------------------------------------------------------------
reflective
  bg-panel         #3f3f3f   #424242   #424242   -           matte_plastic
  knob-surface     #424648   #44484a   #44484a   -           anodised_aluminium

emissive, at their default drive
  accent-input     #4fc3f7   #81d0fb   #b0ffff   5.6 -> 4.3  lens
```

`drive` is the emission's brightest channel, asked for and granted on a 4×
display: `ACCENT_INPUT` is 6.0 times a hue whose blue is 0.93 linear, so it
asks for 5.6.

The `sdr` column is what a display actually receives, sheen included, and it
is generated by the same code the renderer runs — `the_cpu_preview_predicts_-`
`the_gpu` asserts the two agree to within one level on a real GPU. A preview
that flattered the renderer would be worse than none.

For layout rather than colour, the display-list snapshots do the same job:

```sh
cargo test -p fairlightui-lang --test uilib
ls crates/fairlightui-lang/tests/snapshots/uilib_*.txt
```

---

## 7. What you can draw

Colour is most of this guide because it is where the toolkit is unusual. The
shape vocabulary is small and worth listing, mostly so the last row is not
rediscovered the hard way.

| | for | note |
| --- | --- | --- |
| `Node::fill` / `Node::rounded` | panels, tracks, meter fills, knobs | a radius of half the size is a circle |
| `Node::text` | every label | `Overflow::Elide` truncates with an ellipsis; pair it with `.shrink(1.0)` |
| `Node::path` | a knob pointer, an EQ curve, an envelope | normalized 0-to-1 viewbox mapped onto the node's rect |
| `Node::filled_path` | a shaded region, a thumbnail | `.stroked(..)` adds an outline to the same path |
| `Node::columns` | **waveforms, scopes, spectra** | see below |

**Do not draw a waveform as a path.** It is the one place the obvious choice is
the expensive one. A `Node::columns` series takes min/max pairs and the engine
decides how many columns to draw from the width it ends up with, so the cost is
flat in sample count and a longer buffer is free. The same data as a stroked
polyline is linear in points and a 4096-sample frame costs most of a 60 Hz
budget. Numbers in `botdocs/report-gpu-stroking.md`.

Paths are for curves that are genuinely curves — an EQ response, an ADSR
envelope, an indicator line. Those are tens to hundreds of segments and cheap.

**Relief applies to all of them.** A path and a column series carry a `Relief`
like anything else, so a filled shape can be engraved or a waveform can sit
proud of its inset. That is the point of the toolkit and it is easy to forget
for anything that is not a rectangle. Relief is the node's; paint, material and
light are each surface's, so a path's outline can glow over an interior that
does not.

---

## 8. Rules of thumb

- Author albedo by eye. There is no scaling to compensate for.
- If `Albedo::hex` will not compile, the thing glows. Use `Emission`.
- An indicator's off state is `DIM`, not zero.
- Leave `specular` at 0.5.
- `metallic` is 0 unless the surface is bare metal, which in an audio UI it
  almost never is.
- Darken the room, not the paint.
- Check the swatch sheet before arguing with a colour.
- To grey something out, dim the subtree; do not fade the paint.
  `Relief::dimmed(d)` multiplies the light a surface returns, so diffuse, specular and emission go
  down together and relief survives. Scaling the colour instead leaves the
  specular sheen at full strength, which on the dark end of this palette is a
  49% error and reads as barely dimmed.
- A waveform is a column series, not a path.
- Ask the engine for geometry rather than recomputing it. Anything that
  hardcodes a font metric or a resolved size will agree with the tests, which
  use fixed metrics, and be wrong on screen.
