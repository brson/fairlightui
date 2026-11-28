#!/usr/bin/env bash
# What the Vulkan loader's implicit layers cost the Windows viewer's startup.
#
# Other programs -- Steam, OBS, RivaTuner, Epic, the GPU vendor's own tools --
# install implicit layers that load into every Vulkan process. This lists the
# ones the viewer gets, then times the viewer's startup with them and with all
# of them disabled, alternating runs so both see the machine in the same state.
#
# Run from a WSL shell on the Windows host, after `just cross release`:
#
#   scripts/win-vulkan-layers.sh [runs] [document]
#
# Environment reaches the .exe only through WSLENV, hence the exports.

set -euo pipefail

runs=${1:-5}
doc=${2:-swatches/elevation.fui}
exe=./target/x86_64-pc-windows-gnu/release/fairlightui-view.exe

if [[ ! -x $exe ]]; then
    echo "no $exe: run \`just cross release\` first" >&2
    exit 1
fi

# One startup, printing its `startup:` line.
startup() {
    "$exe" --frames 1 "$doc" 2>&1 | rg '^startup:'
}

# The milliseconds a `startup:` line gives `step`.
step_ms() {
    rg -o "$1 ([0-9]+)ms" -r '$1'
}

median() {
    sort -n | awk '{ v[NR] = $1 } END { print v[int((NR + 1) / 2)] }'
}

echo "== implicit layers the loader inserts"
VK_LOADER_DEBUG=layer WSLENV=VK_LOADER_DEBUG "$exe" --frames 1 "$doc" 2>&1 \
    | rg -i 'insert(ed)? .*layer' | sort -u || echo "(none reported)"

echo
echo "== startup, $runs runs each, alternating"
with=() without=()
for ((i = 1; i <= runs; i++)); do
    line=$(startup)
    echo "with layers:    $line"
    with+=("$line")
    line=$(VK_LOADER_LAYERS_DISABLE='~implicit~' WSLENV=VK_LOADER_LAYERS_DISABLE startup)
    echo "without layers: $line"
    without+=("$line")
done

echo
echo "== medians"
for step in instance total; do
    a=$(printf '%s\n' "${with[@]}" | step_ms "$step" | median)
    b=$(printf '%s\n' "${without[@]}" | step_ms "$step" | median)
    printf '%-9s with layers %5sms   without %5sms\n' "$step" "$a" "$b"
done
