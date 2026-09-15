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

# Tests that open real windows. Excluded from `just test` because they pop up
# on the desktop; a hidden window does not reach the code they cover.
test-window:
    cargo test -p fairlightui-view -- --ignored

# The demo scene, in a window.
view:
    cargo run -p fairlightui-view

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
