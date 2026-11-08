#!/usr/bin/env bash
# Generates every binding from core/bindings/api into core/generated/. Run on macOS or
# Linux. Nothing in core/generated/ is written by hand or committed.
#
#   swift/   Swift, from UniFFI        kotlin/  Kotlin, from UniFFI
#   ts/      TypeScript types and CoreClient, from core-api-gen
#   wasm/    wasm-bindgen glue and .d.ts for the WebAssembly build
#
# Tauri needs no files: it uses ts/ and the commands in core/bindings/tauri.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=generated
rm -rf "$OUT"
mkdir -p "$OUT"

cargo build -q -p core-uniffi
case "$(uname -s)" in
  Darwin) LIB=target/debug/libcore_uniffi.dylib ;;
  *) LIB=target/debug/libcore_uniffi.so ;;
esac
for lang in swift kotlin; do
  cargo run -q -p core-uniffi-bindgen --bin uniffi-bindgen -- generate --library "$LIB" --language "$lang" --out-dir "$OUT/$lang" >/dev/null
done

cargo run -q -p core-api --features ts --bin core-api-gen -- "$OUT/ts"

cargo build -q -p core-wasm --target wasm32-unknown-unknown
# wasm-bindgen's tool and library must be the exact same version.
VER=$(cargo tree -p core-wasm -i wasm-bindgen --depth 0 --target wasm32-unknown-unknown | head -1 | sed -E 's/.* v([0-9.]+).*/\1/')
BG=build-tools/bin/wasm-bindgen
if [[ ! -x $BG || "$($BG --version)" != *"$VER"* ]]; then
  cargo install -q wasm-bindgen-cli --version "$VER" --locked --root build-tools
fi
$BG --target nodejs --out-dir "$OUT/wasm" target/wasm32-unknown-unknown/debug/core_wasm.wasm

echo "generated:"
(cd "$OUT" && find . -type f | sort)
