#!/bin/zsh
# Builds the Rust core, generates Swift bindings and links the macOS harness.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
cargo build --release --lib --target aarch64-apple-darwin
cargo build --bin uniffi-bindgen
rm -rf gen && mkdir -p gen
./target/debug/uniffi-bindgen generate --library target/aarch64-apple-darwin/release/libcore_spike.dylib --language swift --out-dir gen
mkdir -p build/macos
cp target/aarch64-apple-darwin/release/libcore_spike.a target/aarch64-apple-darwin/release/libcore_spike_static.a
SDK=$(xcrun --sdk macosx --show-sdk-path)
xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target arm64-apple-macos26.0 -parse-as-library \
  -Xcc -fmodule-map-file=gen/core_spikeFFI.modulemap -Igen \
  gen/core_spike.swift apple/Harness.swift apple/App.swift \
  -Ltarget/aarch64-apple-darwin/release -lcore_spike_static -Xlinker -dead_strip \
  -o build/macos/spike
ls -lh build/macos/spike
