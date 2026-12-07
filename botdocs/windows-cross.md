# Cross-compiling to Windows

Windows is where the HDR output path can be tested: it is the one platform
where wgpu reports the display and offers scRGB, and no Linux machine used for
development can show HDR (`botdocs/hdr-primer.md` §6). So the toolkit is
cross-built from Linux with the gnu ABI and run on a Windows HDR panel.

```
just cross                  # the whole workspace, for x86_64-pc-windows-gnu
just cross release          # the same, optimised, in target/x86_64-pc-windows-gnu/release
just view-win doc.fui       # build the viewer and run it, with any of its flags
```

`view-win` runs the `.exe` directly, so it only works from a shell on the WSL
host, where interop hands `.exe` files to Windows. The sandbox containers build
but cannot run it.

## The toolchain

One package and one target. The gnu ABI needs no linker configuration, no SDK
download and no shims; rustc finds `x86_64-w64-mingw32-gcc` itself.

```
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
```

Both halves of `mingw-w64` are needed. The C compiler builds `blake3`, reached
through `rmx`. The binutils supply `x86_64-w64-mingw32-dlltool`, which builds
the import libraries `windows-sys` needs; without it everything that reaches
the Windows API — winit, wgpu's DX12 backend — fails with
`error calling dlltool`. The metapackage pulls in
`binutils-mingw-w64-x86-64`; a bare `gcc-mingw-w64-x86-64` does not guarantee
it.

The sandbox image has all of this (and `file`, to check the result is a PE).
It has no MSVC toolchain, and nothing in the dependency graph wants one: DX12
through windows-rs works on gnu and the rest is pure Rust. If a shipped build
ever must match the MSVC ABI, that is `x86_64-pc-windows-msvc` plus
`cargo-xwin`, `lld-link` and `llvm-lib`; xwin downloads about 1.1 GB of CRT and
SDK into `~/.cache/cargo-xwin`, under a Microsoft licence it asks you to accept.

Do not add wine. HDR needs a real D3D12 swapchain on a real panel; build in the
container, run on Windows.

## The binary

`just cross` builds `fairlightui-view.exe`, and `fairlightui.exe`, the CLI —
though the CLI has gained the site generator, and megaspace-pipeliner with it,
since a workspace cross-build was last confirmed. `-p fairlightui-view` is the
part that matters.

The viewer is a console-subsystem binary, so Windows opens a console beside the
window, which is where its startup report goes: window size and scale, adapter,
`DisplayInfo`, surface format and colour space, output transform and
diffuse-white scale.

mingw debug info is enormous: the dev viewer has measured over ten times the
size of an MSVC build of the same code. Build `--release` if that is in the way.

**Files read from the source tree.** Four paths are compiled in with
`env!("CARGO_MANIFEST_DIR")`, so a cross-built binary holds Linux paths:

| file | read by | override |
| --- | --- | --- |
| `uilib/prelude.fui` | every `.fui` document | `FAIRLIGHTUI_PRELUDE` |
| `crates/fairlightui-view/src/inspector.fui` | the viewer's sidebar, on by default | none; `--no-inspector` skips it |
| `crates/fairlightui-view/src/browser.fui` | the viewer's browser, opened with the sidebar | none; `--no-inspector` skips it |
| `crates/fairlightui-lang/examples/compressor.fui` | the compressor demo and tests | none |

Whether these resolve on Windows is untested. A rooted path resolves against the
current directory's root, which for a process started from the checkout in WSL
is the `\\wsl.localhost\<distro>` share, so they may well. If they do not, point
the prelude at a path Windows can read and forward the variable across interop,
which passes only what `WSLENV` names:

```
WSLENV=FAIRLIGHTUI_PRELUDE FAIRLIGHTUI_PRELUDE=uilib/prelude.fui just view-win --no-inspector doc.fui
```

A sidebar or browser that cannot be read exits the viewer with the error.

## Opening on the HDR display

Windows has no per-application setting for which display a window opens on,
only which is *primary*, so on a mixed SDR/HDR desktop a window lands on the
SDR one. Dragging it across works — a move re-queries the display and
reconfigures the swapchain — but is not a way to start.

`--display SPEC` takes an index or any part of the monitor's name, defaulting to
`FAIRLIGHTUI_DISPLAY`. Set the variable once on the machine; forward it with
`WSLENV` if it is set in the WSL shell rather than on the Windows side.

```
FAIRLIGHTUI_DISPLAY=DISPLAY2 just view-win doc.fui
just view-win --display list doc.fui     # report the displays and exit
```

`list` (or `?`) is answered once the event loop is running, since monitors come
from it — so the viewer still needs a file argument, and builds the document
and sidebar, before it lists and exits. A spec matching nothing warns, lists,
and opens where the OS wanted, so an unplugged monitor does not stop the
program. Names on Windows are the adapter and output (`\\.\DISPLAY2`), not
anything on the bezel, hence the case-insensitive substring match. Making the
HDR panel primary in Settings also works, and moves every other window too.

Positioning is honoured on Windows and X11 and ignored on Wayland.

## What to try when it looks wrong

`--sdr` forces the SDR surface and transform: it says whether the fault is the
colour or the surface. The startup report says what was chosen; on an HDR
display in HDR mode expect `Rgba16Float` in `ExtendedSrgbLinear`, an
`Hdr { headroom }` transform, and diffuse white at `sdr_white_nits / 80`.

A brightness-slider change with the window stationary is not picked up; move or
resize the window to re-query.

## Status

- The gnu cross-build has worked in the sandbox from cold, producing a PE32+
  console executable; not re-run for this revision. The package set on the WSL host itself has not been
  confirmed since `dlltool` was found missing there.
- The viewer has run on Windows and shown the HDR path on an HDR panel. Nobody
  has judged whether it looks right, nothing covers it in tests, and nothing has
  been run on Windows since the document language and the sidebar took over the
  viewer.
- wgpu writes no HDR metadata.

One trap worth remembering, because it is invisible on Linux: a Windows build
failing inside `wgpu-hal`'s dx12 backend with "multiple different versions of
crate `windows`" is a stale lockfile, not an ABI problem — the last time, a
`gpu-allocator` built against an older `windows`. `cargo update -p` the crate
holding the old version.
