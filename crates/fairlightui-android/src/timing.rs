//! Where a frame's time goes, said to logcat every two seconds, when a
//! system property asks.
//!
//! ```text
//! adb shell setprop debug.fairlightui.timing 1
//! ```
//!
//! and then start the app. While it is on, frames are drawn back to back and
//! the scene is built for every one, so there is a steady load to measure
//! whether or not anything moves; and the renderer waits for the GPU after
//! each, so the GPU's share is its own. Both cost frames, so the rate it
//! reports is a floor rather than what the app does with timing off.

use std::ffi::{CStr, c_char};
use std::time::{Duration, Instant};

use fairlightui_gpu::Timing;

/// The system property that turns timing on, read when the app starts.
const PROPERTY: &CStr = c"debug.fairlightui.timing";

/// Whether timing is asked for: the property is `1` or `true`.
pub fn asked() -> bool {
    property(PROPERTY).is_some_and(|v| v == "1" || v == "true")
}

/// A system property's value, where it has one.
fn property(name: &CStr) -> Option<String> {
    let mut value = [0 as c_char; libc::PROP_VALUE_MAX as usize];
    // SAFETY: `value` is `PROP_VALUE_MAX` long, which is the most the call
    // writes, its terminating NUL included.
    let len = unsafe { libc::__system_property_get(name.as_ptr(), value.as_mut_ptr()) };
    // SAFETY: the call wrote a NUL-terminated string into `value`.
    (len > 0).then(|| unsafe { CStr::from_ptr(value.as_ptr()) }.to_string_lossy().into_owned())
}

/// The host's half of where the frames went, summed; the renderer's
/// [`Timing`] is the other half. Every stage is per frame drawn except
/// `build`, which is per scene built.
pub struct Stages {
    since: Instant,
    pub frames: u32,
    pub built: u32,
    pub build: Duration,
    /// Waiting for the swapchain to hand over an image, which is where vsync
    /// shows up.
    pub acquire: Duration,
    /// Drawing and presenting on the CPU, the wait for the GPU included.
    pub draw: Duration,
}

impl Stages {
    pub fn new() -> Self {
        Stages {
            since: Instant::now(),
            frames: 0,
            built: 0,
            build: Duration::ZERO,
            acquire: Duration::ZERO,
            draw: Duration::ZERO,
        }
    }

    /// Whether two seconds of frames are in.
    pub fn due(&self) -> bool {
        self.frames > 0 && self.since.elapsed() >= Duration::from_secs(2)
    }

    /// What the frames since the last report cost, and start again.
    pub fn report(&mut self, gpu: Option<Timing>) -> String {
        let secs = self.since.elapsed().as_secs_f64();
        let n = self.frames;
        let ms = |d: Duration, n: u32| d.as_secs_f64() * 1000.0 / f64::from(n.max(1));
        let mut out = format!(
            "timing: {n} frames in {secs:.1}s, {:.1} a second, {} built; ms per frame\n",
            f64::from(n) / secs,
            self.built,
        );
        out.push_str(&format!("  build     {:7.3}  per scene built\n", ms(self.build, self.built)));
        out.push_str(&format!("  acquire   {:7.3}  waiting for an image to draw into\n", ms(self.acquire, n)));
        out.push_str(&format!("  draw      {:7.3}  on the CPU, the wait for the GPU included\n", ms(self.draw, n)));
        if let Some(g) = gpu {
            for (name, d) in [("instances", g.instances), ("geometry", g.geometry), ("encode", g.encode), ("submit", g.submit)] {
                out.push_str(&format!("    {name:<9} {:7.3}\n", ms(d, n)));
            }
            out.push_str(&format!("    gpu       {:7.3}  waited for\n", ms(g.gpu, n)));
            for (label, d) in &g.passes {
                out.push_str(&format!("      {label:<9} {:7.3}  on the GPU, by timestamp\n", ms(*d, n)));
            }
        }
        *self = Stages::new();
        out.trim_end().to_owned()
    }
}
