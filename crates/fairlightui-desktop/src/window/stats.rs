//! What the window says about its own speed: how long it took to start, and
//! with `--timing` where each frame's time went.

use std::time::Duration;

use web_time::Instant;

/// The steps from the event loop starting to the first frame presented,
/// each named by what had just finished, and reported once in one line.
///
/// The window is hidden until the first frame has been tried, so the steps
/// after `window` are how long it takes to appear.
pub struct Startup {
    began: Instant,
    marks: Vec<(&'static str, Instant)>,
}

impl Startup {
    /// Start counting now.
    pub fn new() -> Self {
        Startup { began: Instant::now(), marks: Vec::new() }
    }

    /// `step` has just finished.
    pub fn mark(&mut self, step: &'static str) {
        self.marks.push((step, Instant::now()));
    }

    /// The line that reports it: each step's time since the one before, and
    /// the total.
    pub fn report(&self) -> String {
        let mut line = String::from("startup:");
        let mut last = self.began;
        for &(step, at) in &self.marks {
            line += &format!(" {step} {:.0}ms,", (at - last).as_secs_f64() * 1e3);
            last = at;
        }
        line += &format!(" total {:.0}ms", (last - self.began).as_secs_f64() * 1e3);
        line
    }
}

/// The host's half of where a frame goes, summed; the renderer keeps the rest.
///
/// Every stage is per frame drawn except `build`, which is per scene built,
/// since most frames build nothing.
pub struct Stages {
    since: Instant,
    pub frames: u32,
    pub built: u32,
    pub build: Duration,
    pub animate: Duration,
    pub fit: Duration,
    pub atlas: Duration,
    /// Waiting for the swapchain to hand over an image, which is where
    /// vsync shows up.
    pub acquire: Duration,
}

impl Stages {
    /// Start summing now.
    pub fn new() -> Self {
        Stages {
            since: Instant::now(),
            frames: 0,
            built: 0,
            build: Duration::ZERO,
            animate: Duration::ZERO,
            fit: Duration::ZERO,
            atlas: Duration::ZERO,
            acquire: Duration::ZERO,
        }
    }

    /// Whether two seconds of frames are in.
    pub fn due(&self) -> bool {
        self.frames > 0 && self.since.elapsed().as_secs_f64() >= 2.0
    }

    /// What the frames since the last report cost, stage by stage, and
    /// start again.
    pub fn report(&mut self, gpu: Option<fairlightui_gpu::Timing>) -> String {
        let secs = self.since.elapsed().as_secs_f64();
        let ms = |d: Duration, n: u32| d.as_secs_f64() * 1000.0 / f64::from(n.max(1));
        let n = self.frames;
        let mut out = format!(
            "timing: {n} frames in {secs:.1}s, {} built, ms per frame\n  build     {:7.3}  per scene built\n",
            self.built,
            ms(self.build, self.built),
        );
        for (name, d) in [("animate", self.animate), ("fit", self.fit), ("atlas", self.atlas)] {
            out.push_str(&format!("  {name:<9} {:7.3}\n", ms(d, n)));
        }
        if let Some(g) = gpu {
            for (name, d) in [("instances", g.instances), ("geometry", g.geometry), ("encode", g.encode), ("submit", g.submit)] {
                out.push_str(&format!("  {name:<9} {:7.3}\n", ms(d, n)));
            }
            out.push_str(&format!("  gpu       {:7.3}  waited for, over {} renders\n", ms(g.gpu, n), g.frames));
            for (label, d) in &g.passes {
                out.push_str(&format!("    {label:<9} {:7.3}  on the GPU, by timestamp\n", ms(*d, n)));
            }
        }
        out.push_str(&format!("  acquire   {:7.3}  waiting for an image to draw into\n", ms(self.acquire, n)));
        *self = Stages::new();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_counts_each_step_from_the_one_before() {
        let began = Instant::now();
        let ms = Duration::from_millis;
        let s = Startup { began, marks: vec![("window", began + ms(10)), ("first frame", began + ms(35))] };
        assert_eq!(s.report(), "startup: window 10ms, first frame 25ms, total 35ms");
    }

    #[test]
    fn a_timing_report_is_per_frame_and_starts_again() {
        let mut s = Stages::new();
        s.frames = 4;
        s.built = 2;
        s.build = Duration::from_millis(10);
        s.fit = Duration::from_millis(2);
        let out = s.report(None);
        assert!(out.contains("4 frames"), "{out}");
        assert!(out.contains("build       5.000  per scene built"), "{out}");
        assert!(out.contains("fit         0.500"), "{out}");
        assert_eq!((s.frames, s.built, s.build), (0, 0, Duration::ZERO));
        assert!(!s.due(), "a report with no frames is not due");
    }
}
