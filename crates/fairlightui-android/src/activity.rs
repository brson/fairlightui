//! The host: the activity's window, the surface on it while there is one,
//! and the frames asked of winit's event loop.
//!
//! The app is on a thread of its own, behind a [`Front`]: its scenes are
//! built there, and `android_main`'s thread -- which is not Android's main
//! thread -- routes touches, springs the animator towards the scene last
//! built, and draws. A build that runs long holds up the next scene, not a
//! scroll or a transition already on its way.

use std::sync::{Arc, Once};
use std::time::Instant;

use android_logger::Config;
use fairlightui_core::fit::Fit;
use fairlightui_core::window::{DevicePoint, DeviceSize, ScaleFactor};
use fairlightui_core::interact::{Event, Modifiers, Pointer};
use fairlightui_core::node::Edges;
use fairlightui_gpu::{Renderer, Swapchain, best_adapter, surface_choice};
use fairlightui_host::{App, Front, Link, Notice, Scheme};
use jni::objects::JObject;
use jni::{JavaVM, jni_sig, jni_str};
use rmx::log::LevelFilter;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, KeyEvent, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::platform::android::EventLoopBuilderExtAndroid;
use winit::platform::android::activity::AndroidApp;
use winit::window::{Window, WindowId};

use crate::timing::{self, Mode, Stages};
use crate::touch::{self, Phase};

/// Send `log` and panics to logcat, under the tag `fairlightui`, and make a
/// panic end the process.
///
/// Standard output goes nowhere on Android, so without this a panic is a
/// process that vanished. [`run`] does it; an app that can fail before then
/// does it first.
///
/// A panic aborts rather than unwinds. android-activity catches a panic out
/// of `android_main` and finishes the activity, but the process lives on,
/// and the next launch in it runs `android_main` again, where winit refuses
/// a second event loop: an app that never comes back to the front until it
/// is killed. Aborted, it is a crash, with a tombstone in
/// `adb logcat -b crash`, and the next launch starts a new process.
pub fn logcat() {
    static HOOK: Once = Once::new();
    android_logger::init_once(Config::default().with_max_level(LevelFilter::Info).with_tag("fairlightui"));
    HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            rmx::log::error!("{info}");
            std::process::abort();
        }))
    });
}

/// Run the app `make` makes in the activity `android` was handed to
/// `android_main` for, until the activity finishes, and then end the
/// process.
///
/// `make` is called on the thread the app's scenes are built on, which is
/// not this one, since a document cannot move between threads, with a
/// [`Link`] to that thread for the app's other threads to send on.
///
/// winit makes one event loop a process, so an activity made again in the
/// same process could not run. And android-activity holds the activity's
/// `onDestroy` until `android_main` returns, which winit never asks of it:
/// Android's main thread waits forever, and every touch after is an ANR.
/// So the host watches for the activity leaving for good, and the process
/// goes with it.
pub fn run<A: App + 'static>(android: AndroidApp, make: impl FnOnce(Link) -> A + Send + 'static) -> ! {
    logcat();

    // A second activity in one process -- Android makes the new one before
    // destroying the old when a launch clears the task -- is refused here.
    let event_loop = EventLoop::<Built>::with_user_event()
        .with_android_app(android.clone())
        .build()
        .unwrap_or_else(|e| panic!("a second activity in this process, which winit cannot run: {e}"));
    event_loop.set_control_flow(ControlFlow::Wait);
    let proxy = event_loop.create_proxy();
    let start = Instant::now();
    let front = Front::spawn(
        make,
        start,
        scheme_of(&android),
        text_scale_of(&android),
        // Closed is the activity going, and with it the need for frames.
        move || {
            let _ = proxy.send_event(Built);
        },
        say,
    );
    let timing = timing::asked().map(Stages::new);
    match timing.as_ref().map(|s| s.mode) {
        Some(Mode::Gpu) => rmx::log::info!("timing: on; drawing back to back, and waiting for the GPU after every frame"),
        Some(Mode::Rate) => rmx::log::info!("timing: the rate; drawing back to back, the GPU not measured"),
        None => {}
    }
    let mut host = Host {
        swapchain: None,
        gpu: None,
        window: None,
        front,
        android,
        start,
        timing,
        resized: None,
    };
    event_loop.run_app(&mut host).expect("run");
    rmx::log::info!("the activity is going; so is the process");
    drop(host);
    std::process::exit(0)
}

/// `Configuration.UI_MODE_NIGHT_MASK` and `UI_MODE_NIGHT_YES`.
const UI_MODE_NIGHT_MASK: i32 = 0x30;
const UI_MODE_NIGHT_YES: i32 = 0x20;

/// The scheme the system is in, from the activity's resources.
///
/// Not from the `AConfiguration` android-activity keeps, which it reads from
/// the asset manager: on the emulator that went on saying light after dark
/// mode was turned on while the process ran, though a start in either mode
/// read right. Java's `Resources` has the change by the time the activity
/// hears of it.
fn scheme_of(android: &AndroidApp) -> Scheme {
    let ui_mode = with_activity(android, |env, activity| {
        let resources = env
            .call_method(activity, jni_str!("getResources"), jni_sig!("()Landroid/content/res/Resources;"), &[])?
            .l()?;
        let config = env
            .call_method(&resources, jni_str!("getConfiguration"), jni_sig!("()Landroid/content/res/Configuration;"), &[])?
            .l()?;
        env.get_field(&config, jni_str!("uiMode"), jni_sig!("I"))?.i()
    })
    .expect("read the activity's uiMode");
    match ui_mode & UI_MODE_NIGHT_MASK {
        UI_MODE_NIGHT_YES => Scheme::Dark,
        _ => Scheme::Light,
    }
}

/// The reader's font size, as Settings has it, where the app may ask; one
/// where it may not.
fn text_scale_of(android: &AndroidApp) -> f32 {
    #[cfg(feature = "system")]
    // SAFETY: android-activity's VM and activity, alive as long as `android`.
    let said = unsafe { fairlightui_system::android::text_scale(android.vm_as_ptr(), android.activity_as_ptr()) };
    #[cfg(not(feature = "system"))]
    let said = None;
    said.unwrap_or(1.0)
}

/// Put the activity's task in the background, as the system does on back
/// at a launcher's first activity, since Android 12: the app keeps its
/// state, and comes back as it was.
///
/// The system does not do it itself because winit says it handled the back
/// key, which it says of every key but the volume keys.
fn to_background(android: &AndroidApp) {
    with_activity(android, |env, activity| {
        env.call_method(activity, jni_str!("moveTaskToBack"), jni_sig!("(Z)Z"), &[jni::sys::JNI_TRUE.into()])?.z()
    })
    .expect("put the activity's task in the background");
}

/// Whether the activity is going for good: finishing, or about to be made
/// again for a configuration change the manifest does not list.
///
/// Both are known by the time its window goes. Android destroying a
/// stopped activity it is not finishing, which "Don't keep activities"
/// does, says neither, and still hangs; see `botdocs/android.md`.
fn leaving(android: &AndroidApp) -> bool {
    with_activity(android, |env, activity| {
        let finishing = env.call_method(activity, jni_str!("isFinishing"), jni_sig!("()Z"), &[])?.z()?;
        let changing = env.call_method(activity, jni_str!("isChangingConfigurations"), jni_sig!("()Z"), &[])?.z()?;
        Ok(finishing || changing)
    })
    .expect("ask the activity whether it is finishing")
}

/// How far in from each edge of the activity's window the system draws
/// over it, in its pixels: the status and navigation bars and a camera's
/// cutout. Nothing before the window is laid out.
///
/// winit 0.30 does not say, so it is asked of the window's decor view.
/// Asked every frame, which is a dozen JNI calls: there is no callback
/// for a change without a Java class of our own.
fn insets(android: &AndroidApp) -> Edges {
    with_activity(android, |env, activity| {
        let window = env.call_method(activity, jni_str!("getWindow"), jni_sig!("()Landroid/view/Window;"), &[])?.l()?;
        let decor = env.call_method(&window, jni_str!("getDecorView"), jni_sig!("()Landroid/view/View;"), &[])?.l()?;
        let insets = env
            .call_method(&decor, jni_str!("getRootWindowInsets"), jni_sig!("()Landroid/view/WindowInsets;"), &[])?
            .l()?;
        if insets.is_null() {
            return Ok(Edges::ZERO);
        }
        // Android 11 says which insets; before it, the system window's are
        // the bars, and a cutout is inside them.
        if AndroidApp::sdk_version() >= 30 {
            let types = jni_str!("android/view/WindowInsets$Type");
            let bars = env.call_static_method(types, jni_str!("systemBars"), jni_sig!("()I"), &[])?.i()?;
            let cutout = env.call_static_method(types, jni_str!("displayCutout"), jni_sig!("()I"), &[])?.i()?;
            let i = env
                .call_method(&insets, jni_str!("getInsets"), jni_sig!("(I)Landroid/graphics/Insets;"), &[(bars | cutout).into()])?
                .l()?;
            let mut side = |name| env.get_field(&i, name, jni_sig!("I")).and_then(|v| v.i());
            Ok(Edges {
                left: side(jni_str!("left"))? as f32,
                top: side(jni_str!("top"))? as f32,
                right: side(jni_str!("right"))? as f32,
                bottom: side(jni_str!("bottom"))? as f32,
            })
        } else {
            let mut side = |name| env.call_method(&insets, name, jni_sig!("()I"), &[]).and_then(|v| v.i());
            Ok(Edges {
                left: side(jni_str!("getSystemWindowInsetLeft"))? as f32,
                top: side(jni_str!("getSystemWindowInsetTop"))? as f32,
                right: side(jni_str!("getSystemWindowInsetRight"))? as f32,
                bottom: side(jni_str!("getSystemWindowInsetBottom"))? as f32,
            })
        }
    })
    .expect("ask the window for its insets")
}

/// `f` with the activity, on this thread attached to the VM.
fn with_activity<T>(
    android: &AndroidApp,
    f: impl FnOnce(&mut jni::Env, &JObject) -> jni::errors::Result<T>,
) -> jni::errors::Result<T> {
    // SAFETY: the VM and the activity are android-activity's, and live as
    // long as `android` does. The activity is a global reference, which
    // `JObject` does not delete.
    let vm = unsafe { JavaVM::from_raw(android.vm_as_ptr().cast()) };
    vm.attach_current_thread(|env| {
        let activity = unsafe { JObject::from_raw(env, android.activity_as_ptr().cast()) };
        f(env, &activity)
    })
}

/// What outlives the surface: everything it took to make one.
struct Gpu {
    renderer: Renderer,
    adapter: wgpu::Adapter,
    instance: wgpu::Instance,
}

struct Host {
    /// Declared first so it is dropped first, before the window it is on.
    /// `None` while the activity is in the background and has no window.
    swapchain: Option<Swapchain>,
    gpu: Option<Gpu>,
    /// The activity's window. winit's stands for whichever native window
    /// the activity has, so it is made once and outlives the surfaces on it.
    window: Option<Arc<Window>>,
    /// The app, on a thread of its own, and what routes touches to it and
    /// draws its scenes here.
    front: Front,
    android: AndroidApp,
    start: Instant,
    /// Where the frames' time is going, when it was asked for; see
    /// [`timing`].
    timing: Option<Stages>,
    /// The size the window was last resized to, in physical pixels, until
    /// the next frame configures the swapchain for it.
    ///
    /// Noted rather than done, since configuring a swapchain waits for the
    /// GPU, and a window dragged to a new size in freeform or split screen
    /// is resized faster than it draws.
    resized: Option<(u32, u32)>,
}

impl Host {
    fn elapsed(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn redraw(&self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// A surface on the window the activity was just given, and the device
    /// to draw on it the first time, chosen for that surface.
    fn attach(&mut self, window: Arc<Window>) {
        let (gpu, surface) = match self.gpu.take() {
            Some(gpu) => {
                let surface = gpu.instance.create_surface(window.clone()).expect("create surface");
                (gpu, surface)
            }
            None => {
                // Without `DEBUG`, which a debug build turns on, and which
                // hands the driver each shader's WGSL as SPIR-V debug info:
                // the PowerVR compiler aborts on it.
                let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
                desc.flags.remove(wgpu::InstanceFlags::DEBUG);
                let instance = wgpu::Instance::new(desc);
                let surface = instance.create_surface(window.clone()).expect("create surface");
                let adapter =
                    pollster::block_on(best_adapter(&instance, Some(&surface))).expect("no adapter for this window");
                let info = adapter.get_info();
                rmx::log::info!("adapter: {} on {:?}", info.name, info.backend);
                let mut renderer = pollster::block_on(Renderer::with_adapter(&adapter)).expect("device");
                renderer.measure(self.timing.as_ref().is_some_and(|s| s.mode == Mode::Gpu));
                (Gpu { renderer, adapter, instance }, surface)
            }
        };
        let caps = surface.get_capabilities(&gpu.adapter);
        let (format, color_space) = surface_choice(&caps.format_capabilities, false)
            .unwrap_or_else(|| panic!("the window offers no format this can draw: {:?}", caps.format_capabilities));
        let size = window.inner_size();
        rmx::log::info!("surface: {}x{} at {:.2}x, {format:?}", size.width, size.height, window.scale_factor());
        self.swapchain = Some(Swapchain::new(
            surface,
            &gpu.adapter,
            &gpu.renderer.device,
            (format, color_space),
            (size.width, size.height),
            wgpu::TextureUsages::empty(),
        ));
        self.gpu = Some(gpu);
    }

    fn touch(&mut self, phase: TouchPhase, id: u64, pos: DevicePoint) {
        let phase = match phase {
            TouchPhase::Started => Phase::Started,
            TouchPhase::Moved => Phase::Moved,
            TouchPhase::Ended => Phase::Ended,
            TouchPhase::Cancelled => Phase::Cancelled,
        };
        let time = self.elapsed();
        let mut redraw = false;
        for &kind in touch::events(phase) {
            let event = Event { kind, pos, mods: Modifiers::default(), time, pointer: Pointer(id) };
            redraw |= self.front.input(event).redraw;
        }
        // A scroll is drawn now; anything else is drawn when its scene is
        // built, which wakes the loop.
        if redraw {
            self.redraw();
        }
    }

    /// Draw a frame: the newest scene built, or the transition towards it.
    fn frame(&mut self) {
        let (Some(swapchain), Some(gpu), Some(window)) = (self.swapchain.as_mut(), self.gpu.as_mut(), self.window.as_ref())
        else {
            return;
        };
        if let Some((width, height)) = self.resized.take() {
            swapchain.resize(width, height);
        }
        let t = self.start.elapsed().as_secs_f64();
        // In dp, the window's pixels over Android's density: a scene that
        // fills it is laid out in dp and drawn at the density, so its 48px
        // is a finger's width on any phone.
        let (w, h) = swapchain.size();
        let size = DeviceSize::from_whole((w, h));
        let dp = ScaleFactor(window.scale_factor() as f32);
        self.front.window(size.to_logical(dp).as_scene());
        let dp = dp.get();
        let i = insets(&self.android);
        self.front.inset(Edges { left: i.left / dp, top: i.top / dp, right: i.right / dp, bottom: i.bottom / dp });
        if let Some(took) = self.front.take()
            && let Some(stages) = self.timing.as_mut()
        {
            stages.build += took;
            stages.built += 1;
        }
        // Not built yet, which the first frame can be: the build thread
        // wakes the loop when it is.
        let Some(scene) = self.front.scene() else { return };
        let fit = Fit::contain(scene.viewport(), size);
        self.front.pane.ui.set_fit(fit);

        let acquiring = Instant::now();
        let Some(target) = swapchain.acquire() else {
            self.redraw();
            return;
        };
        let drawing = Instant::now();
        let moving = self.front.draw_sdr(&mut gpu.renderer, &target, (w, h), t, fit);
        // winit asks this of every window before it presents. The desktop
        // host needs it to keep frames from queueing in a Wayland
        // compositor; on Android winit does nothing with it, and taking the
        // next image already waits once every one is queued.
        window.pre_present_notify();
        target.present(&gpu.renderer.queue);
        if let Some(stages) = self.timing.as_mut() {
            stages.acquire += drawing - acquiring;
            stages.draw += drawing.elapsed();
            stages.frames += 1;
            if stages.due() {
                rmx::log::info!("{}", stages.report(gpu.renderer.take_timing()));
            }
        }

        // Timing draws back to back, building for every frame, as the
        // viewer's `--frames` does. Anything the app asked for comes from its
        // thread.
        if self.timing.is_some() {
            self.front.again();
            self.redraw();
        }
        if moving {
            self.redraw();
        }
    }
}

impl ApplicationHandler<Built> for Host {
    /// The activity has a window again, or for the first time.
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let window = match &self.window {
            Some(window) => window.clone(),
            None => {
                let window = Arc::new(event_loop.create_window(Window::default_attributes()).expect("create window"));
                self.window = Some(window.clone());
                window
            }
        };
        self.attach(window);
        // The scheme and the font size may have changed while there was no
        // window to say so.
        self.front.scheme(scheme_of(&self.android));
        self.front.text_scale(text_scale_of(&self.android));
        self.redraw();
    }

    /// The activity's window is going. The surface on it has to go first.
    fn suspended(&mut self, event_loop: &ActiveEventLoop) {
        self.swapchain = None;
        if leaving(&self.android) {
            event_loop.exit();
        }
    }

    /// With no window the loop turns only for the activity's lifecycle, so
    /// this is where a finish that comes in the background is seen.
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.swapchain.is_none() && self.window.is_some() && leaving(&self.android) {
            event_loop.exit();
        }
    }

    /// A scene built on the app's thread, ready to draw, or the app's
    /// answer to back: where it went nowhere, it goes to the background.
    fn user_event(&mut self, _event_loop: &ActiveEventLoop, _built: Built) {
        if self.front.declined_back() {
            to_background(&self.android);
        }
        self.redraw();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.resized = Some((size.width, size.height));
                self.redraw();
            }
            // winit's word for any change of configuration, which is also
            // how a change of dark mode or of the font size arrives.
            WindowEvent::ScaleFactorChanged { .. } => {
                let (scheme, text_scale) = (scheme_of(&self.android), text_scale_of(&self.android));
                rmx::log::info!("configuration changed: {scheme:?}, text scale {text_scale}");
                self.front.scheme(scheme);
                self.front.text_scale(text_scale);
                self.redraw();
            }
            WindowEvent::Touch(touch) => {
                // winit reports a touch in physical pixels.
                let pos = DevicePoint::new(touch.location.x as f32, touch.location.y as f32);
                self.touch(touch.phase, touch.id, pos);
            }
            WindowEvent::RedrawRequested => self.frame(),
            // The back button, and the back gesture, which comes as the key.
            WindowEvent::KeyboardInput {
                event: KeyEvent { logical_key: Key::Named(NamedKey::BrowserBack), state: ElementState::Pressed, repeat: false, .. },
                ..
            } => self.front.back(),
            _ => {}
        }
    }
}

/// What the app's thread wakes the event loop with: a scene is ready, or
/// the app went nowhere on back.
struct Built;

/// A notice, to logcat.
fn say(notice: &Notice) {
    let text = notice.text().trim_end();
    match notice.is_fault() {
        true => rmx::log::warn!("{text}"),
        false => rmx::log::info!("{text}"),
    }
}
