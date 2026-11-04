#!/bin/zsh
# Plays the DV playlists from srv-002-dv.sh and srv-003-convert.sh in AVPlayer on macOS, iOS and tvOS simulators.
set -uo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
IP=7CC000E9-F9D5-47F8-A03D-F122EA34DCAD; TV=0777EDF8-1D02-41E3-A152-8CAEE70AE6ED
python3 -I -m http.server 8765 --bind 127.0.0.1 --directory build/srv002/hls >/dev/null 2>&1 &
SRV=$!
perl -e 'select(undef,undef,undef,1)'
U=http://127.0.0.1:8765
cat > build/srv002/hls/dv/control-video.m3u8 <<'M3U'
#EXTM3U
#EXT-X-VERSION:7
#EXT-X-INDEPENDENT-SEGMENTS
#EXT-X-STREAM-INF:BANDWIDTH=30000000,CODECS="hvc1.2.4.L153.B0",RESOLUTION=3840x2160,FRAME-RATE=23.976,VIDEO-RANGE=PQ
../video/index.m3u8
M3U
LIST=($U/dv/hvc1-video.m3u8 $U/dv/dvh1-video.m3u8 $U/dv/hvc1-full.m3u8 $U/dv/dvh1-full.m3u8 $U/dv/control-video.m3u8 $U/dv/hvc1/index.m3u8 $U/dv/dvh1/index.m3u8 $U/video/index.m3u8 $U/p7/index.m3u8)
xcrun swiftc -O -swift-version 5 -parse-as-library -sdk "$(xcrun --sdk macosx --show-sdk-path)" -target arm64-apple-macos26.0 apple/HlsProbe.swift -o build/probe/macos
echo "##### macOS"; perl -e 'alarm 200; exec @ARGV' build/probe/macos $LIST 2>&1
for pair in "iphonesimulator arm64-apple-ios26.0-simulator $IP ios" "appletvsimulator arm64-apple-tvos26.0-simulator $TV tvos"; do
  set -- ${=pair}
  SDK=$(xcrun --sdk $1 --show-sdk-path); echo "sdk: $SDK"
  xcrun --sdk $1 swiftc -O -swift-version 5 -parse-as-library -sdk "$SDK" -target $2 apple/HlsProbe.swift -o build/probe/$4
  xcrun simctl boot $3 2>/dev/null; xcrun simctl bootstatus $3 -b >/dev/null 2>&1
  echo "##### $4 simulator"; for u in $LIST; do perl -e 'alarm 40; exec @ARGV' xcrun simctl spawn $3 $PWD/build/probe/$4 $u 2>&1 || echo "$u: stopped by the 40 s limit"; done
  xcrun simctl shutdown $3
done
kill $SRV
