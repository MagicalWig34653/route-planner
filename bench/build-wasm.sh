#!/bin/bash
# Builds the routing engine for the browser into bench/public/pkg.
set -euo pipefail
cd "$(dirname "$0")/.."
target="${CARGO_TARGET_DIR:-target}"
cargo build --release --locked -p router-wasm --target wasm32-unknown-unknown
"${WASM_BINDGEN:-wasm-bindgen}" --target web --no-typescript --out-dir bench/public/pkg \
  "$target/wasm32-unknown-unknown/release/router_wasm.wasm"
bench/node_modules/.bin/wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
  --enable-mutable-globals --enable-reference-types --enable-multivalue -o bench/public/pkg/router_wasm_bg.wasm bench/public/pkg/router_wasm_bg.wasm
ls -l bench/public/pkg/router_wasm_bg.wasm | awk '{print "wasm bytes:", $5}'
