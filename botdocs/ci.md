# Continuous Integration

What `.github/workflows/ci.yml` runs, and on what. It runs on every push to
master, on pull requests, and by hand from the Actions tab.

| Job | Runner | What |
|-----|--------|------|
| `test` | Linux, macOS, Windows | `cargo test --all`, which is `just test` |
| `formal` | Linux | `just test-formal 0 1000`: the Lean proofs and the oracle |
| `web` | Linux | the web host built for `wasm32-unknown-unknown` |
| `cross-windows` | Linux | `just cross`: everything built for `x86_64-pc-windows-gnu` |
| `emacs mode` | Linux | `just test-mode` |

## Windows and graphics

The window and GPU tests skip, saying so, where there is no display or no
adapter. On the Linux runner the job installs Xvfb and Mesa's lavapipe so
that they run: the shutdown tests start `xvfb-run` themselves, and wgpu
draws with lavapipe. Neither winit nor baseview links X at build time; they
load the X and xkbcommon libraries when they run, so only the runtime
packages are installed.

The baseview tests read `DISPLAY` and the job sets none, so they skip in the
main test step as they do in `just test`. A step after it runs them under
`xvfb-run`, one thread at a time, as `just test-plugin-window` does. They
compare a window's frame with an image drawn on the same adapter, which on
the runner is lavapipe for both.

What the macOS and Windows runners give wgpu is up to GitHub's images: the
macOS runner has Metal, and Windows has WARP through DX12. Either may run
render tests the Linux runner's lavapipe does not, and disagree with them at
the edges of a tolerance.

The native Windows job builds with the MSVC ABI, which the tree does not
otherwise use (see [Cross-compiling to Windows](windows-cross.md)); the
`cross-windows` job covers the gnu ABI that `just cross` builds.

## The Lean job

Elan is installed by its script and fetches the version `formal/lean-toolchain`
pins. The toolchain and `formal/.lake` are cached on the toolchain, the
lakefile and the Lean sources, so a change to a proof rebuilds only what it
touches. A thousand oracle seeds take about ten seconds; the build is most of
the job.
