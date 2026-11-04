#!/bin/zsh
# Builds the core to WASM, generates the JS glue and bundles the Solid page.
set -euo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"; mkdir -p build results web/src/pkg
cargo build --release --lib --target wasm32-unknown-unknown -q
VER=$(cargo tree --target wasm32-unknown-unknown -i wasm-bindgen --depth 0 2>/dev/null | head -1 | sed -E 's/.* v([0-9.]+).*/\1/')
BG=build/wasm-tools/bin/wasm-bindgen
[[ -x $BG && "$($BG --version 2>/dev/null)" == *"$VER"* ]] || cargo install wasm-bindgen-cli --version "$VER" --locked --root build/wasm-tools -q
$BG --target web --out-dir web/src/pkg target/wasm32-unknown-unknown/release/core_runtime.wasm
RAW=web/src/pkg/core_runtime_bg.wasm
[[ -d web/node_modules/vite ]] || (cd web && npm install --ignore-scripts --no-audit --no-fund solid-js vite vite-plugin-solid playwright-core binaryen)
cp $RAW build/core_raw.wasm
web/node_modules/.bin/wasm-opt -Oz --enable-bulk-memory --enable-bulk-memory-opt --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue --enable-call-indirect-overlong build/core_raw.wasm -o $RAW
(cd web && node_modules/.bin/vite build --logLevel warn)
{
  echo "wasm before wasm-opt: $(stat -f %z build/core_raw.wasm) bytes, gzip $(gzip -9 -c build/core_raw.wasm | wc -c | tr -d ' ') bytes"
  echo "wasm after wasm-opt: $(stat -f %z $RAW) bytes, gzip $(gzip -9 -c $RAW | wc -c | tr -d ' ') bytes"
  for f in web/dist/assets/*; do echo "$f: $(stat -f %z $f) bytes, gzip $(gzip -9 -c $f | wc -c | tr -d ' ') bytes"; done
} | tee results/sizes-web.txt
