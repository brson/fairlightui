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

/// Hold for the length of a test, so one window is open at a time.
///
/// Each window makes a Vulkan device of its own, and several alive at once
/// in one process segfaulted inside the Vulkan loader now and then, as
/// `fairlightui-view`'s tests found; the test harness runs tests on threads
/// side by side. Poisoning is ignored: a failed assertion in one test says
/// nothing about the next.
fn one_window() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// A meter that counts its frames and answers `next_frame` as it is told.
struct Counted {
    frames: Arc<AtomicUsize>,
    next: Box<dyn Fn() -> NextFrame + Send>,
}

impl fairlightui_baseview::App for Counted {
    fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}

    fn text_scale(&mut self, _scale: f32) {}

    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        self.frames.fetch_add(1, Ordering::SeqCst);
        common::meter_scene(0.5, metrics)
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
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
    let _one = one_window();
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
    // Woken, it asks for a scene every frame, and each is built while the
    // one before it is drawn: the window closing after its second frame may
    // leave a third built and never drawn.
    let built = frames.load(Ordering::SeqCst);
    assert!((2..=3).contains(&built), "{built} scenes built in all");
    assert!(start.elapsed() >= idle, "closed before it was woken");
}

/// `After` paces frames, however often the window is woken in between.
///
/// Each wake asks the app again. If every answer armed a timer of its own, the
/// wakes would start chains of frames and the editor would draw far faster
/// than it asked to.
#[test]
fn after_paces_frames_through_wakes() {
    let _one = one_window();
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
    // Each scene is built while the one before it is drawn, so the window
    // closing after its fourth frame may leave a fifth built and never
    // drawn, when drawing is slow enough for the next `After` to come due
    // first. Chains of frames started by the wakes would close the window
    // early, which the time taken catches.
    let built = frames.load(Ordering::SeqCst);
    assert!((4..=5).contains(&built), "{built} scenes built for four frames");
    assert!(
        elapsed >= interval * 3,
        "four frames in {elapsed:?}, faster than one per {interval:?}"
    );
}

/// A box that springs to wherever `right` says, counting the scenes built.
struct Sliding {
    built: Arc<AtomicUsize>,
    right: Arc<AtomicBool>,
    /// Set when `right` changes, and taken by the next `next_frame`.
    dirty: Arc<AtomicBool>,
}

impl fairlightui_baseview::App for Sliding {
    fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}

    fn text_scale(&mut self, _scale: f32) {}

    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        use fairlightui_core::prelude::*;
        use fairlightui_core::motion::{Motion, Spring};
        self.built.fetch_add(1, Ordering::SeqCst);
        let x = if self.right.load(Ordering::SeqCst) { 120.0 } else { 0.0 };
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x343434)), |b| {
            b.leaf(
                Node::rounded(Style::stack().at(x, 40.0).size(80.0, 80.0), Albedo::hex(0x424648), 8.0)
                    .motion(Motion::Spring(Spring::new(0.5, 0.0))),
            );
        });
        let layout = layout::solve(tree, Size::new(200.0, 160.0), metrics);
        fairlightui_core::scene::Scene::new(display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO)
    }

    /// Only when something changed, and otherwise a slow heartbeat, so a host
    /// that failed to drive the transition shows as a slow test rather than a
    /// hung one.
    fn next_frame(&self, _t: f64) -> NextFrame {
        if self.dirty.swap(false, Ordering::SeqCst) {
            NextFrame::Now
        } else {
            NextFrame::After(Duration::from_secs(2))
        }
    }
}

/// A transition draws at every refresh until it arrives, without building the
/// scene again: the scene it is moving towards is already built.
#[test]
fn a_transition_draws_without_building() {
    let _one = one_window();
    if !has_display() {
        println!("no DISPLAY: skipped");
        return;
    }

    let built = Arc::new(AtomicUsize::new(0));
    let right = Arc::new(AtomicBool::new(false));
    let dirty = Arc::new(AtomicBool::new(false));
    let app = Sliding { built: built.clone(), right: right.clone(), dirty: dirty.clone() };
    let options = fairlightui_baseview::Options::new(200.0, 160.0).with_frames(12);

    let window = fairlightui_baseview::open(None::<&Never>, options, app).expect("window");
    let waker = window.waker();
    let poked = Arc::new(std::sync::Mutex::new(None));
    let poking = std::thread::spawn({
        let poked = poked.clone();
        move || {
            std::thread::sleep(Duration::from_millis(300));
            right.store(true, Ordering::SeqCst);
            dirty.store(true, Ordering::SeqCst);
            *poked.lock().unwrap() = Some(Instant::now());
            waker.request_poll();
        }
    });

    window.run_until_closed().expect("run");
    let closed = Instant::now();
    poking.join().expect("poking thread");

    let poked = poked.lock().unwrap().expect("poked before closing");
    assert_eq!(built.load(Ordering::SeqCst), 2, "scenes built");
    assert!(
        closed - poked < Duration::from_millis(1500),
        "the transition's frames took {:?}; were they drawn at all?",
        closed - poked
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
