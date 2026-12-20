# Continuous Integration

What `.github/workflows/ci.yml` runs, and on what. It runs on every push to
master, on pull requests, and by hand from the Actions tab.

| Job | Runner | What |
|-----|--------|------|
| `test` | Linux, macOS, Windows | `cargo test --all`, which is `just test` |
| `rt` | Linux | `just test-rt`: `fairlightui-rt` under loom, Miri and ThreadSanitizer; see [the real-time channels](rt.md) |
| `buffer` | Linux | `just test-buffer`: `fairlightui-sumtree` and `fairlightui-buffer` against crop at small sizes, under Miri and ThreadSanitizer, and fuzzed for a minute; see [the code editor's plan](plan-code-editor.md) |
| `formal` | Linux | `just test-formal 0 1000`: the Lean proofs and the oracle |
| `formal (long)` | Linux | nightly, its own workflow: ten thousand more oracle seeds |
| `web` | Linux | the web host built for `wasm32-unknown-unknown` |
| `cross-windows` | Linux | `just cross`: everything built for `x86_64-pc-windows-gnu` |
| `check-apple` | Linux | `just check-apple`: the Rust type-checked for macOS and iOS; see [macOS and iOS](apple.md) |
| `ios` | macOS | everything but the plugin-window host built and linked for `aarch64-apple-ios` |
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

On macOS the viewer's shutdown tests open their windows on the runner's
window server, which a Mac always has. The plugin-window tests still skip
there: AppKit opens windows only on the main thread, and libtest runs no
test on it. See [macOS and iOS](apple.md).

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
touches. A thousand oracle seeds take some minutes, and a build that the
cache does not hold most of the rest.

`just test` ends with the same tests at fifty seeds where Lean is installed
(`just test-formal-short`), and says it skipped them where it is not. CI's
`test` job runs `cargo test` itself, not `just test`, so it does not ask them
twice.

## The long Lean job

`.github/workflows/formal-long.yml` runs at 05:17 UTC each night and by hand
from the Actions tab, where its first seed and count can be given. It asks
ten thousand seeds by default, from `1000 + run number × count`, so each night
starts past the per-push job's thousand and past every earlier night's. A
question that fails says its seed, which `just test-formal SEED 1` asks
again. The tests ask fifty seeds at a time and drop them before the next
(`ask_seeds`), so a run's length costs no memory. It shares the per-push
job's Lean cache, and stops at 180 minutes.
