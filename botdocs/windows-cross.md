# Cross-compiling to Windows

Written 2026-09-03. The toolkit has an HDR output path and this machine cannot
show it, so testing it means a Windows binary on a Windows HDR panel. For the
Linux-side GPU story -- why WSL renders in software until told otherwise -- see
`botdocs/wsl-gpu.md`; for what HDR means and how the platforms differ, see
`botdocs/hdr-primer.md`.

"Linux has no HDR" was the original premise here and it is now out of date as a
general claim: the Wayland colour-management protocol is upstream, Mesa wired it
into the Vulkan WSI in 25.1, and KWin and GNOME support it. It remains true for
*this* configuration, twice over. wgpu's GL backend reports sRGB and nothing
else, and we reach the GPU through Mesa's d3d12 driver on the GL path; WSLg
composites through Weston and RDP and implements none of the protocol. Either
fact alone rules it out, so the Windows plan is unchanged.

The short version, from the WSL host's shell:

```
just cross                        # the whole workspace, for Windows
just view-win doc.fui             # build the viewer and run it, with any of its flags
```

The binary asks for HDR where the display has headroom; see "The binary asks
for HDR now" below for what that means and how far it has been checked.

## On the WSL host

One package and one target. The gnu ABI needs no linker configuration, no SDK
download, and no shims:

```
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build -p fairlightui-view --target x86_64-pc-windows-gnu
```

rustc finds `x86_64-w64-mingw32-gcc` by itself. The C compiler is not
incidental: `blake3` builds C and is reached by the Windows build (through
rustmax, which the document language's parser depends on), so a target without
one fails partway through.

Install the `mingw-w64` metapackage rather than picking gcc out of it. The
binutils half matters as much as the compiler:

```
error: error calling dlltool 'x86_64-w64-mingw32-dlltool': No such file or directory
error: could not compile `windows-sys`
```

`dlltool` builds the import libraries `windows-sys` needs, so everything that
reaches the Windows API -- winit, wgpu's DX12 backend -- stops there. It comes
from `binutils-mingw-w64-x86-64`, which the metapackage pulls in and a bare
`gcc-mingw-w64-x86-64` does not guarantee.

Nothing in the dependency graph argues for the MSVC ABI. DX12 through
windows-rs works on gnu, and everything else is pure Rust. `--workspace`
crosses as well (`just cross`), giving `fairlightui.exe`, the placeholder
command-line binary, alongside the viewer.

Two things about the artifact. It is a console subsystem binary, so Windows
opens a console alongside the window -- which is what you want while the host
still prints its adapter and surface report to stdout. And mingw debug info is
enormous: the viewer is 254 MB at `--dev` against 19 MB for the same binary
built for MSVC. Build `--release` if the size is in the way.

Run the result straight from the WSL shell -- interop hands `.exe` files to
Windows, and `target/` is a path Windows can reach:

```
./target/x86_64-pc-windows-gnu/debug/fairlightui-view.exe
```

`just view-win` is those two steps in one, and passes its arguments through.

**The prelude is a caution here, untested.** Every document is evaluated over
`uilib/prelude.fui`, which is read from disk: from `FAIRLIGHTUI_PRELUDE` if it
is set, otherwise from the source tree the language crate was built from, a
path compiled in with `env!("CARGO_MANIFEST_DIR")`. Cross-built in WSL, that is
a Linux path (`/home/…/uilib/prelude.fui`), which a Windows process cannot
open. If a document will not load on Windows, point the variable at the
prelude with a path Windows can read, and forward it across the interop
boundary, which passes only the variables `WSLENV` names:

```
WSLENV=FAIRLIGHTUI_PRELUDE FAIRLIGHTUI_PRELUDE=uilib/prelude.fui just view-win doc.fui
```

The relative path resolves against the working directory, which interop maps
to the checkout's `\\wsl.localhost\…` share. The same forwarding applies to
`FAIRLIGHTUI_DISPLAY` below when it is set in the WSL shell rather than on the
Windows side.

## In the sandbox container

The image carries the gnu toolchain as of 2026-09-03, and the plain
`cargo build --target x86_64-pc-windows-gnu` above works in it unchanged. What
was added, for the record:

```dockerfile
RUN apt-get update && apt-get install -y --no-install-recommends \
        mingw-w64 \
        file \
    && rm -rf /var/lib/apt/lists/*
```

plus `rustup target add x86_64-pc-windows-gnu` as the rust user. That is the
whole of it, and it matches what the host does. The image has no apt lists of
its own, which is why the layer updates first.

The MSVC ABI is *not* installed: no lld, no llvm-lib, no clang-cl. Add it only
if a shipped Windows build needs to match that ABI:

```dockerfile
RUN apt-get update && apt-get install -y --no-install-recommends \
        lld llvm \
    && rm -rf /var/lib/apt/lists/* \
    && ln -sf /usr/bin/clang /usr/bin/clang-cl
```

with `rustup target add x86_64-pc-windows-msvc` and `cargo install cargo-xwin`.
The symlink is needed because Ubuntu's clang package ships no `clang-cl`; clang
selects its MSVC driver mode from argv[0], so a name is enough. `cargo-xwin`
fetches the CRT and Windows SDK into `~/.cache/cargo-xwin`, which measured
1.1 GB, under a Microsoft licence it asks you to accept. Pre-warm it in the
image or mount it, or every container pays that download again.

Do not add wine. The goal is HDR, which needs a real D3D12 swapchain on a real
panel, and the container has neither `/dev/dxg` nor `/dev/dri` -- a Windows
binary is no more runnable there than a Linux one. Build in the container, run
on Windows.

## Without root, in a container you cannot rebuild

This works entirely at user level and is what proved the toolchain: it produced
a 19 MB PE (`MZ`, `PE\0\0`, machine 0x8664). mingw is not an option here
because installing it needs root, so this is the MSVC path with the missing
LLVM tools stood up out of the `rust-lld` that ships inside the rustup
toolchain.

```
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin
```

`~/.local` is read-only, so the shims go somewhere writable:

```
RL="$HOME/.rustup/toolchains/stable-x86_64-unknown-linux-gnu/lib/rustlib/x86_64-unknown-linux-gnu/bin/rust-lld"
mkdir -p /tmp/winbin
ln -s "$RL" /tmp/winbin/lld-link
printf '#!/bin/sh\nexec clang --driver-mode=cl "$@"\n' > /tmp/winbin/clang-cl
printf '#!/bin/sh\nexec "%s" -flavor link /lib "$@"\n' "$RL" > /tmp/winbin/llvm-lib
chmod +x /tmp/winbin/clang-cl /tmp/winbin/llvm-lib

PATH=/tmp/winbin:$PATH cargo xwin build -p fairlightui-view --target x86_64-pc-windows-msvc
```

`lld-link` must be a symlink rather than a wrapper script: lld picks its flavor
from argv[0], and a script that passes `-flavor link` gets the flavor from the
name anyway and then reads `link` as an input file.

`/tmp/winbin` and the xwin cache do not survive the container.

## The binary asks for HDR now

As of 2026-09-05 the viewer queries the display, picks an extended-linear
surface where there is headroom worth the bandwidth, drives the transform from
what it finds, and lifts diffuse white to the user's setting. It has been on
an HDR panel -- dragging the window onto one is how the HDR path was first
seen -- but nobody has yet judged whether the result *looks* right.
`botdocs/hdr-primer.md` §8 has the shape of what was built and what is still
open; the rest of this section is the wgpu-30 background it was built on.

`--sdr` forces the old path, which is the first thing to reach for if something
looks wrong: it says whether the fault is the colour or the surface.

### Opening on the HDR display

Windows has no per-application setting for which display a window opens on. It
knows only which display is *primary*, so on a mixed SDR/HDR desktop a window
lands on the SDR one and has to be dragged. Dragging does work -- the move
re-queries the display and reconfigures the swapchain, which is how the HDR path
was first seen -- but it is not a way to start.

`--display SPEC` takes an index or any part of the monitor's name, and defaults
to `FAIRLIGHTUI_DISPLAY`. That variable is where the machine-specific answer
belongs: set it once and every host built on `fairlightui-view` obeys it,
with nothing about this desk compiled into anything.

```
FAIRLIGHTUI_DISPLAY=DISPLAY2 just view-win
just view-win --display list     # report the displays and exit
```

`list` (or `?`) reports and exits. It cannot be a flag beside `--caps` because
monitors come from a running event loop, so it is a spec that the window setup
answers before opening anything. A spec that matches nothing is *not* fatal: it
warns, lists, and opens where the OS wanted, because the usual source is the
environment variable and a monitor unplugged for the afternoon should not stop
the program starting.

Names on Windows are the adapter and output (`\\.\DISPLAY2`), not anything
printed on the bezel, which is why matching is case-insensitive and on a
substring. The other answer, with no code at all, is to make the HDR panel
primary in Settings -- correct, and it moves every other window too.

Positioning is ignored on Wayland, where placing your own window is not
permitted. Windows and X11 honour it.

For the record, what wgpu 24 could not do: `SurfaceConfiguration` carried no
colour-space field, and the dx12 backend never called `SetColorSpace1`, so the
swapchain got DXGI's default sRGB space whatever format was configured. The
`Rgba16Float` in the surface format list was a red herring -- dx12 offered it
and Windows still read it as sRGB.

wgpu 30 is what has the path:

- `SurfaceConfiguration::color_space`, with `SurfaceCapabilities::format_capabilities`
  listing the spaces each format allows. `Auto` resolves to `ExtendedSrgbLinear`
  for `Rgba16Float`. Formats available *only* in HDR spaces are excluded from
  `formats` and appear in `format_capabilities` instead.
- `Surface::display_hdr_info(&adapter) -> DisplayHdrInfo`, whose `luminance` is
  populated on Windows through DXGI and nowhere else.

On Windows that gives four numbers: `max_nits` (small-patch peak),
`max_full_frame_nits` (sustained), `min_nits`, and `sdr_white_nits` (the user's
"SDR content brightness" slider, via `DISPLAYCONFIG_SDR_WHITE_LEVEL`). No
headroom multiplier -- that is computed, and there is more than one defensible
way to compute it.

An earlier draft of this file mapped those onto `DisplayInfo`'s
`potential_headroom` / `current_headroom` pair and claimed Windows had no
equivalent of the current value. That was wrong in both directions: the ratio
`max_nits / sdr_white_nits` moves with the brightness slider, so it behaves like
the *current* value, and what Windows lacks is the static *potential* one and
the macOS ramp it exists to defend against. Windows also needs a scale factor
that the pair has no room for at all, because scRGB anchors 1.0 at 80 nits while
macOS EDR anchors it at whatever the display currently calls white.

The direction chosen is therefore not to unify them: store what each platform
reports and compute the transform per platform. `botdocs/hdr-primer.md` has the
reasoning, the anchor table, and the open questions.

wgpu still writes no HDR metadata (`SetHDRMetaData` / `vkSetHdrMetadataEXT`).

### What the 24 to 30 migration touched

All signature churn; nothing about the renderer's shape fought the new API, and
naga accepted the shaders unchanged.

- `RenderPipelineDescriptor::multiview` became `multiview_mask`
- `RenderPassColorAttachment` gained `depth_slice`
- `PipelineLayoutDescriptor` lost `push_constant_ranges`, gained
  `immediate_size`, and its `bind_group_layouts` are now `Option`
- `VertexState::buffers` entries are now `Option` too
- `DeviceDescriptor` gained `experimental_features` and `trace`, and
  `request_device` takes one argument
- `InstanceDescriptor::default()` is gone; `Instance::default()` is the
  equivalent
- `Maintain` became `PollType`, `poll` returns a `Result`, and
  `Wait { submission_index, timeout }` is a struct variant with no shorthand
- `get_mapped_range` returns a `Result`
- `enumerate_adapters` is async, which made `best_adapter` async and put a
  `pollster::block_on` at each of its callers
- `get_current_texture` returns a `CurrentSurfaceTexture` enum rather than a
  `Result`. `Suboptimal` still carries a usable texture and the frame after a
  resize is routinely suboptimal, so the viewer draws it; the other variants
  have no texture. `SurfaceTexture::present` moved to `Queue::present`

The tests and the two cost examples had their own hand-rolled
`request_adapter` calls, which now go through `best_adapter` instead -- fewer
call sites to fix, and the cost examples stop silently benchmarking llvmpipe.

One trap worth remembering, because it is invisible on Linux. The first Windows
cross-build after the bump failed with ten errors inside `wgpu-hal`'s dx12
backend, all of the form "there are multiple different versions of crate
`windows` in the dependency graph". It is not an ABI problem: the lockfile was
holding a `gpu-allocator` built against `windows 0.58` while wgpu-hal 30 wants
0.62. `cargo update gpu-allocator` drops the stale tree and it builds.

## What was and was not verified

Verified in the container: the mingw path, after the image gained the packages
above -- `--workspace` cross-builds in 44 seconds from cold, no shims and no
linker configuration, and `file` calls the result `PE32+ executable (console)
x86-64, for MS Windows`. Also the rootless MSVC recipe, end to end, producing
its own valid PE; that wgpu 24 lacks the colour-space field and the
`SetColorSpace1` call; that wgpu 30 has both APIs.

Verified on Linux after the wgpu 30 port: the full suite green, `--caps`
enumerating adapters, and `--png` producing a correct render. The workspace
still cross-builds for Windows afterwards, once `gpu-allocator` was unstuck.

Not verified: a complete build on the WSL host, as opposed to the container.
The first attempt there failed on a missing `dlltool`, which is what the
metapackage note above is for; the package set has not been confirmed good on
that side since. The `lld` and `llvm` package names in the MSVC layer remain
unchecked, since nothing has needed them.

The viewer has since been run on Windows, far enough to be dragged onto an HDR
display and show the HDR path (that is the history behind `--display`). No
test covers it, and nothing has been checked on Windows since the document
language took over the controls.
