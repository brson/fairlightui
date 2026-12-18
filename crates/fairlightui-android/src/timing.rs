//! Where a frame's time goes, said to logcat every two seconds, when a
//! system property asks.
//!
//! ```text
//! adb shell setprop debug.fairlightui.timing 1      # or `rate`
//! ```
//!
//! and then start the app. Either way frames are drawn back to back and the
//! scene is built for every one, so there is a steady load to measure whether
//! or not anything moves.
//!
//! `1` measures the GPU as well: the renderer waits for it after each frame,
//! so its share is its own, and times each pass with timestamps where the
//! device has them. Both cost frames, so the rate it reports is a floor.
//! `rate` measures neither, and reports the rate the app really draws at,
//! with the CPU's share of drawing, submitting included, as one stage.

use std::ffi::{CStr, c_char};
use std::time::{Duration, Instant};

use fairlightui_gpu::Timing;

/// The system property that turns timing on, read when the app starts.
const PROPERTY: &CStr = c"debug.fairlightui.timing";

/// How much timing measures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// The host's stages, and the renderer's with the GPU waited for.
    Gpu,
    /// The host's stages, and the frame rate as it is without measuring.
    Rate,
}

/// What timing is asked for: the property is `1` or `true` for
/// [`Mode::Gpu`], `rate` for [`Mode::Rate`].
pub fn asked() -> Option<Mode> {
    match property(PROPERTY)?.as_str() {
        "1" | "true" => Some(Mode::Gpu),
        "rate" => Some(Mode::Rate),
        _ => None,
    }
}

/// A system property's value, where it has one.
fn property(name: &CStr) -> Option<String> {
    let mut value = [0 as c_char; rmx::libc::PROP_VALUE_MAX as usize];
    // SAFETY: `value` is `PROP_VALUE_MAX` long, which is the most the call
    // writes, its terminating NUL included.
    let len = unsafe { rmx::libc::__system_property_get(name.as_ptr(), value.as_mut_ptr()) };
    // SAFETY: the call wrote a NUL-terminated string into `value`.
    (len > 0).then(|| unsafe { CStr::from_ptr(value.as_ptr()) }.to_string_lossy().into_owned())
}

/// The host's half of where the frames went, summed; the renderer's
/// [`Timing`] is the other half. Every stage is per frame drawn except
/// `build`, which is per scene built.
pub struct Stages {
    pub mode: Mode,
    since: Instant,
    pub frames: u32,
    pub built: u32,
    pub build: Duration,
    /// Waiting for the swapchain to hand over an image, which is where vsync
    /// shows up.
    pub acquire: Duration,
    /// Drawing and presenting on the CPU, the wait for the GPU included
    /// where it is measured.
    pub draw: Duration,
}

impl Stages {
    pub fn new(mode: Mode) -> Self {
        Stages {
            mode,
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
        let draw = match self.mode {
            Mode::Gpu => "on the CPU, the wait for the GPU included",
            Mode::Rate => "on the CPU, submitting included",
        };
        out.push_str(&format!("  draw      {:7.3}  {draw}\n", ms(self.draw, n)));
        if let Some(g) = gpu {
            for (name, d) in [("instances", g.instances), ("geometry", g.geometry), ("encode", g.encode), ("submit", g.submit)] {
                out.push_str(&format!("    {name:<9} {:7.3}\n", ms(d, n)));
            }
            out.push_str(&format!("    gpu       {:7.3}  waited for\n", ms(g.gpu, n)));
            for (label, d) in &g.passes {
                out.push_str(&format!("      {label:<9} {:7.3}  on the GPU, by timestamp\n", ms(*d, n)));
            }
        }
        *self = Stages::new(self.mode);
        out.trim_end().to_owned()
    }
}
