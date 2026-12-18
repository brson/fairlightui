//! Reaching the GPU, and saying what is there.

use fairlightui_core::output::{DisplayInfo, OutputTransform};
use fairlightui_gpu::connect;

/// Select Mesa's d3d12 driver on WSL, where nothing else will.
///
/// WSL puts the GPU behind `/dev/dxg` rather than a DRM node, so Mesa's loader
/// finds no device, falls through zink, and lands on llvmpipe -- a working
/// adapter that is entirely software. The d3d12 driver is what reaches the real
/// GPU there, and this variable is the only thing that selects it. Mesa reads
/// it as it loads, which is why this runs before any instance exists.
///
/// Which GPU it reaches stays the user's call. `dxcore` may enumerate an
/// integrated part ahead of a discrete one, and `MESA_D3D12_DEFAULT_ADAPTER_NAME`
/// chooses between them; wgpu cannot, because d3d12 exposes one adapter and
/// that choice is already made by the time wgpu asks.
#[cfg(target_os = "linux")]
pub fn prefer_hardware_driver() {
    if !std::path::Path::new("/dev/dxg").exists() || std::env::var_os("GALLIUM_DRIVER").is_some() {
        return;
    }
    // SAFETY: `run_with` is documented to be called before the host starts a
    // thread, and this is the first thing it does.
    unsafe { std::env::set_var("GALLIUM_DRIVER", "d3d12") };
}

/// Nothing to prefer: only WSL needs the driver chosen.
#[cfg(not(target_os = "linux"))]
pub fn prefer_hardware_driver() {}

/// Print what `--caps` prints: the adapters, which one a window would get,
/// and what the display reports where it can be asked.
///
/// For a host with no [`App`](crate::App) to hand
/// [`run_with`](crate::run_with), which is the viewer before it has a file to
/// open. The same rule as `run_with` applies: call it before starting a
/// thread of your own.
pub fn caps() {
    prefer_hardware_driver();
    report_capabilities();
}

/// A wgpu instance as wgpu's own environment variables say: `WGPU_BACKEND`
/// to keep to some backends, and its debugging flags.
pub fn instance_descriptor() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor::new_without_display_handle_from_env()
}

/// [`instance_descriptor`] for presenting to windows on `event_loop`'s
/// display.
///
/// GL needs the display to present at all; see
/// [`connect_surface`](fairlightui_gpu::connect_surface). The handle is the
/// event loop's rather than a window's, so the instance keeps no window alive.
pub fn window_instance_descriptor(event_loop: &winit::event_loop::ActiveEventLoop) -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(event_loop.owned_display_handle()))
}

/// What the adapters and, where we can ask, the display report.
fn report_capabilities() {
    let instance = wgpu::Instance::new(instance_descriptor());
    println!("adapters:");
    for a in pollster::block_on(instance.enumerate_adapters(wgpu::Backends::all())) {
        let i = a.get_info();
        println!("  {:?}  {}  ({:?})", i.backend, i.name, i.device_type);
    }
    // Which of them a window would get. Listing alone does not answer that, and
    // the answer is the whole question when one of them is software.
    if let Some(best) = pollster::block_on(connect(instance_descriptor())) {
        let i = best.adapter.get_info();
        println!("chosen (no surface): {:?}  {}  ({:?})", i.backend, i.name, i.device_type);
    }
    println!();
    println!("display: this build cannot query headroom without a surface.");
    println!("         Open a window and it will report what the surface offers.");
    let t = OutputTransform::select(&DisplayInfo::Sdr);
    println!("         With no headroom the transform is {t:?}.");
}
