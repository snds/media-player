#!/bin/zsh
# Builds the core and the SwiftUI app for macOS, both simulators and both device SDKs,
# plus a Rust-free baseline, then writes what the core adds to results/sizes-apple.txt.
set -euo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"; mkdir -p build results
cargo build --bin uniffi-bindgen -q
OUT=results/sizes-apple.txt; : > $OUT

link() { # name rust-target sdk swift-triple family-plist-or-empty
  local name=$1 rt=$2 sdkn=$3 triple=$4 family=$5
  cargo build --release --lib --target $rt -q
  local L=target/$rt/release
  cp $L/libcore_runtime.a $L/libcore_runtime_static.a
  if [[ $name == macos ]]; then
    rm -rf gen && mkdir -p gen
    ./target/debug/uniffi-bindgen generate --library $L/libcore_runtime.dylib --language swift --out-dir gen
  fi
  local SDK=$(xcrun --sdk $sdkn --show-sdk-path)
  local dir=build/$name; mkdir -p $dir
  for a in home baseline; do
    local app=$dir/$a.app; mkdir -p $app
    cat > $app/Info.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>design.snds.spike.runtime.$a</string>
<key>CFBundleExecutable</key><string>$a</string>
<key>CFBundleName</key><string>$a</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.0.1</string>
<key>UIDeviceFamily</key><array>$family</array>
<key>UILaunchScreen</key><dict/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
<key>UIApplicationSceneManifest</key><dict><key>UIApplicationSupportsMultipleScenes</key><false/></dict>
</dict></plist>
PLIST
  done
  xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $triple -parse-as-library \
    -Xcc -fmodule-map-file=gen/core_runtimeFFI.modulemap -Igen \
    gen/core_runtime.swift apple/HomeApp.swift \
    -L$L -lcore_runtime_static -Xlinker -dead_strip -o $dir/home.app/home
  xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $triple -parse-as-library \
    apple/Baseline.swift -Xlinker -dead_strip -o $dir/baseline.app/baseline
  for a in home baseline; do
    cp $dir/$a.app/$a $dir/$a.stripped; xcrun strip -x $dir/$a.stripped 2>/dev/null || true
    gzip -9 -c $dir/$a.stripped > $dir/$a.stripped.gz
    codesign -f -s - $dir/$a.app >/dev/null 2>&1 || true
  done
  local h=$(stat -f %z $dir/home.stripped) b=$(stat -f %z $dir/baseline.stripped)
  local hz=$(stat -f %z $dir/home.stripped.gz) bz=$(stat -f %z $dir/baseline.stripped.gz)
  echo "$name: app $h bytes, baseline $b bytes, added $(( (h-b)/1024 )) KiB; gzip added $(( (hz-bz)/1024 )) KiB" | tee -a $OUT
}

link macos    aarch64-apple-darwin   macosx           arm64-apple-macos26.0          ""
link ios-sim  aarch64-apple-ios-sim  iphonesimulator  arm64-apple-ios26.0-simulator  "<integer>1</integer><integer>2</integer>"
link tvos-sim aarch64-apple-tvos-sim appletvsimulator arm64-apple-tvos26.0-simulator "<integer>3</integer>"
link ios      aarch64-apple-ios      iphoneos         arm64-apple-ios26.0            "<integer>1</integer><integer>2</integer>"
link tvos     aarch64-apple-tvos     appletvos        arm64-apple-tvos26.0           "<integer>3</integer>"
