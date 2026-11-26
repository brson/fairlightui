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
| `--layers MASK` | the six shading switches: `100000` is the key light alone |
| `--view height` | the elevation field as a ramp with contours, not the picture |
| `--rig K=V,...` | rig fields by their `lighting` names, as PRINT RIG writes them |
| `--dump FILE` | write the scene as a `.flui`, exit |
| `--caps` | list the graphics adapters and say which was chosen |

Every demo built on `fairlightui_view::run` takes the same flags, and most
take environment variables for their starting state; see the
[demos](fairlightui-demos.md). For a demo, `--check` builds one frame and
exits 0 whatever happened, so read what it printed.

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
```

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
