# Running the viewer from an agent session

The sandbox forwards the user's Wayland connection: `WAYLAND_DISPLAY` is set
and points at the desktop they are sitting in front of. **Any window an agent
opens appears on the user's screen.** A sweep over forty documents that opened
a window for each did exactly that, mid-session.

So, from an agent session:

- **To ask whether a document is fine, use `--check`.** It loads the file,
  builds one frame, prints every warning and error, and exits non-zero if there
  were any. No window and no GPU, and fast enough to run over every document
  in the tree:

  ```sh
  for f in $(fd -e fui . swatches crates uilib -E prelude.fui); do
    env -u WAYLAND_DISPLAY -u DISPLAY target/debug/fairlightui-view "$f" --check >/dev/null || echo "== $f"
  done
  ```

- **To look at one, use `--png FILE`.** It renders off-screen and exits before
  any window is made, and holds the scene alone, with no sidebar. `--zoom N`
  draws it again at N times the size; `--pixels --zoom N` enlarges the 1:1
  render instead, for counting what an edge actually holds.

- **Run every viewer command, and anything else that might open a window,
  under `env -u WAYLAND_DISPLAY -u DISPLAY`.** With both unset a window that
  should not have opened fails at once instead of appearing on the desktop.
  `DISPLAY` is usually empty in the sandbox already, but a session launched
  differently may forward X11 too, and unsetting it costs nothing. The test
  suite is run this way for the same reason:
  `env -u WAYLAND_DISPLAY -u DISPLAY cargo test --all`.

- **When a real window is the point** -- a screenshot of the sidebar, a
  shutdown test -- run it under a virtual X server, `xvfb-run -a …`, never on
  the forwarded session. `just test-window` is the exception that uses the
  real one, and only the user runs it.

A flag that takes a value now refuses to run without one: `--dump` with
nothing after it is an error rather than a window. That was how the forty
windows happened, and `tests/host.rs` holds it.

## The GPU, from a sandbox

On the native Linux host (an AMD Radeon 780M at the time of writing) the
sandbox is given `/dev/dri/renderD128`, readable and writable by everyone,
and Mesa's RADV is installed, so **offscreen rendering is on the hardware**:
`--png`, the GPU tests and the benchmarks all pick
`Vulkan AMD Radeon 780M Graphics (RADV PHOENIX)`. `fairlightui-view --caps`
lists the adapters and says which was chosen.

A **window** is a different matter. Under `xvfb-run` there is no DRI3 to
present through, so a window renders on llvmpipe, which is fine for a
screenshot of the layout and useless for timing. `eglinfo` reports failure
for the same sandbox reason, opening the card node rather than the render
node, and says nothing about what wgpu can use.

To compare revisions, build each in a throwaway worktree with its own target
directory and run them interleaved, since the integrated GPU's clocks move
with whatever the desktop is doing:

```sh
git worktree add --detach /tmp/bench/REV REV
(cd /tmp/bench/REV && CARGO_TARGET_DIR=/tmp/bench/target-REV \
  cargo build --release -p fairlightui-gpu --example stage_cost)
/tmp/bench/target-REV/release/examples/stage_cost 3840 2160
```

At 1800x1120 run-to-run noise is about half a millisecond, as large as the
differences worth measuring; at 3840x2160 the lighting pass dominates, and
the median of seven interleaved rounds separates changes of a tenth of a
millisecond. The timing is wall clock with a GPU sync per frame, so it
includes submission; there are no timestamp queries yet.

For where a live frame goes rather than a fixed scene, `--timing` on the
viewer itself prints a stage-by-stage breakdown every two seconds (see the
progress log's "`--timing`: where a frame goes"). Not under Xvfb, though: it
has no DRI3, so Mesa presents from llvmpipe and the GPU line is a CPU's. The
sandbox does have the GPU (`--caps` lists it), only not for a window, so from
an agent session time the same frames offscreen:

```sh
cargo run --release -p fairlightui-view --example motion_cost -- swatches/appear.fui [W H]
```
