default:
    just --list

test:
    cargo test --all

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
