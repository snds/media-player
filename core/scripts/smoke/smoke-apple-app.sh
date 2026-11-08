#!/usr/bin/env bash
# CORE-092. macOS. Builds the Swift smoke-test app (core/smoke-apps/apple) against the AppCore
# Swift package and runs it. Stdout is only the scenario's lines, so CI can compare it with
# the other bindings; everything else goes to stderr.
#
# Needs target/apple/AppCore: run scripts/package-apple.sh, or unzip the `core-apple` CI
# artifact (AppCore.zip) into target/apple.
#
#   --all   also run the app's tests on macOS, and build them for the iOS and tvOS
#           simulators (build only: no simulator is booted and no window opens)
set -euo pipefail
cd "$(dirname "$0")/../.."
[[ -f target/apple/AppCore/Package.swift ]] || { echo "run scripts/package-apple.sh first" >&2; exit 1; }
APP=smoke-apps/apple
W=$PWD/target/smoke/apple-app
mkdir -p "$W"
export CLANG_MODULE_CACHE_PATH="$W/module-cache"
# --disable-sandbox: SwiftPM's own sandbox cannot nest inside another one (local agents).
spm=(--disable-sandbox --package-path "$APP" --scratch-path "$W/.build" --cache-path "$W/.cache"
  --config-path "$W/.config" --security-path "$W/.security")
quiet() { { grep -vE "couldn't create cache file|^warning: " || true; } >&2; }

swift build -q "${spm[@]}" --product smoke-app 2>&1 | quiet
"$W/.build/debug/smoke-app" scripts/smoke

[[ ${1:-} == --all ]] || exit 0
echo "== swift test (macOS)" >&2
swift test -q "${spm[@]}" 2>&1 | quiet
# The package's scheme: "SmokeApp" in Xcode 26, "SmokeApp-Package" in older Xcodes.
scheme=$(cd "$APP" && xcodebuild -list -json 2>/dev/null \
  | python3 -c 'import json,sys; s=json.load(sys.stdin)["workspace"]["schemes"]; print("SmokeApp-Package" if "SmokeApp-Package" in s else "SmokeApp")')
# ARCHS=arm64: the slices are arm64 only (no Intel simulator slice yet, CORE-010).
for p in "iOS Simulator|iphonesimulator" "tvOS Simulator|appletvsimulator"; do
  IFS='|' read -r platform sdk <<<"$p"
  echo "== build for testing: $platform" >&2
  rm -rf "$W/xcode/Build/Products/Debug-$sdk"
  (cd "$APP" && xcodebuild build-for-testing -quiet -scheme "$scheme" \
    -destination "generic/platform=$platform" -derivedDataPath "$W/xcode" \
    -clonedSourcePackagesDirPath "$W/xcode-packages" CODE_SIGNING_ALLOWED=NO ARCHS=arm64) 2>&1 | quiet
  bundle=$W/xcode/Build/Products/Debug-$sdk/SmokeKitTests.xctest
  [[ -d $bundle ]] || { echo "no test bundle built for $platform" >&2; exit 1; }
  echo "built $(basename "$(dirname "$bundle")")/SmokeKitTests.xctest" >&2
done
