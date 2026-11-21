# The gnu ABI rather than msvc: mingw-w64 is the whole toolchain, and nothing
# in the tree wants the other one. See botdocs/windows-cross.md.
win := "x86_64-pc-windows-gnu"

default:
    just --list

test:
    cargo test --all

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

# Everything, built for Windows, where the HDR output path can be tested.
cross:
    cargo build --workspace --target {{win}}

# The Windows viewer, taking the flags the Linux one does. Host shell only.
view-win *args:
    cargo build -p fairlightui-view --target {{win}}
    ./target/{{win}}/debug/fairlightui-view.exe {{args}}

# The website, from mandocs and botdocs, into target/www. See botdocs/website.md.
doc:
    cargo run -p fairlightui-cli -- docs
