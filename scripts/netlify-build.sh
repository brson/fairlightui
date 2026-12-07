#!/bin/bash

set -euxo pipefail

cd "$(dirname "$0")/.."

TOOLCHAIN=1.95.0
rustup default $TOOLCHAIN

cargo install just --locked
# For `just web-module`, which the site's live demos run on. The
# wasm-bindgen CLI must be the version in Cargo.lock.
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
# Netlify sets CONTEXT to "production" only for the main site deploy,
# not for deploy previews or branch deploys.
if [ "${CONTEXT:-}" = production ]; then
    # For `just doc-code`: rustmax-cli, rust-analyzer for the source
    # browser's index, and the nightly whose rustdoc JSON rustmax reads.
    # rustmax-cli pins the nightly, so it moves with rustmax-cli's version.
    cargo install rustmax-cli --version 0.0.15 --locked
    rustup component add rust-analyzer
    rustup toolchain install nightly-2026-10-09 --profile minimal
    just doc-production
else
    just doc
fi
