# fairlightui — Progress

Where the toolkit stands: what exists, what works, what does not, and what is
between it and a shipping plugin. Git history holds the log of how it got
here; a historical fact is kept below only where it still decides something.

For the toolkit's design and its reasons, read
[the design document](fairlightui-design.md); for the language as it is,
[the primer](fairlightui-language-primer.md) and
[the language reference](fairlightui-language.md); for building a UI on it,
[the authoring guide](fairlightui-authoring.md) and
[writing a demo](fairlightui-demos.md). The user's own priorities are in
[the roadmap](../mandocs/roadmap.md): the prelude and `uilib/` in progress,
generative benchmarks and performance on deck.

**Contents**

- [In one paragraph](#in-one-paragraph)
- [Milestones](#milestones)
- [Crates](#crates)
- [What works, by area](#what-works-by-area)
  - [Rendering](#rendering)
  - [Text](#text)
  - [Icons](#icons)
  - [Layout](#layout)
  - [The language](#the-language)
  - [Interaction](#interaction)
  - [Transitions](#transitions)
  - [Output and HDR](#output-and-hdr)
  - [The plugin window](#the-plugin-window)
  - [The web page](#the-web-page)
  - [Android](#android)
  - [The viewer](#the-viewer)
  - [Testing](#testing)
  - [Performance](#performance)
- [Known gaps and bugs](#known-gaps-and-bugs)
- [Open questions](#open-questions)
- [Decisions measured, and ideas rejected](#decisions-measured-and-ideas-rejected)
- [What stands between this and a plugin](#what-stands-between-this-and-a-plugin)
- [Next, after the plugin](#next-after-the-plugin)

## In one paragraph

The renderer, the text stack, the document language, input, transitions and
the viewer are built and tested, and the plugin window has run inside Bitwig.
Nothing that ships runs on fairlightui: `synth4-effects` still depends on
Slint, as far as this repository knows, and the compressor is a document the
viewer opens and the tests drive, not a plugin's editor. The toolkit's
capability is ahead of its deployment, which is the main risk: something
structural may only show itself inside a host.

## Milestones

Against the MVP in [the design document](fairlightui-design.md): the
compressor plugin running on fairlightui with the material pass live.

| | Content | State |
| --- | --- | --- |
| M0 | Core data model, taffy, display list, snapshot harness | done |
| M1a | Scene file | done |
| M1b | Viewer: window, PNG, scene dump | done |
| M1c | Renderer: G-buffer, deferred lighting, output transforms | done, and well past it |
| M1d | Viewer as a tool: hot reload, rig controls, G-buffer inspector | done but for the G-buffer channel inspector |
| M2 | Text from outlines, no atlas | done |
| M3 | Input, hit-test, intents, CLAP gestures, paths | done but for the CLAP adapter |
| M4a | A wgpu surface in the baseview window a host parents | done; ran in Bitwig |
| M4 | The compressor shipped on fairlightui, Slint removed | not started on synth4's side |

Things the MVP excluded and that exist anyway: transitions and appear/leave
animation, filled paths, banded strokes, a column series, a full material
model with procedural texture, light and dark schemes, components with Rust
controllers, wrapping text with real shaping, icons and emoji.

## Crates

| Crate | Lines | Tests | Contents |
| --- | --- | --- | --- |
| `fairlightui-core` | 16250 | 357 | geometry, colour, `Finish`, `Relief`, materials and texture, `Semantics`, node arena and builder, keys, taffy layout, display list and flatten, `Fit`, hit-testing, interaction FSMs and the router, text editing (`edit`), the `motion` animator, lighting rig, output transforms |
| `fairlightui-lang` | 17650 | 444 | the `.fui` language: parser over `bcts`, schema, check pass, evaluator, components and controllers, schemes, the prelude's loading, diagnostics, highlighting for the website |
| `fairlightui-gpu` | 7010 | 143 | the wgpu renderer and its one WGSL file |
| `fairlightui-desktop` | 2660 | 56 | the desktop host: the winit window (`window/`), the headless `--check`, `--dump` and `--png`, the flags, placing a scene, the `.flui` scene file (version 20), and `Dress`, the chrome and the relighting a host may be dressed with |
| `fairlightui-inspector` | 5750 | 106 | the viewer's inspector, as apps on fronts and the host's `Chrome` (`overlay.rs`), knowing no window library: the sidebar (`inspector.rs`, `rig.rs`, `sidebar.rs`, `inspector.fui` and its pages) with the element page (`picker.rs`) and the lighting page, the browser (`browser.rs`, `browser.fui`) and its selection mark (`mark.rs`, `mark.fui`) |
| `fairlightui-view` | 290 | 78 | the viewer: the desktop host dressed with the inspector, and its flags; the viewer binary, examples (showcase, mixer, nonogram, typography, glyphs, finish editor) and benchmarks |
| `fairlightui-text` | 2960 | 90 | skrifa fonts, HarfRust shaping, UAX #14 line breaking, glyph outlines and the text cache, bundled Roboto and Roboto Mono, emoji fallback |
| `fairlightui-host` | 3350 | 41 | what every host shares: `App`, the `Editor` and `Pane` between input and a drawn scene, the `Front` that builds an app's scenes on a thread of its own, the capabilities apps reach each other by (`Link`, `Rewriter`, watching, `Capture`) and the fences frames are held for (`hold`), layers over a window's app with their layout and routing (`layers`, `layout`), `Chrome`, what a host draws around its app (`chrome`), frame scheduling, the glyph atlas, `DocumentApp` |
| `fairlightui-rt` | 840 | 25 | wait-free channels between an audio thread and the app: `snapshot`, a triple buffer; `events`, rings either way; `resources`, heap resources in with a ring back; a `Bell` and `Courier` for a host's callback to wake; checked by loom, Miri and ThreadSanitizer (see [the real-time channels](rt.md)) |
| `fairlightui-baseview` | 790 | 7 | the plugin window: a wgpu surface on a baseview window the host owns |
| `fairlightui-android` | 670 | 2 | the Android host: a NativeActivity, every finger a pointer, the window's insets, the system's dark mode, timing to logcat, and a swatch-library demo (see [Android](android.md)) |
| `fairlightui-mobile` | 30 | 0 | the Android test app: `swatches/mobile.fui` in an APK of its own (see [Android](android.md)) |
| `fairlightui-web` | 760 | 6 | the web host: a WebGPU canvas, the page's pointer, wheel and colour scheme, and `openDocument` for a page (see [the web host](web.md)) |
| `fairlightui-test` | 400 | 7 | snapshot assertions, the UX audit |
| `fairlightui-icons` | 320 | 9 | Lucide icons as stroked paths; the table is data, not source |
| `fairlightui-gen` | 960 | 6 | `.fui` documents grown from a seed by walking the schema, with controls and components; the properties that each loads completely, that what a complete load accepts draws with nothing said, and that a lenient load never panics; a cost benchmark (see [the generator](document-generator.md)) |
| `fairlightui-formal-tests` | 1010 | 10 | differential tests of the check pass against the Lean model in `formal/` (see [the formal model](formal.md)) |
| `fairlightui-cli` | 500 | 4 | `fairlightui docs`, the website generator (see [the website](website.md)) |
| `fairlightui` | 3 | 0 | an empty facade |

Lines are everything under `src`, the shader included, and not tests or
examples. Tests are `#[test]` functions anywhere in the crate, about 1330 in
all, none ignored. `fairlightui-core`'s dependencies are taffy and rmx, which
brings unicode-segmentation and rustc-hash; `serde` is a feature, used by the viewer's scene file.

Outside the crates: `uilib/` holds the prelude (materials, theme roles per
scheme, the rig), `style.fui`'s shared sizes and finishes, and eighteen
components; `swatches/` holds review sheets (`appear`, `carve`, `colors`,
`controls`, `cylinders`, `edges`, `elevation`, `fields`, `library`,
`mobile`, `motion`); `fairlightui-mode.el` is the Emacs mode, tested by `just
test-mode`.

## What works, by area

### Rendering

A forward pass draws rects, fills, glyphs and strokes, in that order, into a
G-buffer; a deferred pass lights it; an output pass encodes for the display.
Passes in a frame: `rects` (the G-buffer), `layers` (grain, clearcoat
roughness and sheen, only when something in the frame is brushed, coated or
fuzzed), `height` (the elevation pyramid, only when shadow or occlusion is
on), `deferred`, the `bloom` mip chain, and `output`, which adds bloom's top
level as it reads. The G-buffer is 24 bytes a pixel: albedo `Rgba8UnormSrgb`,
material terms `Rgba8Unorm`, elevation and emission in half floats. Render
targets and bind groups are pooled by size. Details are in
[the design document](fairlightui-design.md).

- **Primitives:** rounded rects with borders and four radii; filled and
  stroked paths (strokes banded, flat in segment count; fills not banded);
  text; `Cmd::Columns`, a column series expanded after the fit and drawn as
  one surface; clips. Every surface takes a linear gradient. Transparent
  paint draws nothing, emission included.
- **Relief:** `flat`, `bevel`, `groove`, `dome` (optionally with a rim
  angle) and `cylinder` (horizontal or vertical, optionally with a rim angle;
  a pill is a capsule), and `edge`, a plateau with a cove-and-round edge per
  side, which draws the dome and the bevel exactly and may replace them.
  Profiles ramp from the parent's plane. Subtree `dim`
  scales radiance, not paint.
- **Shading:** a key light with a size and a colour (`key_color`, hue only),
  flat ambient diffuse, an analytic studio reflected by every material, GGX
  with anisotropy, height-correlated Smith visibility, an integrated DFG
  table, multiple-scattering compensation, clearcoat, Charlie sheen,
  specular antialiasing. Shadows are marched over the elevation pyramid,
  long as their step is tall and softening with distance, and skipped where
  nothing can cast; ambient occlusion is multi-radius. Bloom thresholds at
  diffuse white, so only emitters and glints bloom, and spends the emission a
  display cannot show as area.
- **Procedural texture:** `noise`, `streaks`, `dimples` and `pebbles`, with
  relief, tone and gloss; band-limited to the device pixel, with relief too
  fine to draw folded into roughness; a per-element seed from the document
  path.
- **CPU preview:** `shade_flat` predicts a flat surface's pixel, held to the
  GPU within a level by test, including grain, texture, tinted keys and
  seeds. Constants shared across the boundary are generated into the shader
  from Rust.

Not built: local
illumination (an emitter lights nothing near it), vignette, film grain,
fresnel rim, joins other than round, an image
primitive. Diffuse takes a flat ambient rather than the studio's irradiance,
and the studio is lit from the key's bearing only.

### Text

Glyphs are rasterized from their Bezier outlines in the fragment shader,
casting rays on both axes: no atlas, no distance field, any fractional size.
Shaping is HarfRust (kerning, ligatures, marks, emoji sequences), breaking
is `unicode-linebreak`, and `max_lines` and `overflow = elide` cut at a
cluster and reshape with the ellipsis. Faces ship with the toolkit -- Roboto
3.016 and Roboto Mono as variable fonts on the weight axis, and a colour
emoji fallback -- so layout is the same on every machine. A frame's shaped
runs and outlines are cached across frames (`TextCache`).

Not built: bidi reordering across runs (no bundled face has a right-to-left
script), text input beyond the desktop viewer's first slice
([text entry](text-entry.md)), font subsetting, glyph bands (UI text has tens of
curves a glyph, and the loop is affordable).

### Icons

`fairlightui-icons` draws the Lucide set as stroked paths; the language's
`icon` element names one, held by test to `Icon::draw` command for command.
`examples/glyphs` browses icons and emoji. Background is in
[the icons and emoji report](report-icons-and-emoji.md).

### Layout

taffy flexbox, with fairlightui's departures: `shrink` defaults to 0; text
that elides has a zero automatic minimum; `place_*` anchors centre or clamp
a node after layout without resizing it; `wrap` and `aspect`. Every node is
`Relative`, since taffy 0.15 made `Static` the default and an absolute child
would otherwise resolve against a distant ancestor. A scene lays out at its
declared size and a `Fit` scales it uniformly into a window, scaling every
length including elevation and rig radii; it never reflows.

Not built: grid (rejected while every column in the target UIs is fixed or
stretched, and it would add a crate to core), virtualization, an overflow
policy. A box can scroll (`Style::scroll`): the layout records its content's
extent, the display list marks its content (`Cmd::Scroll`, `ScrollRegion`),
and the router keeps each one's offset by key and applies it after the
animator, so scrolling builds nothing.

### The language

Covered in full by [the primer](fairlightui-language-primer.md). In brief,
all built: elements `row`, `column`, `stack`, `text`, `path`, `columns`,
`icon` and `field`, with every control a component; `use` for components with props,
model slots (whole or one element of a list), children and placement; Rust
controllers that hear the slots they read change; units on every number,
including time; a bidirectional check pass at load; recovery that draws
what was understood and puts a placeholder where an element cannot be built,
with `--check` refusing it all; a prelude that is a `.fui`;
light and dark versions of the `lighting`, `palette` and `theme` blocks,
chosen by the host; `for … key`; `transition` and `appear`; hot reload of
the whole file graph.

Not built: drawing a file that will not parse (bcts's bracer recovers,
`parse.rs` does not read the partial tree; the viewer keeps the last good
frame); `f64` numbers (`Value::Num` is `f32`, so a document's `t` steps
coarsely after a day open); embedding the prelude and `uilib/`.

### Interaction

The router reads controls from the display list's `Semantics` plane; no
control registers anything. Built: drag along a slider's declared travel or
a knob's 200 px, grab-relative and measured from the press; shift for fine;
wheel; click; right click as `AltActivate`; `steps`; `strokable` cells
painted by a drag along rows and columns; leave-the-window cancels;
hover and press handed to the document as `hovered` and `pressed`. Every
gesture is `Begin`/`SetValue`/`End`/`Cancel`, ready for CLAP.

Not built: keyboard focus for anything but a text field, and arrow-key
increment (`Actions::FOCUS` and `INCREMENT` are declared and unused), double-click to default
(`ClickData::count` is there), a per-control sensitivity, AccessKit.

### Transitions

`transition = spring(120ms)` moves an element's numbers from what they were
to what they are; `appear = fade | rise | grow` brings keyed elements in and
keeps leaving ones as ghosts until they have sprung out. The animator
matches commands by `Key` on the compose side, so a transition costs
compose-only frames. The uilib button, switch, scrollbar and tree row use it. The design is in
[the design document](fairlightui-design.md).

Not built: reduced motion; animating text
size or path shape (only their box moves); holding a leaving element's space
open (neighbours close over the ghost); the rig following a scheme change
smoothly. Materials snap.

### Output and HDR

Everything composites in `Rgba16Float` linear light, and the output pass
applies one of two transforms: SDR, a tone curve that is the identity below
its knee, or HDR with the display's headroom. Emission is granted in the
deferred pass, so what a display refuses goes to bloom. An OOTF exponent is
a viewer flag (`--gamma`), unity by default. Background is in
[the HDR primer](hdr-primer.md).

Drawn to an 8-bit sRGB screen, the output pass dithers: noise of up to one
level either way, in the encoded space, fixed per pixel so a still picture
does not fizz. Without it a slow ramp in the darks, the occlusion's halo on
a dark backdrop, came out as flat bands with a hard line between them that
crawled as the halo moved. A float target needs none, and an image read back
(`render_to_image`, so `--png` and the tests) is left undithered so that
pixels compare exactly. `gpu::dither_step` says which.

| Platform | What the host does | Checked |
| --- | --- | --- |
| Linux | wgpu reports nothing about the display, so SDR; `--sdr` forces it anywhere | daily |
| Windows | scRGB extended-linear surface when DXGI reports HDR active, anchored at SDR white | the viewer once, dragged onto an HDR display; nothing since the language took over the controls (see [cross-compiling to Windows](windows-cross.md)) |
| macOS | EDR, from the potential and current headroom wgpu reports | never run |
| Plugin window | SDR on every platform; asks the display nothing | Linux, in Bitwig |
| Web page | SDR on every browser; WebGPU, or WebGL2 | Linux, in Chromium and Firefox |
| Android | SDR; Vulkan, or GLES | the emulator, on its software renderer, and a PowerVR phone |

### The plugin window

`fairlightui-baseview` puts a wgpu surface on a baseview 0.4.2 window, from
crates.io, standalone or parented into a host's. It runs the same `App`
through the same `Front` as the viewer, both from `fairlightui-host`, the
app on a thread of its own so a build never holds up the host's UI thread:
the scene is built only when something the app can see changed, the app is told
the hover and press before each build, a frame `next_frame` asked for is not
put off by the frames before it, and the animator and the glyph cache live
across frames. It draws only when asked: `next_frame` answers `Now`, `After`
or `Idle`, input that made an intent or moved the hover or press draws, a
transition draws until it arrives, and host-side state wakes it with
`Window::request_poll` or a `WindowWaker`. A `.fui` editor is a
`DocumentApp` made on its build thread with `open_with`, since a document
is not `Send`, and its notices go to the plugin's log.

Four faults found in Bitwig are fixed: the window is mapped,
a lost swapchain is reconfigured, a host resize reaches the child, and the
wgpu instance asks for primary backends only, since a GLES instance's
`eglTerminate` crashed the host on close. `just meter` opens a meter
document in it.

What it lacks against the viewer's host: the scheme is the one it was
opened with, since nothing reports one; `wake` is not asked, so a still
document is rebuilt at its poll rate rather than checked by timestamp.
The plugin's other threads write a document's model by sending on the
`Link` the editor was made with, which a controller hears.

### The web page

`fairlightui-web` runs the same `App` through the `Editor`, on one thread, in a page's
canvas, with WebGPU where the browser can give an adapter and WebGL2 where it
cannot, and the website's live demos are documents in it. It is SDR, has no
keyboard (text entry is the desktop viewer's so far), and builds a ~12 MB module, 3.6 MB
gzipped, most of it fonts. See [the web host](web.md).

### Android

`fairlightui-android` runs the same `App` through the same `Front` in a
NativeActivity, on winit's Android backend. Every finger is a pointer of its
own, with a gesture of its own in the router; the surface is dropped when the activity goes into the background
and made again when it comes back, keeping the device, the renderer and the
app; rotation refits; dark mode is followed live. It runs on the emulator,
on lavapipe, and on a PowerVR phone, at about 20 frames a second while
measuring, the GPU alone over a 60 Hz budget at 2424x1080. See
[Android](android.md), whose [Not done](android.md#not-done) is the list of
what mobile still lacks: long press, text input and the soft keyboard,
TalkBack, phone-sized controls, and the rest.

### The viewer

`fairlightui-view FILE` opens a `.fui` or a `.flui` scene, reloads on save,
and with no file prints its usage. A sidebar, itself a document
(`inspector.fui`), switches the shading layers on its RIG page and edits
the document's rig on its LIGHTING page; `P` prints the rig in force as a
`lighting` block that `--rig` reads back. A top bar (`topbar.fui`) has the
drafts, a scheme row (system, light, dark), a zoom ladder with pan, and a
pixel mode that draws at 1:1 and enlarges nearest-neighbour. The scene is always drawn into a texture of its
own extent, so its picture does not depend on the window. A scene is built
only when something it can see changed; pan, zoom, resize and rig edits are
compose-only, and a still document wakes four times a second to check for
saves. Flags: `--png`, `--dump`, `--check`, `--complete`, `--caps`,
`--timing`, `--rig`, `--layers`, `--scheme`, `--view`, `--sdr`, `--gamma`,
`--display`, `--ui-scale`, `--pixels`, `--zoom`, `--size`, `--frames`,
`--no-inspector`. How to run it from a sandbox is in
[running the viewer](running-the-viewer.md).

The sidebar's ELEMENT page edits a picked surface's colour and material in
its file, and the browser shows the viewed document as a tree of what was
written, outlining the selected element over the scene; see [the authoring
guide](fairlightui-authoring.md). The panels are apps like any other, each
on a `Front` of its own over the viewed one, using only what an app can:
anchors for where they go, capabilities the window grants to watch the
viewed app, take its clicks and edit its source, and fences for frames held
for an answer. Nothing on the window's thread waits on them but the first
frame. See the [design](fairlightui-design.md) and the
[plan](plan-panels.md) that got them there.

The edit-look loop is `Hosted`'s, in `fairlightui-lang`: rereading on save,
the last good scene over a failed frame, the generation that stops a
reloaded scene animating in, and notices for the host to print. The viewer's
`DocumentApp`, in `fairlightui-host`, and every demo use the one loop, so `--check` on a demo builds
a first frame in each scheme and exits non-zero on any fault, as it does on
a `.fui`. `Model::set` panics on a slot the document does not declare, as a
controller's `Scope::set` does.

Not built: the G-buffer channel inspector, hover feedback on the canvas, a
PNG with the sidebar in it.

### Testing

`just test` is `cargo test --all`. GPU tests render offscreen and assert on
pixels, on any adapter including lavapipe. Window tests run the real binary
under `xvfb-run`; `just test-window` runs the shutdown test against the
session's own display, since the bug it guards was Wayland's and Xvfb is
X11; `just test-plugin-window` runs baseview's under Xvfb, which `just test`
skips without a display. Snapshots of the uilib components and the swatch
sheet are in `fairlightui-lang/tests/snapshots`, measured with
`FixedMetrics` rather than the shipping font. The router is driven headless
in `fairlightui-desktop/tests/input.rs`. The UX audit runs over documents.

Practice that has paid for itself: a new test is seen to fail on a mutation
of the code before it is trusted, since several here passed while testing
nothing; and the assertion is on a count of disagreeing pixels, not a mean.

### Performance

Measured on the host's Radeon 780M (RADV) unless said; absolute numbers move
by up to half between sessions on this integrated GPU, so comparisons are
interleaved against the previous build. Tools: `bench` in
`fairlightui-desktop/examples`, `scale`, `stages`, `tiles` and `motion_cost`
in `fairlightui-view/examples`, `stage_cost`,
`stroke_cost` and `target_cost` in `fairlightui-gpu/examples`, `retained_cost`
in `fairlightui-view/examples`, and
`--timing` in the viewer. Analysis of the rebuild-per-frame bet is in
[the design document](fairlightui-design.md).

| What | Cost |
| --- | --- |
| Building the compressor document (evaluate, lay out, flatten) | about 250 us |
| Building `swatches/appear.fui` | 1.1 ms |
| A dense document: 512 uilib sliders | about 15.7 ms, some 25 us an instance in evaluation |
| The same shape built in Rust | about 3 ms; the 16.7 ms wall near 2000 sliders |
| A compose-only frame's CPU, `appear` at 660x800 | springs 0.1, glyph cache 0.07, `queue.submit` about 0.6 ms |
| A moving frame's GPU, `appear` | 1.7 ms at 1x, 7.7 ms at 2x |
| Of the GPU, at 2x | deferred the most, then the G-buffer, bloom, the pyramid (0.3 ms) |
| Procedural texture | about 0.25 ms an octave per 1080p of textured pixels; cell patterns a little more |
| A filled path, unbanded | 1.4 ms at 127 segments, 27 ms at 4095 |

The GPU is most of a frame and grows with pixels, since the deferred pass
relights the whole frame whatever moved. Of the CPU, `queue.submit` over some
twenty-five passes is the largest piece; fewer passes, not more caching, is
the lever there. Evaluation is the first cost to watch as documents grow.

## Known gaps and bugs

- **`groove` is an undercut, not a channel**: a bevel sunk so its rim is
  twice as deep as its floor, which reads half raised. `bevel` with a
  negative elevation is what looks inset. Changing it moves the compressor's
  tracks, so it waits for a deliberate decision.
- **Overflow is CSS's**: a column whose content exceeds its box under
  `justify: center` spills out both ends.
- **A `let` is a place in its block**, so adding one while editing moves the
  key and texture seed of every element after it; a reload snaps the
  animator rather than animating that.
- **A fractional column width** varies a column by a pixel, so a coarse bar
  meter may show it, and a fractional box draws one fewer column.
- **Snapshots use `FixedMetrics`.** Anything that hardcodes a metric agrees
  with them and is wrong on screen; ask the engine instead.
- **On a light panel an emitter reads darker than the panel**, since SDR has
  nothing above white; the light scheme's accent is tuned to its own window
  instead.
- **Specular antialiasing's slope factor was set by eye**, and the CPU
  preview has no such term.

## Open questions

- **Overflow policy**: clamp, warn, or leave it CSS's.
- **Where shipped `.fui` lives**: embedded, or resolved against files beside
  the binary (`use "lib:button.fui"`). Undesigned, and a plugin needs an
  answer.
- **`f64` numbers in the language**: every `Value::Num` an `f64`, narrowed at
  the property readers (about 76 sites), measured against evaluation. Not
  wrapping `t` instead, which trades a slow decay for a jump at every wrap.
- **A `for` key reaching component state**: an instance keeps its state under
  its written `id`, which indexes only by number, so reordering a list moves
  state to a neighbour. An id indexed by the key would close it.
- **Smaller ones the check pass left**: whether `theme.X.material` should
  read as `.albedo` and `.emission` do; whether a bare `0` may take its
  position's unit (leaning no); how much to say about a table whose rows have
  different fields.
- **Image primitive**: whether `Cmd::Columns` has retired the need the
  wavetable display had.

## Decisions measured, and ideas rejected

Kept because they still decide things; reasons beyond this are in
[the design document](fairlightui-design.md).

- **What goes in a blended channel must average to something true.** The
  G-buffer is alpha-blended for analytic antialiasing, so it carries a
  material's numbers rather than its id, a grain at double angle, and the
  dim factor as a fraction; an index or a threshold on a blended value made
  rims at every edge, three separate times. The same blending rules out
  bit-packing and integer formats.
- **Outlines rather than an atlas**, because UI sizes are fractional and
  continuous and the material pass wants exact coverage.
- **HarfRust rather than parley**: parley 0.12 would put a second font stack
  in every build and brings system font discovery, which bundled faces exist
  to avoid. Parley remains the candidate for bidi and editing.
- **Bundled fonts**, because layout is computed from metrics and must not
  vary by machine.
- **The full-screen passes run only over what was drawn**, scissored to
  the frame's drawn bounds and bloom's reach, and the deferred pass returns
  early where nothing covers a pixel. Each layer the viewer draws over the
  scene ran the whole pipeline over the whole window; at 3840x2160 on the
  780M a sidebar strip went from about 9 ms to 3.6, an empty layer from 8.5
  to nothing. Pixel-identical, swatches and a blooming emitter alike.
- **A retained frame draws again only what changed**: every host's scene,
  through pixel mode, compares each frame's instances with the last and
  draws the region that differs, grown by how far each pass reads. At
  3840x2160 on the 780M, a frame with nothing changed went from a whole
  frame (10 to 17 ms) to nothing, and one control nudged to about 3 ms
  (`retained_cost`); a transition over the whole scene costs what it did.
  Exact, and tested so.
- **A rect writes emission only where light can be**: one that makes none
  and lies over no earlier emitter leaves the target cleared, which the
  bloom cut then reads cheaply. About 0.2 to 0.5 ms of a 4K frame, most of
  it in the cut; exact. Not on WebGL2, which cannot mask one target alone
  (`INDEPENDENT_BLEND`); there every rect writes, as before.
- **The worst case, `swatches/stress.fui`**: every pixel a surface, every
  surface a layered and textured material, tall and sunk tiles under a low
  key, 288 lamps, decoration over each tile, and with `auto` a wave over
  all of it. At 3840x2160 on the 780M a whole frame is 30 to 40 ms (the
  clocks drift that much between runs), against `library`'s 14: rects about
  15 to 20, deferred 9 to 11, layers 3, bloom 1.6, height 1.5, output 1.1.
  A nudge, kept, is about 5 to 6 ms; a frame where everything moves costs a
  whole one. Taking one thing out at a time (`still, whole`, ms of rects):
  procedural textures are most of the rects pass, 20 to 8 without them, the
  backdrop's noise alone about 7.5 and the pebbles about 7; the layered
  materials, heights, lamps, wells and labels each cost 1 to 4 of the frame.
  The textures were paid for every fragment drawn, and about 84% of the
  backdrop is covered by tiles drawn after it.
- **A rect hidden under a later opaque one is not shaded**: a depth
  prepass draws each opaque rect's index over where it covers whole, and
  the rects and layers passes test against it before shading. Exact (see
  `fairlightui-design.md` §3.3c). At 4K on the 780M, interleaved with the
  build before: `stress` 31 to 38 ms a whole frame went to 26 to 33, its
  rects pass 15 to 20 to 10 to 15; `library` 10.8 to 11.1 to 9.9 to 10.1,
  rects 3.5 to 2.4. Every swatch draws the same pixels as before natively at
  1x and 3x, and in Chromium on WebGPU and WebGL2.
- **Relaxing quality, measured** (4K, 780M; fastest of four whole frames
  interleaved with the exact build; pixels against the exact render at 2x):
  - Shadow march 24 steps to 16: lighting pass 11.1 to 9.6 ms on `stress`,
    8.5 to 7.8 on `library`. Invisible side by side; 1.8% of `stress`'s
    pixels move by more than 2 levels, the worst 45, along shadow edges on
    textured relief. To 12: about 2.3 ms off `stress`, 5% of pixels; to 8:
    about 3.2 ms, 10%, and visible banding in long shadows.
  - Occlusion at 4 or 3 radii rather than 5, or 3 spread wide: no time
    saved within the noise. The pyramid's levels are cheap reads.
  - Texture octaves 5 to 4 or 3, or the finest drawn scale raised from 1
    and 2 px to 2 and 4 or 3 and 6: no clear saving, and the scale change
    moves pixels by up to 104 levels (the relief's normals). Rejected.
  - Shadows at half resolution, prototyped, then kept in the weighted form
    for scale 2 and up (design §3.3c): a pass marches
    once per two by two block from the block's mean height and stores the
    visibility and that height; the deferred pass upsamples. Interleaved,
    deferred plus the new pass, best of five: `stress` 20.7 ms to 14.7,
    `library` 10.9 to 8.8. Upsampled bilinearly, 2.1% of `stress`'s pixels
    move by more than 2 levels (`library` 0.08%, `edges` 0.08%, worst 28);
    weighting the four texels by how near each one's height is to the
    pixel's costs nothing more and brings that to 1.5% (0.08%, 0.06%,
    worst 17). Marching at full resolution where the four heights disagree
    by more than a few pixels costs most of what the half resolution saved
    on `stress`, whose every tile edge is a step, for 1.1% at 6 px. The
    worst single pixels, 56 levels in every mode, are at the feet of label
    glyphs. Kept frames stay exact: the pass runs over the half of `lit`
    grown by a texel, and the retained test passes in every mode. At 1x a
    texel is two logical pixels, wider than a control's contact shadows,
    and three GPU tests of shadow length and contact failed; it is not used
    there. In headless Chromium, on WebGPU and WebGL2 alike, kept frames
    at 2x match the frame drawn whole, and against the build before it
    `library` and `edges` move 0.05% of pixels by more than 2 levels; the
    rule is the fit's scale, not the device's, so `edges` (420 px wide in a
    900 px canvas) takes it at 1x and `stress` (1600 in 1800) does not at 2x.
  - What the rects pass spends, probed with an override constant on its
    pipelines (not kept), best of three to five interleaved, `stress` at 4K
    whole: 24.2 ms as it is; 7.5 with no texture; 5.1 with no profile
    either; 4.5 writing constants; 24.1 with blending off. The texture is
    70% of it, and the targets' traffic is not measurable. By pattern:
    pebbles 9.0 ms (the `well` and `blue_velvet` finishes, about 60% of the
    frame: a three by three cell search and four octaves of noise), noise
    5.6 (the backdrop), streaks and radial streaks about 1.5 each, near the
    noise of the measurement. `library` loses nothing without its texture.
    The backdrop costs that much under tiles that cover nearly all of it
    because an occluder is the box inset by its largest corner and a pixel
    and a half on every side: 47 by 53 of a 62 by 68 tile with 6 px
    corners, 59% of it. Two occluders per rect, a cross inset by the radius
    along one axis each, would cover all but the corners, and stay exact.
  - The cross, done: interleaved, best of three, `stress`'s rects pass 16.3
    to 13.1 ms and the whole frame 31.9 to 28.5, the prepass 0.27 to 0.45;
    `library` 3.33 to 3.27. Every swatch is the same pixels at 1x and 3x,
    and the kept-frame check passes on WebGPU and WebGL2. An arm inset by
    nothing, or a single quad clear of nothing, fails the exactness test.
  - The pebble texture, taken apart on a swatch that is one pebbled velvet
    over the whole frame (4K, the rects pass 12.7 to 14.8 ms between runs,
    3.3 with the pebbles off). The three by three cell search costs about
    what one octave of noise does; the octaves of noise over the cells
    cost about 1.5 ms each, three of them drawn at a 4 px cell; a cheaper
    hash was within the noise of the measurement; the exact skipping of
    corner cells that cannot be nearer was slower than searching them. The
    rect shader is about 6,400 instructions at 128 VGPRs, 8 waves a SIMD,
    whatever the pebbles do. Kept: a texture with no tone and no gloss
    draws only the octaves that have relief, since the tone of the rest was
    multiplied by zero. The same pixels everywhere; median of six
    interleaved, the pebble swatch's rects 14.4 to 12.8 ms and `stress`'s
    17.7 to 16.4. Not done, since they change the pattern: fewer octaves
    over the cells (two fewer saved 3.1 ms of the pebble swatch's 12.7).
  - The 780M's clocks moved the same scene from 12 to 17 ms between runs
    here, so a saving under a millisecond needs many interleaved runs to
    show.
- **Kept frames checked on the web and Android**: every swatch, driven by
  clicks in headless Chromium on WebGPU (1x, 2x) and WebGL2, matches the
  same frame drawn whole after a resize; on the emulator the GPU tests pass
  on lavapipe and the library app, tapped, matches itself after a rotation.
  See [the web host](web.md#checking-a-kept-frame-in-the-browser).
- **Pooling render targets** took a one-rect frame at 1800x1120 from 18.4 to
  7.6 ms; allocation had been most of the frame.
- **Rejected:** keeping `lit` rather than the finished frame, and putting it
  through the output transform as pixel mode places it, to save the output
  pass. The placing pass then tone-maps and dithers every pixel of every
  frame where it had copied them: a still frame at 3840x2160 went from 0.7
  to 1.6 ms, and the frames that changed gained a few tenths at most.
- **Rejected:** the shadow at half resolution as first tried (texture cache
  locality made it no faster; the later version above measured faster and
  was kept); merging the pyramid and bloom chains into compute (the tail
  passes are a few percent); skipping bloom from the CPU when nothing emits
  (specular glints bloom too); a true spherical cap for `dome` (it loses the
  rim highlight shallow knobs read by, so the rim angle became a parameter);
  the controls swatch's 30-degree key (it all but hid a grain); a black flag
  in the studio; Neubelt and Pettineo's sheen visibility (5.5 times the
  light at grazing); folding `dim` into albedo (wrong by up to half on dark
  panels); a per-field tri-state for the sidebar's rig; CSS grid, for now.
- **Bloom at diffuse white**, because `albedo` cannot exceed 0.9, so only
  light blooms; and before the output transform, so it is tone mapped with
  everything else.

## What stands between this and a plugin

1. **synth4's side of the window.** `gui.rs` calling `fairlightui-baseview`
   instead of Slint, on crates.io baseview, since a git baseview and a
   crates.io one are different crates to Cargo. `Window::resize` from
   CLAP's `gui.set_size`.
2. **Shipping the documents.** A document read from disk finds the prelude
   at `FAIRLIGHTUI_PRELUDE` or in the checkout the crate was built from, and
   `use` names a file on disk. A host with no checkout can read a document
   from a `Bundle` instead (`Document::open_in`): files held in memory, with
   the prelude embedded, and `DocumentApp::new` takes a document read from
   one. Nothing yet makes a plugin's bundle from its documents at build
   time.
3. **The CLAP adapter.** `Begin`/`End` should map to
   `begin_gesture`/`end_gesture` and nothing consumes them, so a host cannot
   record automation from the UI. Small and specified.
4. **Writing a document's model from the plugin's other threads** is
   built, but for the audio thread: every host makes the app with a `Link`
   to its build thread, another thread sends on it, and a controller hears
   the message in `Controller::message`, after which a frame is built.
   Left: the audio thread, which may not send, and wants atomics a ticking
   controller reads.
5. **The compressor's CONFIG and FX tabs** are buttons with nothing behind
   them; those views are further grids of sliders, and mechanical.

## Next, after the plugin

Roughly in order of what each unblocks:

- **Virtualization**, on the scrolling that is built, which unblocks
  `synth4-wt-app` and the sample browser.
- **Keyboard focus beyond text fields, and the rest of text input**
  ([text entry](text-entry.md)), then double-click to default and
  arrow-key increment.
- **An image primitive**, if columns have not retired the need.
- **Generative benchmarks**, per the roadmap, and the GPU work they point at:
  fewer passes per frame, cheaper deferred lighting at 2x.
- **The viewer's leftovers**: the G-buffer channel inspector, hover feedback,
  a PNG with the sidebar.
- **The language, once something asks**: drawing a document that will not
  parse; one salsa database across reloads (parsing the nonogram is 0.6 ms
  against a 1.5 ms frame, so this is about scale); components local to a
  file; namespaced materials; a component control taking the instance's own
  id; the last defaults out of Rust (an omitted `materials` field's values in
  `doc.rs`, and `schema::LIGHTING`'s copy of the prelude's rig, held equal
  by test).
- **Rendering**: banded fills (a 2D tile grid), miter and bevel
  joins, periodic textures (knurling, ribs, grilles), crackle, local
  illumination from emitters, reduced motion.
