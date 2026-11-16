# Running on WSL: why it renders in software, and what fixes it

Diagnosed 2026-09-03 on WSL2 (Ubuntu, Mesa 26.0.8, NVIDIA + AMD integrated).
The symptom was a viewer that opened, drew correctly, and ran at a crawl:

```
libEGL warning: failed to get driver name for fd -1
MESA: error: ZINK: failed to choose pdev
libEGL warning: egl: failed to create dri2 screen
adapter: llvmpipe (LLVM 21.1.8, 256 bits)
```

## What is actually wrong

Nothing is missing. WSL puts the GPU behind `/dev/dxg`, not a DRM node, and
Mesa's loader looks for a DRM node. It gets `fd -1`, tries zink, finds no
Vulkan device either, and settles on llvmpipe -- which is a fully working
adapter, so nothing fails and nothing is reported.

The pieces are all present on a stock WSL install:

- `/dev/dxg` -- the kernel side, from dxgkrnl.
- `/usr/lib/wsl/lib` -- `libd3d12.so`, `libd3d12core.so`, `libdxcore.so`,
  mounted from the Windows driver. WSL adds this to the loader path itself via
  a generated `/etc/ld.so.conf.d/ld.wsl.conf`.
- `/usr/lib/x86_64-linux-gnu/dri/d3d12_dri.so` -- Mesa's D3D12 gallium driver.
  On Ubuntu this is a symlink into the megadriver, which does contain the
  driver: `strings libgallium-*.so` finds `libd3d12.so`, `libdxcore.so` and
  `MESA_D3D12_DEFAULT_ADAPTER_NAME`.

So the fix is selection, not installation:

```
GALLIUM_DRIVER=d3d12 glxinfo -B
    Device: D3D12 (AMD Radeon(TM) Graphics)
    Accelerated: yes
    Max core profile version: 4.6
```

## What the code does about it

Two changes, because deprioritising llvmpipe alone achieves nothing -- until
the variable is set, the hardware adapter is not enumerated at all and there is
nothing better to choose.

`prefer_hardware_driver` in `fairlightui-view` sets `GALLIUM_DRIVER=d3d12` when
`/dev/dxg` exists and the variable is unset. `/dev/dxg` exists on WSL2 with GPU
support and nowhere else, so it needs no other guard. It runs first in
`run_with` because Mesa reads the variable as it loads, and because
`std::env::set_var` is unsafe in edition 2024: sound only while the program is
single-threaded. That is why it lives in the host and not in
`fairlightui-gpu`, which the test suite calls from a threaded harness.

`fairlightui_gpu::best_adapter` ranks the enumerated adapters and takes the
best, replacing `request_adapter`. It needs no driver names: llvmpipe and
lavapipe both report `DeviceType::Cpu`, wgpu-hal's GLES backend having mapped
the `llvmpipe`/`softpipe`/`swiftshader` renderer strings to it. When the pick
is `Cpu` it says so on stderr, which is the part that was missing -- software
rendering used to be silent.

The ranking has three keys, in order: software last, then the API (Vulkan,
Metal and DX12 ahead of GL), then the device class, where `Other` ranks second,
above `IntegratedGpu`. That class order is wgpu's own high-performance order,
and it matters here: the D3D12 adapter arrives through the GL backend, where
wgpu infers a device type from a renderer string reading `D3D12 (NVIDIA ...)`
with vendor `Microsoft Corporation`, and lands on `Other`. On WSL it is the only
hardware adapter there is, so it wins whatever the API key says.

The API key came later, and the class cannot be the first key: on a native
Linux desktop Mesa offers one Radeon through RADV, which reports
`IntegratedGpu`, and through radeonsi's GL, which reports `Other`, so ranking
by class alone sent the toolkit down the GL path there -- the compatibility
backend, and on that machine the unstable one. `adapter_rank` in
`fairlightui-gpu` has the whole of it.

Only `fairlightui-view` sets the variable. The plugin window,
`fairlightui-baseview`, uses `best_adapter` but not `prefer_hardware_driver`,
and setting it there would not be sound anyway: a plugin shares its process
with a host that already has threads. A plugin on WSL renders in software
unless the host was started with `GALLIUM_DRIVER=d3d12`.

With both in place `WGPU_BACKEND=gl` is no longer needed. It was only ever a
way to stop wgpu preferring Vulkan-on-lavapipe when no hardware Vulkan existed.

## What is still manual

**Which GPU.** Mesa's d3d12 driver exposes exactly one adapter per process,
chosen before load by `MESA_D3D12_DEFAULT_ADAPTER_NAME` (a substring match on
the adapter description). On the machine above, `dxcore` enumerated the AMD
integrated part first, so that is what was used. wgpu cannot rank between them
because it only ever sees one. To get the discrete card:

```
MESA_D3D12_DEFAULT_ADAPTER_NAME=NVIDIA cargo run -p fairlightui-view
```

Hardcoding a vendor would be wrong on other machines, so this stays a user
override. `--caps` prints the adapter that was chosen, which is the handle on
it.

**Tests.** `just test` still runs on llvmpipe: the environment variable cannot
be set soundly from a threaded harness. Export it in the shell to test on
hardware.

```
GALLIUM_DRIVER=d3d12 cargo test --all
```

## Vulkan

Unavailable on this machine, and not a packaging oversight to be fixed later:

- NVIDIA ships no Vulkan ICD in `/usr/lib/wsl/lib`. What is there is the
  compute, D3D12 and encode set -- CUDA, NVENC, OptiX, `libnvwgf2umx.so`.
- Mesa's `dzn` (Dozen, Vulkan-on-D3D12, built for exactly this case) is not in
  Debian or Ubuntu's `mesa-vulkan-drivers`. The shipped ICDs are asahi,
  gfxstream, intel, hasvk, lvp, nouveau, radeon, virtio.

So `/usr/share/vulkan/icd.d` offers only `lvp` (lavapipe, software), and GL via
d3d12 is the hardware path on WSL. Building dzn from source is the only route
to Vulkan, and it is experimental enough that a deferred renderer is unlikely
to survive it unmodified.

One consequence worth remembering: d3d12 caps GLES at 3.1, where llvmpipe
offered 3.2. Above wgpu's 3.0 floor and MRT is core in 3.0, so the G-buffer is
fine, but a downlevel-flags failure that appears only on WSL points here.
