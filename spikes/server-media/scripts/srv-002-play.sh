#!/bin/zsh
# Serves the HLS output and plays it in AVPlayer on macOS, iOS and tvOS simulators.
set -uo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
IP=7CC000E9-F9D5-47F8-A03D-F122EA34DCAD; TV=0777EDF8-1D02-41E3-A152-8CAEE70AE6ED
python3 -I -m http.server 8765 --bind 127.0.0.1 --directory build/srv002/hls >/dev/null 2>&1 &
SRV=$!
perl -e 'select(undef,undef,undef,1)'
U=http://127.0.0.1:8765
xcrun swiftc -O -swift-version 5 -parse-as-library -sdk "$(xcrun --sdk macosx --show-sdk-path)" -target arm64-apple-macos26.0 apple/HlsProbe.swift -o build/probe/macos
echo "##### macOS"; perl -e 'alarm 60; exec @ARGV' build/probe/macos $U/master.m3u8 $U/truehd.m3u8 2>&1
for pair in "iphonesimulator arm64-apple-ios26.0-simulator $IP ios" "appletvsimulator arm64-apple-tvos26.0-simulator $TV tvos"; do
  set -- ${=pair}
  xcrun swiftc -O -swift-version 5 -parse-as-library -sdk "$(xcrun --sdk $1 --show-sdk-path)" -target $2 apple/HlsProbe.swift -o build/probe/$4
  xcrun simctl boot $3 2>/dev/null; xcrun simctl bootstatus $3 -b >/dev/null 2>&1
  echo "##### $4 simulator"; perl -e 'alarm 60; exec @ARGV' xcrun simctl spawn $3 $PWD/build/probe/$4 $U/master.m3u8 $U/truehd.m3u8 2>&1
  xcrun simctl shutdown $3
done
kill $SRV
