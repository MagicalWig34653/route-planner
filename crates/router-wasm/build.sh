#!/bin/bash
# Builds the routing engine for the browser into app/src/workers/router/pkg.
# Needs the target wasm32-unknown-unknown, wasm-bindgen 0.2.131 and `npm ci` in app.
set -euo pipefail
cd "$(dirname "$0")/../.."
target="${CARGO_TARGET_DIR:-target}" out=app/src/workers/router/pkg
cargo build --release --locked -p router-wasm --target wasm32-unknown-unknown
"${WASM_BINDGEN:-wasm-bindgen}" --target web --out-dir "$out" "$target/wasm32-unknown-unknown/release/router_wasm.wasm"
app/node_modules/.bin/wasm-opt -O3 --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
  --enable-mutable-globals --enable-reference-types --enable-multivalue -o "$out/router_wasm_bg.wasm" "$out/router_wasm_bg.wasm"
ls -l "$out/router_wasm_bg.wasm" | awk '{print "wasm bytes:", $5}'
