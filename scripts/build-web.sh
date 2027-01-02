#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
cargo build --locked --release --bin storage-bridge
cargo build --locked --release --lib --target wasm32-unknown-unknown --target-dir target
mkdir -p target/web
cp web/* target/web/
"${WASM_BINDGEN:-wasm-bindgen}" --target web --no-typescript --out-dir target/web --out-name engine \
    target/wasm32-unknown-unknown/release/terminal_2048.wasm
