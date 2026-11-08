#!/usr/bin/env bash
# CORE-118: runs the browser's store tests (bindings/wasm/tests/browser) on real IndexedDB in
# headless Chromium. Builds the WebAssembly, makes wasm-bindgen's web glue, and serves both.
# E2E_CHROMIUM names a Chromium already on this computer; otherwise Playwright's headless shell
# is used. `--install-browser` installs it first, with what it needs from the system (CI).
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=target/browser-store
rm -rf "$OUT"
mkdir -p "$OUT"

cargo build -q -p core-wasm --target wasm32-unknown-unknown --locked
# wasm-bindgen's tool and library must be the exact same version.
VER=$(cargo tree -p core-wasm -i wasm-bindgen --depth 0 --target wasm32-unknown-unknown | head -1 | sed -E 's/.* v([0-9.]+).*/\1/')
BG=build-tools/bin/wasm-bindgen
if [[ ! -x $BG || "$($BG --version)" != *"$VER"* ]]; then
  cargo install -q wasm-bindgen-cli --version "$VER" --locked --root build-tools
fi
$BG --target web --out-dir "$OUT/pkg" target/wasm32-unknown-unknown/debug/core_wasm.wasm
cp bindings/wasm/tests/browser/index.html bindings/wasm/tests/browser/harness.js "$OUT/"

# The same version the web app's end-to-end tests use (web/e2e/package.json).
PW=build-tools/playwright
[[ -d $PW/node_modules/playwright-core ]] || (mkdir -p "$PW" && cd "$PW" && npm install --ignore-scripts --no-audit --no-fund --silent playwright-core@1.64.1)
if [[ ${1:-} == --install-browser ]]; then
  "$PW/node_modules/.bin/playwright-core" install --with-deps chromium-headless-shell
fi
BROWSER_STORE_ROOT="$PWD/$OUT" PLAYWRIGHT_CORE="$PWD/$PW/node_modules/playwright-core" \
  node --test --test-reporter=spec bindings/wasm/tests/browser/run.mjs
