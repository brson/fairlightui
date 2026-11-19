# fairlightui — Authoring Guide

How to build a UI on fairlightui, and how to specify colour, material and
relief while doing it. The audience is someone writing a plugin front end, not
someone working on the toolkit; for why it is built this way see
`botdocs/fairlightui-design.md`.

A UI is a `.fui` document. Its controls are components from `uilib/`, pulled in
with `use`, and its defaults -- the materials, the theme and the lighting rig
-- are a file too, `uilib/prelude.fui`, which every document is evaluated over.
There are no controls and no theme in Rust. The syntax is
`botdocs/fairlightui-language-primer.md`; this guide is the model behind the
values you write, and the workflow around them. Putting Rust behind a document
is `botdocs/fairlightui-demos.md` §4.

---

## 1. The short version

```fui
use "../uilib/panel.fui" as lib_panel
use "../uilib/knob.fui" as lib_knob
use "../uilib/button.fui" as lib_button
use "../uilib/meter.fui" as lib_meter

model {
  gain = 0.5
  bypass = false
}

scene {
  size = (220px, 220px)

  stack {
    pin = 0px; finish = theme.bg_backdrop
    lib_panel {
      pin = 10px
      row {
        pin = 0px; padding = 10px; gap = 10px; align = center
        column {
          gap = 8px; align = center
          lib_knob { id = gain; slot = model.gain; label = "GAIN"; diameter = 64px; range = -60db .. 12db }
          lib_button { id = bypass; slot = model.bypass; value = not model.bypass; active = model.bypass; label = "BYPASS" }
        }
        lib_meter { h = 160px; level = model.gain }
      }
    }
  }
}
```

```sh
just view mine.fui                                                  # a window, reloaded on save
just view mine.fui --check                                          # what is wrong with it, no window
just view mine.fui --png /tmp/mine.png                              # a picture, no display needed
```

A `use` path is relative to the file that says it. Everything in the document
is live: turning the knob writes `model.gain`, and the meter reads it on the
next frame. There are no callbacks to write, because a control's `slot` is the
binding.

Three things per element:

| | what it is | example |
| --- | --- | --- |
| **finish** | one surface: what it returns, is made of, and makes | `finish = theme.knob_surface` |
| **relief** | how proud it sits, and the shape of that | `elevation = 4px; profile = dome` |
| **dim** | how far it and everything under it is turned down | `dim = 0.4`, default 1 |

```fui
stack {
  size = (64px, 64px); radius = 32px
  finish = { albedo = #424648, material = anodised_aluminium }
  elevation = 4px; profile = dome
}
```

Colour, material and light travel together in a finish, because they describe
one *surface*; relief and dim are the element's, because they describe its box
and compose down the tree. An element with a border or a stroke draws two
surfaces and carries two finishes -- see §4.

Twice globally, once each: the lighting rig and the material table. Both start
from the prelude (§3).

**Almost no scaling to reason about.** The rig is normalized so a flat,
front-facing, non-emissive surface's *diffuse* response is its albedo, and the
SDR tone curve is the exact identity below its knee. On top of that a
dielectric reflects a few percent of the key specularly whatever it is made
of, so a swatch arrives slightly lighter than authored. The prelude's theme,
from the swatch sheet:

| authored | rendered |
| --- | --- |
| `#9898a8` | `#9797a7` |
| `#424648` | `#44484a` |
| `#3f3f3f` | `#424242` |
| `#343434` | `#3a3a3a` |
| `#27272d` | `#2d2d32` |

The lift is **additive**, so its share is larger the darker the colour: within
a level at the top, six levels at the bottom. That is correct — a black plastic panel
really does have a sheen — but it means you should pick colours by eye and
then **check the swatch sheet** (§8) rather than assume a round trip.

What else departs from the authored value is what should: relief catching the
key light, occlusion in a crease, specular on metal, and emission. All of those
need *relief* to happen — a flat surface has no horizon, so ambient occlusion is
exactly zero on one and the swatch above holds.

---

## 2. The controls

Every control is a component in `uilib/`, written in the same language as the
document that uses it, and each file's header comment says how to use it. Open
any of them on its own -- `just view uilib/knob.fui` -- to see it with its
defaults, or `swatches/library.fui` to see all of them at once.

| file | what it is | the props that matter |
| --- | --- | --- |
| `button.fui` | a button, lit while `slot` holds `value`; three on one slot are a tab row | `slot`, `value`, `label`, `active` |
| `switch.fui` | a latching switch: a button's shape, lit about a quarter as bright | `slot`, `value`, `label`, `active` |
| `knob.fui` | a domed rotary control with a dB readout | `slot`, `label`, `diameter`, `range`, `accent` |
| `slider.fui` | a labelled horizontal slider with a readout | `slot`, `label`, `unit`, `range`, `steps` |
| `stacked_slider.fui` | a slider with its name and readout on a line above the track | `slot`, `label`, `unit`, `range` |
| `response_slider.fui` | a short detented FAST-to-SLOW slider | `slot` |
| `meter.fui` | one channel of a level meter, a lit fill in a sunk track | `level`, `accent`, `top_down`, `width` |
| `stereo_meter.fui` | two meters with a scale between them and a label below | `left`, `right`, `label`, `marks`, `accent` |
| `panel.fui` | a raised plate, or a recess when `inset`, holding what its caller puts in it | `inset`, `clip` |
| `cell.fui` | a captioned inset panel, holding a column or, `across`, a row | `caption`, `across`, `pad`, `gap` |
| `bar.fui` | a raised row: a tab row, a row of switches, a toolbar | `gap`, `align` |
| `heading.fui` | a bold centred section heading | `content`, `type_size`, `tracking` |

A few things hold for all of them:

- **A slot holds 0 to 1**, as every control's does. `range` and `unit` only
  label the readout; what the value *means* is the application's.
- **The control inside is `hit`.** An instance `id = gain` is pressed as
  `gain/hit`, which is the id a host or a test finds it by.
- **`size` is the caller's.** An instance's box is placed by whoever uses it,
  which is why a knob's own size is `diameter` and a heading's type size is
  `type_size`. A panel or cell has no size of its own: give it `w = 200px`, or
  a share of the line, `grow = 1`.
- **A control lights in the theme's accent unless handed another**,
  `accent = warning`, where `warning` is a finish from your own palette.

A component of your own is a `.fui` file like these, with `props` for what its
caller passes and `model` for the slots it binds; the primer's §13 is the
reference. `uilib/` is the place to copy from.

---

## 3. The prelude, and changing it

`uilib/prelude.fui` is what every document starts from. It holds four blocks
and nothing else:

- **`materials`** — the standard table: `default`, `matte_plastic`,
  `anodised_aluminium` and `lens`.
- **`theme`** — the eight roles a component asks for: `bg_backdrop`,
  `bg_inset`, `bg_panel`, `knob_surface`, `knob_pointer`, `text_label`,
  `text_on_lit` and `accent`. Each is a whole finish, colour and material together.
- **`palette`** — finishes in every file's scope. The standard prelude has
  none, since no component uses one.
- **`lighting`** — the studio rig, every field given.

A document changes any of them with a block of the same name:

```fui
theme {
  accent = { albedo = #ffb74d * 0.15, emission = #ffb74d * 6, material = lens }
}

palette {
  chassis = { albedo = #343434, material = matte_plastic }
  warning = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
}

materials {
  soft_touch = { roughness = 0.88, specular = 0.4 }
}

lighting {
  key_azimuth = -25deg
  normalize
}
```

- **`theme` replaces and does not add.** A role the prelude does not declare
  is a mistake, since a component asking for it would depend on its caller
  to say what it is. The replacement reaches every component the document
  uses: that is what makes it a theme.
- **`palette` is the file's own.** A colour only your document uses, a
  second indicator hue or a metal, belongs here rather than in the theme.
- **`materials` joins the table**, and a name already in it is replaced where
  it stands, so `matte_plastic = { … }` restyles every surface made of it.
- **`lighting` overrides what it names** and keeps the prelude's value for
  everything else.

To change the defaults for *every* document rather than one, point
`FAIRLIGHTUI_PRELUDE` at a prelude of your own; without it a document reads
the prelude from the source tree the language was built from. Either way it is
read from disk, so a host currently runs from a checkout.

---

## 4. Colour, and the surface it belongs to

Three values describe a surface, and they travel together in a finish: what it
returns, what it is made of, and what light it makes. This section is the
first and third; §5 is the second.

```fui
{ albedo = #424648, material = anodised_aluminium, emission = #000000 }
```

Any subset, in any order. A finish that names no material gets `default`, and
one with no emission makes none.

### Albedo — the colour of a surface

Albedo is the fraction of incident light a surface returns. It is a ratio, not
a brightness: it does not change when you dim the lights. It is written as an
ordinary sRGB literal, and the language records what the number *means* by
holding it to what a surface can be:

```
Warning: #ffffff returns 1.0000 of the light that hits it, which is more than
fell on it: no surface reflects above 0.9, about fresh snow
  Note: the lightest hex that passes at this hue is #f3f3f3; write that or darker
drawing it as #f3f3f3 so the rest of the scene still shows
`albedo` is reflectance; a light this bright goes in `emission`, where there is no ceiling
```

**The bound is one-sided.** Nothing returns more light than fell on it, so 0.9
linear is a real limit, and an albedo above it is drawn at the ceiling and
reported -- the picture still shows, and `--check` fails. Nothing stops a surface returning very little, so there is no floor:
`{ albedo = #000000 }` is piano black. For reference, in sRGB:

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

If the albedo you want is over the ceiling, the element almost certainly wants
to be emissive. That is not a workaround: a saturated cyan indicator genuinely
is not paint.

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

```fui
emission = #4fc3f7 * 6
```

A hue times a strength in multiples of diffuse white. The reference drives:

| | value | reads as |
| --- | --- | --- |
| dim | 0.5 | tinted, idle. **This is an indicator's "off"**, not zero |
| indicator | 6 | lit |
| alarm | 12 | hard driven: clipping, peak hold |

**Scaling a finish scales its light** and leaves its paint where it is:
`theme.accent * 0.35` is the same lamp turned down. A lens is as dark as it is
whatever sits behind it, so a driven indicator and an idle one differ in
exactly one term, and driving one from a signal is a multiplication.

Two things worth knowing:

- **Emission is added to reflectance, not chosen instead of it.** A surface has
  both: `radiance = albedo * irradiance + emission`. So an indicator is a dark
  window *and* a lamp, and turning the lamp off leaves the window exactly as
  it was. The prelude's accent is that record written out — a window of 0.15
  of the hue, in `lens`, with the lamp at 6 behind it:

  ```fui
  accent = { albedo = #4fc3f7 * 0.15, emission = #4fc3f7 * 6, material = lens }
  ```

  There is no shorthand for it; an indicator of your own is the same three
  fields in another hue.

  The renderer does not synthesise the dark albedo; the 0.15 is the
  author's to write.
- **Strength is intent, not a promise.** An SDR display cannot show 6× white,
  and forcing it through the tone curve costs saturation, washing the hue out
  towards white. So the display grants what it can pay: about 1.3× on SDR,
  which keeps the colour — the whole accent indicator, window and sheen
  included, arrives as `#68c8f8` — and up to the authored value where there is
  headroom. You write what the thing *is*; the pipeline decides what that
  becomes.

### An element that draws two surfaces

A `stack` with a border draws a face and a band; a `path` with a fill and a
stroke draws an interior and an outline. Each is a surface, so each carries its
own finish -- a lit ring around an unlit panel, a matte pointer over a dial
that glows, a brushed rim on a plastic face:

```fui
stack { finish = theme.bg_panel; border = (1px, theme.accent) }

path {
  d = "M 0,0.5 L 1,0.5"
  fill = theme.bg_panel
  stroke = (1.5px, accent_output)
}
```

A border and a stroke are a width and a finish, because the width is the one
thing about a band that is not a property of its surface. Nothing is inherited
between the two: a lamp lit all over says so twice, or names the same finish
twice.

---

## 5. Material

Three numbers do the work, a fourth and fifth for surfaces with a grain, and
four more for what lies over a surface: a coat, and fibres.

```fui
materials {
  anodised_aluminium = { roughness = 0.4, metallic = 0, specular = 0.5 }
}
```

- **`roughness`** — 0 is a mirror, 1 is fully diffuse. This is the dial that
  does most of the visible work and the one worth tuning.
- **`metallic`** — 0 or 1, and nothing in between for a real surface. **Not a
  style knob**: it changes what the base colour means. See below.
- **`specular`** — dielectric reflectance on the usual 0-to-1 remapping, where
  0.5 gives the 4% that almost every non-metal has. Leave it at 0.5 unless
  there is a reason. Ignored entirely for metals.
- **`anisotropy` and `grain`** — brushed and turned metal. See below.
- **`clearcoat`** — 0 to 1: a clear gloss lacquer over whatever the rest of
  the material describes. Car paint, a knob cap's gloss over its colour, piano
  black. What it reflects, the surface under it does not receive, so a coat
  darkens pale paint slightly and puts a sharp reflection on dark paint.
  `{ roughness = 0.7, clearcoat = 1 }` is matte paint under gloss, which reads
  differently from glossy paint (`roughness = 0.08`) wherever the key is not
  reflected: the body stays matte.
- **`clearcoat_roughness`** — the coat's own roughness, 0.08 (a polished
  lacquer) unless said. Around 0.3 is a satin coat: the reflection over the
  paint softens into a broad sheen and the paint under it is unchanged.
- **`sheen`** and **`sheen_roughness`** — 0 to 1, fibres over the surface:
  velvet, felt, the soft-touch coating on a hardware knob. A sheen is
  strongest at grazing, so it is a pale rim where a dome turns away and
  lifts the side away from the key, and next to nothing on a face seen head
  on. Its colour is the albedo's hue halfway to white, so it shows on dark
  and saturated colours and barely on pale ones, which is what white velvet
  does. `sheen_roughness` (0.5 unless said) runs from a thin rim at 0.3 to a
  haze over the whole face at 0.8. `{ roughness = 0.8, sheen = 0.6 }` on a
  dark grey is soft-touch rubber; on the shallow domes a UI draws, the rim is
  the last few pixels, so a sheen reads best on a knob or a deep bevel.
- **`texture`** — a pattern across the face, `noise`, `streaks`, `dimples`
  (a planishing hammer's bowls) or `pebbles` (leather's plateaus and grooves), with
  `texture_scale` (the largest features, a length, 4px unless said) and three
  amounts: `texture_tone` scales the albedo by about that fraction either way,
  `texture_gloss` moves the roughness, and `texture_relief` is a height, which
  the renderer lights. Relief does the most: 0.3px on a 3px scale is a powder
  coat's orange peel, 0.6px on 8px a sand casting. `streaks` draws the pattern
  out `texture_stretch` times (24 unless said) along the `grain`, so a linear
  grain gives brushing lines and a radial one a lathe's rings; give a brushed
  or turned metal both, since the anisotropy shapes the highlight and only the
  texture shows the marks. `texture_detail` (0.5) is how much each finer
  octave adds, and `texture_seed` picks another variant; give dimples a low
  detail (0.2) for clean bowls. Cells want a larger scale than noise: 12px of
  1px relief is a hammered panel, 7px of 0.6px a leather. Nothing finer than
  about a pixel is drawn, and relief finer than about 2px is not either, so
  the smallest texture that shows is set by the screen, and a zoomed UI shows
  more of the texture's detail rather than a magnified copy. The relief that
  is not drawn makes the surface rougher instead, so a small texture with
  relief is a satin version of its material rather than the material.

Emission is *not* here. A material describes how a surface responds to light
that arrives; emission is light it makes. The two sit side by side in a finish
rather than one inside the other, which is what lets one lens serve every
brightness.

Unlike the rig, the table is resolved once, at load, and cannot read the
model: a material is baked into the display list as identity rather than
value.

### Brushed and turned: the grain

`roughness` says how big the highlight is; `anisotropy` says how much of that
size is spent *along* the grain instead of across it. It moves light without
adding any, so a brushed surface has a streak where a bead-blasted one has a
blob, and neither is brighter than the other. The studio the surface reflects
is smeared the same way, so a brushed or turned metal shows its grain with
the key switched off too.

```fui
brushed_metal = { roughness = 0.3, metallic = 1, specular = 0.5, anisotropy = 0.85, grain = linear(0deg) }
turned_metal = { roughness = 0.3, metallic = 1, specular = 0.5, anisotropy = 0.85, grain = radial }
```

- **`anisotropy`** — 0 to 1. 0.85 reads as strongly brushed and is the practical
  ceiling; the last of the range thins the streak to a line and the surface
  stops reading as metal. A machined faceplate is nearer 0.6.
- **`grain`** — `linear(angle)` for a brush that went one way, `radial` for
  something turned on a lathe. Radial is resolved per fragment about the
  primitive's centre, so the streak closes into the ring a knob cap has.

Neither is in the prelude, which carries only what the theme is made of; the
showcase's `materials` block (`crates/fairlightui-view/examples/showcase/
showcase.fui`) has both, and a set of other metals, to copy from. Two things
worth knowing before reaching for them:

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
live in `fairlightui_core::lighting::metal_f0`.

**A dark metal is not a material.** If you want a dark surface that reads as
metal, it is anodised, painted or powder-coated — all dielectric coatings over
the metal — so model it as a dielectric with a dark albedo. That is what the
knob is, and why the prelude's `anodised_aluminium` has `metallic = 0`. Nothing
checks a document for this: a dark albedo on a `metallic = 1` material renders
near black, and the swatch sheet is where you will see it.

---

## 6. Relief

```fui
stack {
  size = (64px, 64px); radius = 32px; finish = theme.knob_surface
  elevation = 4px; profile = dome
}

stack {
  grow = 1; finish = theme.bg_inset
  elevation = -1px; profile = groove(2px)
}
```

- **`elevation`** — logical pixels above the parent's plane. It *accumulates*
  down the tree, so a panel raises its whole group and a knob inside it raises
  further. Negative recesses.
- **`profile`** — how elevation varies across the shape: `flat`, `dome`,
  `dome(angle)`, `bevel(width)`, `groove(width)`, `cylinder(axis)`,
  `cylinder(axis, angle)` with the axis `horizontal` or `vertical`. A profile ramps between two
  heights — the plane the shape is sitting on and its own elevation above that —
  so `elevation` means the same thing whether or not a profile is set, and
  whatever the parent is doing. A dome at `elevation = -6px` dishes six pixels
  into whatever it is on.

The house elevations, which the components use: 1px for a panel, bar or
button, 4px for a knob, -1px for a meter's inset, -0.5px for a track.

Plain `dome` is a half-ellipsoid, whose rim is vertical whatever its height:
free edge definition on a shallow dome, and a hard dark band on a tall one that
no elevation will soften. `dome(angle)` gives the rim the angle you ask for and
shapes the curve to suit; the primer's §7 has the table.

A dome is what collapses a knob from eight nodes to three: one circle with a
dome replaces six nested gradient rings that were faking the same shading, and
unlike them it moves when the light does.

A control held down sits lower, and not flush. `uilib/button.fui` puts its face
at -0.5px while `pressed` is true, against 1px at rest: a face at no height has
nothing for its bevel to catch and all but disappears, and a full pixel down is
as deep as a well is sunk. `pressed` and `hovered` are what the router knows
about the element they are read on; a Rust host hands them over through
`App::pointer` -- see `botdocs/fairlightui-demos.md` §2.

---

## 7. The lighting rig

Set once, globally, in a `lighting` block over the prelude's:

```fui
lighting {
  key_azimuth = -15deg     // 0 lights from above, 90 from the right
  key_elevation = 55deg    // 90 is head-on and flattens every bevel
  key_intensity = 1.0498662
  ambient = 0.14           // keeps surfaces facing away from the key off black
  exposure = 1.0
}
```

The five fields shown are the ones a palette depends on. The other thirteen --
`key_softness` and `shadow_strength`, the `specular` and `relief`
multipliers, `ao_strength` and `ao_radius`, `bloom_strength`,
`bloom_threshold` and `bloom_radius`, and the studio every surface reflects,
`studio_sweep`, `studio_floor`, `studio_card` and `studio_horizon` -- shape
the shading around it, and are
what the viewer's sidebar puts on sliders. Its PRINT RIG writes what you
dialled in as a `lighting` block, ready to paste.

The prelude's rig is normalized so flat irradiance is 1.0 (1.001, as the
swatch sheet's header prints it), which is what makes the palette pickable by
eye. If you change the key or the ambient, write `normalize` in the block to
keep that property, or accept that every palette shifts. A rig field may read
the model and is evaluated every frame; a rig that switches a layer off for a
demonstration leaves `normalize` out, or the ambient rises to cover for the
missing key and the demonstration says nothing.

To make the whole UI darker, **dim the rig rather than darkening the paint**.
Those are different operations, which is the point of authoring albedo.

`Lighting::STUDIO` in `fairlightui-core` is the same rig written out in Rust,
for code with no document to read; `crates/fairlightui-lang/tests/prelude.rs`
holds the two equal.

---

## 8. Seeing what you get

The viewer is the first tool: `just view mine.fui` opens the document beside
the rig sidebar and reloads it whenever it or a component it uses is saved. A
file that will not parse leaves the last good frame up and says why on
stderr. `--check` asks whether a document is fine with no window at all, and
`--png` renders it with no display; from an agent session, read
`botdocs/running-the-viewer.md` first.

For colour, the swatch sheet:

```sh
cargo test -p fairlightui-lang --test swatches
cat crates/fairlightui-lang/tests/snapshots/swatches.txt
```

Every theme role beside what an SDR display and a 4× HDR display actually
receive, generated with no GPU and no font, from the prelude itself. Regenerate
after a palette or rig change with `UPDATE_SNAPSHOTS=1`.

```
name             authored  sdr       hdr(4x)   drive       material
------------------------------------------------------------------------
reflective
  bg_panel         #3f3f3f   #424242   #424242   -           matte_plastic
  knob_surface     #424648   #44484a   #44484a   -           anodised_aluminium

emissive, at their default drive
  accent           #1c5168   #68c8f8   #a4ffff   5.6 -> 4.3  lens
```

`authored` is the albedo, so for the accent it is the window, `#4fc3f7 * 0.15`.
`drive` is the emission's brightest channel, asked for and granted on a 4×
display: the accent is 6 times a hue whose blue is 0.93 linear, so it asks for
5.6.

The `sdr` column is what a display actually receives, sheen included, and it
is generated by the same code the renderer runs — `the_cpu_preview_predicts_-`
`the_gpu`, in `fairlightui-gpu/tests/render.rs`, asserts the two agree to
within one level on a real GPU. A preview that flattered the renderer would be
worse than none.

For layout rather than colour, the display-list snapshots of the components do
the same job:

```sh
cargo test -p fairlightui-lang --test uilib
ls crates/fairlightui-lang/tests/snapshots/uilib_*.txt
```

---

## 9. What you can draw

Colour is most of this guide because it is where the toolkit is unusual. The
element vocabulary is small and worth listing, mostly so the last row is not
rediscovered the hard way.

| element | for | note |
| --- | --- | --- |
| `row`, `column`, `stack` | layout, panels, tracks, meter fills, knobs | a `stack` with a `finish` draws; a `radius` of half the size is a circle |
| `text` | every label | `overflow = elide` truncates with an ellipsis; `lines` caps a wrapped paragraph |
| `icon` | a Lucide icon by `name` | stroked, so `weight` is a parameter |
| `path` | a knob pointer, an EQ curve, an envelope | `d` in a normalized 0-to-1 viewbox mapped onto the element's box; `fill` and `stroke` |
| `columns` | **waveforms, scopes, spectra** | see below |

**Do not draw a waveform as a path.** It is the one place the obvious choice is
the expensive one. A `columns` series takes min/max pairs and the engine
decides how many columns to draw from the width it ends up with, so the cost is
flat in sample count and a longer buffer is free. The same data as a stroked
polyline is linear in points and a 4096-sample frame costs most of a 60 Hz
budget. Numbers in `botdocs/report-gpu-stroking.md`.

Paths are for curves that are genuinely curves — an EQ response, an ADSR
envelope, an indicator line. Those are tens to hundreds of segments and cheap.

**Relief applies to all of them.** Text, a path and a column series take
`elevation` and `profile` like anything else, so a filled shape can be
engraved or a waveform can sit proud of its inset. That is the point of the
toolkit and it is easy to forget for anything that is not a rectangle. Relief
is the element's; paint, material and light are each surface's, so a path's
outline can glow over an interior that does not.

---

## 10. Rules of thumb

- Build from `uilib/`, and restyle with a `theme` block rather than by editing
  a component.
- Author albedo by eye. There is no scaling to compensate for.
- If an albedo is over the ceiling, the thing glows. Use `emission`.
- An indicator's off state is a dim drive, not zero.
- Leave `specular` at 0.5.
- `metallic` is 0 unless the surface is bare metal, which in an audio UI it
  almost never is.
- Darken the room, not the paint.
- Check the swatch sheet before arguing with a colour.
- To grey something out, dim the subtree; do not fade the paint. `dim`
  multiplies the light a surface returns, so diffuse, specular and emission go
  down together and relief survives. Scaling the colour instead leaves the
  specular sheen at full strength, which on the dark end of this palette is a
  49% error and reads as barely dimmed.
- A waveform is a column series, not a path.
- Ask the engine for geometry rather than recomputing it. Anything that
  hardcodes a font metric or a resolved size will agree with the tests, which
  use fixed metrics, and be wrong on screen.
