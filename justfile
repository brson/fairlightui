# The gnu ABI rather than msvc: mingw-w64 is the whole toolchain, and nothing
# in the tree wants the other one. See botdocs/windows-cross.md.
win := "x86_64-pc-windows-gnu"

default:
    just --list

# The suite reads the resources -- uilib, and the viewer's own documents --
# from this checkout, as a build from it does by default. The crates that
# read them are run again with the copies embedded in the crates, which is
# what an installed build reads; see `botdocs/plan-vio.md`.
test:
    cargo test --all
    FAIRLIGHTUI_RESOURCES=embedded cargo test -p fairlightui-lang -p fairlightui-host -p fairlightui-desktop -p fairlightui-inspector -p fairlightui-view -p fairlightui-gen
    just test-formal-short

# A short run of `test-formal`, where Lean is installed, so that a change to
# a rule the model has is held to it before CI says so; where it is not,
# says so and passes. Fifty seeds take some seconds once the model is built,
# and the first build some minutes.
test-formal-short:
    #!/usr/bin/env bash
    set -euo pipefail
    if ! command -v lake >/dev/null; then
        echo "Lean is not installed, so the formal model's tests are skipped: see botdocs/formal.md"
        exit 0
    fi
    just test-formal 0 50

# Build the Lean model of the check pass in formal/, which checks its proofs,
# and the oracle the Rust is tested against. Any warning fails it, a `sorry`
# among them, as does a declaration resting on an axiom beyond Lean's three
# (formal/AxiomCheck.lean). Needs Lean through elan; see botdocs/formal.md.
formal-build:
    cd formal && lake build --wfail

# The check pass's types and the readers' rules, the core calculus's
# derivations, the places the element page edits a literal as, and the code
# editor's text summaries, held to the Lean model's oracle, over COUNT seeds
# from SEED. `just test` runs fifty where Lean is installed, CI a thousand on
# each push, and the nightly `formal-long` workflow many more from a seed it
# moves on each night; the laws the model proves are in `law_tests`, which
# `just test` runs too.
test-formal SEED='0' COUNT='200':
    just formal-build
    FORMAL_ORACLE_TEST=1 FORMAL_ORACLE_SEED={{SEED}} FORMAL_ORACLE_COUNT={{COUNT}} cargo test -p fairlightui-formal-tests --test oracle_tests -- --nocapture
    FORMAL_ORACLE_TEST=1 FORMAL_ORACLE_SEED={{SEED}} FORMAL_ORACLE_COUNT={{COUNT}} cargo test -p fairlightui-formal-tests --test derive_oracle -- --nocapture
    FORMAL_ORACLE_TEST=1 FORMAL_PLACES_SEED={{SEED}} FORMAL_PLACES_COUNT={{COUNT}} cargo test -p fairlightui-formal-tests --test places_oracle -- --nocapture
    FORMAL_ORACLE_TEST=1 FORMAL_TEXT_SEED={{SEED}} FORMAL_TEXT_COUNT={{COUNT}} cargo test -p fairlightui-formal-tests --test text_oracle -- --nocapture

# The emacs mode, against the checked-in documents. Not part of `just test`
# because it wants an emacs, which the Rust toolchain does not.
test-mode:
    emacs -Q --batch -l fairlightui-mode-tests.el -f ert-run-tests-batch-and-exit

# The shutdown tests against the display you are sitting in front of, window
# and all. `just test` runs them too, under a virtual X server -- but the bug
# they were written for is Wayland's, and Xvfb is X11, so the teardown that
# actually broke is only covered here.
test-window:
    FAIRLIGHTUI_TEST_SESSION_DISPLAY=1 cargo test -p fairlightui-view --test shutdown

# The plugin-window host, against a virtual X server. `just test` runs the same
# tests and finds no DISPLAY, which they say and skip.
test-plugin-window:
    xvfb-run -a cargo test -p fairlightui-baseview -- --test-threads=1 --nocapture

# The real-time channels of `fairlightui-rt`, checked as tricky atomics
# want: every interleaving of the snapshot and the bell by loom, undefined
# behaviour and weak memory by Miri over several seeds, and data races by
# ThreadSanitizer, which fails at its first report. Nightly, with Miri and
# rust-src; see botdocs/rt.md. The plain tests, the no-allocation test among
# them, run with `just test`.
test-rt:
    RUSTFLAGS="--cfg loom" cargo test -p fairlightui-rt --test loom --release
    MIRIFLAGS="-Zmiri-many-seeds=0..8" cargo +nightly miri test -p fairlightui-rt
    TSAN_OPTIONS="halt_on_error=1" RUSTFLAGS="-Zsanitizer=thread" RUSTC_WRAPPER= cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu -p fairlightui-rt --lib --test stress

# The sum tree and the rope, checked as a persistent tree shared between
# threads wants: the unit tests and the differential tests against crop
# again with chunks of 24 bytes and nodes of two to four, so that little
# text makes deep trees; Miri over the unit tests and the snapshot tests,
# the differential tests being too slow under it to say more than the unit
# tests do; ThreadSanitizer over snapshots of ropes and buffers read and
# dropped on other threads while the original is edited, the race crop
# 0.4.3 has; and a minute of fuzzing each of the rope against a `String`
# and the buffer's undo and anchors against a stack of texts. Nightly, with
# Miri, rust-src and cargo-fuzz; see botdocs/plan-code-editor.md. The plain
# tests run with `just test`, and the editor's again here at small sizes.
# Miri wants isolation off for proptest, which reads and writes the cases
# it has seen fail.
test-buffer:
    CARGO_TARGET_DIR=target/small RUSTFLAGS="--cfg rope_small --cfg sumtree_small" PROPTEST_CASES=256 cargo test --release -p fairlightui-buffer --lib --test crop --test snapshots
    CARGO_TARGET_DIR=target/small RUSTFLAGS="--cfg rope_small --cfg sumtree_small" PROPTEST_CASES=256 cargo test --release -p fairlightui-editor --lib
    MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test -p fairlightui-sumtree -p fairlightui-buffer --lib --test snapshots
    TSAN_OPTIONS="halt_on_error=1" RUSTFLAGS="-Zsanitizer=thread" RUSTC_WRAPPER= cargo +nightly test -Zbuild-std --target x86_64-unknown-linux-gnu -p fairlightui-buffer --test snapshots
    just fuzz-buffer edits 60
    just fuzz-buffer buffer 60

# Fuzz TARGET for SECONDS: `edits`, the rope's edits against a `String`, or
# `buffer`, the buffer's edits, undo and anchors against a stack of texts.
# A failure leaves its input in crates/fairlightui-buffer/fuzz/artifacts/,
# which `cargo +nightly fuzz run TARGET <file>` runs again. The host's
# triple is given because cargo-fuzz otherwise builds for the one it was
# built for, and the binary CI installs is a musl one.
fuzz-buffer TARGET='edits' SECONDS='600':
    cd crates/fairlightui-buffer/fuzz && cargo +nightly fuzz run --target "$(rustc +nightly -vV | sed -n 's/^host: //p')" {{TARGET}} -- -max_total_time={{SECONDS}} -max_len=4096

# The meter scene in a plugin window. `--parented` nests it in another window,
# which is what a DAW does to an editor.
meter *args:
    cargo run -p fairlightui-baseview --example meter -- {{args}}

# A scene or document, in a window, with the rig controls beside it.
view *args:
    cargo run -p fairlightui-view -- {{args}}

# A scene or document alone, with no sidebar and scaled to the window.
view-bare *args:
    cargo run -p fairlightui-view -- --no-inspector {{args}}

# A document, reloaded as it is saved.
view-doc path:
    cargo run -p fairlightui-view -- {{path}}

# Where the HDR output path can be tested. The build lands in
# target/x86_64-pc-windows-gnu/debug, or release.
# Everything, built for Windows; `just cross release` to optimise.
cross mode="debug":
    cargo build --workspace --target {{win}} {{ if mode == "release" { "--release" } else if mode == "debug" { "" } else { error("mode is debug or release, not " + mode) } }}

# The Windows viewer, taking the flags the Linux one does. Host shell only.
view-win *args:
    cargo build -p fairlightui-view --target {{win}}
    ./target/{{win}}/debug/fairlightui-view.exe {{args}}

# Type-check everything for macOS and iOS, from any host and with no Apple
# SDK: the C that build scripts compile goes to stubs that make empty objects,
# which nothing reads because nothing links. The Rust is checked as it would
# be on a Mac; the C, and that the frameworks link, only CI's macOS job
# checks. The plugin-window host is left out of iOS, which baseview has no
# backend for. Needs the four targets: see botdocs/apple.md.
check-apple:
    #!/usr/bin/env bash
    set -euo pipefail
    stubs="$PWD/scripts/apple-check"
    # cc asks xcrun for the SDK unless SDKROOT names a directory that exists,
    # and runs the compiler through sccache when rustc is, which will not run
    # a compiler it does not recognise.
    sdk="$PWD/target/apple-check-sdk"
    mkdir -p "$sdk"
    check() {
        echo "== $1"
        RUSTC_WRAPPER= TARGET_CC="$stubs/cc" TARGET_CXX="$stubs/cc" TARGET_AR="$stubs/ar" SDKROOT="$sdk" \
            cargo check --workspace --all-targets --target "$@"
    }
    check aarch64-apple-darwin
    check x86_64-apple-darwin
    check aarch64-apple-ios --exclude fairlightui-baseview
    check aarch64-apple-ios-sim --exclude fairlightui-baseview

# The web module, into target/web: the wasm and its JavaScript, and the
# script that opens a page's demos. The wasm-bindgen CLI must be the version
# in Cargo.lock.
web-module:
    cargo build -p fairlightui-web --target wasm32-unknown-unknown --profile web
    rm -rf target/web
    wasm-bindgen --target web --no-typescript --out-dir target/web target/wasm32-unknown-unknown/web/fairlightui_web.wasm
    cp crates/fairlightui-web/demo/embed.js target/web/

# The web host and a page to try it in, into target/web: the module, and
# every swatch as files.json; uilib is in the module. Serve the directory and open it
# in a browser with WebGPU; `just web-serve` does both halves.
web: web-module
    cp crates/fairlightui-web/demo/index.html target/web/
    for f in swatches/*.fui swatches/*/*.fui; do jq -n --arg p "$f" --rawfile s "$f" '{($p): $s}'; done | jq -s add > target/web/files.json

# `just web`, served at http://localhost:8000.
web-serve: web
    python3 -m http.server -d target/web 8000

# The website into docs/, from mandocs and botdocs, with the web module its
# live demos run on, and a stub page in place of the API docs and source
# browser under docs/code/, which `doc-full` builds. See botdocs/website.md.
doc: web-module
    mkdir -p target/site-code-stub/code
    printf '%s\n' {{CODE_STUB}} > target/site-code-stub/code/index.html
    cargo run -p fairlightui-cli -- docs --web target/web --deployed-with target/site-code-stub
    cp -r target/site-code-stub/code docs/code

# The docs, and the API docs and source browser under docs/code/.
doc-full: web-module doc-code
    cargo run -p fairlightui-cli -- docs --web target/web --deployed-with target/site-code
    cp -r target/site-code/code docs/code

# Build the full docs into docs/ for deployment, with analytics.
#
# The site's own pages get the tracker from their templates; the pages
# rustmax writes get it after, inserted before the first `</head>`.
doc-production: web-module doc-code
    cargo run -p fairlightui-cli -- docs --production --web target/web --deployed-with target/site-code
    cp -r target/site-code/code docs/code
    find docs/code -name '*.html' -exec sed -i '0,/<\/head>/s||{{GOATCOUNTER}}</head>|' {} +

# The API docs and source browser, from `rustmax rmxdoc-browse`, in
# target/site-code/code/, outside docs/ since building the docs clears it.
# Slow: it indexes the workspace with rust-analyzer. Needs rustmax-cli,
# rust-analyzer, and the nightly rustmax names for rustdoc JSON.
doc-code:
    rm -rf target/site-code
    rustmax rmxdoc-browse -o target/site-code/code --no-deps

CODE_STUB := "'<!DOCTYPE html><html><head><title>Not built</title></head><body><p>The API docs and source browser are built by <code>just doc-full</code>.</p></body></html>'"

GOATCOUNTER := '<script data-goatcounter="https://fairlightui.goatcounter.com/count" async src="//gc.zgo.at/count.js"></script>'

# `just doc`, served at http://localhost:8000, which the demos need: a page
# opened as a file cannot load a module.
doc-serve: doc
    python3 -m http.server -d docs 8000

# Android: an emulator with no window, for driving with adb, made the first
# time. `-gpu guest` because the emulator's own SwiftShader crashes on the
# SPIR-V naga writes; see botdocs/android.md. Runs until killed, or
# `adb emu kill`.
android-emulator: (_android-emulator "fui" "-no-window")

# The same emulator in a window, which wants a display.
android-emulator-window: (_android-emulator "fui")

# An emulator shaped like a phone, with no window: a Pixel 7's screen in dp,
# 411x914, at half its pixels, 540x1200, since the emulator draws on the CPU.
# Its system bars are a phone's size, which the default AVD's are not.
android-phone-emulator: (_android-emulator "fui-phone" "-no-window")

# The same phone in a window, which wants a display.
android-phone-emulator-window: (_android-emulator "fui-phone")

# `ANDROID_AVD_HOME` is set because avdmanager is Java, which finds the
# home directory in /etc/passwd, while the emulator reads `$HOME`. In a
# container the two can differ, and then one cannot see the other's AVD.
_android-emulator avd *flags:
    #!/usr/bin/env bash
    set -euo pipefail
    export ANDROID_AVD_HOME="${ANDROID_AVD_HOME:-$HOME/.android/avd}"
    mkdir -p "$ANDROID_AVD_HOME"
    image="system-images;android-35;google_apis;x86_64"
    if ! avdmanager list avd -c | rg -qx "{{avd}}"; then
        case "{{avd}}" in
            fui) echo no | avdmanager create avd -n fui -k "$image" ;;
            fui-phone)
                echo no | avdmanager create avd -n fui-phone -k "$image" -d pixel_7
                cfg="$ANDROID_AVD_HOME/fui-phone.avd/config.ini"
                sd '(?m)^hw\.lcd\.(width|height|density)=.*\n' '' "$cfg"
                printf 'hw.lcd.width=540\nhw.lcd.height=1200\nhw.lcd.density=210\n' >> "$cfg"
                ;;
            *) echo "no recipe for an AVD named {{avd}}" >&2; exit 1 ;;
        esac
    fi
    exec "$ANDROID_HOME/emulator/emulator" -avd "{{avd}}" -no-audio -no-boot-anim -no-snapshot -gpu guest {{flags}}

# The swatch library as an APK, for phones and the emulator both, into
# target/<profile>/apk/examples/library.apk. Wants cargo-apk. A release
# build is signed with the same debug key as a debug one, so either replaces
# the other on a device: fine for trying it, not for publishing.
android-apk profile="debug": (_android-apk profile "crates/fairlightui-android/Cargo.toml" "--example" "library")

# `just android-apk`, installed on whatever adb is connected to and started.
# Its log is `adb logcat -s fairlightui`; see botdocs/android.md for timing.
android profile="debug": (android-apk profile)
    adb install -r target/{{profile}}/apk/examples/library.apk
    adb shell am start -n org.fairlightui.library/android.app.NativeActivity

# The phone-sized test app, `swatches/mobile.fui`, as an APK into
# target/<profile>/apk/fairlightui-mobile.apk. Its own package, so it
# installs beside the library rather than over it.
android-mobile-apk profile="debug": (_android-apk profile "crates/fairlightui-mobile/Cargo.toml" "--lib")

# `just android-mobile-apk`, installed and started.
android-mobile profile="debug": (android-mobile-apk profile)
    adb install -r target/{{profile}}/apk/fairlightui-mobile.apk
    adb shell am start -n org.fairlightui.mobile/android.app.NativeActivity

_android-apk profile manifest *what:
    #!/usr/bin/env bash
    set -euo pipefail
    flags=()
    case "{{profile}}" in
        debug) ;;
        release)
            key="${ANDROID_USER_HOME:-$HOME/.android}/debug.keystore"
            if [ ! -f "$key" ]; then
                mkdir -p "$(dirname "$key")"
                keytool -genkey -keystore "$key" -storepass android -alias androiddebugkey -keypass android \
                    -dname "CN=Android Debug,O=Android,C=US" -keyalg RSA -keysize 2048 -validity 10000
            fi
            export CARGO_APK_RELEASE_KEYSTORE="$key" CARGO_APK_RELEASE_KEYSTORE_PASSWORD=android
            flags=(--release)
            ;;
        *) echo "profile is debug or release, not {{profile}}" >&2; exit 1 ;;
    esac
    cargo apk build --manifest-path {{manifest}} {{what}} "${flags[@]}"

# Where the release APK's CPU time goes, sampled with call stacks for
# `seconds`, while it draws back to back with timing in `rate` mode, into
# target/android-profile: `report.txt` is the time in each function itself,
# `children.txt` the time under each, callees included. Wants a device whose
# APK is `just android release`'s, and python3, for the NDK's simpleperf
# scripts. Leaves the timing property off.
android-profile seconds="10":
    #!/usr/bin/env bash
    set -euo pipefail
    sp="$ANDROID_NDK_HOME/simpleperf"
    case "$(adb shell getprop ro.product.cpu.abi | tr -d '\r')" in
        arm64-v8a) target=aarch64-linux-android ;;
        x86_64) target=x86_64-linux-android ;;
        *) echo "a device of an ABI this does not build for" >&2; exit 1 ;;
    esac
    lib="$PWD/target/$target/release/examples"
    out=target/android-profile
    rm -rf "$out"
    mkdir -p "$out"
    adb shell setprop debug.fairlightui.timing rate
    adb shell am force-stop org.fairlightui.library
    adb shell am start -n org.fairlightui.library/android.app.NativeActivity > /dev/null
    sleep 3
    (cd "$out" && python3 "$sp/app_profiler.py" -p org.fairlightui.library -lib "$lib" \
        -r "-e cpu-clock -f 4000 -g --duration {{seconds}}")
    adb shell setprop debug.fairlightui.timing 0
    report="$sp/bin/linux/x86_64/simpleperf report -i $out/perf.data --symfs $out/binary_cache"
    $report --sort dso,symbol --percent-limit 0.5 > "$out/report.txt"
    $report --children --sort dso,symbol --percent-limit 1 > "$out/children.txt"
    echo "wrote $out/report.txt and $out/children.txt"

# A crate's tests, built for x86_64 Android and run on the emulator by adb.
# The GPU crate's render tests are the ones worth it: they draw with the
# emulator's driver rather than the host's.
android-test pkg="fairlightui-gpu":
    #!/usr/bin/env bash
    set -euo pipefail
    ndk=$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin
    export CC_x86_64_linux_android=$ndk/x86_64-linux-android26-clang
    export AR_x86_64_linux_android=$ndk/llvm-ar
    export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER=$ndk/x86_64-linux-android26-clang
    for t in $(cargo test -p {{pkg}} --target x86_64-linux-android --no-run --message-format=json | jq -r 'select(.profile.test == true) | .executable // empty'); do
        adb push "$t" /data/local/tmp/ > /dev/null
        adb shell "cd /data/local/tmp && ./$(basename "$t")"
    done

# Check that every crate would publish, without publishing any.
#
# Manifests only. `--no-verify` skips building each packaged crate, which is
# the slow half and says nothing a normal build does not.
publish-check:
    cargo publish --dry-run --workspace --no-verify

# Publish the workspace in one shot.
#
# Right for a release of crates that are all already up, which rate limits
# barely touch: a new version of an existing name gets a burst of thirty and a
# refill a minute. Wrong for a first publish and wrong for resuming a run that
# stopped part way, because cargo checks the whole set against the index
# before it uploads anything and fails on the first crate already published.
# Use `publish-drip` for those.
publish:
    cargo publish --workspace

# Publish the workspace a crate at a time, waiting out the rate limit.
#
# A new crate name is limited to one per ten minutes after a burst of five, so
# a first publish of this workspace stops after five and 429s, and cargo has
# no way to pace itself. This reads the index to see what is already up,
# excludes it, publishes what is left, and sleeps when the registry says to.
# It verifies the whole workspace once at the start and publishes
# `--no-verify` thereafter, so the waiting is not spent rebuilding.
# Interruptible and re-runnable. See `botdocs/release.md`.
publish-drip:
    uv run --no-project scripts/publish-drip.py
