# fairlightui — Progress

Status against the milestones in `botdocs/fairlightui-design.md`.

Most of this file is a log: each section describes the tree as it was when
that work landed, and a later section supersedes an earlier one where they
disagree. The crate table just below, "Open questions", and the last two
sections -- "What stands between this and a plugin" and "Post-MVP" -- are kept
current. For the language as it is, read `fairlightui-language-primer.md`; for
the toolkit as it is, `fairlightui-design.md`.

## M0 — core, layout, display list, harnesses

**Done.** No GPU, no window, no font, no synth4 dependency.

M0's own contents are below. The table is kept current for the whole toolkit,
because it is the cheapest answer to "how big is this thing".

| Crate | Lines | Contents |
| --- | --- | --- |
| `fairlightui-lang` | 9360 | the document language: parser over `bcts`, schema, check pass, evaluator, element vocabulary, components and their controllers, the prelude's loading, diagnostics |
| `fairlightui-core` | 9310 | geometry, colour, `Finish`, `Relief`, `Semantics`, text seam, node arena, builder, taffy layout, display list, hit-testing, interaction FSMs and the pointer router, lighting rig, output transforms |
| `fairlightui-gpu` | 4460 | wgpu renderer and shaders |
| `fairlightui-view` | 3770 | application host, document host, viewer binary, the sidebar (`inspector.rs` and the document `inspector.fui`), the compressor as a fixture (plus examples, among them the showcase, a mixer, a nonogram and the finish editor, and benchmarks) |
| `fairlightui-text` | 2700 | skrifa fonts, HarfRust shaping, line breaking, glyph outlines, the bundled faces and emoji fallback |
| `fairlightui-baseview` | 910 | the plugin window: a wgpu surface on a baseview window the host owns |
| `fairlightui-io` | 400 | the scene file format |
| `fairlightui-test` | 390 | snapshot harness, UX audit |
| `fairlightui-icons` | 320 | the Lucide icons as stroked paths (the table itself is data, not source) |

Lines are everything under each crate's `src`, shaders included, and not its
tests or examples. `fairlightui` and `fairlightui-cli` are left out: they are
the workspace template's placeholders, an empty facade and a hello-world
binary.

**866 tests, none ignored.** Clippy 1.97 reports 13 small lints, among them
`clone` on `Finish` and `Stroke`, which are `Copy`. `fairlightui-core`'s
entire default dependency tree is two crates: taffy, and taffy's slotmap.

The compressor port was a *test*, `fairlightui-widgets/tests/compressor.rs`,
until the widgets were deleted; it is `crates/fairlightui-lang/examples/compressor.fui`
now, and still not a shipping UI. The controls, theme, materials and rig are
`.fui` files in `uilib/`, and there is no widget crate (see "No widget crate"
below). Nothing that ships runs on fairlightui yet; see
"What stands between this and a plugin" at the end.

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

1. ~~**Post-layout geometry.**~~ **Settled; see "Placement the solver cannot
   know" below.** The answer was neither a caller computation nor a second
   layout pass: the two things a node cannot say before it is measured are
   declared on the style and applied at read-back.

2. **Overflow has no policy.** The RESPONSE heading lands 4.4px above its
   panel because the column's content (59.6) exceeds the panel's inner height
   (38.8) and `justify: center` overflows symmetrically. That is CSS
   behaviour inherited from taffy. Whether fairlightui should clamp instead,
   or warn, or leave it, is now a design choice rather than a fidelity
   question — and the redesign may simply give the panel more room.

3. **Snapshots are measured with `FixedMetrics`, not with the shipping font.**
   This started as "text metrics are a stub, parley lands in M2 and the
   snapshots move with it". M2 landed, parley was deferred, and real metrics
   arrived through `Shaper` — but the snapshots still use `FixedMetrics`
   deliberately, because hermetic geometry is worth more than typographic
   realism in a diff.

   The residual hazard is real and has bitten once. `scale_mark` computed a
   label's height as `font.size * 1.2`, which is exactly the `FixedMetrics`
   line-height ratio and not Roboto's ~1.17, so it agreed with every snapshot
   and disagreed with the only build that ships. Anything that hardcodes a
   metric will pass its tests and be wrong on screen. The defence is to ask the
   engine rather than to reproduce it — which is what `Place` now does for that
   case.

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

### Authoring model, materials and emission

Moved to **`botdocs/fairlightui-authoring.md`**, which is the guide for
building a UI on this rather than a status log. In brief, and all done:

- Colours are typed by meaning. `Albedo` is range-checked at compile time;
  `Emission` is a hue plus a strength in multiples of diffuse white.
- A `Material` is three numbers — roughness, metallic, specular — and holds no
  emission, because emission is light a surface makes rather than how it
  responds to light.
- `metallic` changes what the base colour means, so `is_plausible_pairing`
  checks colour against material. It caught our knob being flagged as a metal
  seventeen times too dark to exist; it is anodised, which is a dielectric.
- Emission strength is intent. `grant_emission` gives out as much over-white as
  the display has headroom for, because forcing an authored 6x through an SDR
  tone curve costs saturation.
- `tests/snapshots/swatches.txt` shows every authored value beside what SDR and
  a 4x HDR display receive.

### The palette is albedo now

A node's color is **reflectance**, not the finished pixel:
`radiance = albedo * irradiance + emission`. The rig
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

## M1 — re-planned around a scene file and a viewer

The original M1 was "wgpu backend inside the plugin". A viewer is a better
container for the same work: it is a winit app, so we own the surface and HDR
is reachable without first doing the baseview raw-window-handle upgrade; it is
the fastest path to seeing pixels; and it doubles as the hot-reload preview
that M0 was supposed to include.

| | | state |
| --- | --- | --- |
| **M1a** | Scene file format | **done** |
| **M1c** | Renderer: instanced rounded rects, MRT G-buffer, deferred lighting, output transforms | **done for rects** |
| **M1b** | Viewer app: winit window, PNG output, scene dump | **done** (window confirmed working on hardware) |
| **M1d** | Viewer as a tool: file watch and hot reload, rig controls, G-buffer channel inspector | **hot reload and rig controls done**; the channel inspector is not |

`/dev/dri` and lavapipe are both present in the dev sandbox, so the renderer
can be verified headless by rendering offscreen and asserting on pixels rather
than by looking at it.

### M1a — the scene file

`fairlightui-io` carries a `Scene`: display list, material table, lighting
rig, viewport. Magic, a version, then a postcard body. A version mismatch is a
hard error rather than a migration, because a silently misread scene is worse
than a refusal.

Display capability and the output transform are deliberately **not** in the
file. Those belong to the machine showing the scene, and baking them in would
mean a scene recorded on an HDR laptop looked wrong on an SDR desktop.

`serde` is a feature on `fairlightui-core`, off by default, so an application
that only builds and renders scenes keeps its one-crate dependency tree.

The compressor knob panel encodes to 726 bytes, and

```sh
cargo run -p fairlightui-view -- --dump /tmp/scene.flui
cargo run -p fairlightui-io --example show -- /tmp/scene.flui
```

round-trips to a byte-identical snapshot with elevation, profile, material and
emission intact.

One model change fell out: `Material::name` was `&'static str`, which cannot
come back from a decoder and forced every material to be a compile-time
constant. It is a `Str` now, and `Material` is `Clone` rather than `Copy`.

### M1c — the renderer

`fairlightui-gpu`: three passes, and the split is the architecture rather than
an optimisation. Rects know shapes and nothing about light; the deferred pass
knows light and nothing about shapes; the output pass knows the display and
nothing about either. Everything composites in `Rgba16Float`.

Verified by rendering offscreen and asserting on pixels, on a real GPU, with
no window: rounded corners are round, clips cut, gradients run the right way,
a dome shades across its face where a flat disc does not, an emitter is
brighter than the same colour unlit, and headroom buys a brighter emitter.

**The renderer contradicted the documentation, and the documentation was
wrong.** A dielectric reflects a few percent of the key specularly whatever
its base colour, so an authored albedo arrives slightly *lighter*:

    #c0c0c0 -> #bebebe    #3f3f3f -> #424242
    #9898a8 -> #9797a7    #27272d -> #2d2d32

The lift is additive, so it is a level or two on a light colour and six on the
darkest in the theme. `shade_flat` had no specular term at all, which meant
the swatch sheet was flattering the renderer. It has one now, and
`the_cpu_preview_predicts_the_gpu` asserts the two agree to within one level.

Not drawn yet: text and paths, which are M2.

### Animation, and the frame loop

There is no animation system. The demo takes wall-clock seconds since start,
runs it through a sine, and derives every moving value — knob angle, meter
levels, slider positions — from that one scalar. The whole tree is rebuilt
from it each frame, laid out, flattened and uploaded. That is the
rebuild-per-frame model doing exactly what §2.2 of the design says it should,
and nothing else is involved.

Measured at the demo's 90 commands: **about 100us per frame** for rebuild,
layout and flatten, or 0.6% of a 16.7ms budget
(`cargo run --release -p fairlightui-view --example bench`). For scale,
Spineless Traversal measures Chrome taking 2.1ms to *incrementally* lay out
2301 nodes with 23 dirty.

**Shutdown was a segfault, and is fixed.** `State`'s field order is drop
order, and it was wrong: `window` was declared before `surface`. The surface
holds its own `Arc<Window>`, so dropping our handle first left the *surface*
teardown to drop the last reference, destroying the window and its Wayland
objects part-way through EGL's own shutdown. `eglTerminate` then marshalled
onto a connection being dismantled underneath it and the process died inside
libwayland-client. wgpu makes it reachable at all because its instance brings
up every backend, so a GLES/EGL instance exists and must be terminated even
when Vulkan is the adapter in use.

Measured rather than assumed, after a first attempt got it wrong: original
order fails 40 runs out of 40, corrected order 0 out of 20. Holding the
instance alive was tried and does nothing (20/20 still fail). Winit's
`exiting` hook is kept as belt and braces but is neither necessary nor
sufficient on its own.

`tests/shutdown.rs` spawns the real binary and insists on a zero exit status.
A hidden window is not an alternative: an unmapped surface never reaches the
faulting path, so a test using one passes whether or not the bug exists. What
*is* an alternative is a window nobody has to look at, so it runs under
`xvfb-run` and belongs to the ordinary suite rather than being `#[ignore]`d
out of it.

Xvfb is X11 and the bug was Wayland's, so the automatic run covers the X11
teardown and `just test-window` covers the other, against the session display.
Being explicit about which is why the test prints the one it took.

**The loop is wrong for a plugin, though.** It calls `request_redraw` at the
end of every frame under `ControlFlow::Poll`, so it redraws forever whether or
not anything changed, paced only by vsync. That is fine for a demo whose whole
point is to move, and wasteful in an editor sitting idle — the Slint pipeline
it replaces had a `glFinish` throttle for this exact reason. Wanted: redraw on
state change or while an animation is in flight, and `ControlFlow::Wait`
otherwise. Display-list diffing would also give damage tracking, which the
design calls for and nothing implements yet.

> The plugin's half is fixed: the baseview editor draws only when the app's
> `next_frame` asks (see "baseview from crates.io, and the editor draws only
> when it has to"). The viewer does too now: see "Smaller fixes after the
> docs audit". Damage tracking is still not built.

### Running it

> Superseded: `demo.rs` and the default scene are gone. The viewer opens the
> file it is given and with none prints its usage (see "The viewer has no
> default scene"); `botdocs/running-the-viewer.md` has the commands.

```sh
cargo run -p fairlightui-view                      # window on the demo scene
cargo run -p fairlightui-view -- --png out.png     # render once, no display needed
cargo run -p fairlightui-view -- --dump s.flui     # write the scene as a file
cargo run -p fairlightui-view -- s.flui            # window on a scene file
```

**One definition of the demo scene**, in `crates/fairlightui-view/src/demo.rs`,
used by every mode. An earlier build had a separate `dump` example in
`fairlightui-widgets` carrying its own seven-command placeholder, so a dumped
file rendered as a lone knob while the window showed the real thing. That
example is deleted and `a_dumped_scene_renders_identically_to_the_original`
pins the round trip: same command count, same snapshot, and a byte-identical
render.

### The host is a library

`fairlightui-view` is a library with a thin binary on top. An application is a
`fairlightui_view::App` -- state, `scene(&self, t, metrics)`, `apply(action)` -- and
`run(app)` supplies the arguments, window, swapchain, fit, atlas, routing and
teardown. `main.rs` is now nine lines: parse, then host either `demo::Model` or
a `SceneFile`.

The alternative was that a second demo copied the window module, which is 250
lines including the drop-order constraint that segfaults when it is got wrong.
A copy is a copy of that too. It also means every demo answers `--png` and
`--frames`, so any of them runs in CI without a display server.

`examples/mixer.rs` is the second application: four channel strips and a master
bus, meters driven by the model rather than the clock, so a drag has a visible
consequence somewhere other than the control being dragged. `tests/host.rs`
covers the plumbing they all inherit -- opening at the natural size, zoom and
its overrides, and a scene file that shows the last good scene when it catches
a generator mid-write. How to write one: `botdocs/fairlightui-demos.md`.

## M2: text, done

`fairlightui-text` (skrifa) plus a Slug fragment shader in
`fairlightui-gpu/src/shaders.wgsl`. Glyphs are rasterized on the GPU straight
from Bezier outlines: **no atlas, no distance field, no per-size cache.**

The demo now draws its real labels: "+0 dB", "INPUT", "MAIN"/"CONFIG"/"FX",
the meter scale marks, "RESPONSE", "ATK"/"REL"/"KNEE"/"RATIO" with values, and
"FAST"/"SLOW".

### Why outlines rather than an atlas

Two reasons specific to this project. Our UIs scale continuously, so font sizes
are arbitrary, fractional and never repeat -- an atlas either blurs or thrashes.
And the fragment shader computes *analytic coverage*, so the material pass gets
exact per-glyph coverage and text can be engraved or embossed rather than
sitting flat on the surface.

Verified by `glyphs_scale_without_an_atlas` at 12.0 / 23.7 / 47.3 px, and by
eye at 1x / 2x / 4x. A 7 px label looked clipped in the full render; rendering
it at 4x showed it is not, so that was an artifact of viewing a 840x340 image
and not a defect.

### What was simplified, deliberately

Both are recorded next to the code, not just here.

- ~~**Horizontal rays only.**~~ **Reversed; it did need it.** "SLOW" rendered
  as "SI OW" at 6 px: the bottom bar of an L is half a pixel tall, and a
  horizontal ray antialiases *along* itself rather than across, so for a
  horizontal edge it is binary -- the ray either lands inside the bar and
  reports full coverage or misses and reports none. Measured across eight
  sub-pixel offsets, a single axis gave `[8, 0, 0, 0, 3, 8, 8, 8]`: gone
  entirely at three of eight positions.

  Both axes are now cast and averaged, which is the paper's second pass. Note
  what that does and does not buy: the same bar measures 2.01 to 5.99 against
  an honest 4.0, because the vertical pass sees it correctly while the
  horizontal one is still binary. So averaging **damps** the anisotropy rather
  than removing it, and the floor is what matters -- it is well clear of zero.
  Removing it again is caught by `a_sub_pixel_bar_never_disappears_whatever_-`
  `its_position`.

  Cost: the per-fragment curve loop runs twice. Not separately measured; glyph
  fragments are a small share of a UI frame and correctness at 6 px is not
  optional.
- **No bands.** Bands are the paper's acceleration structure, and it notes the
  split variant actively *hurts* at small sizes. UI text is 6-14 px, where a
  glyph has tens of curves and the straightforward loop is affordable.
  `outline.rs` says where they go if profiling disagrees.

### Shaping is HarfRust; parley is still deferred

The design named parley. M2 shipped one-line layout over skrifa advances
instead: one glyph per character, no kerning, no ligatures, no marks. Text
*input* is out of MVP scope, so parley's editor bought nothing, and the novel
risk was the shader rather than the layout.

`Shaper` was the seam, and shaping has since gone into it as **HarfRust**, the
Rust port of HarfBuzz, rather than as parley. Parley 0.12 pins skrifa 0.44 and
read-fonts 0.41 against this crate's 0.50 and 0.47, which would put two copies
of the font stack in every build, and it brings fontique's system font
discovery, which the bundled faces exist to avoid. HarfRust 0.16 is built on
the read-fonts this crate already uses. Each run of text in one face is shaped
with that face's tables: kerning, ligatures, mark positioning, contextual
forms, and the emoji face's sequences, which had briefly been a hand-applied
GSUB lookup. Shape plans are cached per font. Measured against the commit
before, interleaved: layout costs the same (the measure cache absorbs it), and
re-shaping the compressor's 142 glyphs for drawing went from about 65 to 70 us
a frame.

Line breaking followed, in `fairlightui-text/src/wrap.rs`: break
opportunities from `unicode-linebreak` (UAX #14), a greedy fit over the pen
positions of the paragraph shaped once, each chosen line shaped again on its
own, trailing whitespace hanging, and a word wider than the line broken
between clusters. `TextSpec::max_lines` caps it, eliding the last line kept.
`TextMeasure::measure` takes an `Available` -- min-content, max-content or a
width -- because taffy asks all three and the old `Option<f32>` answered the
first two the same, so a wrapping label in a row could not report how narrow
it would go. Text that does not wrap is always asked max-content, so its
measure cache entries are unchanged.

Still missing: bidi reordering across runs (a right-to-left run on its own
shapes correctly, but no bundled face has a right-to-left script) and text
input. Parley remains the candidate for both once its font stack catches up.

### Two things worth knowing

- **The glyph pass binds an empty bind group at index 1.** It writes the
  albedo/G-buffer targets that group 1 would otherwise bind, and wgpu requires
  contiguous layouts. It is a real hole, not a placeholder for something
  missing.
- **Layout and rendering must share a font.** `App::scene` takes the
  metrics so measuring and drawing agree; measuring with one set of advances
  and drawing with another puts text outside the box reserved for it.

## The font ships with the toolkit

`crates/fairlightui-text/fonts/Roboto[wght].ttf`, the face the Slint UIs
already use: first Roboto 1.100141 (2013, 145 KB, Apache-2.0, Regular only),
since replaced by Roboto 3.016 (OFL-1.1), which has the kerning, mark
positioning and GDEF the older build lacked, and is now the variable font cut
down to its weight axis (824 KB). Roboto Mono is its variable font too. A
`Font`'s `weight` is a point on that axis, 100 to 900, and reaches the
shaper, the advances and the outlines; it had been carried since M2 and
ignored, so every label that asked for 700 drew at 400 until then.
`fonts/README.md` has what changed and how the file was derived. `bundled::sans()` is the default and it is
infallible. `system::find_font()` still exists but is opt-in.

The reason is not convenience. **Layout is computed from font metrics**, so a
UI measured with whatever font a machine happens to have is a UI whose geometry
changes per machine: snapshots would disagree between developers, and a plugin
would lay out one way here and another inside a customer's DAW. A pixel
measurement only means something if the metrics behind it ship with the code.
`measuring_does_not_depend_on_the_machine` pins one such width as a constant of
the source tree.

The path list was also already wrong in a way that proves the point -- it had
Debian's DejaVu directory but not Fedora's, so it would have found nothing on
the machine this repo is developed on and text would have silently vanished.
Both are in the list now, and nothing depends on it.

Digits all have the same advance, checked by `digits_are_the_same_width`, so
animated numeric readouts do not jitter without asking the shaper for `tnum`.

Not subset. The full face ships including coverage nothing here uses; Latin-1
would cut it by about three quarters, but that is a build step and 824 KB has
not earned one.

## Presenting a scene at a size other than its own

A scene declares the size it was designed for -- `DisplayList::viewport` --
and `Fit` maps it into a window of another shape: **uniform** scale plus a
centring offset, so the leftover is a black border and never a reflow.

```sh
cargo run -p fairlightui-view              # opens at the declared size, 1:1
cargo run -p fairlightui-view -- --zoom 4  # larger, for inspecting small parts
cargo run -p fairlightui-view -- --size 1200x600
```

The window opens at 1:1 because a scene's declared viewport is the size it was
designed for, and showing it at anything else first would be showing the design
at a scale nobody chose.

Deliberately not a re-layout. Re-solving at the window size would let panels
grow and gaps stay put, which is right for an application window and wrong for
judging a design: what is on screen would stop being what was authored.

`DisplayList::fitted` scales every length, including the easy ones to forget:
corner radii, border and stroke widths, bevel and groove widths, font size,
letter spacing, and **elevation**. Elevation is a height in the same units as
x and y, so leaving it be would flatten the relief in proportion to the zoom --
a normal is made of the ratio between height and width, and only scaling both
keeps it. `relief_keeps_its_shape_under_zoom` pins that. Colours, material ids,
emission strength and gradient angles are not lengths and do not scale.

Zoom costs no sharpness because glyphs come from outlines, and the atlas is
built *after* the fit so glyphs are placed at the size they are drawn.

`Fit::unpoint` inverts the mapping, which input routing will need in M3: the
cursor arrives in window space and the display list is in its own, so without
it every interaction would be off by the border.

### Two real bugs this surfaced

- **The device was capped at 2048 px textures.** `Limits::downlevel_defaults()`
  was requested wholesale, but the resolution cap in it is not a feature
  question -- it would have refused to render a maximised window on any modern
  display. Now `.using_resolution(adapter.limits())` raises the dimension
  limits and leaves the rest downlevel.
- **The border was a hole, not a colour.** The renderer leaves alpha at zero
  where nothing was drawn, which is correct and which tests rely on, so the
  letterbox came out transparent and PNG viewers composited it against white.
  Resolved in the viewer, where deciding what an uncovered pixel should look
  like belongs: `composited` flattens onto black, and the window asks for an
  opaque surface so the desktop cannot show through.

### A test that had no teeth

The pixel test first compared the *mean* difference between a 2x render
downsampled and a 1x render. It passed with font scaling deliberately broken:
text is about 1% of the frame and the flat panels around it match perfectly,
so the mean moved 0.37 -> 0.67 and sailed under the threshold. Counting badly
disagreeing pixels instead moves 390 -> 1569 and discriminates. Verified by
mutation, both directions.

## Text measurement: found by profiling, fixed

Two separate wastes, both in the layout hot path.

**The font was re-parsed per character.** `Font::glyph_for` and
`Font::advance_em` each called `FontRef::new(&self.data)`, rebuilding the
table directory and the charmap or glyph-metrics view -- twice per character,
every frame. Introduced in M2. `Shaper::shape` now parses once per run and
reuses the views. The public per-glyph accessors stay for callers that want
one lookup; they are simply no longer on the hot path.

**Layout asked 3072 times for 101 distinct answers.** taffy measures each node
about twice while resolving flex, and labels like "ATK" and units like "ms"
repeat on every row. `Shaper` now memoizes measurements.

Together: text measurement went from ~2.9 ms of a 6.2 ms frame to ~150 us,
which is within noise of doing no font work at all. The demo scene went from
199 us to 160 us per frame, 0.96% of a 60 Hz frame.

Cache design worth knowing:

- Keys are **hashed (FNV-1a, as `Id` does) and the full key verified on hit**,
  so a lookup allocates nothing and a hash collision costs a miss rather than
  a wrong size. Verified by mutation: dropping `size` from both the hash and
  the check fails three tests.
- `available_width` is in the key even though nothing wraps yet, so adding
  wrapping later cannot silently serve a size measured against a different
  constraint.
- The cache **clears wholesale past 512 entries** rather than evicting.
  Animated readouts make endlessly new strings ("25ms", "26ms"), so it would
  otherwise grow forever; nearly all the win is within a single frame, so
  discarding across frames costs almost nothing.

The lesson worth keeping: the guess was "8% of layout, not worth it", and
counting the calls said 97% of them were duplicates. Two minutes of
instrumentation changed the decision.

## Performance profile

Two benches guard the rebuild-per-frame bet. Numbers and analysis live in
`fairlightui-design.md` SS2.2, 2.2a and 2.2b; the short version:

```sh
cargo run --release -p fairlightui-view --example bench   # one scene
cargo run --release -p fairlightui-view --example scale   # cost vs node count
cargo run --release -p fairlightui-view --example stages  # which stage
cargo run --release -p fairlightui-gpu  --example stroke_cost  # the GPU side
```

The fourth is newer and measures the renderer rather than the rebuild: what a
many-segment path costs stroked, filled, and as a column series, plus the band
occupancy behind the stroke shader. It prints its adapter, because the absolute
milliseconds mean nothing without one.

- The compressor: **199 us, 90 commands, 1.2% of a 60 Hz frame.**
- The wall: **~2.8 us per command, roughly linear, budget gone near 2000-2500
  commands** rebuilt from scratch.
- The split at 512 sliders: **layout 94%, build 4%, flatten 2%**, and about
  half of layout is text measurement.

That last line is why the benches are worth keeping: it contradicts the obvious
guess, and the two stages that would parallelise trivially are together 6% of
the frame.

An earlier claim in the design doc that rebuild would sit "two orders of
magnitude" below Chrome's incremental layout was optimistic by a factor of ten.
Corrected in place rather than left to mislead.

**The wall is further out than §2.2 used to say**, and has been approached
once rather than hit. Re-measured, the 16.7 ms budget goes at about 2000
config sliders / 3969 commands, not the 2000-2500 commands the design doc
carried from before the text-measurement fix.

The approach was the obvious way to draw a waveform: one node per column costs
~0.7 us each in taffy, so 4096 columns is 3 ms — 18% of a frame for a single
widget, which is unacceptable in a frame that has to draw everything else, but
not the wall. Exhausting the budget with plain columns would take about 22,000
of them.

Two things worth keeping from that. **A command is not a fixed unit of cost**:
a config slider's commands run ~1.65 us each because they include text, a bare
absolutely-positioned rect ~0.7 us, so "commands" is a proxy whose exchange rate
varies severalfold with what the commands are. And the general lesson is the one
§2.2 states — bound what the layout engine sees rather than making it cleverer.
`Cmd::Columns` does that for data-shaped displays; virtualization is the same
move for long lists, and is not built.

## M3: input, done

`fairlightui-core/src/ui.rs` is the router; `Model` / `view` / `apply` live in
the viewer. The knob, all four config sliders, the response slider and the tab
buttons are live: drag, shift-drag for fine, wheel to nudge, click to select,
and leave-the-window to cancel.

Architecture is `fairlightui-design.md` SS3.5. What is worth recording here is
what building it settled.

**No per-control registration was needed.** The design sketched
`ui.bind(id, interaction, closure)`. It turned out the display list already
declares everything: `Semantics` carries `Role`, `Actions` and the current
normalized `Value`, and `hit_test` returns them. So the router reads the list
and emits generic actions -- which means a `.flui` file is interactive with no
application code, and no closure ever enters the tree.

**Drag geometry is inferred from `Role` plus the rect.** `Slider` sweeps along
its own long axis, which is what its appearance promises; `Knob` uses a fixed
200 px vertical travel, because a knob's rect is small but its range is not.
Shift divides by 8. This is a convention and it is written down as one; a
control needing different sensitivity has nowhere to say so, and the fix would
be a field on `Semantics`, not a callback.

**Drags are grab-relative**, anchored to the value at press, so grabbing never
makes a control jump to the cursor. Verified by mutation: replacing the origin
with a constant fails eight tests across both layers.

**Deltas are measured from the press, not the previous event**, so a drag is
idempotent under dropped moves.

**The viewer keeps last frame's display list** and hit-tests against that --
the list the user was actually looking at, not one rebuilt at event time.

**`Ui` holds the `Fit`** and takes events in window space. A drag at 2x zoom
moves by the scene distance, not the window one, so a zoomed UI is not twice
as sensitive.

### What the tests cover that unit tests could not

`tests/input.rs` drives the whole loop headless -- no window, no GPU. It exists
because every link in the chain is a different file and nothing else crosses
them: that the ids the demo builds are the ids it applies, that the normalized
value a widget *declares* is the one the model *holds* (disagree and every drag
starts from the wrong origin), and that a gesture therefore changes what the
next frame draws.

One test asserts the meters still animate while the controls hold still.
Conflating outputs with controls is how a knob ends up drifting on its own.

## Slider sensitivity: the declared rect is the travel

Reported as "the mouse velocity on the sliders is too fast". It was: **ten
pixels of mouse swept the entire parameter.**

`travelling_thumb` declared the id and semantics on the *thumb*, a 10 px dot,
and `Travel::infer` takes a slider's sensitivity from the width of the rect
that declared it. So travel was 10 px instead of the track's 96.

Now declared on the travel box -- the container whose width is exactly the
distance the thumb's centre moves. Config sliders went 10 -> 96 px, the
response slider 16 -> 128, and the thumb now tracks the pointer 1:1, which is
correct by construction rather than by a tuned constant.

It also makes the whole track grabbable instead of a 10 px dot, which is what
every slider does.

**The UX audit had already caught this and nobody noticed.**
`compressor_audit.txt` carried the line

```
Slider "RESPONSE" at (412, 245) 16x16: no dimension reaches the 28 inline-control minimum
```

as an accepted finding. It was reporting a real defect -- the control declared
itself to be the size of its thumb -- and it had been snapshotted as known and
tolerated. Worth remembering when reading that file: an accepted audit line is
a deferred bug, not a false positive.

Pinned by `a_sliders_thumb_tracks_the_pointer_one_to_one` and, from the other
side and cheaply, `a_slider_declares_its_track_rather_than_its_thumb`.

## Paths: stroked, and a bug they exposed

`fairlightui-core/src/path.rs` flattens; `stroke_vs`/`stroke_fs` in the shader
draw. The knob has its pointer line.

Two later sections extend this one: **bands on the stroke shader**, which turned
the cost below from linear in segment count to flat, and **filled paths**, which
added the winding half. The claim in the next paragraph that "a fill is a
winding test, cheap and exact per curve" is what the fill was eventually built
on, so it held.

**Flattened, not analytic, and that is not a compromise.** Fair to ask why,
given glyphs are rasterized from their Beziers directly. Filling and stroking
are different problems: a fill is a winding test, cheap and exact per curve,
while a stroke is a *distance* query, and the distance from a point to a
quadratic needs a cubic solved per curve per fragment. Against a polyline it is
a dot product. And the tolerance is in device pixels with flattening happening
**after** the fit, so zooming subdivides further rather than magnifying a
polygon. `zooming_gets_more_segments_at_the_same_tolerance` pins that.

**Minimum distance over all segments**, rather than a quad per segment. That
gives round joins and caps for free and never double-blends where segments
meet -- overlapping translucent quads leave a visible knot at every join.
`a_join_does_not_darken_where_segments_meet` pins it.

**Segments share the glyph curve texture**, numbered from the end of the glyph
curves. A glyph curve is three points and a segment is two, so both fit the same
two-texel slot; sharing costs an unused texel per segment and saves a second
upload path that would have drifted.

### The bug paths exposed

`DisplayList::fitted` was scaling path coordinates as if they were absolute.
They are a normalized 0-to-1 viewbox mapped onto `rect`, which the fit has
already scaled, so at 2x zoom the knob's pointer would have flown off the knob.
Latent since the fit landed and undetectable while nothing rendered paths.

### A test that had no teeth, again

`strokes_and_glyphs_share_the_geometry_texture_without_colliding` passed with
the segment base deliberately zeroed, because its atlas had no *placements* --
so no glyphs rendered, the base was zero anyway, and the mutation was a no-op.
Fixed by giving it a stand-in glyph that actually rasterizes, and it now asserts
the glyph drew before asserting the stroke did not move. Second time this
session that a test needed mutation to prove it was testing anything.

### Still outstanding in M3

> All three still are; they are carried in the lists at the end of this file.

- **The CLAP adapter.** `Begin`/`End` map to `begin_gesture`/`end_gesture` but
  nothing consumes them yet.
- Keyboard focus and arrow-key increment (`Actions::FOCUS`/`INCREMENT` are
  declared and unused), and double-click-to-default (`ClickData::count` is
  already there).
- `LineCap` is carried through but not honoured: min-distance gives round caps
  unconditionally. `Butt` and `Square` need per-segment end handling. Nothing in
  the ported UIs asks for them, and banding did not change this — a band still
  takes a minimum over its own segments, so the caps stay round.

## The UI description format: sketched, not built

> Built since, as `fairlightui-lang` (`ee844d5`), and the viewer opens a `.fui`
> and reloads it on save. This log has no section for that landing; the
> language as it stands is in `fairlightui-language-primer.md`, and the
> sections from "The front end is bcts" on record what changed after.

`fairlightui-io` is a *transport* for a rendered scene, below the widget code.
A user-facing format for describing a GUI sits **above** it, where `.slint`
files are today. The design is in `fairlightui-language.md`, which now carries
a full surface syntax and two complete example documents.

The findings worth carrying even if the design changes:

- **It is far smaller than Slint's language**, because intents mean no
  callbacks, rebuild-per-frame means no reactivity, and a single writer means
  no two-way bindings. That is most of what makes a UI language a compiler.
  This is now measured rather than asserted: at 129 commands, building the tree
  is 14 of 187 microseconds of frame CPU (`examples/stages.rs`), so an
  interpreter ten times slower than the Rust build stage still costs 2% of a
  60 Hz budget.
- **A `.fui` file can be self-sufficient.** Since intents address controls by
  id, one rule covers the whole data model: `bind:` names the slot a control
  reads for its display and writes when the user acts, and nothing else in a
  document writes anything. A button needs a `value:` alongside it, because
  "activate" carries none — the compressor's tab row is three buttons bound to
  one slot, each writing its own index.
- **The parser is not the cost.** The widget registry and the typed property
  bag are about three quarters of it; the parser is a fifth.
- **There is a slice worth building on its own** — a document carrying only
  `lighting`, `materials` and literal-valued nodes, with no expressions and no
  model. It discharges M1d's exit criterion (a palette or rig change visible
  without a rebuild) in two or three days.

Two things in the existing code would be frozen as user-facing contracts the
moment a document names them, and should be fixed first: widget labels are
`&'static str` and cannot take a string read from a file, and `value` means a
normalized fraction on `Knob` but display units on `ConfigSlider`.

Until it exists, the viewer is fed by `demo.rs`.

## Layout fundamentals, read off the other UIs in the repo

The compressor is ported and the gain-staging amplifier needs nothing the
compressor did not. What the *other* `.slint` sources in this repo ask for —
`ui-prototype/` (the mediadb browser) and `crates/synth4-wt-app/ui/` — was read
off and the cheap half of it built. What is left is recorded under "Shapes,
still outstanding" below.

### Placement the solver cannot know

`Style::place` carries a `Place { x, y }` of optional `Anchor`s, applied during
read-back rather than fed to taffy. An anchor centres a node on a fraction of
its parent and optionally clamps it wholly inside.

Two things a node cannot express before layout runs, and both are the same
shape: centring on a fraction needs half its own size, staying inside needs all
of it. This is what `area-height: marks.height` was in Slint — a binding
resolved after layout — and it was open question #1.

It is a **placement correction and never a resize**, which is what makes it
free: no second solve, nothing re-measures, and descendants follow because
read-back passes the corrected rect down. `an_anchor_moves_a_node_without_`
`resizing_it` pins that, because the moment it fed back into sizing this would
need a fixed point.

What it deleted: `StereoMeter::marks_height`, the nine-line `marks_height` in
`tests/compressor.rs` re-deriving the tick column's height from a copy of the
layout arithmetic, the three call sites threading it, and the test guarding the
copy against drift. Both compressor snapshots are byte-identical afterwards, so
the engine's clamp agrees exactly with what the hand arithmetic produced.

It also fixed a latent bug nobody had noticed. `scale_mark` computed its own
label height as `font.size * 1.2` — the `FixedMetrics` line-height ratio, not
the real font's. Every snapshot is taken with `FixedMetrics`, so the two agreed
in every test and disagreed in the shipping renderer, where Roboto's ratio is
about 1.17. Centring and clamping were both off by a fraction of a pixel in the
only build that matters. The engine uses the measured height, so the question
cannot be asked wrong now.

### Shrink is a field, not a constant

`flex_shrink` was hardcoded to `0.0` with a comment explaining that Slint does
not shrink. Parity with Slint was retired as a goal, and a table whose columns
cannot shrink overflows a narrow window instead of eliding.

The **default stays 0**, which is where this departs from CSS. A knob squeezed
to 40% of its width is a bug, not a layout; a cell that should give way says
so. That is the opposite of the CSS default and it is the reason CSS authors
write `flex-shrink: 0` on everything that matters.

### Elision is real now

`Overflow::Elide` was declared in `text.rs` and read by nothing — the sample
browser's name column and its track name both want it. It needed both halves:

- **Layout**: a text that has declared it will elide gets a zero automatic
  minimum width, because "I will elide" and "my full width is a floor" are a
  contradiction and taffy resolves it in favour of the floor. CSS has the same
  trap and makes every author write `min-width: 0` by hand. An explicit minimum
  still wins.
- **Rendering**: `Shaper::shape_elided` truncates the shaped run and appends
  U+2026. It works on the shaped run rather than the string because how much
  fits is a question about advances. With real shaping it now cuts at a
  cluster boundary and shapes the kept head again with the ellipsis, since a
  kerning pair or ligature across the cut is no longer there.

Line metrics are deliberately untouched by elision — an elided cell must not
sit at a different height from its neighbours.

### Wrap and aspect ratio

Both were already in taffy behind a hardcoded value. `Style::wrap()` is what
`layer_panel.slint` hand-rolls, wrapping its add-button grid into rows of
3/3/2. `Style::square()` / `.aspect(r)` is what every knob call site threads a
single `size` into two dimensions for.

### CSS Grid was considered and not taken

taffy's grid is behind a feature flag that pulls in a second crate, which would
end the property that `fairlightui-core`'s entire default dependency tree is
one crate. Without subgrid it also does not express "row rectangle with shared
columns" cleanly, and every column in `sample_list.slint` is a fixed width or a
stretch — nothing there needs track sizing at all. Revisit when a genuinely
content-sized column appears.

### Shapes, read off the same sources

All three of the shape gaps this section originally listed have since been
built, each with its own section below: **`Cmd::Columns`**, **bands on the
stroke shader**, and **filled paths**. The costs are in
`botdocs/report-gpu-stroking.md`.

What is still missing, and still read off the same UIs:

- **No image primitive**, which `waveform.slint` uses today by rendering on the
  CPU. `Paint::Image` is in the design's data model and not in the code. Worth
  re-checking whether `Cmd::Columns` has retired the need before building it —
  the wavetable display is exactly the case columns were added for.
- **No scroll container.** `Role::ScrollArea` and `Actions::SCROLL` are
  declared and unused. Per §2.2 this is one feature with virtualization rather
  than two — a scroll offset alone invites a 10k-row tree that
  rebuild-per-frame cannot afford. This is the largest single piece left, and
  it is what unblocks `synth4-wt-app` and the browser rather than the plugin.

## Filled paths

`Paint::Path` carries `fill: Option<Brush>` and `stroke: Option<Stroke>`, both
independent as in SVG, and `fill_fs` is the **line-segment case of Slug's
A.3**. Next to the glyph version it collapses almost to nothing: a segment is a
degenerate quadratic, so the eight-class sign table becomes "do the endpoints
straddle the ray" and the crossing is a lerp rather than a quadratic root. What
survives from the paper is the part that matters -- fractional coverage from the
crossing distance rather than an integer winding number, which is what
antialiases the edge.

It reuses `stroke_vs` and the `StrokeInst` layout unchanged; fills and strokes
share one instance buffer and differ only in fragment stage and instance range.
Pass order is rects, fills, glyphs, strokes: a shape is filled, then labelled,
then stroked.

Three rules, each with a test that fails without it, all confirmed by mutation:

- **Fractional coverage** rather than integer winding, or a diagonal edge comes
  out a staircase.
- **Both axes**, or a thin horizontal bar flickers with its sub-pixel offset --
  the same trap `fairlightui-text` fell into, and a filled thumbnail is
  fourteen pixels tall. This one needed a test written specially: the obvious
  shapes are too big to notice, and the first three fill tests all survived
  dropping the second axis.
- **Magnitude per axis**, so contour direction does not matter and a shape
  authored clockwise is not an invisible element. That is the non-zero rule for
  simple contours and departs from it for self-intersecting ones, which nothing
  here draws.

Checked against the real target: the `hit` thumbnail from `sample_list.slint`,
path taken verbatim, renders correctly at 1x, 2x and 4x.

**Fills are not banded**, so a fill sits exactly where the stroke did before
banding -- linear in segment count, 1.4ms at 127 segments and 27ms at 4095.
Fine for what fills are for; the thumbnails are eighteen segments in a 60x14
box, and anything waveform-shaped wants `Cmd::Columns` anyway. Banding a fill
is a different construction, not a mechanical extension: a distance query is
local so a stroke prunes along its own axis, but a winding ray runs to infinity
and the two axes want perpendicular band sets that one quad cannot carry. A 2D
tile grid is the way out, at roughly 100 segments per tile against 4095.

## Bands on the stroke shader

The shader was linear in segment count at ~2.9us/segment -- a 2048-point
wavetable frame took 35% of a 60Hz budget and 4096 points took 71% -- because
`stroke_vs` emitted one quad over the node's rect and `stroke_fs` looped every
segment for every fragment inside it.

`build_strokes` now emits **one instance per band**: a quad over a slice of the
bounding box, over a slice of the segment buffer. **`stroke_fs` is unchanged**;
it still loops the range it is handed. Cost went **linear to flat** -- 41x at
4096 points, and past that the residual is smaller than the run-to-run noise.

Both terms of `area x segments` fall at once. Band count scales with segment
count, so the per-fragment loop stays near `BAND_TARGET`; and each band's quad
is tightened to the cross-axis extent of its own segments, which for a curve
that is a function of x collapses the covered area to the ribbon itself.

**A distance query bands better than a winding query, and that is the whole
reason this was cheap.** Slug's bands serve a ray that runs to infinity, so they
must be perpendicular to it, and since the shader casts both axes a fill is
priced by the worse one. A distance query is local: a segment further than
`half_width + 0.5` cannot affect coverage, so culling is *exact* rather than
approximate, one band direction suffices, and the better one can be picked.
Bands tile the quad, so nothing is shaded twice and the no-double-blend property
`a_join_does_not_darken_where_segments_meet` pins is untouched. Baking the band
into the draw also means no band lookup in the shader and no divergence.

### The pixel tests could not see the rule that mattered

Dropping the along-axis padding -- which is what keeps a band correct near its
boundary -- changes nothing visible on a dense path, because a neighbouring
segment in the same band is always nearly as close. It matters where a path
*ends* near a boundary: the band on the far side is empty and the cap is
clipped. So the invariant is tested against a **dashed** fixture, two hundred
short strokes with four hundred ends, asserting directly that every band holds
every segment within `pad` of its slab -- with a counter proving at least one
segment straddled a boundary, or the test proves nothing.

Each of the three rules has exactly one test that notices it, confirmed by
mutation: along-axis padding fails only the invariant test, cross-axis padding
only the two pixel tests, overlapping bands only the tiling test.

Worth recording how that was found. A first pass appeared to survive a mutation
check and had not: the backup being restored between mutations predated the unit
tests, so every restore silently deleted them and `cargo test` reported zero
tests as success. Third time in this file that a test needed to be seen failing
before it meant anything.

- **No image primitive**, which `waveform.slint` uses today by rendering on the
  CPU. `Paint::Image` is in the design's data model and not in the code.
- **No scroll container.** `Role::ScrollArea` and `Actions::SCROLL` are
  declared and unused. Per §2.2 this is one feature with virtualization rather
  than two — a scroll offset alone invites a 10k-row tree that
  rebuild-per-frame cannot afford.

## Column series: `Cmd::Columns`

A waveform is one layout box whose contents are a pure function of that box and
an array. The columns were never layout participants, and building them as
nodes cost ~0.7us each in taffy -- 3ms of a 16.7ms frame at 4096 columns --
solving a flex problem for boxes that lay nothing out.

`Paint::Columns` declares the series; flatten emits one `Cmd::Columns` carrying
the rect and the normalized data; `column_rects` expands it in the renderer.
Cost is **flat in sample count** -- two commands in the display list whatever
the buffer length -- and about 0.05ms CPU plus 0.2ms GPU at 4096 points against
11.9ms for the same data as a stroked path.

**It expands in the renderer rather than at flatten, and that is the whole
design.** How finely to resolve a series depends on the device pixels it lands
on, and `Fit` is applied to the display list after it is built. Expanding
earlier fixes the count to the logical width, so a 2x display gets columns
twice as wide instead of twice as many -- half the detail the panel could show.
Every other primitive already works this way: glyph outlines are placed after
the fit, and paths are flattened after it so zooming subdivides further.

Three things that read as convenience beforehand and turned out to matter:

- The display list is one command per series, so snapshots stay readable --
  `columns (x, y) wxh n=4096 drawn=200` rather than 800 near-identical rects.
- The scene file carries the series rather than its geometry, so a file
  recorded on a 1x machine still holds the samples a 2x machine can resolve.
- Hit-testing and semantics see one control, which is what a waveform is.

Decimation reduces by min and max rather than averaging, because a waveform
exists to show its peaks; a zero-width span still draws a centre line, because
silence should read as silence rather than as nothing.

## The G-buffer was premultiplied and blended again

Every fragment shader wrote its second target as

```wgsl
out.gbuffer = vec4<f32>(elevation, emissive, material, alpha) * alpha;
```

while both targets used `BlendState::ALPHA_BLENDING`, which computes
`src * src.a + dst * (1 - src.a)`. So the alpha was applied **twice**: once in
the shader and once by the blender.

The G-buffer does not carry colour. It carries an **elevation in pixels**, an
**emission strength** and a **material index**, and alpha-blending those is
already the coverage-weighted average they want — provided they are written
straight, exactly as the albedo target does. Premultiplying is the mistake, and
it was in all four shaders: rects, glyphs, strokes and fills.

Opaque primitives were unaffected, because `1 x 1 = 1`, which is why nothing
looked obviously wrong. What was wrong was **every antialiased edge and
anything with alpha below one**: at half alpha an emitter came out at a quarter
strength, and edge pixels lost their relief and had their material index pulled
toward zero — toward the default material — manufacturing a spurious normal
gradient at every boundary in the frame.

Fixed by dropping the `* alpha` and putting the alpha in `.w` so the blender
does the one multiply it is there to do.

### The measurement took three attempts, and the first two lied

Worth recording, because each failure looked like a passing test.

1. **A confounded baseline.** Comparing an emitter against a *plain* rect of a
   different colour meant the albedo changed between the two, so the ratio
   measured albedo and emission together. It reported a negative gain.
2. **Reading sRGB bytes as if they were light.** The target is
   `Rgba8UnormSrgb`, so the hardware encodes on write. Differencing the raw
   bytes gave 0.44 — close enough to a half to pass a loose assertion, and not
   a ratio of anything.
3. **Clipping.** With the emission at 6.0, the indicator strength, the full
   case saturated the 8-bit target while the half case did not, so the ratio
   was between two differently-clamped numbers.

Only with a matched backdrop colour, an sRGB decode on readback, and emission
turned down to 1.0 did the number resolve: **0.258**, against the 0.25 that
double multiplication predicts. After the fix, 0.499.

A loose assertion band is what let attempts 2 and 3 pass. The band is 0.45-0.55
now, which the broken renderer misses by a factor of two.

### And the first test only covered a quarter of the bug

Four shaders had the identical line; a test that drew a rect caught one of
them. Reverting the fix in the glyph, stroke and fill shaders left the suite
green. There is a second test over a filled path and a stroke, and both
mutations are confirmed to fail it.

## Subtree dimming

`layer_panel.slint` greys out disabled and muted rows with `opacity`. This file
previously carried that as an open design question — "alpha-compositing an
already-lit subtree fights the deferred pass; the physically honest version is
an irradiance multiplier" — and it is now built as `Surface::dim`, a **radiance
multiplier**: diffuse, specular and emission all scale together, so a muted
row's indicator goes out with it. It multiplies down the tree, so a control
inside a dimmed row is dimmed without knowing it.

### Why not just scale the colour

Because it is measurably wrong, and wrong in the direction that defeats the
point. A dielectric reflects a few percent of the key specularly whatever its
albedo, so that sheen does not scale with the paint and becomes a larger share
as the surface darkens. Lit-then-dimmed against dimmed-paint-then-lit, on this
theme:

| colour | d | scale the paint | dim the light | error |
| --- | --- | --- | --- | --- |
| `#27272d` backdrop | 0.4 | `#232326` | `#1c1c1f` | **+49%** |
| `#343434` chassis | 0.4 | `#292929` | `#232323` | **+33%** |
| `#3f3f3f` panel | 0.4 | `#2f2f2f` | `#2a2a2a` | +25% |
| `#9898a8` legend | 0.4 | `#65656f` | `#63636d` | +4.5% |

Six or seven sRGB levels on exactly the dark panel colours a plugin is made of,
all of them *under*-dimmed. It is nearly right on light surfaces, and exactly
right on metals — for a metal the albedo *is* the specular reflectance, so
scaling it scales both terms.

### It needed a third render target

All four G-buffer channels were taken: elevation, emission, material id, and
the blend alpha. Dimming has to reach the **lit** result, and the lit result is
`diffuse + spec + ambient_spec + emission` where the two specular terms come
from the material table rather than from anything per-fragment — so there was no
way to fold it into what was already written.

So: a third attachment, `Rgba16Float` like the others, carrying the factor in
`r` and the coverage in `a` so it blends the same way. Cleared to **1.0, not
0.0** — a pixel nothing drew is undimmed, not blacked out. `deferred_fs`
samples it and multiplies once.

The plumbing found a free slot rather than needing one: `surface.w` in the
glyph, stroke and fill instances carried `profile_kind`, which none of those
three shaders has ever read. It carries the dim factor now. Rects use the spare
`misc.y`.

## Ambient occlusion

Ported from `synth4-gui/src/postfx.rs`. This file called it "the one real
regression against the Slint pipeline", which was wrong — see "What the old
post-chain still has that this does not", below. It was the most *important*
one. It is horizon marching over the
elevation field the deferred pass already samples for its normals, so it costs
extra taps rather than a second geometry pass: four steps along the key for the
cast shadow, and four directions at 0.4 of the reach for the omnidirectional
half. `Lighting::ao_strength` and `ao_radius` control it, 0.7 and 2.3 px.

Three things are different from the shader it replaces, and all three are
improvements rather than translation:

- **No magic gain.** The old shader multiplied the raw occlusion by seven,
  because its heights were normalized and the ratio meant nothing. Elevation is
  in logical pixels here and so is the step, so `(rise / run)` is the tangent of
  the horizon angle and a 45-degree bank occludes at 1.0 by construction.
- **Light is attenuated, not the pixel.** The old shader multiplied the finished
  colour, which conflates a cast shadow with a crease. Here the key march
  attenuates the key term and the short marches attenuate the ambient term,
  separately.
- **Emission is not occluded.** A lamp in a crease is still a lamp. The old
  shader dimmed its own indicators wherever they sat in a recess.

A flat surface has no horizon, so occlusion is exactly zero there and the rig's
normalization — flat front-facing surface returns its albedo — survives
untouched. That is asserted rather than assumed, because an AO that leaked a
constant would shift every colour in the theme.

### The rig's two angles, and which half of AO each one drives

Asked directly — does it occlude in the direction the sun suggests? — the first
version answered *yes for azimuth, no for elevation*, and had two further
couplings backwards. All three are fixed:

- **Elevation now sets shadow length.** A point is shadowed when the horizon
  rises above the light, so the horizon slope is measured against
  `tan(elevation)`. It was measured against 1, which is tan(45 degrees): the
  key's altitude was normalized out of the direction and never came back, so
  raising the sun overhead shaded surfaces differently but never shortened
  their shadows. At the rig's 55 degrees it was over-shadowing by about 30%.
- **The crease darkening no longer moves with the key.** The four ambient
  directions were `base + k*90` degrees, so the whole sample set rotated as the
  light moved and a fixed piece of geometry changed its own occlusion when only
  the sun did. Ambient light is the sky, not the sun; the directions are fixed
  screen axes now.
- **A head-on key no longer turns occlusion off.** The `flat_len > 1e-4` guard
  is real — a key at 90 degrees has no direction to cast along — but it wrapped
  both halves, so at that elevation creases stopped darkening too.

The short version of the model: **azimuth points the shadow, elevation sets how
far it reaches, and the crease darkening ignores both.**

### A mutation found a modelling bug, not a test gap

Multiplying emission by the ambient visibility should have failed a test and
did not, and the reason was not the test. The ambient directions were
`base + 90/180/270` degrees — the structure the Slint shader implies — which
has a blind spot **exactly along the key**. The old shader got away with it by
recovering the missing direction through `max(keyOcc, ambOcc)`; splitting them
apart, as the physical reading requires, exposes the hole. A crease directly
under a step got no ambient occlusion at all.

Fixed by marching four directions including the key's own. The test that now
guards it probes *both* sides of a step, because a version with the blind spot
still darkens the top and looks entirely correct.

Mutations confirmed to fail, eleven of them: dropping either half of the
attenuation, occluding emission, marching away from the light instead of toward
it, dropping the distance divide, ignoring the strength parameter in either
term, reinstating the blind spot, ignoring the elevation, rotating the ambient
axes with the key, hardcoding the shadow direction, and guarding both halves on
the head-on test.

Three of those needed the *test* rebuilt rather than added to, and each failure
was a fixture that could not tell the difference:

- A full-width horizontal step is found by any direction with a y component at
  all, so it cannot distinguish the real shadow direction from "upwards". The
  rig's azimuth was 7 degrees then, which is nearly upwards, so the default made
  it worse. Fixed by lighting the same step from the side and asserting it casts
  almost nothing.
- Four directions at 90-degree spacing are invariant under a quarter turn, so
  comparing azimuth 7 against 97 agrees whether or not the set rotates.
- And occlusion that clamps to 1 is the same however it got there, so a
  5-pixel step saturates and hides any difference in reach. The invariance test
  needed an upright step, a wider radius, and a probe placed between what an
  aligned axis can see and what one at 45 degrees can.

## The showcase, and the bug it found

`fairlightui-view/examples/showcase.rs` puts every capability on four tabbed
pages. It exists to be read as much as run, and it earned its place immediately
by finding a divergence nothing else covered.

**An emitter's lens was not dark on the GPU.** `LENS_REFLECTANCE` — an
indicator returns 15% of what falls on it, which is what makes a cyan LED read
as a dark window until it lights — was applied in `shade_flat`, the CPU
reference, and **not in the shader**. `the_cpu_preview_predicts_the_gpu` walks
ordinary surfaces only, so nothing noticed. At 0.2x the preview said `#357b9b`
and the renderer said `#59d2ff`.

It surfaced as a *design* problem rather than a numerical one: an emission ramp
of 0.2, 0.5, 1 and 2 came out as four identical bright swatches, because the
diffuse term was swamping the emission before it could vary. Fixing the shader
made the ramp read, and made the compressor demo's own swatch strip ramp for
the first time.

**Three earlier tests broke, correctly.** They measured emission by
differencing an emitter against plain paint, which is only valid while emission
is purely additive. A lens changes the diffuse term too, so the unlit reference
is now a *barely* lit lens rather than an ordinary surface.

### The constants are generated now, not copied

Asking whether the two 0.15s could be linked turned up that it was never one
constant. Four numbers were written out on both sides of the CPU/GPU boundary:

| | |
| --- | --- |
| `lighting::LENS_REFLECTANCE` | how much of the key an indicator's lens returns |
| `material::DIELECTRIC_F0` | reflectance a dielectric's specular term is built on |
| `output::START_COMPRESSION` | where the SDR tone curve stops being the identity |
| `output::DESATURATION` | how hard it pulls toward the peak channel above that |

Two of them are 0.15 and unrelated, which is exactly the arrangement in which
someone changes one and "fixes" the other.

`shader_source()` now formats them from the Rust definitions and prepends the
result to `shaders.wgsl`, so there is one definition and the shader reads it.
Verified by changing each constant in Rust and watching the rendered pixels
follow — and, with the preamble bypassed, watching the two sides diverge.

The cost is that `shaders.wgsl` no longer compiles standalone: a bare `naga`
run reports the four names undeclared. That is said at the top of the file, and
it is the better trade — writing them out twice is what let the lens go missing
from the shader in the first place.

`{:?}` rather than `{}` for the f32 literals, so what reaches the shader reads
back to the same bits. An abbreviated decimal would put the drift straight
back.

The other thing building it exposed was less interesting but worth saying: the
first version of three pages was nearly invisible, because a panel-coloured
block on a panel has no edge until something lights it. Giving the sample
blocks relief fixed it — which is the argument for the whole toolkit, so it may
as well be the first thing the page shows.

## What the old post-chain still has that this does not

Prompted by asking whether an emitter lights what is next to it. It does not,
and measurably so: a lamp driven to 12x diffuse white — `Emission::ALARM` —
changes the panel one pixel away by **exactly zero**, at every distance out to
40 px. `emission` is `albedo.rgb * g.g` and `irradiance` comes only from the
globals, so nothing in the deferred pass reads a neighbour's emission. It does
read a neighbour's *elevation*, for normals and for occlusion, so the machinery
for a neighbourhood gather is already there.

Two separate absences hide behind that one question:

- **Local illumination — never existed.** A lamp acting as a light source for
  the geometry around it is one-bounce screen-space GI, and neither pipeline has
  ever done it. Not a regression, and a real feature if wanted: inject emissive
  pixels into a low-resolution irradiance buffer and add it to the ambient term,
  which is the same place occlusion already attenuates.
- **Bloom — a regression this file missed, now ported.** See below.

The full list of what `postfx.rs` does and this does not, bloom now excepted:
vignette, film grain, fresnel rim lighting, and output dither. Occlusion and specular are
ported and improved on. Of the rest, dither is the one with a correctness
argument — an 8-bit target banding a dark gradient is visible, and this
renderer composites in `Rgba16Float` and then quantises with nothing to break
up the steps.

## Bloom

A mip chain: halve the frame five or six times, then walk back up adding each
level into the one above with a tent filter. About **0.24 ms** of a 16.7 ms
frame at 800x200 on an integrated GPU.

Two things are different from the Slint pipeline it replaces, and both matter:

- **It thresholds at diffuse white, and that is a consequence of the model
  rather than a tuned number.** `Albedo` cannot exceed 0.9, so no ordinary
  surface reaches 1.0 and only emitters and specular glints bloom. `postfx.rs`
  thresholded at 0.45 of a 0-to-1 luminance, which had no such meaning and
  caught pale paint.
- **It is added before the output transform, not screen-blended after it.**
  Glow is light, so it should be tone mapped with everything else: a panel with
  headroom then shows it as intensity and one without rolls it off, which is
  the rule the rest of the renderer already follows.

### One blur is not a glow

The first version was a single separable blur at one width, and it looked
**blocky, with vertical streaks**. Convolving a lit shape with a finite kernel
gives a blurred *box* that stops dead where the kernel's support ends: a 16 px
emitter measured 217, 108, 47 (background) across four pixels and then nothing.
On a tall meter that hard-edged halo reads as a streak down each side.

Summing blurs at doubling widths has no edge — it approximates the power law a
real lens scatters by. The same emitter now falls off smoothly over seventy-odd
pixels. `a_glow_falls_off_smoothly_and_has_no_edge` pins monotonicity, a
falloff that never loses half its remaining brightness in one step, a tail that
reaches, and a near field that is still peaked rather than washed.

**Three things in the first mip version were wrong, and measuring found all
three.** Each had a confident comment attached:

- **A four-tap box downsample**, on the belief that one bilinear tap "misses
  three quarters of the source". It does not: at a halving, a tap at the centre
  of a 2x2 block averages exactly those four. Measured against a deliberately
  naive version, the glow was *identical to the digit*. Now one tap.
- **Dividing the strength by the level count**, so a small window with fewer
  levels would not glow less. Measured across 128 px and 256 px frames,
  unnormalised comes out at **1.006** and dividing takes it to **0.911** — the
  deepest levels are blurred far enough to add almost nothing, so there was
  nothing to normalise and the division over-corrected. The test written to
  justify it stayed; the division did not.
- **`bloom_radius` keeps the glow steady under zoom.** It does not: the chain
  gains a whole level whenever the frame doubles, and that alone very nearly
  does it — ignoring the radius entirely still passed the zoom test. What the
  radius actually buys is control over the spread, and smoothing over the step
  between one level count and the next.

### The grant was in the wrong place, and bloom is what proved it

The stated reason for building it — an SDR panel flattens everything past 1.0,
so bloom is how it still says which of a 6x indicator and a 12x alarm is
brighter — **did not work**, and a test written to assert it failed flat: `0`
separation with bloom, `0` without.

`OutputTransform::grant_emission` caps an emitter at what the display can pay,
and it was being applied **on the CPU, before the G-buffer**. On SDR that cap is
1.3 however hard a thing is driven, so 6x and 12x were already the same number
by the time anything could see them. The difference was destroyed upstream of
the effect that exists to preserve it.

The grant now happens in `deferred_fs`, so the G-buffer carries what was
*asked* for, and `bloom_cut_fs` adds `albedo * (asked - granted)` — the light
the display refused to pay as intensity, spent on area instead. That is the
whole mechanism, and the separation test passes on it.

It also let the showcase's emission cell go back to the strengths an author
actually writes. It had to be drawn at 0.2/0.5/1/2 because `DIM`, `INDICATOR`
and `ALARM` arrived as three identical swatches; now the interiors still clip
and the *halo* carries the ramp.

### Rig lengths have to scale with the fit

`a_zoomed_render_is_the_same_picture_at_higher_resolution` caught this
immediately: a blur radius fixed in device pixels reaches half as far in scene
terms at 2x zoom, so the zoomed render stopped being the same picture — 3.3% of
pixels disagreeing against a 0.3% budget.

`ao_radius` had the same latent flaw and nothing had noticed, because its effect
is small. Both are lengths in logical pixels that travel *outside* the display
list, so `DisplayList::fitted` never saw them. `Lighting::scaled(k)` is the
rule made explicit, and the host applies it beside `fitted`.

## Switching the shading chain off, a layer at a time

The showcase's SHADING row turns each of key, ambient, specular, relief,
occlusion and bloom off on its own. It is the first thing resembling M1d's "rig
controls", and it needed almost nothing: four of the six were already
magnitudes on `Lighting` that go to zero, and the two that were not are
worth having anyway.

- **`Lighting::specular`** multiplies both specular terms. The question "what is
  the sheen doing to this palette" is one an author has when a theme looks
  washed out, and `postfx.rs` had the same knob.
- **`Lighting::relief`** scales the elevation field where normals are derived
  from it, so 0 faces every normal front and the whole frame shades as if it
  were painted. That is the toolkit's central claim made switchable, and it
  reads immediately: the four profiles collapse into four flat rectangles and
  the five material domes into five discs.

  Deliberately independent of `ao_strength`, which reads the elevation field
  directly rather than through a normal — so occlusion survives relief being
  switched off, and the two can be told apart.

All six off is **dark, not flat**: with no key and no ambient there is nothing
to return and only emitters are left. The row goes dark with everything else,
and stays clickable, because hit-testing reads the semantics plane and does not
care how lit a control is.

One thing the row itself taught: six lit accent buttons in a row is a great deal
of glare once bloom exists, and the eye reads them as the subject rather than as
chrome. The toggles use about a tenth of an indicator's drive. An indicator says
"this is happening"; a switch says "this is on", and that wants far less light.

## `Profile::Groove` is not an inverted bevel

Reported from the showcase: the groove looked odd — inset by its occlusion but
partly outset by its shading. It is, and the cause is the profile rather than
the render.

    bevel  +3:  edge  0.0 -> interior  3.0   ramp rises inward
    groove -3:  edge -6.0 -> interior -3.0   ramp rises inward
    bevel  -3:  edge -0.0 -> interior -3.0   ramp falls inward

**A groove's ramp runs the same way a raised bevel's does.** `base * (2 - t)`
puts the rim at twice the depth of the floor and rises inward from it, so the
ramp turns away from the key and goes dark at the top edge — the signature of
something *raised* — while the depth reads as recessed through occlusion. Two
contradictory cues, which is exactly what was seen.

**What the eye reads as a recess is a lit top edge**, and that needs the ramp to
fall inward, which is a `Bevel` with a *negative* elevation. Rendered side by
side, `Bevel(-3)` is unmistakably inset and `Groove(-3)` is not.

So the doc was wrong: "inverted bevel" describes a shape it does not compute.
Corrected to say what it is — a bevel sunk so its rim is twice as deep as its
floor, an undercut recess — and to point at `Bevel` with a negative elevation
for anything that should simply look inset.

The showcase's PROFILE row now shows a bevel at both signs, because the sign is
what decides raised or sunk and that is the more useful thing to demonstrate.

**Not changed: the formula.** Every use of `Groove` is one logical pixel on a
meter or slider track, where what shows is the dark line of the undercut and the
ramp is far too small to read — so the shape is doing no harm where it is
actually used. Making it a true two-walled channel, or deleting it in favour of
a negative bevel, both change how the shipping compressor looks, and that is a
call to make deliberately rather than in passing.

## Materials: five more, and a bug the fifth uncovered

The showcase's material row looked flat, and measurement said why. Four of the
six standard materials were `metallic 0, specular 0.5` differing only in
roughness — and for a dielectric, roughness modulates a specular lobe worth 4%
of the key, so on a lit dome those four spanned 78 to 123 out of 255 and read as
one material at four polishes.

| material | rough | metal | spec | brightest | range |
| --- | --- | --- | --- | --- | --- |
| default | 0.6 | 0 | 0.5 | 86 | 61 |
| anodised_aluminium | 0.4 | 0 | 0.5 | 123 | 98 |
| matte_plastic | 0.75 | 0 | 0.5 | 78 | 54 |
| satin_paint | 0.55 | 0 | 0.5 | 90 | 66 |
| lens | 0.15 | 0 | 0.6 | **253** | 228 |
| bare_aluminium | 0.25 | **1** | 0.5 | **255** | 221 |

Only the two axes that actually move something — very low roughness, or
metallic — produced a distinct surface. So five were added at the ends of those
axes: `rubber` (0.92 rough, 0.35 specular, below the ordinary 4%, which is what
makes it read as dead rather than merely rough), `gloss_lacquer` and `glass`
(coatings, which `specular`'s own doc allows above 4%), and `cast_metal` and
`polished_metal`.

**Metal colour was the biggest thing going unused.** A metal's base colour *is*
its specular reflectance, so gold, copper and chromium look nothing alike — and
`lighting::metal_f0` has had all of them measured since M0 with only aluminium
exposed. `GOLD_METAL`, `COPPER_METAL` and `STEEL_METAL` now sit beside
`BARE_METAL`, and the material only says how polished a thing is.

### The material id is interpolated, and it showed

Adding those made a real defect visible: every rubber dome had a **dashed dark
ring** around its antialiased rim.

The G-buffer carries the material as an *index*, in a channel alpha-blended
like every other, so a partly covered edge pixel gets an id **between** the two
materials. There is no average of "rubber" and "glass". With the old table it
never mattered — the dielectrics were 0 to 4 and the sole metal was 5, so no
pair in use straddled anything. A rubber dome at id 6 on a plastic panel at id 2
crossed **id 5, bare_aluminium**, and a metal has no diffuse term, so the dark
rubber colour read as specular reflectance came out near black.

Isolated by rendering the same dome at ids 2, 3 and 6 over the same panel: only
the one four steps away, crossing the metal, had the ring.

Fixed for now by **ordering the table so an in-between id is a material
genuinely in between** — every dielectric before every metal, roughest to
smoothest within each group, pinned by `dielectrics_come_before_metals`. That is
the best an index can do and it removes the visible artifact.

**The real fix is to stop storing an index**, and that is the next section.

## The G-buffer carries a material's numbers, not its id

An index cannot be blended. Ordering the table bought a frame free of the
artifact but not a rule, because the next material anyone inserts can put a
metal back between two dielectrics. Roughness, metallic and specular each
interpolate to something true, so the buffer now carries those three and the
`MaterialId` stops at the instance builder.

The channels were already there, and the fit is exact:

| target | before | after |
| --- | --- | --- |
| gbuffer | elevation, emissive, **material id**, alpha | elevation, emissive, **roughness**, alpha |
| dim | dim, unused, unused, alpha | dim, **metallic**, **specular**, alpha |

`material_of` resolves the id in `build_instances`, `build_glyphs` and
`build_strokes`; the shader reads the three numbers where it used to index a
uniform. That retires the 256-entry material UBO, its bind-group entry, the
layout entry, and a `write_buffer` every frame. `MaterialTable::CAPACITY`
survives, because a `MaterialId` is still one byte -- but nothing downstream of
the instance builders reads that byte, so the doc that blamed the G-buffer for
the cap was corrected.

The glyph and stroke instances each grew a `material` attribute to carry
metallic and specular. Glyphs had two spare floats in `range.zw` but a varying
is clearer than a reused slot, so both got their own `vec4`.

**What it looks like.** Every metal dome in the showcase's second row had a
bright-and-dark dashed ring around its rim; all five are clean. The whole frame
moves a little (max channel delta 10 out of 255) for two reasons worth
separating: thin strokes and glyph edges are mostly *edge* fragments, so their
shading was the most wrong and gained the most; and a fragment no primitive
covers now has `specular 0` rather than default-material `0.5`, so the bare
backdrop stopped returning a faint sheen it had no surface to return.

**What pins it.** `an_instance_carries_a_materials_numbers_and_not_its_id`
builds the same material at two different ids -- once at 1, once at 41 -- and
asserts the instances are byte-identical. If an id leaks back into the buffer
the two differ by exactly that id. Four mutations were each killed: the id
restored to the roughness slot, metallic zeroed, specular pinned at 0.5, and
metallic and specular swapped.

## Anisotropy: brushed and turned metal

A grain is the one material axis an audio panel actually wants that roughness
cannot fake. `Material` gained `anisotropy`, a 0-to-1 strength, and `Grain`,
which is either `Linear(radians)` or `Radial`.

`anisotropy` **spends** the highlight's width rather than adding any. Burley's
mapping splits the GGX alpha into `ax = a / aspect` and `ay = a * aspect` with
`aspect = sqrt(1 - 0.9 * anisotropy)`, so `ax * ay` is invariant: a brushed
surface stretches its highlight into a streak without becoming brighter.
`a_grain_spends_the_lobes_width_rather_than_adding_to_it` pins the invariant,
and it earned its keep immediately -- the first version clamped `ax` at 1.0,
which moved the lobe's area by 11% at roughness 0.7 and the test caught it.

The anisotropic distribution replaced the isotropic one outright rather than
sitting behind a branch, because at `ax == ay` the two are the same function.
Proving that took care: written the textbook way as
`1 / (PI * ax * ay * d * d)` the guard clamps a different quantity than the
isotropic form's, and at roughness 0.04 that alone moved the peak by a factor
of 48000. Scaling through by `ax * ay` makes them agree term for term, guard
included. `the_anisotropic_lobe_reduces_to_the_isotropic_one` pins it, and the
showcase re-rendered afterwards differs by at most 1/255 on a handful of
pixels -- float reassociation, nothing structural.

The visibility term stays isotropic. That is a deliberate approximation, not an
oversight: the distribution is what gives a brushed surface its streak, and
Smith's anisotropic form would need the whole term rewritten away from the
Schlick-k approximation this shares with the CPU preview.

### A grain is an orientation, not a heading

Which is why the buffer carries it at **double angle**. At plain angle a
horizontal grain is 0 and its own equal is PI, so an antialiased edge between
two identically brushed panels would average them to PI/2 -- perpendicular to
both. Doubling makes the two coincide, and it gives the right answer where they
genuinely differ: two grains at right angles average to zero length, which is
no grain, which is what crossed brushing looks like. This is the same lesson as
the material id, one level down -- what goes in a blended channel has to be a
quantity whose average means something.

The strength rides in the vector's length, so one 2-channel write carries both.
The mode does not reach the buffer at all: the *instance* says radial or linear
in the sign of its strength, and the forward pass resolves it, so what blends
is only ever a resolved direction.

**Radial is resolved per fragment about the primitive's own rect.** Not the
instance's quad -- a stroked path is split into bands, and turning about each
band's quad would restart the pattern at every band boundary. Doubling a
vector's angle needs no trig (`cos 2a` is `(x^2-y^2)/r^2` and `sin 2a` is
`2xy/r^2`), and the quarter turn that makes the grain run *around* the centre
rather than out from it is a negation once doubled.

### What pins it

- `the_cpu_preview_predicts_the_gpu_for_a_grained_surface_too` renders a flat
  rect at three grain angles and matches each against `shade_flat` within a
  level, then asserts the three do not render alike -- otherwise both sides
  ignoring the grain would pass.
- `a_turned_grain_is_the_same_surface_either_side_of_its_centre` is the double
  angle end to end: opposite points of a turned cap are the *same* grain, so
  they must render identically, and a quarter turn away must not. It also
  checks the turned grain matches the *perpendicular* brushing rather than the
  parallel one, which is the only thing that would notice the quarter turn
  going missing -- without it a knob cap's ring becomes a starburst.
- Seven mutations killed: the angle not doubled, the linear grain dropped, the
  radial grain dropped, the radial half turn dropped, the two axes swapped,
  `anisotropy_axes` ignoring its argument, and `sign()` in place of the select
  that recovers the tangent -- `sign(0)` is 0, which for a grain straight up
  the screen would give a zero-length tangent.

Writing that first test cost a wrong assumption first: a pixel's centre sits at
a half integer, so the pixel opposite `x` in a full-bleed rect is `W - 1 - x`
and not `W - x`. Mirroring about `W / 2` leaves the pair one pixel apart, which
on that surface is a couple of degrees of grain and seventeen levels of grey.

### The CPU preview cannot answer for a radial grain, so it averages

`flat_specular` describes a flat surface with no extent, and a radial grain has
a different direction at every point of one. Measured across the grain angle at
roughness 0.25 the response spans 0.246 to 0.974 -- so previewing along any one
axis is wrong by up to 47%, and the first version of this did exactly that with
a doc comment claiming it was within a few percent. The test disagreed.

It reports the mean over 32 angles instead, which is the area average of a
turned cap rather than a fudge: on a full annulus every angle occurs equally
often. That mean tracks the isotropic response to within about 1% for light
brushing and drifts to 17% at the strongest, because conserving the lobe's
*area* does not conserve a nonlinear response to it.

### It cost a fourth render target, and that turned out to be the story

There was nowhere to put two more channels. The three targets were exactly full
after the material refactor, and the alphas are not spare -- each is its own
target's blend factor.

The fourth target is priced, and the number is not small:

| viewport | three targets | four | delta |
| --- | --- | --- | --- |
| 1800x1120 | 9.87 ms | 13.05 ms | +3.2 ms (+32%) |
| 900x560 | 1.76 ms | 2.69 ms | +0.9 ms (+53%) |
| 450x280 | 1.00 ms | 1.01 ms | none |

**It tracks area, not primitives.** Going from one dome to a thousand is worth
about 0.4 ms; doubling each side of the viewport is worth five times the whole
frame. That is not the shading -- it is the per-frame render target allocation
this file has flagged as unmeasured since M1c, now measured at roughly **1.7 ms
per megapixel per frame per target**, far more traffic than writing and reading
one can explain. There are five full-res `Rgba16Float` attachments plus the
bloom chain, all created from scratch on every `render`.

So the honest reading is that anisotropy did not cost 32% of a frame; it made
visible a fixed 1.7 ms/MP that all five targets have always been paying.
Caching them across frames, keyed by size, is the fix and would pay for this
several times over. `examples/target_cost.rs` is the harness.

## The lens factor was a threshold on a blended channel

Third instance of the same defect, found by putting a glow on the showcase's
waveform and getting something worse than no glow.

An indicator is a dark tinted window: the colour authored for it is the light
it *emits*, and the lens gives back only `LENS_REFLECTANCE` of what falls on
it, which is what keeps an idle LED from reading as a cyan sticker. The
deferred pass decided that with

```wgsl
let reflect = select(1.0, LENS_REFLECTANCE, g.g > 0.0);
```

and `g.g` is the emission channel *after blending*, so the test is true of any
pixel an emitter so much as clips. A fragment one fifth covered had the whole
of its diffuse crushed to 15%, four fifths of which belonged to the panel
behind it. **Every emitter wore a dark rim**, measured on the waveform at 34
against a background of 66 -- half the panel's brightness, immediately outside
a line that was supposed to be glowing.

The fix is the one this file has now written three times: decide it in the
forward pass where `emissive` is still the instance's own, and write the
resulting *fraction* for the blender to average. A fifth-covered edge then gets
`0.2 * 0.15 + 0.8 * 1.0`, which is what coverage weighting means. It went in
the fourth target's spare channel, which anisotropy had left free -- `dim` grew
the same way.

**The clear value matters and no existing test could see it.** That channel
clears to 1, since a surface nothing drew returns all of what falls on it;
clearing it to 0 puts the same rim on the *outside* of every shape meeting the
uncovered background. Every test scene has a full-bleed backdrop, so the clear
never survives to be blended with, and it was the one mutation of three to
survive. `a_shape_over_nothing_keeps_its_colour_as_coverage_falls` covers it by
drawing over an empty root and dividing the premultiplied colour back out by
alpha -- which has to be constant, and halves at each step when the clear is
wrong. That test needed one correction of its own: the target is
`Rgba8UnormSrgb` and the hardware encodes on write whichever transform ran, so
the bytes had to be decoded before the division meant anything.

## Yes, paths can be emissive -- and what a thin one does to bloom

They always could: a stroke writes emission to the channel a rect does, and
bloom reads the lit result, which has no idea what drew it.
`every_primitive_writes_the_gbuffer_straight_not_premultiplied` has covered
strokes and fills at the G-buffer since the premultiplication fix, and
`a_stroked_path_blooms_like_any_other_emitter` now covers the rest of the
chain.

What is *not* primitive-independent is how much glow a given emission buys.
Bloom is a mip chain -- halve the frame five or six times, then walk back up --
and **a 1.5px stroke is gone after two halvings**, so almost none of its light
reaches the tight levels and what glow there is comes from the broad ones.
Measured on the showcase's waveform, at the emission the column series next
door uses:

| emission | panel at 12px | at 48px |
| --- | --- | --- |
| 1.2 (what the columns use) | 66, unchanged | 66, unchanged |
| 2.5 | 96 | 91 |
| 4.0 | 127 | 121 |
| 6.0 | 158 | 151 |

The stroke needs 2.5 where the column series beside it needs 1.8 for a matching
halo, and turns into a wash past about 4. The extra costs no brightness on an
SDR panel -- emission above 1.3 is refused as intensity and spent on area,
which is exactly what bloom is for -- so it is the same line with a wider halo,
not a brighter one.

### And yes, a column series emits too

Asked because the primitive was missing from the list above, and it was: there
was no test for it. A series stops being its own thing the moment it reaches
the GPU -- `Cmd::Columns` expands into one rect instance per column, each
carrying the series' `Physical` -- so emission, material, grain, elevation and
dimming all come along by construction.

But *by construction* is what the material index and the lens factor both
looked like, so `a_column_series_emits_and_blooms_like_a_rect` now covers it,
and dropping the series' `Physical` in that expansion kills it.

The showcase's series was already emissive at 1.2, which is why the answer was
yes; it was also why the answer was hard to see, since at 1.2 the halo is
confined to the blue channel of a blue emitter. It runs at 1.8 now, which
matches the stroke's halo next door.

**The two halos are the same size and a different shape**, which is the mip
chain seen from the other side. Measured 8px and 48px above each waveform, the
series falls off 108 to 65 while the stroke barely falls at all, 91 to 75. A
comb of bulk still has light in the tight mip levels and gets a halo that hugs
it; a hairline has only the broad ones, so what it gets is closer to a wash
that happens to be centred on the line.

## The column series was antialiased, and that was the problem

Asked whether the series could be antialiased. It already was -- `rect_fs`
computes `coverage = clamp(0.5 - d, 0, 1)` from the same SDF every rect uses,
and a column's top edge lands at a genuine fractional coverage, measured at 112
and 224 of 255 on tops half a pixel apart.

**Antialiasing each column independently is what broke it.** Two columns share
a vertical edge; each covers part of the pixel that edge falls in; and
compositing two half-covered edges gives three quarters, not one. So the
*inside* of a solid series was full of holes:

| column width | interior alpha |
| --- | --- |
| exactly 1.0px | 255 throughout |
| a hair under a pixel | a slow fade, 253 250 248 246 ... down to **191** |
| 1.6px | a comb: 255 194 255 214 214 255 194 ... |
| 2.5px | a hole every third pixel, **191** |

The fade is the clearest tell. Nothing about a solid block varies across it;
what varies is the *phase* of the column boundaries against the pixel grid, and
the coverage lost at each seam tracks that phase.

The fix is not more antialiasing but less of it in the one place it was wrong:
**the shared boundaries snap to whole pixels**, so adjacent columns meet on a
pixel edge and each covers whole pixels with nothing to blend. The count is
`floor` of the width rather than `ceil`, so a column is never asked to be
narrower than the pixel it has to fill -- with `ceil` a boundary can round onto
its neighbour, and clamping the width to a pixel then makes columns overlap and
hide one another.

**The two outer edges stay exactly where the box is.** Nothing abuts them, so
there the antialiasing is the whole point, and the series still tiles its box.
That distinction is worth a test each: `a_box_at_a_fractional_offset_still_
starts_exactly_where_it_is` and `columns_tile_the_box_at_any_width_without_gap_
or_overlap`, both of which take fractional widths and origins, because every
test here previously used round numbers and at round numbers the snapping is a
no-op.

Which is also why nobody had noticed: **the showcase at its default size
re-renders byte-identical**, its series landing on `cw` of exactly 1.0. Resize
the window to 1373x854 and the seams appear as dark streaks through the body of
the waveform. On the row where every column is covered by construction, the
darkest pixel goes from 242 to 249; where columns differ in height the streaks
are much plainer than that number suggests.

Two things this costs, both small: a column's width now varies by a pixel when
`cw` is fractional, which a waveform hides completely and a coarse bar meter
might not; and a fractional box draws one fewer column.

## A surface reflects and emits, and those are two numbers

The model said one. `Surface.emissive` was an `f32` multiplying the node's own
colour, so `radiance = albedo * irradiance + albedo * emission` and a surface
was paint or light with nothing in between. Everything below came out of that
one slot with two claimants, found by trying to put a pointer on a knob.

**The albedo floor was a fact about materials wearing a rule about pixels.**
It sat at 0.02 -- coal -- and real materials do bottom out there, so the
argument for it was sound. But the SDR transform is the identity below its
knee, so authored albedo *is* the displayed pixel, and the floor had quietly
become a statement about the darkest pixel a UI may contain. Nobody chose that,
and it put piano black out of reach: the darkest background expressible was
`#272727`. The ceiling stays, because it carries a distinction -- above 0.9 a
colour has stopped being paint -- and a floor carries nothing. The tell was
that its diagnostic could only advise "use Emission", which is incoherent for
something too dark.

**Emission is a colour now**, premultiplied chroma by strength, and it adds
rather than replaces. `albedo:#0a0a0a emission:#4fc3f7` is a dark window with a
cyan lamp behind it, which is what an indicator physically is and what could
not be written before. `LENS_REFLECTANCE` is gone from the renderer with it: it
existed to synthesise a plausible dark albedo for an emitter that had none, and
emitters have one now. The same 0.15 survives as `theme::lens`, where a theme
can say "the window is a fifteenth of the lit hue" without the shading
believing it.

**A path's `emission:` reads its hue.** It used to take a colour and use only
the strength, applied to whatever the stroke happened to be, because `fill:`
and `stroke:` had already claimed the colour. `stroke:(2px, #808080)
emission:#4fc3f7` is a grey line with a cyan glow.

### The G-buffer had no room, and could not be packed

Twelve payload channels across four attachments is the ceiling. Eight bytes
each is exactly the 32 `downlevel_defaults` allows -- and `Limits::default()`
allows the same 32, so asking for a higher tier buys attachments and not bytes.
Every attachment spends its alpha on coverage, because the whole buffer is
alpha-blended to get analytic antialiasing out of the SDF rather than from
MSAA. That rules out bit-packing outright: the blender operates on the stored
number, so two values packed into one channel are mixed into each other at
every antialiased edge, and integer formats cannot blend at all. Narrow formats
are no help either, since a blended target needs an alpha channel and
`Rgba8Unorm` costs the same eight bytes as `Rgba16Float`.

So emission growing from one channel to three cost one more than the buffer
had. Grain moved to a second pass over the same instances: two channels where
`dim` is one, so shifting it leaves a spare, and anisotropy is what a whole
frame most often has none of.

Folding `dim` away instead was the first attempt and wrong twice -- it is the
approximation `Surface::dim` explicitly warns about, and it destroys data to
save work. What made it tempting was the belief that a second pass meant
copying four coverage algorithms, including the Slug winding and the stroke
banding, because a fragment shader's outputs are fixed by its return type. It
does not: the coverage is factored into `rect_alpha` and friends and shared, so
what is duplicated is four five-line wrappers. The two passes must agree on
alpha to the bit, since the deferred pass unmixes the grain by the albedo
target's coverage.

### The frame was mostly allocation

Measured on an AMD card at 1800x1120, a frame containing one rectangle cost
18.43 ms and one containing a thousand cost 19.93. Every full-resolution
attachment was created from scratch on each `render`.

    primitives      1     200    1000
    per frame    18.43   18.97   19.93   ms   before
                  7.63    8.07    9.14   ms   after

`Targets` keeps them between frames, keyed by size, which is the only thing
that decides their shape. What is left does track what is drawn: 1.5 ms from
one primitive to a thousand, against 7.6 ms of fixed cost for the passes
themselves, which is the next thing to look at.

Pooling turned a latent bug live: the grain pass was skipped whole when a frame
had no anisotropic material, which was safe only while its attachment was
freshly allocated. It always runs now and only its draws are conditional.
Writing that test found a second one -- the skip asked whether the material
*table* held anything anisotropic, and the standard table always has
`brushed_metal`, so the condition was a constant and the skip never happened.

### Also built

**An OOTF, at unity.** The scene-to-display exponent was an assumption and is
now a parameter, defaulting to 1.0 -- which is what sRGB assumes and what the
rest of the desktop does, so a UI departing from it should be choosing to.
`--gamma` on the viewer, deliberately not in the language: it describes the
room the screen is in, and a document carrying its author's room to every other
desk would be describing the wrong thing. Unity is a branch rather than a
`pow`, because `pow(x, 1.0)` compiles to `exp2(1.0 * log2(x))` on some drivers
and is not the identity there.

**Warnings.** A document under edit is worth more than a strict refusal, so an
impossible colour is clamped and reported rather than killing the frame, and a
misspelled material shades as though none were asked for. Each distinct warning
is reported once however many frames it survives.

**The frame uniform is declared once.** `Globals` was written out twice, and
the padding is the part that bites: WGSL aligns a `vec3` to sixteen bytes and
rounds a uniform struct up on its own, and Rust does neither. A macro emits
both now, with a const assertion on the size and a test that every
`globals.` in the shader names a field that exists.

## A node draws two surfaces, and they were sharing one set of terms

`Surface` carried `material` and `emission` alongside `elevation`, `profile`
and `dim`, so they were per node. Most nodes draw one surface and nothing
noticed. Two do not: a rect with a `border:` draws a face and a band, and a
path with a `fill:` and a `stroke:` draws an interior and an outline. Those
pairs shared one material and one emission, which put three things out of
reach -- a lit ring around an unlit panel, a matte pointer over a dial that
glows, a brushed rim on a plastic face.

Nothing downstream required it. The deferred pass has albedo, G-buffer,
material and emission targets and every fragment already carries its own; the
per-node-ness was where the fields happened to be put while emission was still
a scalar on the node's one colour.

**The line is how `flatten` treats a field.** `elevation` accumulates down the
tree and `dim` multiplies down it, so both describe a node and everything under
it. `profile` shapes the whole box -- a border band rides the same dome as the
face it rims, and a path ignores relief entirely. `albedo`, `material` and
`emission` are read once, at the surface carrying them, and passed straight
through. So the last three became a `Finish`, one per drawn surface, and
`Surface` kept the first three.

**Material came along because the invariant is over the pair.**
`is_plausible_pairing` exists because a metal's base colour *is* its specular
reflectance, so a dark base with `metallic` above a half is not a surface that
exists -- and only the two together say so. They lived in different structs, so
the check could only run where something happened to hold both. `theme`'s own
table was already written as triples of name, colour and material.

`Indicator` dissolved into this. It was a struct holding a window colour and a
surface, because the pair had to be returned together and nothing could carry
both; `theme::indicator(e) -> Finish` is the same decision as one value, and
the hazard its doc warned about -- forgetting the window and getting a bright
disc -- stops being expressible. `From<Emission> for Finish` is deliberately
absent for the same reason: a silent conversion would have to guess how dark
the window is.

### A bordered rect is one instance, so it carries two of everything

The band is resolved per fragment from the same signed distance that
antialiases the outline. Splitting it into a second instance would mean drawing
the shape twice and blending the seam, so the band's albedo, material, emission
and grain ride along on the rect instance and the fragment shader swaps all of
them together. Paths and glyphs cost nothing: a fill, each stroke band and each
glyph were already separate instances reading their own terms.

That hit `max_inter_stage_shader_variables`, which is 15 and was already at 13.
The band's grain is what packs: a grain is a strength, an angle, and the centre
a radial one turns about, and the centre is the *rect's* -- both surfaces share
it. So strength and angle travel in the spare lane of `border_material` and
`border_emission`, and the shader rebuilds the vector with the face's centre.

### Two things the language was quietly getting wrong

**A stroke's colour was never range-checked.** `fill:` ran its hex through
`Albedo::coerced_hex` and `stroke:` did not, so the one paint colour in the
language that could reach the display list above the 0.9 ceiling was the one
the primer's own path example used: `stroke:(1.5px, #ffffff)`.

**A border and a stroke had nowhere to say what they are.** They take a whole
finish now, where a colour is asked for: a record naming any of `albedo`,
`emission` and `material`, which are the three words an element already uses
for the same three things.

```
stack albedo:#202020 border:(1px, {albedo:#4a4a4a emission:theme.accent_input})
path fill:#202020 stroke:(6px, {albedo:#aaaaaa emission:#4fc3f7 material:brushed_metal})
```

A record rather than more positional elements, because the third thing wanted a
fourth behind it and `(1px, #4a4a4a, #4fc3f7, brushed_metal)` cannot be read.
A field it leaves out is the element's -- field by field, so a band naming only
its light is still made of whatever the element is made of -- and a bare colour
stays paint and nothing else, which is what almost every border in every
document is.

An emitter written in a *colour* position still contributes its chroma and
nothing else, because a colour position is reflectance everywhere in the
language and `stroke:(1.5px, theme.accent_output)` already means a line the
colour of the accent. `emission:` and `material:` on the element cover every
surface it draws, which is what the node-level fields used to mean and what a
lamp lit all over wants.

### `Surface` is a `Relief`, and the module list says what each thing is

Once paint, material and light had left, `Surface` held elevation, profile and
dim -- a name describing what was no longer in it. It is `Relief` now, and the
crate has one module per concept rather than one named after the struct that
used to hold them all: `finish` for what a surface is, `relief` for where its
box sits and how it is shaped, `material` for the table both index into.

`dim` rides along in `Relief` because it inherits the way elevation does -- it
is the other quantity a node hands its children -- rather than because it is
relief.

### It changed nothing on screen

Which is the point of a refactor that adds a capability. The Rust demo scene,
the Rust showcase, the mixer and `showcase.fui` all render pixel-for-pixel
identical to the commit before, checked with `--png` and `compare -metric AE`.
The compressor's snapshots moved only in field order: `mat=` and `emit=` now
print next to the colour they belong to instead of at the end of the line,
which is the whole change stated in one diff.

## A colour cannot paint, so the language stopped letting it

Three colour properties, three different answers to the same question. An
`emission` value in `albedo:` was an error; in `fill:` and in a stroke's colour
it silently contributed its hue and dropped its drive; a bare hex was
range-checked in two of the three and unchecked in the third. Each was
defensible on its own and together they were not a model.

The cause was two type systems that did not line up. *Slots* -- `albedo:`,
`emission:`, `material:` -- mapped onto the three terms of a surface. *Values*
carried a kind too, because a palette entry was declared `albedo #343434` or
`emission #4fc3f7`. A value in the wrong slot is a type error, and the language
had three different opinions about what to do with one.

**There is one kind of colour now, and it cannot paint.** `#3f3f3f` is a
quantity of light and nothing else. What draws takes a `finish`:

    {albedo:#3f3f3f}                            paint, and nothing else
    {albedo:#c8c8c8 material:polished_metal}    a colour and what it is made of
    {albedo:#0a0a0a emission:#4fc3f7 * 6}       a dark window with a lamp behind it
    indicator(#4fc3f7)                          the window, the lens and the lamp

The field is what says how a colour is read, which is what the *slot* used to
say and what the value's kind used to argue with. `albedo` is reflectance and
is held to the 0.9 ceiling; `emission` is the light itself and has none. Four
slots take a finish and nothing else takes a colour: `finish:` on anything that
paints, `fill:` and `stroke:` on a path, `border:` on a rect.

**A palette is a table of surfaces.** An entry is a finish, so the panel colour
and the plastic it is made of are one decision, and `theme.accent_input` is a
window with a lamp behind it rather than a bright hue that had to be dimmed by
hand at every use. The kind declaration went with it -- there is nothing left
to declare when the value carries both terms. `theme.knob_surface.albedo` reads
one term back off a finish, which is how the swatch sheet wears one colour in
six materials, and is the only way to get a colour out of one.

**Two hidden constants went.** A hex in an emission position no longer means
"times six": `{emission:#4fc3f7 * 6}` says the six, and `indicator(#4fc3f7)`
says it for the case that always wanted it. And a surface that emits no longer
acquires the lens material behind the author's back; `indicator` carries the
lens, because that is what it is for.

The widgets took the same change: `Knob.accent` and the meters' are `Finish`
rather than `Emission`, and driving one from a signal is `accent.dimmed(k)` --
scaling a finish scales its light and leaves its window, which is exactly what
`Emission::scaled` plus a re-derived lens was doing by hand.

### What moved on screen

Less than the size of the diff suggests, and every difference is a hidden rule
becoming visible:

- **Theme colours carry their materials now**, so a panel written
  `finish:theme.bg_panel` is matte plastic where it used to be the default
  material. Those pairings are the ones `fairlightui-widgets` already asserted
  in its own table; the language just could not say them. Mean difference
  across the compressor is half a pixel value, peak eight.
- **A `scene`'s `material:` was silently dropped** -- the root node read its
  albedo and its relief and nothing else. `knob-30.fui` asked for felt and got
  the default; it gets felt now.
- **The showcase's paths cell** drew its triangle and cubic in the accent's raw
  chroma, which is 0.93 linear and not paint. It draws them in the accent's
  window colour instead, which is what the Rust showcase always did.

## The front end is bcts, and adjacency separates nothing

The language had two rules that only a parser could hold. **A bare identifier
was a flag or the start of a sibling**, and the only thing telling them apart
was a closed list of six words -- `clip`, `square`, `wrap`, `top_down`,
`normalize`, `inset` -- so adding a flag meant editing the parser. And **a
list's elements were separated by adjacency as well as by commas**, so
`[0.02 -0.05]` was one element holding a subtraction: a hundred and twenty-eight
waveform samples came out as sixty-odd and the picture was noise with nothing to
point at.

Both are the same rule, and it is gone. **A member starts with a name**, and
what follows it says which of five kinds it is:

    name = value     a property
    name { … }       a child element
    name             a flag
    let name = expr  a binding
    for … / if …     a repeat, a branch

Members are separated by a newline, a `;` or a `,` -- the same three at every
level, inside every kind of brace -- and nothing is separated by adjacency.
There are no positional members left: a `text`'s string is `content = "…"` and a
scene's size is `size = (840px, 340px)`, so the two places the old grammar had
an argument before the properties are properties now.

`gap = 8px radius = 4px` is therefore an error that says so, where `gap:8
radius:4` once parsed and `[0.02 -0.05]` once silently lost half a waveform. The
error a document author makes most often is the one the format is least able to
catch, so the rule that catches it is worth the braces it costs.

### bcts does the lexing and the braces, and nothing above that

`bcts` 0.6 is a token and brace toolkit rather than a document format: `Source`
to `Chunk` to `ChunkLex` to `Bracer`, then `split_lines`, `split_commas` and
`parser_util::eat_number` over the brace tree. The expression grammar above it
is unchanged from the hand-written parser it replaces -- which was the point of
choosing a toolkit rather than KDL or RON, since expressions are the core of
this language and a general-purpose format makes them second-class strings.

What it buys, beyond four hundred lines of lexer deleted:

- **Braces are matched once**, by a matcher that recovers. An unclosed `{` still
  yields its subtree and a stray `}` is dropped, both with a span. Nothing above
  reads that partial tree yet -- drawing a half-typed document, which the
  syntax proposal called the reason to move to bcts at all, is still not
  built -- but the tree a half-typed document produces is there.
- **Adjacency is read off spans.** `#3f3f3f` is a `#` glued to a word and
  `bevel(2px)` is a name glued to a parenthesis, so whitespace never has to
  reach the parser to say that two tokens touch.
- **A number carries its suffix**, which is what made units cheap.

### A number that has a unit writes it

`w = 200px`, never `w = 200`. A bare number used to mean logical pixels wherever
a length was wanted, which is a rule a reader carries rather than something the
line tells them, and it made `grow = 1` and `gap = 1` look alike. A length
position refuses a bare number and a bare-number position refuses a unit, each
naming the property and the fix.

The five units are `px`, `pct`, `db`, `deg` and `rad`, and a unit is a value
rather than a tag, so it survives arithmetic: `100px * 1.28` is `128px` and
`-240deg + model.pos * 300deg` is an angle. That is what let `sin` and `cos`
start taking an angle and refusing a bare number, which is a real bug class
closed -- `knob-30.fui` computes its pointer as `cos(-240deg + model.pos *
300deg)` and the first conversion of the file read those degrees as radians and
drew the pointer 100 degrees out. The type caught it; nothing else would have.

`&&`, `||` and `!` became `and`, `or` and `not`, and `<` and `>` became `.<` and
`.>` because a bare `<` opens a bracket to the brace matcher and would swallow
the rest of the file.

### The check that a syntax change is a syntax change

All four checked-in documents were converted in bulk by a throwaway printer over
the old AST, then fixed by hand where a unit had to be chosen. `showcase.fui`
renders pixel-for-pixel identical on all five of its pages and the other three
on their one. The showcase went from 943 lines to 1423, which is the cost of the
braces and is the thing modularity is for.

Two diagnostics improved while the examples for the docs were being generated
from the real code rather than written by hand, which is the argument for doing
it that way: `did you mean \`radius\`?` under `no property \`radius\`` was a
suggestion of distance zero, and the unit error now names the author's own
number -- `write the unit: \`radius = 15px\`` -- because retyping it with the
unit on the end is the whole of the fix.

## The property table was written down, and then it could be checked

Four places knew what a property was called and none of them said what it was.
`build.rs` held the names, twice -- a `COMMON` list and eleven `OWN` lists --
for `unused` to measure a document against. The *type* was whichever getter the
call site reached for, and the default was the `unwrap_or` beside it. `doc.rs`
kept two more tables of its own for the rig and the materials, with their own
`num`/`degrees`/`pixels` closures, and they had already drifted in their
wording.

`schema.rs` is the one table: for every property, what it is called, what it
accepts, and what it falls back to. Ninety-odd declarations, mostly
transcription -- and the transcribing is where it started paying, because
nothing had ever checked those answers against each other.

### Counting the thing first

`unused` asked "did any getter touch this name", which is the wrong question
twice over. A test comparing the schema against what each element would accept
found **255 (element, property) pairs that were advertised and silently
ignored**, in two families:

- A **widget** builds its own subtree and lays itself out, so it read four of
  the thirty-six common names and advertised all of them. `knob { w = 40px }`
  was refused by an error whose own `available:` list contained `w`. That is
  the primer's "the message is confusing", and it was confusing because it was
  wrong.
- A property **behind a condition** -- `corners` was only called when the
  element painted -- so `stack { radius = 4px }` with no `finish` came back as
  a property a `stack` does not have.

The first wanted a schema that says what each element reads; the second wanted
the read to happen whether or not the value is used, which is also the better
rule, since adding a `finish` later should not change whether `radius` was
legal. Both are zero now, and the count is pinned so it cannot grow back.

### A default has to be verified, not transcribed

Before trusting any of it: a test that every constant default draws the same
picture written out as left out. It wanted the generated document to have
children -- a container with an empty body draws the same whatever its `gap`
is, so the first version was comparing two blank pictures and passing. With
children it catches a wrong `gap` and a wrong knob size, and it caught two
transcription errors: `wheel` had no declared default where the code used
zero, and `stereo_meter` had no declared `label` default where its three
siblings did.

It also turned up that **`scene` had no vocabulary at all**. `unused` was never
called on it, so `albeedo = theme.bg` loaded clean and the backdrop was quietly
not what was asked for -- which the primer had listed as a thing that bites and
nobody had connected to the missing table.

### A want that only labels a table is checked nowhere

The half worth insisting on. Having written `Want::Length` beside `gap`, the
temptation is to leave `opt_len` hardcoding pixels and add an assertion that
the two agree. That gets a guarantee and no definition: `Want::Length` would
still *mean* nothing, and the rule that a length is pixels would still live in
whichever getter a call site reached for.

`Props::read` is a match on `Want` instead, so the want picks the reader. That
is what made the check pass possible at all -- `satisfies(Want, Ty)` is the
same function over a type instead of a value -- and it is why the six
enumerated settings stopped carrying their own name tables: `Want::OneOf` owns
which names are legal, and `align` and `role` turn the matched name into what
it means and do nothing else.

### What a pass sees that a reader cannot

`check.rs` walks the tree once at load and types the expressions. Bidirectional,
because four of this language's constructs have no type until a property
receives them -- a bare name, a tagged call, a record in a paint position, an
empty list -- and because pushing a want into both arms of an `if` refuses the
wrong one at the arm.

The three things it sees that nothing did:

- **a branch that is false at load.** `showcase.fui` has four pages behind one
  `if`, and page four's mistakes waited for the tab to be clicked.
- **both sides of an operator.** The unit rule was "take whichever one is
  there", so `w = 10px + 5deg` laid out at fifteen pixels and threw the `deg`
  away. Confirmed by rendering it against `w = 15px`: no differing pixels.
- **a name, before a frame reaches it.** A slot, a theme entry, a setting, a
  call form or a record field that does not exist.

It found one in the tree on its first run: `sin(t * 1.1rad + 0.4)`, five times
in `showcase.fui`, adding a bare number to an angle for a meter's phase offset.
It drew correctly because the runtime took whichever unit was there and that
one was radians. The document was right by accident and did not say so, and
pixel equality -- the check every conversion in this project has been held to
-- cannot see that. A type can.

**`Ty::Unknown` is the load-bearing case** and every rule goes quiet on it. The
bar was the four checked-in documents saying nothing, because the first false
positive on a working document is the end of anyone reading the output.

### Drawing what was understood

A property that will not read is dropped to the schema's default and reported;
the element draws. A damaged row of three elements is pixel-identical to the
same row with the three mistakes deleted, which is what "at the default" has to
mean to be worth anything. Only a file that will not parse, or an element that
cannot be built at all, still costs the frame -- that last row of the plan's
recovery table is not built, because keeping an element's siblings needs the
builder to unwind a node it has already pushed.

> Since built, and without unwinding anything: every item recovers on its own,
> so a container cannot fail after attaching its node, and an element that
> cannot be built is drawn as a placeholder in its own box
> (`build::placeholder`), a dark red recess. Only a file that will not parse
> costs the frame now.

`--strict` -- `Document::parse_strict` and `open_strict`, which the tests call
and the viewer does not (its `--check`, since, reports every warning and exits
non-zero on any, which is the same verdict) -- is what keeps the suite's teeth: it refuses
everything the above repairs and reports all of it rather than the first, since
a pass that runs before anything is drawn has no reason to stop early.

One duplicate had to be fixed by a rule rather than a patch. The check pass and
the property readers both see a bad `profile` on a branch that runs, and both
were right in different words -- and the warning bag deduplicates by where a
complaint points and what it says, so it kept both. They say the same sentence
now. Two spellings of one complaint is one too many, and agreeing is what makes
them one.

### What it cost, and what came back

`build.rs` lost `COMMON`, eleven `OWN` lists, `accepted`, and most of its `?`:
everything funnelled through one reader, so recovering there made the whole
chain infallible and fifty question marks went with it. Against that,
`schema.rs` and `check.rs` are new. The places a property's name is written
went from four to one, and the places its type is written from about
twenty-three to one.

## A profile ramps between two heights, and only carried one

Reported from `uilib/knob-30.fui`: a knob built as a `+10px` bevelled body with
a `-10px` dome inside it, which should be a dished cap and rendered dead flat —
106 at every pixel across the disc.

**The profile was scaled from zero rather than from the surface under it.** The
shader had `elevation = base * shape(t)`, where `base` is the *accumulated*
elevation, so a raised parent was multiplied by the shape along with the child:

    now:   h(t) = (parent + own) * shape(t)
    want:  h(t) =  parent + own  * shape(t)

The two agree exactly when `parent` is zero, which every standalone example and
every test was, so nothing caught it. They disagree by `parent * (1 - shape(t))`
everywhere else, and three ways:

- **A shape whose delta cancelled its parent was flat.** `+10` then `-10` is a
  `base` of zero, and zero times a hemisphere is nothing. This is the reported
  bug.
- **A shape's edge fell to the backdrop**, however high the thing it was resting
  on. The compressor's knob is `elevation: 4.0` on a panel at `1.0`, so it was a
  *five* pixel dome whose rim cut a one pixel moat through the panel around it.
- **A shape with no relief of its own was not flush.** A `Bevel` with
  `elevation: 0.0` inside a raised parent ramped from the backdrop up to the
  parent's height, a trench around something meant to be level with its
  surroundings — 106 either side and 46 at the seam.

The last two are the same fault as the first and were never reported, which is
what a bug that only shows up as "the shading looks a bit off" does.

**The fix is the missing operand.** `Physical` carries `plane` now, the parent's
absolute elevation, and the shader ramps `plane + rise * shape(t)` with
`rise = base - plane`. `Flat` is unchanged, being a plateau at `base` and
already relative. Scene format 5, and `surface.z` in the rect instance carried a
second copy of `dim` that the rect shader never read, so the height goes there
rather than growing the vertex.

Worth saying that `Relief`'s own doc comment already described the fixed
behaviour — "a delta in logical pixels relative to the parent's plane" — so this
is the renderer catching up with what the type always claimed.

**A groove is now cut into the thing it is in.** `Groove` is defined as "a bevel
sunk so that its rim is twice as deep as its floor", and the depth it measured
was from the backdrop. Every track in the compressor is `elev=0.50 from=1.00` or
`elev=-1.50 from=-1.00` — a rise of `-0.5` on a surface that is not at zero — so
the rim came out exactly level with the panel around it rather than below it,
and what should have been an undercut was a bevel meeting its surround flush.
Measured from the plane it is cut into, the rim is now a pixel under it. This is
adjacent to the older complaint recorded above, but it is not the same one: the
shape of a groove at zero is unchanged, and the formula is still not a
two-walled channel.

**What moved.** 6.5% of the compressor's pixels, almost all of it small: 15507
by 1–4 levels, 2943 by 5–15, 119 by more. It is the moats closing and the domes
losing the parent's height from their amplitude — the knob is a 4px dome now
rather than 5px, which is what the widget asked for. Eyeballed against the
before: the knob's top highlight is a touch softer and the slider thumbs sit
flush instead of in a dimple. If a control now reads as too shallow the answer
is to raise its own elevation, which finally means what it says.

Pinned by `a_profile_is_shaped_from_the_plane_it_sits_on` in `display.rs`, and
by `a_dome_is_shaped_from_the_surface_it_sits_on` and
`a_shape_with_no_relief_of_its_own_is_flush_with_its_parent` in the render
tests. Both render tests were run against the old shader first and fail on it —
the dish on a plinth measures a shading slope of 0 where the same dish on the
backdrop measures 96.

## A dome's rim is a choice now, not a consequence

Reported from `uilib/knob-30.fui` again: a dome and a bevel side by side, shaded
so differently that the pair does not read as one object — a dark ring against a
light one — and giving them the same elevation making it go away.

Nothing was wrong. Both were shaded correctly for the height fields they
describe, and the explanation is the rig rather than the renderer.

**The key sits 55 degrees up, so a surface tilted more than 55 degrees away from
it gets no diffuse at all** — ambient only, a flat value with no gradient in it.
The threshold slope is `tan(55) = 1.43`, and the two shapes were on opposite
sides of it:

- A `bevel(1px)` at `1px` is a 45 degree chamfer. Ten degrees short, so it still
  catches 0.174 of head-on: a light ring.
- The dome's rim is *vertical*. `Dome` is a half-ellipsoid, and
  `sqrt(1 - (r/R)^2)` has an infinite tangent at `r = R` **whatever the height**,
  so every dome ends in a wall. Past the terminator, so a dark ring.

Which is also why matching the elevations "fixed" it: at `bevel(1px)` the
elevation *is* the tangent, and anything from 2px up is past the terminator too.
It matched them by making both black.

Worth writing down because it is not a bug and it is not obvious: the shape's
steepness is set entirely by its aspect, `rise/R`. The compressor's knob is
4px on a 50px radius, aspect 0.08, and never comes near the terminator — which
is why that one has always looked right and this one did not at 10px on 14.

**What was missing is a way to say what the rim should be.** `Profile::Dome`
takes an optional angle now, spelled `dome(25deg)`, and the angle is honoured
exactly: the curve becomes `1 - (r/R)^n` with `n = tan(angle) * R / rise`, which
is a cone at `n = 1`, a paraboloid at 2, and a flat top with a rolled edge above
that. `n` below 1 would put a spike at the centre rather than a summit, so the
shallowest reachable is the cone and an angle under `atan(rise/R)` is met with
it. Scene format 6.

**Plain `dome` is unchanged**, deliberately. A true spherical cap was built first
and measured before it was thrown away: it is the honest shape, its rim angle
falls out of the height the way a real cap's does, and it fixed the reported
problem without any new vocabulary. What it also did was take the compressor's
knob from 123 to 88 at `r/R = 0.95` on the key side — the ellipsoid's vertical
rim was catching the key head-on and drawing the bright edge line that makes a
shallow knob read as round. That highlight is an artifact of a wall that is not
there, and it is also the thing holding the flagship demo together, so the
shape stayed and the angle became a parameter instead.

Pinned by `a_domes_rim_angle_is_the_one_it_was_given` in the render tests, which
checks a shallow rim catches more light than the ellipsoid's wall and a steep
one less, and by `a_dome_may_be_given_the_angle_its_rim_meets_the_plane_at` for
the spelling, the units and the two refusals.

**One wart inherited, not introduced.** A bad argument *inside* a profile call
is reported twice — once by the check pass, pointing at the argument, and once
by the reader, pointing at the whole call. `bevel(2deg)` and `travel` already do
this; the deduplication in `Warnings::push` is on `(span, message)` and neither
matches. Fixing it means either the check pass widening its span to the call or
the readers carrying argument spans, and both are bigger than this change.

## The viewer has a control surface, and the rig is a thing you can turn

M1d's rig controls, which the post-MVP list below has been asking for since the
milestone was written. Designed in a proposal, built in the five stages it
staged, and the proposal deleted once the sidebar became a document (see "The
sidebar is a document").

The argument for doing it was already in the tree. `examples/showcase.rs`'s
SHADING row is six buttons that zero six fields of the rig, and its own doc
comment says why that belongs everywhere: "Every one of them is a field of the
rig rather than something this demo invented, so the row is a control surface
for the renderer and not a set of hooks put in for a screenshot." It was locked
inside one example, and it reached six fields of the thirteen, on or off, at the
studio value. Open `compressor.fui` in the viewer and there was no way to ask
what relief was contributing to it.

**A sidebar, drawn in fairlightui, as a scene of its own.** Four tabs — the six
shading switches, the key, the fill and tone, the occlusion and bloom — reaching
every numeric field of `Lighting`, for any scene the viewer can open. It is
composited over the scene being viewed through the alpha the renderer already
writes, and it is lit by `Lighting::STUDIO` whatever the scene's rig is doing.
That last part is the whole reason it is a second scene rather than more nodes
in the first: with all six layers off there is no light in the scene and only
what makes its own is left, and the controls that would switch them back on must
not go dark with it. `the_sidebar_stays_lit_when_the_scene_has_no_light_at_all`
renders both and insists the sidebar is bit for bit what it was.

### The canvas is a hole, and nothing had to be clipped to make one

The scene is drawn into the whole window and the sidebar over the top of it. The
sidebar's scene simply does not draw the canvas, and the renderer leaves alpha
at zero where nothing was drawn, so the hole is the absence of geometry. No
scissor rect — which matters, since one would have had to be threaded through
five passes and a bloom chain to be correct.

The constraint that buys: **the sidebar has to stay opaque.** At a zoom large
enough to overflow, the part of the scene that runs under the controls is hidden
by them and nothing else. A translucent sidebar would show it sliding underneath
during a pan, and would need the scissor after all.

### The composite is premultiplied, and so was a bug already in the tree

`Renderer::render_over` is the output pass loading instead of clearing, with a
blend state, and `output_pipeline` keyed by `(format, compose)` rather than by
format alone. The blend factors are not a matter of taste: `deferred_fs` ends
`return vec4(lit * coverage, coverage)` and says so in a comment, and
`output_fs` carries that alpha through untouched, so `ALPHA_BLENDING` would
apply coverage a second time. Measured on a 56/255 covered pixel: #5f5f5f drawn
alone, #2c2c2c composited wrong.

Asking that question found the same error live. `view::composited`, which
flattens coverage onto the letterbox for a PNG, multiplied the premultiplied
colour by its coverage again *and* added the background term in sRGB bytes
rather than in linear light. Both were invisible because `LETTERBOX` is black,
which zeroes the second term and makes the first a scene outline one shade too
dark. Fixed rather than documented as harmless: the constant is a constant and
not a law, and the GPU path had to answer the same question two functions away.

### Two rig sources, and no per-field tri-state

A `.fui`'s `lighting` block is evaluated per frame, so a document can *animate*
its rig — which rules out the sidebar simply owning it. The answer is one line:

> While following, the stored rig is overwritten from the scene every frame.
> While overriding, it is not.

So the sliders show what is actually being drawn, a document that animates its
rig moves them, and **touching a slider adopts the rig with no special case at
all**: `Ui` grabs relative to the value the widget declared, that value is the
scene's, and `apply` flips the source on the first `SetValue`. Nothing jumps.
Switching back to SCENE keeps the edits, which makes the pair of buttons an A/B
between the authored look and yours; RESET RIG is the only thing that discards
them.

The six switches multiply what is in force rather than setting what `STUDIO`
holds, so they work without adopting the rig at all — AO off on a document
asking for `ao_strength = 0.3` is zero, and on again is 0.3. That is the common
case: the question is usually "what is relief doing here", not "what would
another rig look like".

The alternative was a per-field tri-state, each slider following or overridden.
More expressive, and it needs a third visual state on twelve controls in a
228-pixel column. Two states for the whole rig is legible; twelve independent
ones are not.

### One table, and the language holds it honest

`PARAMS` is twelve `Param`s carrying the `.fui` spelling of each field, the tab
it appears on, its range and a pair of function pointers. It is the only
declaration: the sliders, `--rig`, `PRINT RIG` and the tab layout all read it.
`every_field_of_the_rig_is_reachable_and_spelled_as_the_language_spells_it`
asserts the names are `schema::LIGHTING`'s, in order — so a field added to
`Lighting` and to the language and forgotten here fails, and so does one renamed
in either place.

Which is what makes the loop close. PRINT RIG writes a `lighting` block,
`what_print_writes_parses_back_as_the_rig_it_printed` runs it through
`Document::parse_strict` and compares every field, and `--rig`/`--layers` put
one back so `--png` can render it with no display at all. A look found by
dragging sliders in front of the scene it is for can be pasted into a document
or captured in CI.

### Zoom is a control, not a consequence of the window

The window no longer rescales the scene as it is resized; resizing changes how
much of the scene you can see, and FIT is the old behaviour when it is wanted.
A ladder rather than a slider, because the zooms that matter are exact: 1:1 is
the size the scene was authored at, and 2 and 4 are where a glyph's outline and
a bevel's ramp can be counted in pixels. Middle-drag pans, clamped every frame
rather than only on the drag, since a zoom-out moves the limit and would
otherwise leave a scene flung off an edge it was legal before.

`--no-inspector` is the viewer exactly as it was, which is what keeps
`tests/fit.rs` and `tests/shutdown.rs` honest about the old path.

### The scale factor stopped being an accident

The host never mentioned the scale factor and got away with it, because
`Fit::contain(natural, physical)` fills the window either way and a 2x display
therefore drew the scene at 2x. A 248-pixel sidebar laid out against physical
pixels is 124 logical pixels — half its size, with 7-point labels at 3.5 points.
So the chrome is laid out logical and drawn through a fit, and a zoom of 1 still
means one *logical* pixel as it always did. Inspecting physical pixels is what
`--zoom 4` is for.

### The first sizes were the compressor's, and that was wrong

Reported on looking at it: the controls and text were too small by at least
half. They were obeying the display -- this compositor reports 1.50x and the
chrome is laid out logical and drawn through a fit, so a 248-pixel sidebar was
arriving as 372 physical pixels. The sizes were simply wrong: the sidebar was
built out of `fairlightui-widgets`' own numbers, 7-pixel labels on 20-pixel
rows, and **those are the compressor's**. A plugin panel is packed to fit in a
plugin window, where the information is the meters and the chrome should get out
of the way; a tool's controls are the subject and want reading.

Rebuilt against a `Metrics` struct that names each size once and scales once --
320 wide, 26-pixel rows, 10-pixel labels -- with `--ui-scale N` and
`FAIRLIGHTUI_UI_SCALE` on top of it, which is where a machine-specific answer
belongs the way `FAIRLIGHTUI_DISPLAY` already is. The window's minimum height
is derived from the tallest page rather than declared, so a row added to the
footer cannot quietly start being clipped.

Half of this goes wrong silently, and did: `switch` and `stacked_slider` are
written against a seven-pixel font and take the multiple as a parameter, so a
sidebar that scaled its boxes and not its `scale` grows buttons with the same
small labels inside them. `a_ui_scale_moves_every_size_in_the_sidebar_together`
compares the set of font sizes the chrome draws at two scales and insists they
double, which is what caught it.

The scale factor is in the startup report now, beside the adapter and the
surface. It is otherwise invisible: a compositor reporting 1 on a HiDPI panel
and one reporting 2 are indistinguishable from a screenshot of the result.

### What it costs, and what was left out

Two full renders per frame: every pass runs twice over the whole window, bloom
chain included, because the chrome is a real scene. Nothing on a GPU at these
sizes; close to double on llvmpipe. Two mitigations exist and neither is built,
deliberately — the chrome's rig could run at `bloom_strength: 0.0`, which skips
the mip chain outright and costs only the active tab's halo, and the chrome
could be rendered once to a texture and blitted, which wants a measurement
rather than a suspicion.

Not built: hover feedback on the canvas (the router knows which control the
pointer is over and the sidebar has room to say so — that is the *other* sense
of "inspector", and a fifth tab), material editing, and a chrome-inclusive PNG.
`showcase.rs` keeps its own SHADING row; the two edit different things now, since
the demo's row sets `STUDIO` fields and the sidebar multiplies whatever the demo
produced.

Two widgets came out of it into `fairlightui-widgets`: `switch`, which is the
showcase's local `toggle` lifted verbatim, and `stacked_slider`, which is
`config_slider` with the name and readout on a line of their own — the row form
gives the name thirty pixels, and "BLOOM THRESHOLD" fits nowhere in that.

## The editor opens in a window the plugin does not own

`fairlightui-baseview` is M4a, and the one unknown the design's milestone table
carried is closed. A wgpu surface comes out of a baseview window, the renderer
draws into it, and `tests/renders.rs` holds what the window shows, standalone
and nested in a parent the way a DAW nests it, to `render_to_image`'s picture
within two levels. A frame that is all one colour fails on its own, so a blank
reference cannot pass. `just meter` opens synth4's loudness meter in it.

The handle question was no question. baseview's `platform_handle()` returns an
owned handle on raw-window-handle 0.6 that is `Send + Sync`, which is the bound
`create_surface` wants for a `Surface<'static>`: no translation, no unsafe. The
0.5-against-0.6 conflict recorded at the end of this file went away when synth4
upgraded baseview and nobody told this repository. What does differ from
`fairlightui-view` is the host's shape: `WindowHandler` takes `&self`, so every
piece of state is in a `Cell` or a `RefCell`; there is no event loop and no
window to close; and `PluginApp` is declared here, because borrowing
`fairlightui-view`'s `App` would put winit and its Wayland and X11 stacks in
every plugin binary. `PluginApp::needs_redraw` lets an idle editor stop drawing.
Presentation is SDR, and asks the display nothing.

### A real host found four faults that reasoning had not

Putting the editor in Bitwig found them, and the log line naming adapter,
backend and size is how three of them were found without a debugger. The window
was never shown, because `Window::create` does not map it, so it came up black
whenever the host did not map the child itself. A swapchain that handed back no
texture was skipped rather than reconfigured, so once a host moved the window it
parented, every later frame was skipped too. A host's resize never reached the
child window; `with_pending_size` is polled once a frame now. And
`Instance::default` brought up every backend, including GLES, whose drop runs
`eglTerminate` against the display EGL bound at startup -- under
`WAYLAND_DISPLAY`, the host's own connection -- so closing the editor crashed
Bitwig's engine. The viewer reaches the same fault and fixes it by drop order;
a plugin cannot, since the host's window goes first, so the instance asks for
the primary backends and falls back to all of them only when there are none.

## Dependencies moved, and taffy's default position moved with them

taffy 0.10 to 0.15, skrifa 0.49, salsa 0.28.5, bcts 0.7.1, png 0.18 and
pollster 1.0. Only taffy needed code, and one change in it was quiet: its
default `Position` is now CSS's `Static`, which is not a containing block, so
an absolute child resolved against the nearest positioned ancestor instead of
its parent. A meter fill at 100% of a 24px track came out 88px wide. Every node
is `Relative` now, which is what `read_back` always assumed, and the
default-property harness in `fairlightui-lang` caught it by its blind-spot count
moving. taffy 0.15 also brings slotmap, so `fairlightui-core`'s tree is two
crates.

## A box with a payload is a button assembled by hand

A bound `row`, `column` or `stack` could be made draggable with `travel`, but
nothing made one clickable: only `button` read `value` as an activation
payload, so a control drawn by hand could be a slider and never a button.
`value` on a layout box is its payload now, and because it is an expression it
may read the slot it writes, which is how one click steps a cell through three
states. The primer has it under "A control assembled by hand".

## A nonogram, generated in Rust and drawn by documents

`examples/nonogram/` is the first demo split where a document cannot say
everything. `puzzle.rs` is what the language cannot: randomness, a line solver,
and a verdict over every cell. A grid is kept only if the solver settles it,
which proves the answer unique, and the solver reaches for the weakest technique
that makes progress, so the strongest it needed grades the puzzle into one of
four levels. `pattern.rs` is what a puzzle is drawn from -- random cells,
shapes, blobs, caves, Truchet tiles, near mirrors, and pipes and circuits by
wave function collapse in `wfc.rs` -- and a picture that does not grade is drawn
again rather than edited, so the puzzle is always the picture. What was learned
is about pictures: long connected structure pins a board down and is easy,
small separate pieces are ambiguous, and mazes were tried and dropped because
nearly every one is easy. The documents draw the board, the clues, an options
screen and undo, and the example's tests run with the suite and play a game
through the real router. See `fairlightui-demos.md`.

The toolkit gained three things on the way. **A right click is an intent of its
own**, `Action::AltActivate`, under the same rule as a left click; a document
says what it means with `alt_value`, and a FILL/MARK switch swaps the two for a
pointer with one button. **A stroke paints a row**: a control marked `strokable`
acts on press, each further one the drag reaches is `Action::StrokeOver`, the
stroke keeps to the row or column it started along, and `Document::apply`
writes a crossed cell only if it held what the first one held. And documents
indent by two, because a nonogram cell sits fourteen levels down.

## Documents can use other documents as components

`use "button.fui" as toolbar_button` makes a `.fui` file an element. Its
`props` are values the caller passes, its `model` slots are places, either the
caller's or the instance's own under its id's path, `children` puts the caller's
body inside, and a host reloads when any file in the graph is saved.
`uilib/button.fui` draws what the Rust `toolbar_button` draws, and the nonogram
is built from it and three components of its own. What the implementation
decided that the design did not is below; how to write one is §13 of
`fairlightui-language-primer.md`.

### What the implementation decided that the design did not

- **An instance's own slot is stored lazily.** It reads as its default until
  written. The default is stored before the next intent is applied, so a
  gesture's `Begin` finds something to restore on `Cancel`. A host that reads
  `doc.model` before any intent sees nothing at that path yet.
- **A material two files both define is a warning, not a load error.** The
  first definition wins, which is the repair; `--strict` refuses it. (The
  prelude is the exception, later: a document's material of a prelude name
  replaces it in place.)
- **A prop's default may read the model and earlier props**, which is how the
  button's `active` defaults to `model.slot == value`.
- **The press target of a component is a path, `fresh/hit`.** There is no way
  for a component's control to take the instance's own id.
- **A controller lives as long as the document is hosted**, not as long as its
  instance is drawn: an instance behind an `if` that goes and comes back finds
  the controller it had, and `Hosted::reload` keeps controllers and runs each
  `start` again into the fresh model.
- **`Scope` reads and writes only the slots the component declares**, and
  panics on any other name, so the file says everything its controller touches
  and draws without it.

### Controllers hear the slots they read change

A Rust controller sits behind each instance of a component, and a slot it is
passed may be marked `in` or `out`. `Controller::changed` tells it when a slot
it reads holds something it did not write last; what it writes in answer is
delivered round by round, and controllers still answering each other after 32
rounds panic naming the slots. The nonogram's game became `Board`, the
controller of `board.fui`, hearing NEW, CLEAR and the options through the slots
`nonogram.fui` passes it, and it draws pixel for pixel what it drew before.

## The language reads more of the host, and says more about stacks

Five smaller things, each from the nonogram and each in the primer.

**A button sinks while it is held.** The router says which control the pointer
holds, `Ui::pressed`, and `App::pointer` hands that and the hover to the app
before each frame; a document reads them as `pressed` and `hovered`. The
built-in button, `toolbar_button` and `uilib/button.fui` drop half a pixel while
held, because flush lost the bevel's light and a full pixel is as deep as a
nonogram cell.

**A `theme` block replaces entries of the built-in theme**, and only replaces: a
name outside the ten is refused with a suggestion. It travels with the scope
into every component, so a component asks for `theme.bg_inset` as a role and
the document using it says what that looks like. Rust widgets still read the
built-in theme.

**A control may be bound to one element of a list**, `bind = model.cells[i]`,
and `fill(value, count)` declares a list without writing it out. The board had
been a hundred slots its controller named and nothing declared; with those
gone, a controller reads and writes only slots its component declares, and
`Scope` panics on any other name.

**A component's model slot may be passed one element of a list** as well,
`slot = model.muted[i]`, which was refused until the mixer wanted four MUTE
buttons from `uilib/button.fui` over one `muted` list. A `Slot` carries the
index, every read and write goes through it, and controllers are told of a
change by the element's own key, `muted[1]`, so an instance passed one element
does not hear its neighbours change.

**A stack directly in a row or column with no size is a warning.** A stack takes
no size from its children, so in a row it has no width unless it says or grows,
and no height when the row centres it. The nonogram's title was in one and hung
from the middle of the header. The check pass says so where the source makes it
certain.

### A caller places a component

An instance takes **placement** -- `w`, `h`, `size`, the `min_*`/`max_*`
bounds, `aspect`, `grow`, `shrink`, `margin`, `at`, `pin`, `place_*`,
`visible` and `dim` -- and applies it to the component's root once built, field
by field over what the root says, with `dim` multiplying. The rest of the box
vocabulary is how the component lays out and draws itself, and an instance
given any of it is told so. It is merged onto the root rather than given to a
box wrapped around it, as SwiftUI and Flutter wrap, because a stack takes no
size from its children: a wrapper would hide the component's natural size, and
every instance would have to give one. A prop may not have a placement name. `uilib/switch.fui` is
the first component that needs it, and is held to the Rust `switch` placed
both ways; the switch's label is painted now, as the button's is, which moves
140 pixels of the typography page's switches by under 1%.

`uilib/cell.fui` is the second: a caption over an inset panel, the group every
page of the showcase is made of. `showcase.fui` wrote it out 24 times, each
the same bar its width or `grow`, which is placement, and three with a tighter
`gap`, which is the cell's one prop; all 24 are the component now, and every
page's display list and semantics are what they were. Two groups that lay out
a row inside, one with wider padding, are still written out.

## The typography example is a document

`examples/typography/` is `typography.fui`, a `group.fui` of its own, and a
Rust host. The language took three things for it. **A string names a character
by its code point**, `\u{301}`, which the SHAPING page is made of: combining
marks, joiners, flags and keycaps cannot be read pasted in. **`fixed` and
`signed`** write a number to a count of places, padded if asked, which is what
"digits hold still" needs: `format` writes `12.0` as `12` and the readout
jumped. **`text` takes `overflow = clip | elide`**, defaulting as before.

What a document cannot know is how the shaper laid out its paragraph. The host
finds the paragraph's text command after each frame by its id, measures that
spec -- lines, size, narrowest and widest -- and writes the numbers into the
model, drawing again only when they changed, so the paragraph's font, width,
alignment and cap are said once, in the document. Every page and wrapping
state matches the Rust version within 2% per pixel; what differs inside that
is the backdrop and the wells, which the Rust example painted in the default
material and the document paints in the theme's plastic, and the gold, whose
red the albedo ceiling holds at 0.9. Splitting a string into characters is the
one thing written out by hand: the "a character at a time" rows are lists.

## One showcase, a document

There were two: `showcase.rs`, and `showcase.fui`, the same pages written again
with a still waveform and three cells it could not say. Now there is
`examples/showcase/`, the document and a Rust host whose whole job is the
signal: 2048 `{ lo, hi }` columns and a 256-point path, written into the model
before each frame. The language took the last two things the Rust had over it:
**`radius` takes four lengths**, round from the top left, and **`albedo` takes
`linear(angle, from, to)`**, a gradient whose ends are each held to the paint
ceiling. The SHAPES page took the Rust's cell widths, and the emitter swatches,
the dimmed lamps and the clipped bar took `theme::emissive`'s face -- the
accent's own hue lit, which a document writes out as `albedo`, `emission` and
`lens` -- where they had been an indicator's dark window.

Every page renders within 2% per pixel of the Rust one bar 0.3 to 1.4% of the
frame, all accounted for: the RIG tab, the metals and the input blue's face
(the Rust painted above the albedo ceiling; a document holds them at 0.9), the
cubic in PATHS (the Rust's stroke is the accent's full hue as paint), and two
captions the document words for itself. The CONTROLS page keeps the document's
narrower cells, because at the Rust's widths its meters ran 8px off the edge,
which the document's size check had already caught once.

The showcase's last two hand-written groups, METERS and WHAT THEY ACT ON, lay
their contents along a row, so `uilib/cell.fui` took `across` and props for
its inner box -- `pad`, `gap`, `align`, `justify` -- and all 27 groups are the
one component. The tab and SHADING rows, and typography's tab row, were each a
raised panel holding a row 5px in, which is `uilib/bar.fui` now. Every page of
both documents draws and routes exactly as it did.

Typography's own `group.fui` -- a raised panel with its caption inside, where
the cell is an inset one with its caption above -- is gone, and its eleven
groups are cells. That one did change the picture, on purpose: the two
examples now look like one toolkit.

The showcase's tab bar was 34px with 28px buttons in it, 5px in from each
edge, so the buttons hung 4px past the bar's inner edge -- a number carried
over from `showcase.rs`, which had the same bar. Typography's was 38px and
fit. The cause was the bar's shape: a panel with a row pinned inside it, and a
pinned child gives its box no size, so every caller guessed a height. The bar
is the row itself now, with the panel's finish and bevel and 5px of padding,
and is as tall as what it holds; none of its callers gives a height, and the
two that were right come out the same.

## Every control the documents use is in the library

`uilib/` took `slider.fui`, `response_slider.fui`, `knob.fui`, `meter.fui` and
`stereo_meter.fui`, each held by `tests/uilib.rs` to the Rust widget of the
same name for what it draws and what it announces, and the showcase, the
mixer and typography use them: every page draws and announces what the
elements did. The knob's test compares its pointer point by point, because the
snapshot counts a path's segments and not where they go -- the first version
of it passed with the pointer too long. `compressor.fui` keeps the elements,
since the language document reproduces it byte for byte.

The language took two things for them. **`readout`** says what a bound control
announces as its value, which a document could not: it said the bare position,
`0.3`, where the widget says `30ms`. **A range answers to `.lo` and `.hi`**, so
a component given `range = -60db .. 12db` can label a readout with it. And the
Rust widgets took two, so a document can draw what they draw: their labels are
painted, as the button's and the switch's already were, and the knob's
pointer is `#f3f3f3`, the whitest paint there is, where it was pure white, a
light. The compressor's snapshots moved by exactly those two.

What the components do not take: `scale`, which nothing but the compressor's
toolbar sets; and a knob's `size`, which is `diameter`, since `size` is any
instance's caller's. The detent dots stay unclickable: the thumb's travel box
lies over them, as the widget's does.

## The compressor is a document, and the viewer opens it

`compressor.fui` uses the library's controls now, drawing and announcing what
the elements did; it took the reference-swatch band `demo.rs` drew below the
device, so it is everything the Rust compressor was. `demo.rs` is what is left
of that: where the document is, its size, and `app()`, `document()` and
`scene(t)` for the viewer, the bench and the tests. The input-routing tests
drive the document through the real router as they drove the Rust model.

What changed on the way: the device's backdrop, body and meter recess are the
theme's plastic, where the Rust painted them in the default material, and the
headings are painted; the bare-aluminium swatch is held at the paint ceiling,
`#f3f3f3` for `#f5f6f6`. And a button assembled from a box no longer announces
a value -- it said `0`, where a `button` widget says nothing -- unless the
document gives it a `readout`.

A frame costs more: the bench measured 132us on the Rust compressor and about
300us on the document, which is evaluating it every frame. That is under 2% of
a 60Hz frame, and it is the first number to watch if documents get bigger.

### The viewer has no default scene

`fairlightui-view` looks at the file it is given, and with none prints its
usage and exits 2; the showcase stays an example. `demo` is
`fairlightui_view::compressor` now, since nothing opens it by default: the
bench and the input, fit, inspector and round-trip tests drive the compressor,
which is the smaller and steadier scene to assert against. The compressor lost
the swatch band it took from `demo.rs`, and is the device alone again, 840 by
340; the bench measures it at about 250us a frame.

## The glyphs example is a document

`examples/glyphs/` is `glyphs.fui`, a `glyph.fui` that draws an icon or an
emoji, and a host that lists the two libraries -- the page on show, the
counts, and the picked glyph and what it is made of -- into the model each
frame. Every state rendered against the Rust version is within 2% per pixel
everywhere; what moved inside that is the theme's materials, as in the other
conversions.

The language took two things. **`icon`** draws one of the Lucide icons by
name, held by a test to `Icon::draw` command for command, geometry included;
its `weight` is grid units as a bare number and pixels as a length, and an
unknown name suggests the nearest. **`steps`** makes a control stop on that
many positions: a gesture writes only the steps, and a notch of the wheel is
one. The page slider needed it -- without it the slot holds wherever the drag
let go, the thumb rests between pages and the readout says `17.3` -- and the
Rust version had it by rounding in `apply`, which a document has nowhere to
do.

That slider was also broken in the Rust example before any of this: it sat in
a stack, which stretches nothing, so its track was 0px wide. A column fixed it
there, and the document has a column too.

### A held switch sinks

A button sat just below the panel while held and a switch did not, because
the Rust `Switch` had no `pressed` to draw it with and `switch.fui`, held to
it, copied the gap. `Switch` takes `pressed` now, and `switch.fui` says
`if pressed` as `button.fui` does, held to the widget both ways. The
inspector's sidebar switches sink too: the host hands the sidebar the control
its router has held, as it hands an app the one the scene's router has.

### The viewer has a pixel mode

Every zoom re-rasterizes, which is right for reading a design and wrong for
asking what one pixel at the authored size holds. PIXELS in the sidebar, `N`
from the keyboard and `--pixels` on the command line draw the scene once at
1:1 and enlarge it, nearest-neighbour: `Renderer::render_magnified` renders
into a texture in the target's own format, then a blit gives each target
pixel the texel its centre falls in, so the copy is of finished display values
and is exact. `pixel_mode_gives_each_pixel_the_one_to_one_texel_under_its_centre`
holds it to the 1:1 frame pixel for pixel. It divides the pixel's centre and
not its corner: a float quotient on the GPU is not correctly rounded, and the
first version started a block a pixel late wherever `3.0 / 3.0` came out
under one.

**Pixel mode's zoom is physical pixels.** The display's scaling is left out,
so at 100% one scene pixel is one pixel of the screen and whole zooms give
square blocks, and on a desktop scaled past 100% the scene is smaller in
pixel mode than out of it. FIT and the pan limits still work in the canvas's
logical pixels, so the inspector is told the display's scale every frame.
Three versions came before this one: two snapped the zoom to whole physical
pixels, which resized the scene unpredictably on toggling, and one enlarged
by the zoom times the display's scale, which kept the size but gave blocks
of uneven width at 1.5x. The renderer keeps attachments for two
sizes rather than one, since the scene and the sidebar are drawn at different
sizes every frame.

**And the scene is never drawn into the window directly any more.** Even at
1:1 with no display scaling, turning PIXELS on visibly changed the picture,
because the renderer's output depends on its target: bloom builds its mip
chain from the target's size, so a glow came out differently in a window than
in a texture of the scene's size -- nearly every pixel of the compressor, by
up to 39 levels -- and centring in a canvas of odd width put the scene on a
half pixel, which moved it by up to 205. The viewer now draws the scene into a
texture of its own extent at a whole-pixel offset and copies it into place
(`Placement`), so the picture is a property of the scene and the zoom rather
than the window. `one_to_one_is_the_same_picture_in_any_window_and_in_pixel_mode`
holds it bit for bit. Only a scene that runs past the canvas, zoomed in or
panned away, is drawn into a canvas-sized texture instead. The renderer now keeps attachments for two
sizes rather than one, since pixel mode draws the scene at its own size and
the sidebar at the window's every frame.

### Shadows as long as their step is tall, and soft by distance

Occlusion was four samples of the elevation field at fixed distances of 1 to
4 `ao_radius` toward the key, keeping the steepest. So every step's shadow was
the same length whatever its height -- an 8px plate under a 30-degree key
should throw 14px and threw 4 -- and was four hard copies of the step's edge
at those distances, fading by `1/d`. The ambient half was four axes and two
samples, under a pixel deep at the swatch's radius.

Both read an elevation pyramid now: the G-buffer's elevation copied out and
halved by bloom's own downsample, sampled between levels for any radius.

- **The key's shadow** is marched toward the light, 24 steps packed toward the
  start, as far as the lower edge of the key can still pass under the frame's
  highest point (`height_max`, from the display list). The key has a size,
  `key_softness`, so at distance `d` the ray is a cone `d * tan` wide, and each
  step asks what fraction of it clears the field. The edge is crisp at the
  foot of a step and blurs with distance, so a taller step casts a longer,
  softer shadow. `shadow_strength` is how dark it is, and is the key's alone.
- **The ambient term** is how far a point sits below the average height
  around it, over the radius, at five radii doubling from `ao_radius`, the
  steepest taken. Around a taller step it spreads further and softer, and it
  has no directions to make crosses at corners.

What went wrong on the way, each now a comment where it was fixed: a
half-pixel floor on the cone also applied vertically and hid half the key
from every flat floor; steps shorter than a pixel read the point's own
neighbours and ringed every rounded plateau in shadow; stopping the march
where the key's centre cleared the step cut the soft tail off square; and
blurring the field by the cone's width as well counted the softness twice,
so a softer key cast a shorter, fainter shadow. The field is read averaged
over the step spacing only, which is what keeps it from banding.

`a_shadow_is_as_long_as_its_step_is_tall`,
`a_softer_key_widens_the_shadow_edge_and_a_taller_step_more` and
`a_shadow_brightens_smoothly` replace `a_shadow_fades_with_distance_from_what_casts_it`,
which held the old `1/d` fade. The tests that switched occlusion off with
`ao_strength` switch `shadow_strength` too, and the AO layer in the sidebar
does both. The ambient term reaching 20px from a 5px step is no longer a
failure: such a step really hides a few percent of the sky.

### The prelude

What every document starts from is a file now, `uilib/prelude.fui`, rather
than Rust: the material table, the theme's ten roles, a shared palette of four
metals, and the rig. It is the first of the steps that moved every default
and control out of Rust.
It is a module of every document, so it is watched for edits and its mistakes
name its file, and it is read from disk -- `FAIRLIGHTUI_PRELUDE`, or the
source tree -- since nothing is embedded yet.

- **A material of an existing name replaces it in place.** It used to be
  accepted and never used, because lookup took the first entry of a name.
- **The theme's roles are the prelude's.** `THEME_NAMES` and the Rust mapping
  are gone; a document's block replaces and may not add, as before.
- **Elements given no finish follow the theme in force**, so a `theme` block's
  `text_label` reaches every unstyled `text`, which it did not.
- **The rig is the prelude's**, and it must give every field, so no value
  comes from Rust.
- **`indicator()` is gone**, along with the lens and two numbers it hid. Its
  uses are written out.
- **An albedo is held to its ceiling in floats.** It was rounded to a byte to
  reuse the hex check, so a computed albedo like `#4fc3f7 * 0.15` drifted by a
  level, which writing indicators out made visible.

`the_prelude_is_the_rust_theme_and_materials_exactly` holds the prelude to the
Rust values with equality, so this moved no pixel, and goes with the Rust side.

### No built-in controls

`panel` and `heading` are `uilib/panel.fui` and `uilib/heading.fui`, held to
the widgets like the other seven, and the eight widget elements are gone from
the language: its vocabulary is `row` `column` `stack` `text` `path` `columns`
`icon`, and every control is a component. The documents that used `panel` and
`heading` render pixel for pixel as they did. A heading's type size is
`type_size`, since `size` is placement. Twelve property names only the widgets
read went with them, and the schema's record and range kinds.

One diagnostic had to move rather than go: the widget elements required an
`id`, which is what caught a control nobody could drag. Any element with
`bind` and no `id` is that error now.

### The sidebar is a document

`crates/fairlightui-view/src/inspector.fui` draws the viewer's sidebar from
the uilib controls, a new `stacked_slider.fui` among them, and saving it
redraws the sidebar of a running viewer. It is a view and nothing else:
`sidebar.rs` writes `Inspector`'s state into its model before every frame, and
a click on it is read back from the control's binding -- the slot and the
payload or element -- and handed to `Inspector::apply` as the `Action` it
always answered, so the inspector is still the one place anything is
decided, and its unit tests did not change. The rig table stays in Rust, since
`--rig` and PRINT RIG read it, and is written into the document as a list of
records it loops over.

The document is written at seven tenths of its size on screen, because the
controls' labels are seven pixels and the sidebar's were ten, and is fitted
up by `sidebar::SCALE` times `--ui-scale`. At a UI scale of 0.7 it is drawn at
its own size, and there it drew the same display list as the Rust sidebar on
every page in both sources before the Rust was deleted. At other scales one
thing moved: the panels' relief scales with everything else now, where the
Rust sidebar scaled its switches' and left the panels' at 1px.

**Its first version answered no clicks.** `Sidebar::scene` fitted the
document's list into the window itself, and `DisplayList::fitted` moves what
is drawn but not the controls' regions, so the router looked for every
control at the document's own coordinates, off at the window's left edge. It
returns the unfitted scene and its placement now, which the host gives the
router as it does the viewed scene's. The tests had found each control's
centre in the same unmoved regions and clicked there, so they agreed with the
bug; they place it through the fit now, and fail on the old version.

### No widget crate

`fairlightui-widgets` is deleted, which is the last of those steps: no
control, theme, material or default rig is Rust any more.

- **The uilib components keep what the widgets drew** as snapshots,
  `fairlightui-lang/tests/snapshots/uilib_*.txt`, recorded while every one of
  them still matched its widget command for command. A snapshot that moves is
  a control that looks or announces differently.
- **The swatch sheet reads the prelude**, `fairlightui-lang/tests/swatches.rs`.
  Its reflective rows are what they were to the digit; its emissive rows show
  the lens window each accent is drawn with, where they showed the accent's
  hue painted, which is not what the theme draws.
- **The plugin-window meter is a document**, `fairlightui-baseview/examples/meter.fui`,
  and baseview's tests depend on the language rather than the widgets.
- **The Rust compressor port is gone**; `compressor.fui` replaced it long ago.
- **`scale` measures a document of uilib sliders**, so its numbers now include
  evaluation: 512 sliders were about 15.7ms a frame, against about 3ms to lay
  out and flatten the same shape built in Rust, which `stages` still measures
  with plain nodes. Around 25us a component instance is evaluation, which a
  dense control surface written as a document will feel.
- **`Lighting::STUDIO` stays in core**, as the prelude's rig written out for
  code with no document -- mostly the renderer's tests -- and `tests/prelude.rs`
  holds the two equal. The plan had it leave; four copies in four test crates
  would have been worse than one held to the prelude.

### The prelude holds what the controls use, and nothing else

The prelude's table and theme were carried over from the Rust theme module and
had grown past anything a control asked for. Now they are exactly what
`uilib/` reads:

- **Four materials:** `default`, `matte_plastic`, `anodised_aluminium` and
  `lens`. The eight others -- rubber, lacquer, glass and five metals -- moved
  into the showcase's `materials` block, which is the one place that
  demonstrated them; `glyphs` and `typography` declare the `polished_metal`
  their gold is made of. `satin_paint` is gone too: it differed from `default`
  by 0.05 of roughness, and the text roles drawn in `default` instead come out
  identical to the 8-bit level on both displays.
- **Seven roles.** `bg`, `accent_gr` and `accent_output` were used by no
  control, only passed by the compressor, mixer and showcase, which now
  declare them in their own palettes. `accent_input` is `accent`, the one
  indicator a control lights in unless handed another.
- **No palette.** Nothing used the prelude's four metals; the showcase
  declared its own of the same names. Sharing a prelude's palette still works,
  and `tests/prelude_override.rs` covers it with a prelude given by
  `FAIRLIGHTUI_PRELUDE`.
- **The knob wears `theme.knob_surface` whole**, where it took the role's
  albedo and named `anodised_aluminium` itself, so restyling the role's
  material did nothing to it.

The uilib snapshots moved only in material ids, checked line by line: the
table is shorter, and text is now id 0.

### The studio rig takes the controls swatch's shading, at the old key

The prelude's rig, `Lighting::STUDIO` and the schema's defaults now take
`swatches/controls.fui`'s azimuth (-15 degrees), softness (30 degrees),
shadow strength (0.4), AO (1.4 at 5px) and bloom (0.05 at 4px). The bloom threshold stays at 1.0.
The key stays at 55 degrees and the ambient at 0.14, so the normalized key
intensity is the old 1.0509038 and flat surfaces render exactly as before.

The controls swatch's own key, 30 degrees up under an ambient of 0.3, was
tried first and reverted: the low key moves the highlight away from the view
direction, and on a metal the ambient adds a specular floor the same at
every grain angle, so together they all but hid the grain. A grain's
directional sheen dropped from more than double to about a sixth.

- **A rig written in degrees holds what was written.** An angle went
  degrees -> radians -> degrees on its way to the rig, which keeps -25 and 55
  but turns 30 into 30.000002. `Unit::to_degrees` converts directly.
- **The GPU render tests have a rig of their own**, `RIG` in
  `tests/render.rs`: the previous studio values. Several leaned on its
  particulars -- a halo eight pixels out, a hard key from the side casting
  nothing -- and they measure the renderer, not the house look.
- **The bloom threshold stays at 1.0**, where the controls swatch had 0.8,
  so only emitters and glints bloom; at 0.8, paint paler than that glowed.
- **The showcase's RIG page opens at the new values**, and its softness slider
  reaches 60 degrees, since 30 is now where it starts.

### Smaller fixes after the docs audit

The audit that rewrote these docs turned up a handful of code problems:

- **The studio key is normalized exactly.** It was 1.0509038, which lit a
  flat surface at 1.00085; `(1 - 0.14) / sin(55deg)` is 1.0498662. The test
  that held it used a 1e-3 tolerance, which is how the extra 0.1% lasted, and
  now holds it to f32 precision.
- **Finishes, records, ranges and calls compare equal** when they are, so a
  button whose `value` is one of them lights. Records compare by field name.
- **`scene` refuses what it cannot use**: sizing and placement, `visible`,
  `radius`, `border`, and the semantic and gesture properties. It reads its
  own layout through `build::scene_style`, so it never reads the others.
- **The evaluator refuses what the check pass warns about**: `10px + 5deg`
  and `2px * 3px` cost the value rather than drawing fifteen pixels.
- **`normalize = 5` is reported and normalizes nothing**, where it meant true.
- **A metal darker than any metal is reported.** `is_plausible_pairing` was
  used only by its own test; a finish whose material is metallic now warns
  when its colour is below `METAL_BASE_FLOOR`. The swatches example's chip
  row was exactly that, the knob grey over a bare metal, and now wears a grey
  a metal can have.
- **The viewer skips idle frames.** `App::next_frame` and `App::wake`, with
  `NextFrame` moved to `fairlightui-core::ui` so the plugin window and the
  viewer share it. A document that reads `t` draws every refresh; one that
  does not wakes every quarter second and draws only if a file it came from
  was saved. Input always draws, and `--frames` draws back to back. The
  examples with their own `App` keep the default, every refresh.
- Clippy is clean, and stale comments in `build.rs`, `doc.rs`, the GPU crate
  and the baseview meter example are corrected.

### A studio to reflect, and a key with a size

The finish editor showed the presets looking alike, and the reason was the
light rather than the materials: one directional key and a flat ambient. A
smooth surface had only the key's highlight to show it was smooth, and a
dielectric reflected no environment at all, so lacquer, lens and matte
plastic differed only inside one glint.

- **A studio.** `studio` in `lighting.rs` and the shader: a bright sweep on
  the key's side (3x the ambient), a dark floor opposite (0.2x) and a bounce
  card behind the camera (1x), seen along the reflected ray and prefiltered
  analytically by widening its steps with the lobe. It replaces the "ambient
  specular" stand-in, which had no direction and was weighted by metalness.
  Every material reflects it through Karis's analytic split-sum fit
  (`env_brdf`), scaled by `ambient`, `specular` and the crease occlusion. A
  black flag behind the camera was tried first and dropped: a polished flat
  faceplate in front of one is black, which is true and is not what anyone
  photographing one does. No new rig fields: the bearing is the key's.
- **The key has a size.** Karis's representative point: the highlight is lit
  from the nearest point of the key's disc, `key_softness` across, with the
  lobe's energy divided by `(a / key_width)^2`. A glossy surface shows the
  softbox with an edge, a rough one is unchanged, and the softness slider now
  trades a highlight's size for its brightness. Below the sun's size the key
  is taken as the sun's, so softness 0 is bright rather than unbounded.
- **The GGX distribution was clamped.** `d_ggx_aniso` divided by `max(PI d^2,
  1e-6)` with `d` of order `a^2`, and for a glossy surface the guard was the
  answer: at roughness 0.08 it held the peak 190 times low. That cap was all
  that kept a point key's glint finite. It is now `1 / (PI ax ay q^2)`, which
  needs no guard, and the key's size bounds it instead.
- **Specular antialiasing.** The lobe is widened by how fast the normal turns
  across a pixel (Tokuyoshi and Kaplanyan), and by the slope error the half
  precision elevation carries, `h * 2^-11`. The second is the one that
  mattered: a mirror's softbox on a 12px dome drew a hatched edge. Its factor
  of four was set by eye; neither term exists on a flat surface, so the CPU
  preview has neither.

What it costs a palette: dark dielectrics reflect a little of the card, so
the theme's darkest colours arrive 2 to 4 levels lighter than before, and
`text_on_lit` 9 levels off its authored `#343434` where the bound was 8, now
10. The accent's lens window keeps 84% of its authored saturation where the
bound was 85%, now 82%. A flat metal face reflects the card rather than a
uniform fill, and reads darker than it did: brushed `#d9e5f2` flat on was
`#5e6874` and is `#48515a`, with its relief carrying the sweep.

Not done, and the next steps for diversity: a clearcoat lobe, multiple-
scattering energy compensation for rough metals, sheen, and procedural
micro-surface. Diffuse still takes a flat ambient rather than the studio's
irradiance, which would have moved every palette; and the studio's
reflection is isotropic, so a brushed surface stretches the key's highlight
but not its reflection of the studio.

### The studio is part of the rig

The studio's four numbers were constants; they are rig fields now, spelled
as the others are and reaching everywhere the others reach: `studio_sweep`,
`studio_floor` and `studio_card` in multiples of `ambient`, and
`studio_horizon`, an angle, where it had been the sine of one (0.2, now
12 degrees, which moves no swatch by a level). The language's `lighting`
block and the prelude, `Lighting` and the GPU uniforms, the scene file
(version 7), `--rig` and PRINT RIG, a STUDIO page in the viewer's sidebar
(the tabs are two rows of two and STUDIO alone), and a STUDIO cell on the
showcase's RIG page, whose drag-every-slider test covers the four. The
bearing still follows the key's: a studio lit from somewhere the key is not
is a second light, and would want to be one.

### Energy compensation, and a clearcoat

**The visibility term was wrong first.** Compensating for the light a single
bounce loses needs that loss measured, and integrating the shader's own lobe
showed the loss was mostly not real: the Schlick-k visibility (`k = (r+1)^2 /
8`, a direct-lighting remap) returned 29% of a smooth surface's light at
grazing, where GGX returns all of it. Compensating against that would have
amplified an artifact threefold. It is height-correlated Smith now
(`v_smith`, Heitz's form), on the GPU and in the preview.

**The split sum is integrated rather than fitted.** Karis's analytic fit was
made for another visibility term and was off by 5 to 16% against this one.
`lighting::dfg` integrates the model's own scale and bias over a 32x32 grid of
`n_dot_v` and roughness, once per process, by Hammersley points over Heitz's
visible normals: 512 per cell agree with 65536 to 0.0015, where sampling the
distribution itself was 0.029 at 512 and 0.009 at 4096. The renderer uploads
the same numbers as an `Rg32Float` texture and reads it texel by texel (`f32`
is not filterable everywhere), and the preview does the same bilinear
arithmetic.

**Compensation** is Fdez-Aguera's `1 + f0 (1 / E - 1)`, on the key's
highlight and the studio's reflection alike. A rough white metal returns all
of a uniform room now, where the roughest returned 31%
(`a_rough_white_metal_returns_what_a_smooth_one_does`, the white furnace).
Metals brighten with roughness: the GPU test's brushed metal rose six levels.

**Clearcoat** is a material field, 0 to 1, with the coat's roughness fixed at
0.08 and its index at about 1.5. It is a second lobe over everything else, lit
from the same point of the key's disc and reflecting the same studio, and the
surface under it loses what it reflects, by its Fresnel at the view. It rides
in the material target's spare channel; a rect instance had no spare lane
left at the varying limit, so the face's goes in the emission's `w` and the
band's in `grad.z`, which held a solid-or-gradient flag that the gradient's
direction already says. The finish editor has a CLEARCOAT slider and two
presets, LACQUERED (matte paint under a coat) and COATED METAL. Scene files
are version 8.

What it cost: the theme's darkest colours moved a level more, and a GPU test
that a turned grain reads nearer the perpendicular brushing than the parallel
one by a factor of four now passes at three (3 levels against 11, where it
was 2 against 12). The first shader draft evaluated the coat's lobe with the
half vector's tangent components zeroed, which reads the peak everywhere; the
preview parity test caught it as a white rect.

### A grain smears the studio as well as the key

The studio entry above left this undone: a brushed metal stretched the key's
highlight and reflected the studio as though it had no grain, so with the key
off a brushed dome drew the same at every grain angle. The studio is now
reflected about McAuley's bent normal, as Filament does: bent toward the plane
holding the across-grain direction and the view, so the reflection does not
change along the grain, by the anisotropy, damped below roughness 0.2 where
the lobe is too narrow to show it. Seen head on the bent normal is the
surface's, so a flat face is unchanged and the CPU preview, which shades only
flat faces, needs no term for it. On domes and rims the reflection moves by
up to about a hundred levels. `a_grain_shapes_the_studio_it_reflects_and_not_only_the_key`
renders a brushed dome with the key off at two grain angles; before this, no
pixel differed.

### What the material work cost, and the clearcoat skip

Measured on the hardware for the first time from a sandbox (RADV on the
host's Radeon 780M; see `running-the-viewer.md`), `stage_cost` at 3840x2160,
medians of seven interleaved rounds: 11.90 ms before the studio, 12.12 after
it, 12.71 after compensation and the clearcoat, 12.72 with the bent normal.
Most of the 0.82 was the coat, whose second lobe and second studio ran on
every pixel whether it had a coat or not. They run only where `clearcoat` is
above zero now, a per-pixel branch rather than a frame flag: an uncoated
region is coherent, so whole waves skip it, and only those straddling a
coat's edge pay. An uncoated frame went from 12.50 to 11.88 ms in the same
measurement, back to where it started.

`fairlightui-view --caps` asked for a file before reading the flag; it is
answered first now, through `fairlightui_view::caps`, and `caps_needs_no_file`
runs the binary to hold it.

### A sheen, a coat's own roughness, and a lookup for what will not fit

`Material` gains `clearcoat_roughness` (0.08 unless said, the old fixed
value), `sheen` and `sheen_roughness`; scene format 9, three `materials`
fields, and a LAYERS page in the finish editor with velvet, soft-touch and
satin-coat presets.

**The sheen** is Estevez and Kulla's Charlie distribution with their fitted
visibility, layered over everything as OpenPBR's fuzz is: what the fibres
reflect, the surface and coat under them do not receive, by the sheen's
directional albedo, integrated on the CPU into the DFG texture's third
channel. Neubelt and Pettineo's simpler visibility was tried first and returned
5.5 times the light that arrived at grazing on a short pile. Even Charlie's
fit is not reciprocal at the very silhouette (1.64 in the grazing column below
roughness 0.2), so the table is capped at one there. Its colour is the
albedo's hue halfway to white, a fixed choice rather than a field. It lifts a
flat face seen head on by less than a level, which is right and is why
`a_sheen_rims_a_dome_and_leaves_its_face_alone` looks at a dome; on the
shallow domes a UI draws, the grazing part is the last few pixels, and it
shows best on dark or saturated colours.

**The plumbing** is what the design called for. The rect instance was at the
varying limit, so the coat and sheen numbers are not on instances: each
frame's builders dedupe the drawn materials' four layer numbers into `Layers`,
uploaded as a 256-entry uniform, and an instance carries a slot per surface
where the clearcoat used to ride. The fragment shader writes what it looks
up, never the slot. The slot is keyed by the numbers, not the id, so
`an_instance_carries_a_materials_numbers_and_not_its_id` still holds. The
grain pass became the *layers pass*, writing a second attachment (coat
roughness, sheen, sheen roughness) and running when anything is brushed,
coated or fuzzed; otherwise both its targets are the zero texel.

**Cost**: a plain 3840x2160 frame, seven interleaved rounds against the
revision before, +0.12 ms median paired difference, and +0.09 ms with the
sheen code removed -- inside the noise, and none of it the sheen itself.

### Procedural texture: noise and streaks, with relief

`Material` gains a `texture` (`fairlightui_core::texture`): `noise` or
`streaks` along the grain, with a scale, a relief in pixels, and a tone and a
gloss that vary the albedo and roughness. Scene format 10, eight `texture_*`
fields, a TEXTURE page in the finish editor, and `brushed` and `turned` now
show their tool marks, with `cast` and `powder` for relief. The design is
§3.3b.

**No new attachment and no new pass.** The main pass's fragment shaders lay
the texture over the albedo, roughness and elevation they already write; the
deferred pass's normal comes from the elevation, so relief is lit for free.
The texture's two rows ride in the per-material lookup table beside the
coats and sheens, which is now three rows a slot (12 KB of the 16 KB a
uniform is promised). Glyphs, fills and strokes carry their command's corner
as the anchor in two lanes that were spare.

**Band-limited by construction**: with no perspective, an octave's size in
device pixels is known, so octaves finer than a pixel (tone) or two (relief)
fade out and are skipped rather than aliased. That needed the fit's scale at
the renderer, which the material table never sees: `DisplayList::scale`.

**Parity**: an integer hash, so the CPU's field and the shader's agree, and
`the_cpu_preview_predicts_a_textured_surface` compares a flat textured rect
pixel by pixel. Other new tests: the fit scales a texture
(`a_texture_is_measured_in_logical_pixels`), a fill wears the rect's pattern,
and relief too fine to show draws the plain surface.

**Cost**: about 0.25 ms per octave per 1080p screenful of textured pixels on
the 780M; five octaves on a 4K screen-filling dome were +4.7 ms. The first
radial version cost twice that, from an integer remainder wrapping the
lattice, now a compare; hashing the corners' shared steps once took the rest
from twelve PCG steps to seven.

**Found on the way**: a radial grain on a rect's *border* took its centre from
the face's grain lanes, which hold it only when the face is radial too, so a
turned band on a linearly brushed face turned about the screen's corner. It
is now computed from the rect.

**Not done**, from the proposal: Worley cells (hammered dimples, leather), and
periodic patterns (knurling, ribs, grilles) with analytic filtering. Noise
read as a casting rather than as planishing dimples, so the preset is called
`cast`.

### Cells, and relief too fine to draw is roughness

Two more patterns, `dimples` (`F1^2` of Worley cells: bowls meeting at
ridges) and `pebbles` (a smoothstep of `F2 - F1`: plateaus parted by
grooves), each the largest octave with noise over it, centred and scaled by
measured constants so a cell octave weighs what a noise octave does. A
pebble's octave fades by its groove, its finest feature. Presets `hammered`
and `leather`; the editor's pattern switches are two rows.

**The fold.** Octaves faded out for being too fine used to vanish, which made
a textured surface glossier the smaller it was drawn. Their slope variance is
now known per octave from measured rms slopes, pinned within 10% by
`the_slopes_are_what_the_fold_assumes`, and folded into the roughness as
`alpha^2 + 2 sigma^2`, scaled by the rig's relief. It is not small: 0.6px of
relief on a 2px noise takes a roughness of 0.4 to 0.76. A flat dielectric's
face hardly shows a roughness change, so the test of it uses a glossy metal.

**Text** now has its own test, `text_wears_the_texture_a_rect_does`: wholly
covered glyph pixels match the full-viewport rect's.

**Cost**: a cell octave is a little dearer than a noise octave -- nine cells
of hashing against four corners. At 12px on a 4K screen-filling dome, noise
was +5.4 ms and dimples or pebbles +6.0.

**Left**: periodic patterns (knurling, ribs, grilles) with analytic filtering,
crackle (pebbles with a thin groove, which wants the groove as a field), and a
per-node seed.

### Every surface its own variant of a texture

Two surfaces of one textured material were the same picture. Now each command
carries `Physical::seed`, added to the material's in the hash. A document
seeds an element by its path through the document -- item index in its block,
`for` repetition, `if` arm, component instance -- hashed in `Env::path`, so
the seed survives frames, reloads, state changes and scrolling, and an `if`
opening before an element does not reseed it. `seed = n` on any element
overrides it (on an instance, for its whole subtree). Rust callers get
`Node::seed`, `Builder::set_seed`, and an `Id`-derived default. Scene format
11.

The rect instance had no spare lane, so it gained an attribute and its
`local` and `size` varyings were packed into one to make room under the
fifteen-varying limit. A seed is 24 bits so a float carries it exactly; the
first try rounded it with `+ 0.5`, which above 2^23 lands on the next even
number, and `a_seed_picks_another_variant_and_the_preview_knows_which` caught
it at 16 levels off. The icon test that compares a document's paths with the
icon library's now ignores the seed, which is not geometry.

## baseview from crates.io, and the editor draws only when it has to

baseview is published now, and `fairlightui-baseview` takes 0.4.2 from
crates.io instead of a git rev that was 0.3.2. synth4 must make the same move:
`open` returns baseview's `Window` and `Error`, and a git baseview and a
crates.io one are different crates to Cargo even at one version.

0.4 stopped calling the handler every frame. `on_frame` is gone; `draw` runs
when the window is shown, exposed or resized and when the handler asks, and a
`poll` hook runs on a wake and before each frame. Its wakers are `Send + Sync`
but not safe from the audio thread: X11 takes a mutex and writes an eventfd,
Win32 posts a message. So this is push where something can push and a poll at
the editor's own rate where it cannot:

- `PluginApp::needs_redraw(t) -> bool` is now `next_frame(t) -> NextFrame`:
  `Now`, `After(duration)` or `Idle`, asked after each frame and on each wake.
  The default stays a frame every refresh. A meter answers `After` while it
  moves and `Idle` at rest.
- Input that produced an intent asks for a frame itself. A resize or an expose
  is drawn by baseview without asking.
- State that changes on the host's side wakes the editor with
  `Window::request_poll` or a `WindowWaker` from `Window::waker`.
- `Options::with_pending_size` is gone. The plugin resizes with
  `Window::resize` from CLAP's `gui.set_size`, which does not echo back to the
  host as a resize request. The check that skipped resizing to the current size
  moves to synth4 with it.

Two things in baseview are easy to get wrong. Every `request_redraw_after` arms
a timer of its own, and the app is asked on every frame and every wake, so the
host keeps one request outstanding and folds a later one into an earlier one.
Without that, each wake starts another chain of frames. And on X11 a timer
whose `TimerHandle` is dropped keeps running but stops calling `on_timer`, so the
handle has to be stored. That is how the nested test's host stand-in first hung.
`tests/scheduling.rs` covers an idle editor drawing once until it is woken, and
`After` holding its pace while another thread wakes the window every 5ms.

## The viewer builds a scene only when it has changed

A frame in the viewer is now two halves. **Build** asks the application for a
scene (evaluate, lay out, flatten) and the sidebar's document for its own.
**Compose** (`State::compose`) fits what was built to the window, makes the
glyph atlas, renders and presents, and evaluates nothing. Until now every
frame did both, so moving the pointer over a still document evaluated it at
the pointer's event rate, and so did every step of a pan.

The application's scene is kept in `Built` and built again only when
something it can see has changed: an intent applied, the hover or press
(compared against what `App::pointer` was last told), the scheme, or a frame
it asked for through `next_frame` -- `Now` marks the scene stale, and a timed
wake that `wake()` says has something new does the same. Pan, zoom, resize,
pixel mode and the sidebar's rig and layers are all applied after the scene,
so they are compose-only. That holds because a scene is laid out at its natural
size and placed by a `Fit` afterwards; a scene whose layout followed the window
would make resize a build input.

The sidebar keeps its own: `Sidebar::scene` compares a `Shown` -- the
inspector's fields it writes into the document, the window, the pointer and
the scheme -- and builds only when it differs. `Sidebar::write` reads only
from the `Shown`, so a field added to the document cannot be missed by the
comparison. Hit-testing reads the kept scenes, which are what was drawn, so
`State::last` and `last_chrome` are gone.

What asks for a frame changed with it. Every window event used to; now a
list does (press, wheel, key, leaving, resize, move, scale, theme), and a
pointer move asks only when routing it applied an intent or changed a hover
or a press. The list rather than "everything but" because X11 sends
`AxisMotion` alongside every pointer movement, plus `Ime`, `Focused` and
`Occluded`, and each of those was a frame.

Checked by driving a private Xvfb with XTest over `uilib/button.fui`: 602
pointer moves built the scene only on entering and leaving the button, a
middle-drag pan of 20 steps composed 20 frames and built none, and a press
and release built once each. The contract this puts on an `App` is in its
doc comment: a model that changes behind the host's back, as the mixer's
stand-in engine's does, has to ask for its frames through `next_frame`, since
a stray window event no longer rebuilds it by accident.

Not done: `fairlightui-baseview` still builds on every draw, and the glyph
atlas is still made per compose even when the fit has not changed.

## Every node has a key, and a `for` may name its repetitions

Before an animation can carry anything from one frame to the next it needs to
know that a node in this frame is the one from the last, and only controls
could say: an `Id` is chosen by its author and means "this can be pressed".
Every drawing command now carries a `Key` (`fairlightui_core::node::Key`),
which means only "this one", and scene files are at version 14 for it.

The `Builder` gives every node a key it was not given. Inside
`Builder::keyed(base, …)` nodes step from `base` in the order they are built;
outside one, from the parent's key and the child's place among its siblings,
which is all a tree built in Rust has to go on.

A document already had the better answer, and it was the texture seed: the
path an element's seed came from is stepped by its place in its block, its
`if` arm, its component instance and its `for` repetition, which is exactly
"which element is this". So `Env::path` became a `Path { key, seed }`, stepped
together, and each element builds inside `keyed(path.key)`. The two halves
differ only where a written `seed` restarts the seed: two elements given one
are meant to look alike, which for an identity would make them one. With no
`seed` written the halves are equal, so the default seed is the number it
always was and no snapshot moved.

`for row in model.rows key row.id` steps the path by the key's value -- a
number, a string, a boolean or a name, with the kind part of it -- rather than
the index, so a row that moves keeps its key and also its texture variant,
which used to jump to whichever row took its place. A key taken twice, or one
that is not one of those kinds, is reported and that repetition is named by its
place. `fairlightui-mode.el` highlights `key` only after a `for`, since it is
an ordinary name everywhere else.

What a key does not do: reach a component instance's state, which is kept
under the instance's written `id` (the item under "Post-MVP"). And a `let`
still counts as a place in its block, so adding one while editing moves the
key and the seed of every element after it, as it always moved the seed.

## The clock is an `f64`

`App::scene`, `App::next_frame`, baseview's `PluginApp` and
`Document::scene`/`frame` take the time as `f64` seconds, and the hosts read
it with `as_secs_f64`, as input events already did. In `f32` a host open for a
day stepped its clock by 7.8 ms, half a frame, so anything timed from it
stuttered, and a plugin editor is the kind of window left open for days. An
animator keyed to frame times needs the frame times.

A document's `t` is still an `f32` when an expression reads it, because every
number in the language is one; the conversion is at that read, in `eval`. It
steps by a millisecond after two hours or so and by eight after a day, which a
`sin(t)` meter does not show. The examples that run a stand-in signal in Rust
(the mixer's engine, the showcase's waveform) now compute their phases in
`f64` and narrow only the result.

## Transitions

An element says `transition = spring(120ms)` (or `spring(0.3s, 0.25)`, or
`none`) and moves from what it was to what it is instead of jumping. The
language gained a time unit for it, `ms` and `s`. `uilib/button.fui` and
`switch.fui` sink and light on a 120 ms spring, and since the sidebar is built
from them its switches do too.

How it works is in the design, §3.2: `Node::motion` is inherited down the tree
by flatten, every command carries a `Motion`, and `fairlightui_core::motion::
Animator` sits on the compose side of the viewer -- one for the scene and one
for the sidebar -- matching commands by `Key` and springing each of their
numbers towards the list. While anything moves the host asks for the next
refresh without marking the scene stale, so a transition costs compose-only
frames. Checked in Xvfb on `button.fui`: a press is one build and then six
compose-only frames, elevation 1.000, 0.227, -0.370, -0.490, -0.499, -0.500,
then quiet; a release the same way back.

The spring is SwiftUI's parametrisation, a duration and a bounce, evaluated in
closed form from the displacement and velocity it set off with, so a retarget
mid-flight keeps its velocity and a late frame is no less right. A command seen
for the first time, or whose shape changed (a border appeared, a solid became
a gradient), is drawn as it is; one that vanished is forgotten. Materials snap.

Not done:

- **baseview.** The plugin host neither has the build/compose split nor an
  animator, so a plugin editor's transitions jump.
- **Reduced motion.** The platform's setting is not read; it would set every
  spring to `Still`.
- **Text size and paths** move only their box: a glyph's size and a path's
  shape are not numbers the animator steps.
- **`icon`** has no `transition` of its own; it inherits its parent's.
- **Scheme changes** move every colour when the scene has a transition, but
  the rig is not a command and changes at once.

## Coming and going

`appear = fade | rise | grow | none` on an element, timed by its `transition`
and reaching everything inside it. The design is §3.2's last paragraph:
flatten resolves the declaring node's `Appear` into an `Entry` on each command
(`Rise` by the node's own elevation, `Grow` about its centre), the animator
springs a new key in from it, and keeps a vanished one as a ghost -- its last
command, put back after the key that came before it, inside its old clips --
until it has sprung out. Every way fades, since alpha is coverage and the
G-buffer blends by it; `a_surface_fades_as_one_paint_light_and_relief_together`
holds the renderer to that, a glowing raised surface at alpha 0 leaving the
backdrop within three levels.

The first list an animator sees is drawn as it is, and so is the first after
`Animator::snap_next`, which the viewer calls when `App::generation` moves --
`DocumentApp` counts its reloads there, since an edit to a `let` moves every
key after it -- and when the sidebar reloads.

`swatches/appear.fui` is the scenarios: tab pages crossing over, a
disclosure's rows rising out of the panel, notifications stacking (a keyed
list whose newest rises in and oldest sinks out), a channel list gaining and
losing strips, a CLIP badge, a dialog growing over dimmed content, an empty
state giving way to a staggered grid, and a hover tooltip. What rises is
matte: the first try rose a lamp, and a surface lit from within glows the same
at any height, which hid the relief entirely.

Checked by rendering the flip through the real `Animator` at fixed times,
offline, since Xvfb's software renderer gives a 450 ms spring two frames:
pages crossfade, rows come up out of their panel catching the light, ghosts
shrink and fade where they were. Where the layout closes a ghost's space
before it has gone -- the oldest notification, a removed channel -- the
neighbour sliding in passes over it for a few frames.

What it does not do: hold a leaving element's space open. The document has
laid out without it, so its neighbours start closing the gap at once and the
ghost fades over them -- Framer Motion's "pop layout". A ghost cannot be
pressed or announced. A `transition`-less element with an `appear` comes and
goes at once, said in the docs rather than warned about.

## `--timing`: where a frame goes

`--timing` prints, every two seconds, what the frames since cost stage by
stage: building a scene (per scene built, since most frames build nothing),
the sidebar, the animators, the fit, the glyph atlas, and from the renderer
(`Renderer::measure`) the rect instances, the glyph/stroke/column geometry,
recording and submitting, and the GPU. The GPU is measured by waiting for it
after each submit, which every backend can do and timestamp queries are not,
so the frames it times are not quite the frames it would draw. `acquire` is
the wait for a swapchain image, which is where vsync shows.

A window needs a display, and the sandbox's only one for an agent is Xvfb,
which has no DRI3: Mesa presents into it from llvmpipe, so `--timing` there
times a CPU pretending to be a GPU. The machine does have one -- an AMD Radeon
780M on RADV, through `/dev/dri/renderD128`, which `--caps` lists and a
surfaceless `Renderer` picks. `examples/motion_cost.rs` uses it: the frames the
viewer would draw, into an offscreen texture, with no window.

`swatches/appear.fui`, release, Radeon 780M, ms per frame:

| frame | build | animate | fit | atlas | instances | geometry | encode | gpu | total |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| still, 660x800 | - | - | 0.007 | 0.34 | 0.04 | 0.11 | 0.74 | 2.37 | 3.60 |
| moving, 660x800 | - | 0.11 | 0.005 | 0.37 | 0.04 | 0.11 | 0.86 | 2.36 | 3.86 |
| built, 660x800 | 1.10 | - | 0.006 | 0.35 | 0.05 | 0.11 | 0.84 | 2.49 | 4.95 |
| still, 1320x1600 | - | - | 0.011 | 0.42 | 0.05 | 0.12 | 0.94 | 7.10 | 8.65 |
| moving, 1320x1600 | - | 0.14 | 0.010 | 0.50 | 0.06 | 0.19 | 1.16 | 7.46 | 9.54 |

What it says:

- **A transition costs what a frame costs.** Moving is a still frame plus the
  springs, a tenth of a millisecond. Putting the springs on the GPU would save
  that tenth and nothing else; it is not worth doing for its own sake.
- **The GPU is most of a frame, and grows with the pixels**: two thirds at 1x,
  four fifths at 2x, where 7.5 ms is most of a 120 Hz budget. That is the
  deferred lighting, which relights the whole frame whatever moved, and
  `stage_cost` is the tool for which of its passes to cut.
- **Of the CPU's 1.2-1.9 ms, recording is the most** (0.7-1.2 ms in
  `encode`, which builds bind groups every frame), then the glyph atlas
  (0.35-0.5 ms), which `atlas_for` rebuilds from a fresh `Shaper` every
  compose, so nothing it shaped last frame is remembered.

## A frame's text and bind groups are kept

The two CPU costs `motion_cost` found are kept between frames now.

**Text.** `atlas_for` made a fresh `Shaper` every compose, so every run was
shaped again and every glyph's outline extracted again, with the outlines
looked up by a linear scan. `fairlightui_text::atlas::TextCache` keeps both:
outlines for the life of the cache (em space, and a font has only so many
glyphs), set runs by everything that changes how they are set, dropped
wholesale past `RUNS_KEPT` as the measure cache is. `GlyphOutlines` indexes
by hash. The viewer's `text::Glyphs` holds one per scene and copies only new
curves into the renderer's atlas. `atlas::build` is unchanged for one-off
pictures, and tests hold the cache to it glyph for glyph, across frames and
across a wrapping box's widths.

**Bind groups.** The full-screen passes made about twenty bind groups every
frame, all naming only the pooled targets, the lookup table and the sampler.
`Targets` keeps them now, per whether the frame is layered, in the order the
passes run. The curve texture is kept too, grown by doubling, with its bind
group; only its used rows are written. A GPU test draws a frame, then a
layered one and a long run of text, then the first again, and holds the two
byte for byte.

`swatches/appear.fui`, Radeon 780M, ms per frame, before and after:

| | atlas | encode | submit | total |
| --- | --- | --- | --- | --- |
| moving 660x800, before | 0.37 | 0.86 (with submit) | | 3.86 |
| moving 660x800, after | 0.07 | 0.05 | 0.63 | 3.2-3.5 |
| moving 1320x1600, before | 0.50 | 1.16 (with submit) | | 9.54 |
| moving 1320x1600, after | 0.08 | 0.69 (with submit) | | 7.1 |

The atlas is a fifth of what it was. Splitting `encode` showed what is left of
it is `queue.submit` at about 0.6 ms -- wgpu's validation and tracking and the
driver's submit, over some twenty-five passes and the frame's writes -- and
recording itself is 0.05 ms. Fewer passes would be the next thing there, not
more caching. The GPU, 2.2 ms at 1x and 6 ms at 2x, is still most of a frame.

## Each pass timed on the GPU

`Renderer::measure` now also writes a timestamp at either end of every pass
where the device has `TIMESTAMP_QUERY` (requested when the adapter offers it,
and nothing else asks for a feature), and sums them by the pass's label into
`Timing::passes`. `motion_cost` and `--timing` print them. Wall-clock waits
after each frame could not attribute anything, and on an integrated GPU whose
clock follows its load they did not even order correctly: switching occlusion
off made `stage_cost`'s frame slower.

`swatches/appear.fui`, moving frames, Radeon 780M, GPU ms:

| pass | 1x | 2x |
| --- | --- | --- |
| deferred | 0.73 | 2.63 |
| of which the key's shadow | | 1.38 |
| rects (the G-buffer) | 0.61 | 1.66 |
| bloom | 0.26 | 0.68 |
| height (the pyramid) | 0.17 | 0.48 |
| output | 0.05 | 0.16 |

The shadow was found by switching it off in a `lighting` block: 2.63 ms of
deferred became 1.26. Occlusion costs nothing measurable.

## Three GPU passes made cheaper, and one idea that was not

Measured with `motion_cost`, which now reports the median frame rather than
the mean -- the GPU here also drives the desktop and clocks itself by load,
and a mean took in every frame something else got in the way of -- and always
against the previous build, interleaved, since the same build's numbers moved
by half between sessions.

**The G-buffer is 24 bytes a pixel, not 32.** Albedo is `Rgba8UnormSrgb`
(at most 0.9, and sRGB keeps the darks a palette is mostly made of) and the
material terms `Rgba8Unorm`; elevation and emission keep half floats. Every
layer a pixel is covered by writes and blends all four, so the rect pass is
11-20% cheaper. One test's tolerance moved from one level to two: a textured
fill and rect compute the same albedo by different routes, and eight bits can
round the two to neighbouring steps.

**Bloom no longer adds itself back in a pass of its own.** The output pass
adds the chain's top level as it reads `lit`, which saves writing the whole
frame once more: bloom 0.26 -> 0.21 ms at 1x, 1.53 -> 1.17 at 2x, for 0.01 and
0.07 more in the output pass. Skipping bloom from the CPU when nothing emits
was the other idea, and is not safe: the cut keeps anything in `lit` past the
threshold, specular highlights included.

**The key's shadow is not marched where nothing can cast one.** The elevation
pyramid's G channel is the highest height in each texel, built by
`height_down_fs` over three by three so an odd level loses no row. Before
marching, `key_visibility` reads the highest over the region the march could
reach -- the path widened by what its blurred samples average over -- and if
that is low enough for every step to clear the cone, the answer is 1 without
the 24 steps. The bound is exact: `swatches/appear.fui` at 2x renders byte
for byte the same with the skip as without it. It saves 5-6% of the deferred
pass on that dense sheet and 15% on `swatches/controls.fui`, a sparse one: a
march's reach is set by the tallest thing in the frame, so in a dense frame
nearly every pixel has something taller within it.

All three, `swatches/appear.fui`, GPU ms a moving frame: 1.85 -> 1.68 at 1x,
8.8 -> 7.7 at 2x.

**Tried and taken out: the shadow at half resolution on dense displays.**
A pass marched one texel a 2x2 block and the deferred pass upsampled by
height, marching in full only where the four texels disagreed -- which made it
match the full march to a level, where plain interpolation had left two-pixel
stairs on crisp diagonal edges. It was no faster. A texel's march reads
samples twice as far from its neighbours', so the texture cache serves it far
worse: about 2.3 ns a texel at half resolution against 0.9 a pixel inline,
which a quarter of the pixels does not recover, before the edges' full marches.

## Merging the pass chains: measured, and not worth it

The elevation pyramid and the bloom chain are about twenty render passes a
frame between them, one a level, and the idea was to fold each into one or two
compute dispatches, as AMD's single-pass downsampler does. Timing every level
on its own first (the labels made unique for the run, then put back) said what
there was to win, at 1120x1040 on the 780M:

| | first level | second | each after |
|---|---|---|---|
| pyramid | 0.16 ms | 0.12 ms | 3-10 us |
| bloom, down then up | 0.14 ms | 0.03 ms | 2-35 us |

The tail is small. Running every pass past the third twice, which is
harmless for the down passes, moved the whole frame by less than the run-to-run
noise of about a millisecond, so the tail is a tenth or two of a 4-5 ms frame
at 2x: a compute rewrite would buy a few percent at most. Dropped.

What the table did show is that the pyramid's second level costs nearly what
the first does, at a quarter of the pixels. Not its 3x3 max window: narrowing
that to 2x2, widened only on an odd level's last row or column, changed
nothing, and was reverted. Both passes read a full-size image, the G-buffer
and the first level, and the chain is bound by memory traffic, not
arithmetic.

So the fix was the pyramid's format. It was `rgba16float` with two channels
used; it is `rg16float` now (`HEIGHT_FORMAT`). The pyramid passes dropped from
0.17 to 0.12 ms at 1x and from 0.48 to 0.31 ms at 2x, steady across
interleaved runs. The deferred pass, which samples the pyramid for the shadow
and occlusion, should read half the bytes too, but any change there was within
the noise. `appear`, `controls` and `motion` render byte-identical at 2x
before and after.

## What stands between this and a plugin

The toolkit's capability is ahead of its deployment. `synth4-effects` still
depends on Slint, as far as this repo knows; nothing that ships runs on
fairlightui, and the compressor is a document the viewer opens and the tests
drive, not a plugin's editor. That inverts the priority -- the risk of adding
more capability is finding out late that something structural does not work
inside a host.

The window is no longer an unknown. raw-window-handle was spiked and was not a
problem; `fairlightui-baseview` opens on baseview 0.4.2 from crates.io, draws
only when asked, and survived a real host (see "The editor opens in a window
the plugin does not own" and "baseview from crates.io"). What is left:

**1. synth4's side of the window.** `gui.rs` calling `fairlightui-baseview`
instead of Slint, and moving to crates.io baseview with it, since a git
baseview and a crates.io one are different crates to Cargo.

**2. The prelude and `uilib/` are read from the source tree.** The prelude is
found at `FAIRLIGHTUI_PRELUDE` or in the checkout the crate was built from, and
a `use` names a file on disk, so every host -- a plugin included -- runs from a
checkout. Embedding them, or resolving something like `use "lib:button.fui"`
against sources shipped beside the binary, is not designed. The same goes for
a plugin's own documents.

**3. The CLAP adapter**, carried over from M3. `Begin`/`End` map to
`begin_gesture`/`end_gesture` and nothing consumes them, so a host cannot
record automation from the UI. Fully specified, small.

The compressor's CONFIG and FX tabs are buttons with nothing behind them: those
views are unported. They are further grids of sliders, and mechanical.

## Post-MVP, in rough order of what unblocks most

Scroll and virtualization (one feature, §2.2) unblocks `synth4-wt-app` and the
browser. Then an image primitive if columns has not retired the need, and text
input with keyboard focus. Subtree dimming was on this list
and is built: `Relief::dim` multiplies down the tree. M1d -- the viewer as a
tool -- has hot reload and the rig sidebar; what is left of it is a G-buffer
channel inspector, which would show the albedo, elevation, material and
emission planes rather than the lit result, and the sidebar's own leftovers:
hover feedback on the canvas, material editing, a PNG with the chrome in it.

Still outstanding from M3, and unchanged: keyboard focus and arrow-key
increment (`Actions::FOCUS`/`INCREMENT` are declared and unused),
double-click-to-default (`ClickData::count` is there), and `LineCap` other than
round, which the stroke shader does not honour.

The language, once something asks:

- **Drawing a document that will not parse.** The check pass recovers
  property by property and an element that cannot be built is a placeholder,
  but an unclosed brace or a member that will not read still refuses the whole
  file and the viewer keeps the last good frame. bcts's bracer and
  `split_lines` already recover; `parse.rs` reads neither.
- **`f64` numbers in the language.** A document's `t` is narrowed to `f32`
  where it is read, so its step grows with how long the host has been open:
  ~1 ms at two hours, 7.8 ms at a day (frame-to-frame time uneven by +/-40%),
  31 ms at three days (motion at 30 fps), 250 ms at a month. Nothing shipped
  minds -- only demos read `t`, and the animator keeps time in Rust -- but a
  pulsing lamp or a spinner written as `sin(t)` in an editor left open for days
  would step. The fix is every `Value::Num` an `f64`, narrowed where it
  reaches a property (about 76 sites and the property readers), measured
  against evaluation, which is most of a document frame. Not wrapping `t`
  before narrowing: that trades the slow decay for a jump at every wrap in
  anything not periodic over exactly that span.
- **A `for` key that reaches component state.** `for c in cells key c.id`
  names a repetition's nodes and texture, but an instance inside one keeps its
  state under the `id` written on it, and an id indexes only by number, so
  `id = cells[i]` still moves state to its neighbour when the list reorders.
  An id indexed by the key (`cells[c.id]`) would close it.
- **One salsa database across reloads**, so editing a component's body does not
  re-check its users unless its interface changed. `parse` builds a fresh
  database per call; parsing the nonogram costs 0.6ms in release against a
  1.5ms frame, so this is about scale.
- **Components local to a file**, for the small ones, on the same machinery.
- **Namespaced materials**, so two libraries can both say `plastic`.
- **A component's control taking the instance's own id**, so a one-control
  component's press target is `fresh` rather than `fresh/hit`.
- **Defaults still in Rust:** a `materials` entry that omits a field gets
  roughness 0.5, metallic 0 and specular 0.5 from `doc.rs`, and the check
  pass's rig defaults (`schema::LIGHTING`) are a second copy of the prelude's
  rig, held to it through `Lighting::STUDIO` by test.
- **Small questions the check pass left open:** whether `theme.X.material`
  should read, as `albedo` and `emission` do (an asymmetry `schema::FINISH`
  records); whether a bare `0` may take the unit of its position (leaning no:
  every unit is written); and how much to say about a table whose rows have
  different fields (leaning toward a note only when a use fails).
