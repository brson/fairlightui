# Cross-compiling to Windows

Written 2026-09-03. The toolkit has an HDR output path; Linux and Wayland have
nowhere to send it, so testing it means a Windows binary on a Windows HDR
panel. For the Linux-side GPU story -- why WSL renders in software until told
otherwise -- see `botdocs/wsl-gpu.md`.

Read the last section before investing in any of this: as of wgpu 24 the
binary you get is still SDR.

## On the WSL host

One package and one target. The gnu ABI needs no linker configuration, no SDK
download, and no shims:

```
sudo apt install mingw-w64
rustup target add x86_64-pc-windows-gnu
cargo build -p fairlightui-view --target x86_64-pc-windows-gnu
```

rustc finds `x86_64-w64-mingw32-gcc` by itself. The C compiler is not
incidental: `blake3` builds C and is reached by the Windows build, so a target
without one fails partway through.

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
crosses as well, giving `fairlightui.exe` alongside the viewer.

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

## The binary is SDR until wgpu is upgraded

wgpu 24 has no surface colour-space control. `SurfaceConfiguration` carries no
such field, and the dx12 backend never calls `SetColorSpace1`, so the swapchain
gets DXGI's default sRGB space whatever format is configured. The `Rgba16Float`
in the surface format list is a red herring: dx12 offers it, and Windows still
reads it as sRGB. `PredefinedColorSpace` in that version is for canvas image
copies, not surfaces.

wgpu 30 is what has the path:

- `SurfaceConfiguration::color_space`, with `SurfaceCapabilities::format_capabilities`
  listing the spaces each format allows. `Auto` resolves to `ExtendedSrgbLinear`
  for `Rgba16Float`. Formats available *only* in HDR spaces are excluded from
  `formats` and appear in `format_capabilities` instead.
- `Surface::display_hdr_info(&adapter) -> DisplayHdrInfo`, whose `luminance` is
  populated on Windows through DXGI and nowhere else.

`DisplayLuminance` lines up with our `DisplayInfo` in `fairlightui-core::output`:

| `DisplayInfo` | wgpu 30 |
| --- | --- |
| `sdr_white_nits` | `sdr_white_nits`, from `DISPLAYCONFIG_SDR_WHITE_LEVEL` |
| `potential_headroom` | `max_nits / sdr_white_nits` |
| `current_headroom` | nothing; Windows has no equivalent |

That last row is a design question rather than plumbing. The potential/current
split models Apple EDR, where headroom ramps as content appears; wgpu exposes
that as an Apple-only field. `OutputTransform::select` gates on
`current_headroom`, so on Windows it must be set equal to `potential_headroom`
or HDR is never chosen.

wgpu still writes no HDR metadata (`SetHDRMetaData` / `vkSetHdrMetadataEXT`).

### Migration cost

Bumping both crates to wgpu 30 and checking gives 35 errors in
`fairlightui-gpu`, all signature churn, before it reaches `fairlightui-view`:

- `RenderPipelineDescriptor` has no `multiview` (10)
- `RenderPassColorAttachment` gains `depth_slice` (7)
- `push_constant_ranges` moved off `PipelineLayoutDescriptor` (4)
- `DeviceDescriptor` gains `experimental_features` and `trace`; `request_device`
  takes one argument
- `wgpu::Maintain` is gone, `enumerate_adapters` is async,
  `InstanceDescriptor::default()` is gone, buffer mapping returns `Result`
- assorted type mismatches (8)

Nothing suggested the renderer's shape fights the new API, and no WGSL or naga
errors surfaced -- though those cannot appear until it compiles.

Do the upgrade on Linux first, where `just test` proves the port, and only then
add the colour-space plumbing and cross-compile. Porting, cross-building and
bringing up HDR at the same time makes any failure three failures.

## What was and was not verified

Verified in the container: the mingw path, after the image gained the packages
above -- `--workspace` cross-builds in 44 seconds from cold, no shims and no
linker configuration, and `file` calls the result `PE32+ executable (console)
x86-64, for MS Windows`. Also the rootless MSVC recipe, end to end, producing
its own valid PE; that wgpu 24 lacks the colour-space field and the
`SetColorSpace1` call; that wgpu 30 has both APIs; the 35-error count.

Not verified: a complete build on the WSL host, as opposed to the container.
The first attempt there failed on a missing `dlltool`, which is what the
metapackage note above is for; the package set has not been confirmed good on
that side since. The `lld` and `llvm` package names in the MSVC layer remain
unchecked, since nothing has needed them.

Nothing here has been run on Windows. The binary is built and well-formed; that
it starts, opens a window and finds a D3D12 adapter is still untested.
