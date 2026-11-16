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
