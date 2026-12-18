# The GPU on WSL

On WSL2 the toolkit reaches the GPU through Mesa's D3D12 gallium driver, over
OpenGL. Left to itself, Mesa does not find that driver and falls back to
llvmpipe, which works — slowly, and silently. This note is why, what the code
does about it, and what is still manual.

The symptom, from a stock environment:

```
libEGL warning: failed to get driver name for fd -1
MESA: error: ZINK: failed to choose pdev
libEGL warning: egl: failed to create dri2 screen
adapter: llvmpipe (LLVM 21.1.8, 256 bits)
```

## Why

Nothing is missing. WSL puts the GPU behind `/dev/dxg`, not a DRM node, and
Mesa's loader looks for a DRM node. It gets `fd -1`, tries zink, finds no
Vulkan device either, and settles on llvmpipe — a fully working adapter, so
nothing fails.

The pieces are all present on a stock WSL install:

| piece | where |
| --- | --- |
| kernel side, dxgkrnl | `/dev/dxg` |
| `libd3d12.so`, `libd3d12core.so`, `libdxcore.so`, from the Windows driver | `/usr/lib/wsl/lib`, on the loader path via `/etc/ld.so.conf.d/ld.wsl.conf` |
| Mesa's D3D12 driver | `d3d12_dri.so`, a link into Ubuntu's gallium megadriver |

So the fix is selection, not installation:

```
GALLIUM_DRIVER=d3d12 glxinfo -B
    Device: D3D12 (AMD Radeon(TM) Graphics)
    Accelerated: yes
```

## What the code does

**`prefer_hardware_driver`** in `fairlightui-view` sets `GALLIUM_DRIVER=d3d12`
when `/dev/dxg` exists and the variable is unset. `/dev/dxg` exists on WSL2 and
nowhere else, so it needs no other guard. It runs first in `run_with` and in
`caps`, because Mesa reads the variable as it loads, and because
`std::env::set_var` is only sound while the program is single-threaded. That is
why it lives in the host and not in `fairlightui-gpu`, which tests call from a
threaded harness.

**`fairlightui_gpu::best_adapter`** asks the backends one at a time, stopping
once none left could offer anything better, and takes the best adapter by
`adapter_rank`, three keys in order:

| key | best to worst |
| --- | --- |
| software | hardware, then `DeviceType::Cpu` |
| API | Vulkan, Metal, DX12, WebGPU; then GL; then Noop |
| device class | discrete, `Other`, integrated, virtual, CPU |

Software is recognised by device type alone: llvmpipe and lavapipe both report
`Cpu`, wgpu's GL backend mapping `llvmpipe` and `swiftshader` renderer strings
to it. When the pick is `Cpu` it says so on stderr.

On WSL the D3D12 adapter arrives through GL with vendor `Microsoft
Corporation`, which wgpu cannot classify, so it is `Other`. It is the only
hardware adapter there is, so it wins. The API key has to come before the class
for native Linux: Mesa offers one Radeon through RADV (`IntegratedGpu`) and
through radeonsi's GL (`Other`), and class alone sent the toolkit down GL —
the compatibility backend, and on that machine an unstable one.

`WGPU_BACKEND=gl` is not needed.

**The instance needs the display handle for a window.** wgpu's GL backend
picks its EGL platform from `InstanceDescriptor::display`. With none it opens
EGL's surfaceless platform, which renders (so `--caps`, which has no window,
chooses D3D12) but cannot present to a window, Wayland or X11. The D3D12
adapter is then refused for the window's surface, and lavapipe is the only
adapter left. So the desktop host builds its instance with the event loop's
`owned_display_handle()` (`window_instance_descriptor`), and `connect_surface`
shares it between the instances it makes. The symptom, when it is missing,
is `--caps` choosing D3D12 while a window prints
`no hardware adapter: rendering in software on llvmpipe`.

## Where it does not apply

| context | GPU on WSL |
| --- | --- |
| `fairlightui-view`, and hosts on `run_with` | hardware, automatically |
| `fairlightui-baseview` plugin window | software, unless the plugin host was started with `GALLIUM_DRIVER=d3d12` |
| `just test` from a WSL shell | software, unless exported |
| a sandbox container on a WSL host | hardware: the launcher passes `/dev/dxg`, mounts `/usr/lib/wsl`, and presets `LD_LIBRARY_PATH` and `GALLIUM_DRIVER=d3d12` |

The plugin window uses `best_adapter` but cannot set the variable soundly: a
plugin shares its process with a host that already has threads. Tests are the
same problem, so from a WSL shell:

```
GALLIUM_DRIVER=d3d12 cargo test --all
```

## Which GPU

Mesa's d3d12 driver exposes exactly one adapter per process, chosen before load
by `MESA_D3D12_DEFAULT_ADAPTER_NAME`, a substring of the adapter description.
`dxcore` may list an integrated part first, and wgpu cannot rank between them
because it only ever sees one. To get the discrete card:

```
MESA_D3D12_DEFAULT_ADAPTER_NAME=NVIDIA just view doc.fui
```

Hardcoding a vendor would be wrong on other machines, so this stays a user
override. `--caps` prints the adapters and which one was chosen.

## No Vulkan

There is no hardware Vulkan on WSL, and not by oversight:

- NVIDIA ships no Vulkan ICD in `/usr/lib/wsl/lib` — only compute, D3D12 and
  encode (CUDA, NVENC, OptiX, `libnvwgf2umx.so`).
- Mesa's `dzn` (Vulkan on D3D12) is not in Debian or Ubuntu's
  `mesa-vulkan-drivers`, still gated behind upstream's `microsoft-experimental`
  build option. The ICDs shipped are asahi, gfxstream, intel, hasvk, lvp,
  nouveau, radeon and virtio — `lvp`, lavapipe, being the only one that runs
  here, in software.

So GL through d3d12 is the hardware path, and it rules out HDR on WSL: wgpu's
GL backend offers sRGB only (`botdocs/hdr-primer.md` §6).

d3d12 caps GLES at 3.1 where llvmpipe offers 3.2. That is above wgpu's 3.0
floor, and MRT is core in 3.0 so the G-buffer is fine, but a downlevel-flags
failure that appears only on WSL points here.

## A crash when a thread that drew ends

Any thread that drew through d3d12, dropped its renderer and then ended died
of SIGSEGV, in a frame with no symbol, called from libc's thread exit. Every
test that draws is such a thread, so `browser` and `roundtrip` in
`fairlightui-view` failed with it; the viewer, which draws on its main thread
and exits the process, never did. Plain `Dropped Escape call with
ulEscapeCode` lines from the driver are noise and not this.

The fault is in Microsoft's `libd3d12core.so`, from `/usr/lib/wsl/lib`:

1. Mesa's d3d12 driver loads `libd3d12.so` when an instance brings up GL, and
   that loads `libd3d12core.so`, which loads the GPU vendor's driver
   (`amdxc64.so`, or NVIDIA's).
2. `libd3d12core.so` makes a `pthread_key` with a destructor, which each
   thread that uses it gets a value of.
3. When the last EGL display goes, Mesa unloads `libd3d12.so`, and
   `libd3d12core.so` with it, without the key being deleted.
4. The thread ends, glibc runs the key's destructor, and it is no longer
   mapped.

Under gdb the faulting address is exactly the destructor `pthread_key_create`
was given from `libd3d12core.so`, and `LD_DEBUG=files` shows the library's
link map destroyed before the thread ends. It happens with the AMD and the
NVIDIA adapters alike, and the copy here is dated October 2023; no stable WSL
release as of December 2026 replaces it.

**`pin_d3d12`**, private to `fairlightui-gpu`, works round it: once adapters
have been listed, it marks `libd3d12core.so` never to be unloaded, with
`dlopen`'s `RTLD_NOLOAD | RTLD_NODELETE`, so the destructor stays where it
was. It is called from the ranking every host and test goes through
(`best_adapter`, `connect`), and loads nothing, so off WSL it does nothing. A
host that chose its adapter without either would go unpinned; none does.

To check whether a WSL update has fixed it, take the pin out and run the two
tests above with `GALLIUM_DRIVER=d3d12`.
