# Android

`fairlightui-android` draws an `App` into a NativeActivity's window with
wgpu: Vulkan where the device has it, GLES where it does not. It is the
fourth host, after the viewer's window, the plugin's and the web page's, and
like the viewer's and the plugin's a thin window around `fairlightui-host`'s
`Front`, which builds the app's scenes on a thread of its own. The crate docs
in `crates/fairlightui-android/src/lib.rs` say how an application uses it.

It runs on the emulator, which draws in software, and on one phone, whose
GPU is a PowerVR DXT-48-1536 on Vulkan.

## Trying it

```text
just android-emulator      # in a second shell, or in the background
just android               # build the APK, install it, start it
adb logcat -s fairlightui  # its log
```

`just android-apk` only builds. The APK is
`target/debug/apk/examples/library.apk`, holding an arm64 library for phones
and an x86_64 one for the emulator. `just android release` and
`just android-apk release` are the same in the release profile, into
`target/release/`: 13 MB against the debug build's 107 MB, and the one to
put on a phone, over Wi-Fi especially, and the only one whose times mean
anything. It is signed with the debug key, so a release build replaces a
debug one on a device without uninstalling it; it is not for publishing.

Debug info is split out of the libraries before they go in the APK
(`strip = "split"`), and kept beside them in
`target/<profile>/apk/examples/lib/*/liblibrary.dwarf`. It is the swatch library, with every
swatch and `uilib/` file compiled in; `DOCUMENT` in
`crates/fairlightui-android/examples/library.rs` picks the swatch.

`just android-test` builds a crate's tests for x86_64 Android and runs them
on the emulator through adb, `fairlightui-gpu` by default. Its render tests
are the ones worth it there: they draw on the emulator's driver rather than
the host's, which is how the half-float fault below was found.

## The test app

`crates/fairlightui-mobile` is a second APK, `org.fairlightui.mobile`,
labelled "fui mobile", which installs beside the library rather than over
it. It shows `swatches/mobile.fui`, which says `fill`, so it is laid out in
the window in dp -- the surface's pixels over the density -- rather than
letterboxed: one column upright and two on its side. Its `size`, 412x916,
a 1080x2400 phone's screen in dp, is what it is in a PNG. Targets are 48px
and type 12px and up, since uilib's controls are a desktop's. It is where the features under
[Not done](#not-done) get built and tried, a section each:

- **Insets**, the amber at the edges: `window.inset`, where the status bar,
  the navigation bar and a camera's cutout are drawn over the scene. The
  rest is pinned inside them.
- **TAP**, a tab row and a counter: what works now.
- **TWO FINGERS**, a pair of faders, which two fingers move at once.
- **SCROLL**, twenty rows to pick, in a `scroll = vertical` box that
  takes what is left of its half. A drag scrolls it and picks nothing, a
  tap picks a row, and a fling coasts.
- **HDR**, emission at 1, 2, 4 and 8 times diffuse white, which SDR
  clips alike.

```text
just android-phone-emulator   # in a second shell, or in the background
just android-mobile           # build, install, start; `release` as for the library
```

The document opens in the viewer too, `just view swatches/mobile.fui`, and
its tests are in `fairlightui-lang`'s `documents.rs`: the audit finds
nothing, a drag on the list scrolls it and picks nothing, a tap picks the
row under it, each fader moves its own slot.

## Timing

```text
adb shell setprop debug.fairlightui.timing 1
just android release
adb logcat -s fairlightui
```

With the property set when the app starts, it draws back to back, builds
the scene for every frame, and every two seconds logs where the frames went:
the build, the wait for a swapchain image, the CPU's share of drawing, and
the renderer's own breakdown, the GPU's time per pass among it where the
device has timestamp queries. The renderer waits for the GPU after each
frame to measure it, which costs throughput, so the frame rate reported is a
floor.

`setprop debug.fairlightui.timing rate` measures neither the GPU nor its
passes, so the rate it reports is the rate the app draws at, building every
frame; its `draw` is the CPU's whole share of drawing, submitting included.
`setprop debug.fairlightui.timing 0` and a restart turn timing off.
`debug.` properties can be set from adb without root.

The emulator's numbers are lavapipe's, on the host's CPU: about five frames
a second for the library swatch, the deferred pass the most of it. They say
the measuring works, and nothing about a phone.

On the PowerVR phone, release build, landscape at 2424x1080, the library
swatch measured 20 frames a second, steady. Per frame: the scene built in
3.0 ms, `submit` took 17.5 ms of CPU, and the GPU 27 ms, of which deferred
lighting 13.1, rects 7.4, height 2.5, bloom 2.3 and output 0.6. The same
swatch on a Radeon 780M at 1120x563 is 0.9 ms of submit and 2.8 ms of GPU,
in the same proportions: about 10 ms of GPU per million pixels on the phone
against 4.4 on the laptop. Those GPU times are too high to be the whole
story, since the app holds 60 Hz below.

The `submit` twenty times the laptop's was wgpu-hal's: it destroyed every
Vulkan framebuffer each time a command encoder was recycled, and PowerVR
builds a render target per framebuffer, about 15 ms of CPU a frame in all.
With [wgpu patched](#patched-wgpu), `rate` mode
went from 45-50 frames a second, with `draw` 15.3 ms, to a steady 60, the
display's rate, with `draw` 5.3 ms, `build` 2.4 and `acquire` 8.8, which is
waiting for vsync. The profile still has one render target made a frame,
which is the output pass's, into the swapchain image: wgpu wraps the image
in a new texture at every acquire, so the view and the framebuffer key are
new every frame. Nothing above wgpu can keep a view per image; a fix is
wgpu-hal keeping a framebuffer per swapchain image until the swapchain is
reconfigured. It costs perhaps half a millisecond of the main thread a
frame, the freeing being on the driver's own thread, so it waits.

## The toolchain

- The NDK, with `ANDROID_NDK_HOME` and `ANDROID_NDK_ROOT` set. The sandbox
  image has r29 (`29.0.14206865`), SDK platform 35 and build-tools 35.
- `rustup target add aarch64-linux-android x86_64-linux-android`.
- `cargo install cargo-apk`. It is deprecated, but it builds a NativeActivity
  APK with no Java and no Gradle, and does here with NDK r29. It finds the
  NDK's linker itself; only `just android-test`, which is plain cargo, sets
  the linker and `cc` variables. A Gradle project is the way off it, and
  will be wanted anyway for anything Java has and the NDK does not, such as
  HDR. Insets are asked of the decor view through JNI instead.

The C in the tree is `blake3`, through `bcts` and rustmax, and builds with
the NDK's clang.

## The emulator

It needs `/dev/kvm`, which the sandbox is given when the host has it. The
recipe makes an AVD named `fui` on the `android-35` `google_apis` x86_64
image the first time, and starts it with no window. It boots in about
fifteen seconds.

The GPU mode is the thing to get right:

| `-gpu` | What happens |
| --- | --- |
| `swiftshader_indirect` | the emulator segfaults during boot |
| `swangle_indirect` | boots; the emulator segfaults when wgpu makes a pipeline |
| `guest` | works: Vulkan on lavapipe, inside the guest |

`swangle_indirect` dies in the emulator's own SwiftShader, which logs
`SPIR-V ERROR: Invalid source language operand: 10` before it goes: naga
marks its SPIR-V as WGSL, and that SwiftShader predates the value. Emulator
37.3.10 is the newest there is on either channel, so an upgrade does not
help. Hence `guest`.

Driving it is adb:

```text
adb shell input tap 160 764               # device pixels
adb shell input swipe 372 830 372 700 400 # a drag, over 400 ms
adb exec-out screencap -p > shot.png
adb shell input keyevent KEYCODE_HOME     # into the background
adb shell input keyevent KEYCODE_BACK     # back, which the app takes first
adb shell cmd uimode night yes            # dark mode
adb shell settings put system accelerometer_rotation 0
adb shell settings put system user_rotation 1   # landscape; 0 back
adb shell wm size 1080x2400; adb shell wm density 420   # a phone's screen
```

The AVD's own screen is 320x640 at 160 dpi, smaller than any phone. A
reboot forgets `wm size`.

`just android-phone-emulator` (and `-window`) starts a second AVD,
`fui-phone`, made from the Pixel 7's profile with its screen halved: 540x1200
at 210 dpi, which is the Pixel's 411x914 dp at a quarter of the pixels, since
lavapipe draws every one on the CPU. Its system bars are a phone's, which is
what insets want, and the mobile app fills it with no letterbox to speak
of. Run one emulator at a time: the recipes call `adb` with no `-s`,
which wants a single device.

What the emulator cannot say: how fast the deferred pipeline is on a phone's
tiled GPU, whether Adreno's or Mali's drivers draw it right, and anything
about HDR. Those want a phone.

## The host

**The surface comes and goes.** Android takes an activity's window away when
it goes into the background and gives it a new one when it comes back. The
host drops the swapchain on `suspended` and makes another on `resumed`;
the instance, adapter, device, renderer, glyph atlas and app all stay, so
coming back costs a swapchain. winit's `Window` on Android stands for
whichever native window the activity has, so it is made once.

**Every finger is a pointer.** An event says which pointer it is from, and
the host numbers a finger as Android does, from landing to lifting. The
router keeps a gesture for each: two fingers drag two faders, one scrolls a
list while another holds a slider in it, and a finger on a control another
holds does nothing. A finger landing is a move there and a press, and
lifting is a release and a leave, or the last control touched would stay
hovered. `touch.rs` is that, tested off Android. Hover is one for all the
fingers, the last one's; `App::pointer` is told every control held down, so
two buttons held at once both read `pressed`.

**The scheme comes from Java.** winit's `Window::theme` is always `None` on
Android, and the `AConfiguration` android-activity keeps, which it reads
from the asset manager, went on saying light on the emulator after dark mode
was turned on while the process ran, though it read right at a start in
either mode. The host asks the activity's `Resources` through JNI instead,
at a resume and at every configuration change, which winit reports as
`ScaleFactorChanged`.

**Insets come from Java too.** winit 0.30 drops Android's insets, so the
host asks the activity's decor view for its root `WindowInsets` through JNI
before every frame, the system bars' and the cutout's from Android 11 and
the system window's before it, and passes them in dp to `App::inset`. Every
frame and not on a change, since there is no callback without a Java class
of our own, and turning the phone from one side to the other moves the
cutout without changing the window's size. A dozen JNI calls, against a
frame. The phone emulator's cutout makes its status bar 104dp upright; on
its side the bar is thin, and the cutout's 104dp is on whichever side the
top of the phone is.

**Back is the app's first.** The back button and the back gesture come
from winit as a press of `NamedKey::BrowserBack`, which the host hands to
`App::back` on the build thread. An app that went somewhere builds again;
one that did not is at its start, and the host does what Android would and
puts the task in the background with `moveTaskToBack`, through JNI. It does
not finish the activity, which is what Android's own default does from
Android 12 on as well, and which the next section says the host cannot
survive. winit marks every key but volume handled, so Android does nothing
of its own with back. `adb shell input keyevent KEYCODE_BACK` presses it.
Predictive back, the default for apps targeting Android 16, sends no key
and wants an `OnBackInvokedCallback`, a Java class; the apps here target
35.

**One activity a process.** winit makes one event loop a process, and
android-activity holds the activity's `onDestroy` on Android's main thread
until `android_main` returns, which winit never asks of it, since it drops
`Destroy` on the floor. So an activity destroyed while its process lives
hangs Android's main thread for good: an ANR at the next touch, and an app
that stays resident but never comes to the front again. And if
`android_main` did return, the next launch in that process could not make
its event loop. The host keeps to one activity a process three ways:

- The manifest lists every change of configuration in `configChanges`, so
  Android never destroys the activity to make it again. A change of font
  size, which was not listed, reproduced the hang on the emulator.
- When the window goes, and on each turn of the loop while there is none,
  the host asks the activity through JNI whether it `isFinishing` or
  `isChangingConfigurations`. If so it leaves the loop, and `run` ends the
  process.
- A panic aborts the process rather than unwinding. android-activity would
  catch it, finish the activity and leave the process alive, and the next
  launch would panic again at the event loop.

What is left: Android destroying a stopped activity it is not finishing,
which "Don't keep activities" asks for, would still hang, since nothing the
activity says gives it away (on the emulator that setting did not destroy
it at all). A launch that clears the task, `am start -f 0x10008000`, makes
the new activity before destroying the old, and the second `android_main`
panics at the event loop; the process ends, and the next launch is clean.
The way out of all of it is an event loop that outlives an activity, which
is winit's to give or a host of our own.

**Logs go to logcat**, under the tag `fairlightui`, panics included:
standard output goes nowhere. `logcat()` sets that up, and `run` calls it.

A document that is standing still asks for no frames, and the app sits at
no CPU.

## Profiling

```text
just android release
just android-profile        # or `just android-profile 20` for 20 seconds
```

starts the app with timing in `rate` mode, samples its CPU with call stacks
using the NDK's simpleperf for ten seconds, and writes
`target/android-profile/report.txt`, the time in each function itself, and
`children.txt`, the time under each, callees included. Our library is
symbolised from the unstripped build in `target/<target>/release/examples`;
the system's and the driver's from what simpleperf pulls off the device.
It wants python3 for the NDK's scripts.

simpleperf can only attach to an app that is debuggable, short of a rooted
phone, so the demo's manifest says it is, in release builds too. There is
no Java, which is what that slows.

## Waiting for the GPU on PowerVR

The PowerVR driver answered a wait with no timeout, which wgpu passes as
`UINT64_MAX` nanoseconds, with `VK_TIMEOUT` on work that, not waited for,
finished. The renderer waits in one-second slices instead, retried
(`wait_for_gpu` in `fairlightui-gpu`), which every driver should take as the
same wait. Only measuring and readbacks wait; drawing never does.

wgpu makes the same wait itself in `Surface::configure`, to have the GPU
idle before the swapchain changes, and turns the timeout into a validation
error, which panics. A phone rotated while a frame was on the GPU crashed
so, now and then: `Failed to wait for GPU to come idle before reconfiguring
the Surface`. `Swapchain` waits in slices before every configure, so
wgpu's wait finds the work done.

## Patched wgpu

wgpu comes from a fork, `brson/wgpu`, branch `fairlightui-framebuffers`:
the 30.0.1 release and one commit, pinned by `rev` in the workspace's
`[patch.crates-io]`. Every crate of wgpu's workspace is patched from it, not
only wgpu-hal, because wgpu-hal from git brings naga and wgpu-types from git
with it, and wgpu-core has to use the same ones.

The commit: wgpu-hal's Vulkan backend caches a `VkFramebuffer` per render
pass in each command encoder, and destroyed the whole cache in `reset_all`,
which runs whenever wgpu-core recycles an encoder whose submission has
completed. So every pass of every frame made a new framebuffer. The PowerVR
driver builds a hardware render target for each, with memory from the
kernel, and frees it on a worker thread; for the renderer's 28 or so passes
that was about 15 ms of CPU a frame. The patch keeps framebuffers used since
the last reset and destroys the rest. One whose attachments are gone is never
looked up again, since the key holds the views' identities, and is destroyed
a reset later. wgpu-hal 30.0.2 has the same code.

When wgpu is upgraded, rebase the commit onto the new release or drop the
patch if upstream has fixed it; the fix is not yet offered upstream.

## Shader debug info on PowerVR

A debug build turns on wgpu's `InstanceFlags::DEBUG`, with which wgpu-core
hands every shader's WGSL to the backend, and naga writes it into the
SPIR-V as debug info. The PowerVR compiler aborts on that
(`SIGABRT` in `spvcompiler::LLVMDIWriter::Init`, under
`vkCreateGraphicsPipelines`), before the first frame and with nothing in
the `fairlightui` log; `adb logcat -b crash` has it. The host makes its
instance without `DEBUG`, in either profile. Validation stays.

## Shaders and lavapipe

wgpu withholds `SHADER_F16_IN_F32` on Mesa's llvmpipe and lavapipe unless the
device has native f16, and the emulator's lavapipe does not. Without it naga
refuses `pack2x16float`, `unpack2x16float` and `quantizeToF16`, and every
pipeline fails. The rect shader packs its colours as 16-bit unorms for this
reason. Phones and GLES are not affected, but the emulator is the only
Android test bed there is, so keep those three builtins out of the shader.

## Not done

What the phone still lacks, roughly in the order it is worth doing. The
first two are small and make the phone sheet feel native; after them, text
input if the aim is real apps, and phone-sized controls if it is writing
them comfortably.

**Missing features**

- **Long press.** A touch has no right click, so `AltActivate`, a
  control's secondary action, cannot be reached on a phone. A long press
  would be it: a timer in the router, cancelled by moving past the slop.
- **Text input and the soft keyboard.** The router edits a focused `field`
  and the desktop viewer types into it, but the Android host sends it no
  key or text events. On Android it also means showing and hiding the IME
  through JNI, taking composed text, and moving the layout so the keyboard
  does not cover the field. The largest item here, and what a real app with
  a search box needs. Planned in [Text entry](text-entry.md), which found
  that NativeActivity under winit can type plain ASCII and nothing else.
- **TalkBack.** Controls carry roles, labels and values for accessibility,
  and nothing hands them to Android. Large; AccessKit is the likely way.
- **Gestures of two fingers together**, such as a pinch: every finger is a
  pointer, and nothing reads two at once.
- **Haptics.** No tick on a press, as native controls give. Small, through
  JNI's `View.performHapticFeedback`.
- **HDR.** The host draws SDR and asks the display nothing.

**Polish on what is there**

- **A row flashes pressed as a list scrolls.** A press on a button in a
  scrolled box shows pressed at once and lets go when the drag becomes a
  scroll, so the row under the finger blinks. Android waits about 100 ms
  before showing a press inside a scrolling container; the router could do
  the same for a press that may yet become a scroll.
- **Phone-sized controls, and writing them less often.** uilib's controls
  are a desktop's, 28px buttons and 7px labels, so `swatches/mobile.fui`
  writes its own buttons, captions, rows and faders as components in the
  file, sharing a finger's sizes in a `phone` record. Still open: whether
  those belong in a file of their own, or uilib controls should scale to a
  phone.
- **uilib's slider probably has dead ends.** Its control is the thumb's
  travel, inset from the track, as the phone sheet's faders were, so the
  half of a thumb at an end that overhangs the travel hits nothing. The
  faders were fixed by making the whole track the control with
  `travel = vertical(own - thumb)`; the slider has not been checked.
- **Scrolling** has no overscroll bounce or edge glow, no indicator, no
  accessibility for the box, and a drag in nested scrolled boxes goes to
  the innermost that can scroll rather than the one along the drag. The
  clip is a rectangle, so a rounded list's rows have square corners. A
  leaving transition of content in a scrolled box can draw unscrolled if
  what it was drawn after is gone too.
- **`pressed` and hover.** Hover is one for all the fingers, the last
  one's, and a finger other than the last shows its button pressed however
  far it has slid off.
- **Insets before Android 11** come from the system window's insets, and
  are untested: on an older phone that does not draw edge to edge they may
  pad for bars the scene is not under. Rounded display corners are not
  insets and are not read.

**Robustness and reach**

- **Activities destroyed without finishing**, as "Don't keep activities"
  asks, still hang, and a second activity in one process crashes: see [One
  activity a process](#the-host). Both want an event loop that outlives an
  activity.
- **Speed on a phone.** The library swatch holds 60 Hz on the PowerVR
  phone with the wgpu-hal patch, though timing mode `1` said the GPU took
  27 ms a frame; waiting for the GPU after every frame likely lets its clock
  drop, so that number is too high by an unknown amount. Nothing has been
  measured on a 120 Hz display, or on Adreno or Mali.
- **Other hosts.** The web canvas keeps its first shape and the plugin
  host is not told a window, so `fill` and `window.inset` lay out only on
  Android and in the viewer; the web host sends every pointer as the mouse,
  though a browser says which finger an event is from.
- **`swangle_indirect`**, which would want naga's SPIR-V without the WGSL
  source marker.
