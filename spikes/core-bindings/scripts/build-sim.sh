#!/bin/zsh
# usage: build-sim.sh ios|tvos — builds the harness and a Rust-free baseline as simulator apps.
set -euo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
case $1 in
  ios)  RT=aarch64-apple-ios-sim;  SDKN=iphonesimulator;  TRIPLE=arm64-apple-ios26.0-simulator;  FAMILY="<integer>1</integer><integer>2</integer>" ;;
  tvos) RT=aarch64-apple-tvos-sim; SDKN=appletvsimulator; TRIPLE=arm64-apple-tvos26.0-simulator; FAMILY="<integer>3</integer>" ;;
  *) exit 2 ;;
esac
cargo build --release --lib --target $RT
L=target/$RT/release
cp $L/libcore_spike.a $L/libcore_spike_static.a
[[ -f gen/core_spike.swift ]] || { echo "run build-macos.sh first"; exit 1; }
SDK=$(xcrun --sdk $SDKN --show-sdk-path)

bundle() { # name id
  local app=build/$1/$2.app; mkdir -p $app
  cat > $app/Info.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>design.snds.spike.$2</string>
<key>CFBundleExecutable</key><string>$2</string>
<key>CFBundleName</key><string>$2</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.0.1</string>
<key>UIDeviceFamily</key><array>$FAMILY</array>
<key>UILaunchScreen</key><dict/>
<key>UIApplicationSceneManifest</key><dict><key>UIApplicationSupportsMultipleScenes</key><false/></dict>
</dict></plist>
PLIST
}

bundle $1 spike
xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $TRIPLE -parse-as-library \
  -Xcc -fmodule-map-file=gen/core_spikeFFI.modulemap -Igen \
  gen/core_spike.swift apple/Harness.swift apple/App.swift \
  -L$L -lcore_spike_static -Xlinker -dead_strip -o build/$1/spike.app/spike
bundle $1 baseline
xcrun swiftc -O -swift-version 5 -sdk "$SDK" -target $TRIPLE -parse-as-library \
  apple/Baseline.swift -Xlinker -dead_strip -o build/$1/baseline.app/baseline
for a in spike baseline; do
  cp build/$1/$a.app/$a build/$1/$a.stripped; xcrun strip -x build/$1/$a.stripped 2>/dev/null || true
  codesign -f -s - build/$1/$a.app >/dev/null
done
s=$(stat -f %z build/$1/spike.stripped); b=$(stat -f %z build/$1/baseline.stripped)
echo "$1: harness+core $s bytes, baseline $b bytes, added $(( (s-b)/1024 )) KiB"
