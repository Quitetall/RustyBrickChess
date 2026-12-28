#!/usr/bin/env bash
set -euo pipefail
out=${1:?Supply an absolute output directory}
[[ "$out" = /* ]] || exit 2
cd "$(dirname "$0")/.."
cargo build --locked --lib --target wasm32-unknown-unknown --release --features embed
wasm-bindgen --target web --out-dir "$out" --out-name core \
  "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/rbc_frontend.wasm"
python3 -B embed/package.py "$out"
