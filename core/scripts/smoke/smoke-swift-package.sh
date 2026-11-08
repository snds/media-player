#!/usr/bin/env bash
# macOS. Runs the Swift smoke script through the Swift package from package-apple.sh, the
# way an app would use it: `import AppCore`, statically linked from the XCFramework.
# Prints the same lines as smoke-swift.sh, which links the debug dylib instead.
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ -f target/apple/AppCore/Package.swift ]] || { echo "run scripts/package-apple.sh first" >&2; exit 1; }
S=target/smoke/swift-package
rm -rf "$S"
mkdir -p "$S/Sources/Smoke"
export CLANG_MODULE_CACHE_PATH="$PWD/$S/module-cache"
cat >"$S/Package.swift" <<'SWIFT'
// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "Smoke",
    platforms: [.macOS("26.0")],
    dependencies: [.package(path: "../../apple/AppCore")],
    targets: [.executableTarget(name: "Smoke", dependencies: [.product(name: "AppCore", package: "AppCore")])]
)
SWIFT
{ echo "import AppCore"; cat scripts/smoke/main.swift; } >"$S/Sources/Smoke/main.swift"
# --disable-sandbox: SwiftPM's own sandbox cannot nest inside another one (local agents).
swift build -q --disable-sandbox --package-path "$S" --scratch-path "$S/.build" \
  --cache-path "$S/.cache" --config-path "$S/.config" --security-path "$S/.security" 2>&1 \
  | { grep -vE "couldn't create cache file|^warning: " || true; }
"$S/.build/debug/Smoke"
