#!/bin/zsh
# Compiles DSTokens for macOS, iOS and tvOS, and runs its value tests on macOS.
# Device builds run with signing off: this checks compilation only, nothing runs on a device.
set -eu -o pipefail
ROOT=${0:A:h:h}
PKG=$ROOT/swift/DSTokens
B=${DS_TOOL_BUILD:-$ROOT/.tool-build}/swift
mkdir -p "$B/cache" "$B/home/Library/Caches"
if [[ -z "${DEVELOPER_DIR:-}" && -d /Applications/Xcode_26.1.1.app ]]; then
  export DEVELOPER_DIR=/Applications/Xcode_26.1.1.app/Contents/Developer
fi
export CLANG_MODULE_CACHE_PATH=$B/cache SWIFTPM_MODULECACHE_OVERRIDE=$B/cache
# SWIFTPM_FLAGS lets a caller add --disable-sandbox where the build itself already runs inside a sandbox.
FLAGS=(${=SWIFTPM_FLAGS:-} --package-path "$PKG" --scratch-path "$B/spm" --cache-path "$B/spm-cache" --config-path "$B/spm-config" --security-path "$B/spm-security")
echo "== swift build (macOS)"
swift build "${FLAGS[@]}" 2>&1 | tail -2
echo "== swift test (macOS)"
swift test "${FLAGS[@]}" 2>&1 | tail -6
cd "$PKG"
for pair in "iphonesimulator|generic/platform=iOS Simulator" "appletvsimulator|generic/platform=tvOS Simulator" "iphoneos|generic/platform=iOS" "appletvos|generic/platform=tvOS"; do
  sdk=${pair%%|*}; dest=${pair#*|}
  echo "== xcodebuild -sdk $sdk"
  # Quiet when it works. When it fails the reason is often far from the end, so show the lot.
  if ! CFFIXED_USER_HOME="$B/home" xcodebuild build -scheme DSTokens -sdk "$sdk" -destination "$dest" -derivedDataPath "$B/dd-$sdk" \
    -clonedSourcePackagesDirPath "$B/spm-src" CODE_SIGNING_ALLOWED=NO SWIFT_VERSION=6 \
    CLANG_MODULE_CACHE_PATH="$B/cache" >"$B/xcodebuild-$sdk.log" 2>&1; then
    cat "$B/xcodebuild-$sdk.log"
    echo "xcodebuild failed for $sdk with $(xcodebuild -version | head -1)"
    exit 1
  fi
  tail -2 "$B/xcodebuild-$sdk.log"
done
echo "All Swift checks finished."
