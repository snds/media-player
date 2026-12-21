#!/usr/bin/env bash
# macOS. Compiles the generated Swift and runs the smoke script. Run generate-bindings.sh first.
set -euo pipefail
cd "$(dirname "$0")/../.."
B=target/smoke/swift; rm -rf "$B"; mkdir -p "$B"
export CLANG_MODULE_CACHE_PATH="$PWD/target/smoke/module-cache"
cp generated/swift/*.swift scripts/smoke/main.swift scripts/smoke/adapters.swift smoke-apps/apple/Sources/SmokeKit/Scenario.swift "$B/"
for m in core_api core_uniffi; do
  cat "generated/swift/${m}FFI.modulemap" >> "$B/module.modulemap"
  cp "generated/swift/${m}FFI.h" "$B/"
done
swiftc -swift-version 5 -module-cache-path "$PWD/target/smoke/module-cache" -module-name CoreSmoke -I "$B" -Xcc "-fmodule-map-file=$B/module.modulemap" \
  -L target/debug -lcore_uniffi "$B"/*.swift -o "$B/smoke"
DYLD_LIBRARY_PATH=target/debug "$B/smoke"
