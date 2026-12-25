# Running the viewer from an agent session

The sandbox forwards the user's Wayland connection: `WAYLAND_DISPLAY` is set
and points at the desktop they are sitting at. **Any window an agent opens
appears on the user's screen.** Nothing an agent needs from the viewer needs a
window.

## The rules

- **Run every viewer command, and anything else that might open a window,
  under `env -u WAYLAND_DISPLAY -u DISPLAY`.** With both unset, a window that
  should not open fails at once instead of appearing on the desktop. The test
  suite too: `env -u WAYLAND_DISPLAY -u DISPLAY cargo test --all`.
- **To ask whether a document is fine, use `--check`.** It loads the file,
  builds one frame in each scheme, prints every warning and error, and exits
  non-zero if there were any. No window, no GPU.
- **To look at one, use `--png FILE`.** It renders offscreen and exits before
  any window exists, and draws the scene alone, with no sidebar. It is
  undithered where a window is dithered, so a band a level apart in the
  darks shows in the PNG that the window hides.
- **When a real window is the point** -- a screenshot of the sidebar -- run it
  under a virtual X server, `env -u WAYLAND_DISPLAY xvfb-run -a ...`. Winit
  prefers Wayland whenever `WAYLAND_DISPLAY` is set, so `xvfb-run` alone still
  opens on the desktop.
- **Never run `just test-window`, `just view`, `just view-bare`,
  `just view-doc` or `just meter`.** They are for the user, on the real
  display.

A flag missing its value is an error, not a skipped flag, so a trailing
`--png` or `--dump` cannot fall through to opening a window.

## The useful flags

The binary is `target/debug/fairlightui-view`; `--help` lists everything.

| flag | what |
| --- | --- |
| `--check` | load, build a frame per scheme, report, exit 0 or 1 |
| `--png FILE` | render one frame to a PNG, exit |
| `--zoom N` | with `--png`, draw it again at N times the size |
| `--pixels` | with `--zoom`, enlarge the 1:1 render instead, for counting what an edge holds |
| `--size WxH` | render at exactly this size, letterboxed |
| `--scheme light\|dark` | a PNG is dark without it |
| `--text-scale N` | what `text_scale` reads; one without it |
| `--layers MASK` | the six shading switches: `100000` is the key light alone |
| `--view height` | the elevation field as a ramp with contours, not the picture |
| `--rig K=V,...` | rig fields by their `lighting` names, as `P` prints them |
| `--dump FILE` | write the scene as a `.flui`, exit |
| `--caps` | list the graphics adapters and say which was chosen |

Every demo built on `fairlightui_view::run` takes the same flags, and most
take environment variables for their starting state; see the
[demos](fairlightui-demos.md). For a demo, `--check` builds a frame in each
scheme and exits 1 if the demo reported a fault, as it does for a `.fui`; a
demo that reports nothing passes whatever it drew, so read what it printed.

```sh
V="env -u WAYLAND_DISPLAY -u DISPLAY target/debug/fairlightui-view"
$V uilib/knob.fui --check
$V uilib/knob.fui --png /tmp/knob.png --zoom 3
$V swatches/edges.fui --png /tmp/heights.png --view height --zoom 4
$V swatches/controls.fui --png /tmp/light.png --scheme light --layers 100000
env -u WAYLAND_DISPLAY -u DISPLAY SHOWCASE_PAGE=2 \
  cargo run -q -p fairlightui-view --example showcase -- --png /tmp/s.png
```

Checking every document in the tree takes seconds:

```sh
for f in $(fd -e fui . swatches crates uilib -E prelude.fui); do
  env -u WAYLAND_DISPLAY -u DISPLAY target/debug/fairlightui-view "$f" --check >/dev/null 2>&1 || echo "== $f"
done
```

## Driving a window under Xvfb

To check something that only a window shows -- routing between the panels,
a drag that leaves one, a frame held for an answer -- drive the viewer with
synthetic input on a virtual X server and look at screenshots.

- **Give the screen room**: `xvfb-run -a -s "-screen 0 1400x900x24" ...`;
  the default screen is smaller than the viewer with its panels.
- **Input**: XTest through `python-xlib`
  (`uv run --with python-xlib python script.py`), `xtest.fake_input` for
  `MotionNotify`, `ButtonPress` and `ButtonRelease`, and for key presses.
  There is no window manager, so **keys go nowhere until the window is given
  the focus** with `set_input_focus` on the viewable top-level window. A
  drag is a press, a run of small moves with a short sleep between, and a
  release, or the router sees a jump rather than a drag.
- **Screenshots**: `import -window root shot.png` (ImageMagick), then read
  the PNG. The window opens at the screen's top left; the sidebar's left
  edge is at the window's width less the sidebar's width.
- **Timing**: llvmpipe takes a few hundred milliseconds a frame with the
  panels open, so sleep a second or two before a screenshot, and expect one
  taken too soon to show a frame half updated -- a panel at its old width,
  a tab not yet lit -- rather than a bug. Comparing a latency against the
  previous commit's binary, built side by side, tells a regression from
  llvmpipe's spread, which is a few hundred milliseconds.
- **The element page writes files when committed**: a slider dragged on a
  picked surface drafts an edit of the literal in the document or in
  `uilib/prelude.fui`, and COMMIT writes it. Restore it with `git checkout`
  afterwards.
- `pkill -f` on the viewer's name also matches the shell running the
  script; kill the background job by `%1` or its pid instead.
- **A black screen** in every screenshot, with the log naming a hardware
  adapter rather than llvmpipe, means `WAYLAND_DISPLAY` was left set: the
  window opened on the host's compositor, not on Xvfb. Every `xvfb-run`
  that opens a window needs `env -u WAYLAND_DISPLAY` in front of it.

## The GPU, from a sandbox

On the native Linux host the sandbox is given a DRM render node and Mesa's
RADV, so **offscreen rendering is on the hardware**: `--png`, the GPU tests
and the benchmarks all pick the Radeon 780M. `--caps` lists the adapters and
says which was chosen.

A **window** is not. Under `xvfb-run` there is no DRI3 to present through, so
a window renders on llvmpipe: fine for a screenshot of the layout, useless for
timing. For the same reason `--timing`, which times a live window, measures a
CPU under Xvfb. Time the same frames offscreen instead:

```sh
cargo run --release -p fairlightui-view --example motion_cost -- swatches/appear.fui [W H]
cargo run --release -p fairlightui-gpu --example stage_cost [W H]
cargo run --release -p fairlightui-view --example retained_cost [DOC] [W H]
```

`retained_cost` times the viewer's retained frames against frames drawn
whole: still, one control nudged, and a transition. `swatches/stress.fui` is
the worst frame there is to give it: see its header.

To compare revisions, build each in a throwaway worktree with its own target
directory, and run them interleaved, since the integrated GPU's clocks move
with whatever the desktop is doing:

```sh
git worktree add --detach /tmp/bench/REV REV
(cd /tmp/bench/REV && CARGO_TARGET_DIR=/tmp/bench/target-REV \
  cargo build --release -p fairlightui-gpu --example stage_cost)
/tmp/bench/target-REV/release/examples/stage_cost 3840 2160
```

At 1800x1120 run-to-run noise is about half a millisecond, as large as the
differences worth measuring. At 3840x2160 the lighting pass dominates, and the
median of seven interleaved rounds separates changes of a tenth of a
millisecond. The timing is wall clock with a GPU sync per frame, so it
includes submission.

## Startup time

Once the first frame is presented, the viewer prints how long each step to it
took, each counted from the step before:

```
startup: event loop 67ms, window 10ms, adapter 155ms, display 2ms, renderer 93ms, swapchain 180ms, first frame 45ms, total ...
```

The window is made hidden and shown once the first frame has been tried, so
nobody watches it stand empty; the steps after `window` are how long it takes
to appear. Release figures on Windows with an RTX 3060 Ti on Vulkan, and what
was learned getting them there:

- `adapter` includes making the instance, and is mostly the Vulkan loader
  and drivers, about 140ms. Implicit layers, which other programs install
  into every Vulkan process, cost nothing measurable (`VK_LOADER_DEBUG=layer`
  lists them, `VK_LOADER_LAYERS_DISABLE='~implicit~'` turns them off; pass
  either through `WSLENV`), and nor did the AMD iGPU's driver beside
  NVIDIA's.
- GL is left out of the instance unless nothing else has hardware
  (`connect_surface` in `fairlightui-gpu`): bringing it up cost 45ms, for
  nothing, when Vulkan had the GPU.
- `best_adapter` stops asking backends once none left could beat what it
  has, so a Vulkan machine never asks DX12, which took 200ms to list its
  adapters.
- `renderer` was 2.6s in a debug build until the DFG and sheen tables stopped
  being integrated at startup; they are data in
  `fairlightui-core/src/lighting/tables.rs` now. Naga is not the cost: the
  whole shader parses, validates and writes SPIR-V in about 65ms in debug.
  The rest is the device, about 80ms, and pipelines the driver has cached.
- `swapchain` is NVIDIA's Vulkan creating the swapchain, about 180ms, in SDR
  as in HDR. The sliced GPU wait in front of `configure` is 1ms of it.
- DX12 (`WGPU_BACKEND=dx12`) makes its swapchain in 5ms, but lists adapters
  in 235ms and compiles the shader with FXC in 2s, uncached, so Vulkan is
  the faster start.
