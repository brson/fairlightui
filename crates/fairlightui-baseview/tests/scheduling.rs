//! When the window draws: only when there is something new to show.
//!
//! Needs an X server, like `renders.rs`.
//!
//! ```sh
//! xvfb-run -a cargo test -p fairlightui-baseview
//! ```

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use fairlightui_baseview::NextFrame;
use fairlightui_core::geom::Size;
use fairlightui_core::text::TextMeasure;

fn has_display() -> bool {
    std::env::var_os("DISPLAY").is_some()
}

/// A meter that counts its frames and answers `next_frame` as it is told.
struct Counted {
    frames: Arc<AtomicUsize>,
    next: Box<dyn Fn() -> NextFrame + Send>,
}

impl fairlightui_baseview::PluginApp for Counted {
    fn scene(&self, _t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.frames.fetch_add(1, Ordering::SeqCst);
        common::meter_scene(0.5, metrics)
    }

    fn next_frame(&self, _t: f32) -> NextFrame {
        (self.next)()
    }
}

fn options(frames: u64) -> fairlightui_baseview::Options {
    fairlightui_baseview::Options::new(f64::from(common::WIDTH), f64::from(common::HEIGHT))
        .with_natural(Size::new(common::WIDTH, common::HEIGHT))
        .with_frames(frames)
}

/// An idle editor draws once when it opens, and again only when woken.
#[test]
fn an_idle_editor_draws_only_when_woken() {
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let frames = Arc::new(AtomicUsize::new(0));
    let moving = Arc::new(AtomicBool::new(false));
    let app = Counted {
        frames: frames.clone(),
        next: Box::new({
            let moving = moving.clone();
            move || {
                if moving.load(Ordering::SeqCst) {
                    NextFrame::Now
                } else {
                    NextFrame::Idle
                }
            }
        }),
    };

    let window = fairlightui_baseview::open(None::<&Never>, options(2), app).expect("window");
    let waker = window.waker();
    let idle = Duration::from_millis(400);
    let waking = std::thread::spawn({
        let frames = frames.clone();
        move || {
            std::thread::sleep(idle);
            let while_idle = frames.load(Ordering::SeqCst);
            moving.store(true, Ordering::SeqCst);
            waker.request_poll();
            while_idle
        }
    });

    let start = Instant::now();
    window.run_until_closed().expect("run");

    let while_idle = waking.join().expect("waking thread");
    assert_eq!(while_idle, 1, "frames drawn while idle");
    assert_eq!(frames.load(Ordering::SeqCst), 2, "frames drawn in all");
    assert!(start.elapsed() >= idle, "closed before it was woken");
}

/// `After` paces frames, however often the window is woken in between.
///
/// Each wake asks the app again. If every answer armed a timer of its own, the
/// wakes would start chains of frames and the editor would draw far faster
/// than it asked to.
#[test]
fn after_paces_frames_through_wakes() {
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let interval = Duration::from_millis(100);
    let frames = Arc::new(AtomicUsize::new(0));
    let app = Counted {
        frames: frames.clone(),
        next: Box::new(move || NextFrame::After(interval)),
    };

    let window = fairlightui_baseview::open(None::<&Never>, options(4), app).expect("window");
    let waker = window.waker();
    let done = Arc::new(AtomicBool::new(false));
    let waking = std::thread::spawn({
        let done = done.clone();
        move || {
            while !done.load(Ordering::SeqCst) {
                waker.request_poll();
                std::thread::sleep(Duration::from_millis(5));
            }
        }
    });

    let start = Instant::now();
    window.run_until_closed().expect("run");
    let elapsed = start.elapsed();
    done.store(true, Ordering::SeqCst);
    waking.join().expect("waking thread");

    // The first frame comes when the window opens; the other three are paced.
    assert_eq!(frames.load(Ordering::SeqCst), 4, "frames drawn");
    assert!(
        elapsed >= interval * 3,
        "four frames in {elapsed:?}, faster than one per {interval:?}"
    );
}

/// An uninhabited window type, so `None::<&Never>` picks the unparented path.
enum Never {}

impl raw_window_handle::HasWindowHandle for Never {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        match *self {}
    }
}
