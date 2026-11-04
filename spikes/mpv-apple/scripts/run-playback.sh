#!/bin/zsh
# Runs every probe headless with simctl spawn on the iOS and tvOS simulators, then shuts them down. No Simulator.app.
# Needs: fetch.sh, make-media.sh, relink-dynamic.py for ios-sim and tvos-sim, build-probe.sh for both.
set -uo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
ROOT=$PWD
REF=$ROOT/../reference-media/build/video
A=$ROOT/build/media/mpeg2-720p-10s.ts
B=$ROOT/build/media/mpeg2-576i-10s.mpg
for pair in "ios-sim 7CC000E9-F9D5-47F8-A03D-F122EA34DCAD" "tvos-sim 0777EDF8-1D02-41E3-A152-8CAEE70AE6ED"; do
  P=${pair% *}; ID=${pair#* }
  xcrun simctl boot $ID 2>/dev/null; xcrun simctl bootstatus $ID -b >/dev/null 2>&1
  PR=$ROOT/build/probe/mpv_probe-$P
  go() { perl -e 'alarm 45; exec @ARGV' xcrun simctl spawn $ID "$@" 2>&1 | grep -vE '^(\[mvk-info\]|\s)' ; echo "exit=$pipestatus[1]"; }
  echo "##### $P: versions and licence, read at run time"
  go $PR info $A
  echo "##### $P: software render"
  for f in $REF/mpeg2.ts $A $B $REF/h264_8.mkv $REF/hevc_main10.mkv $REF/av1_8.mkv $REF/vp9_p0.webm; do
    go $PR sw $f 14 $ROOT/build/$P-sw.ppm | grep -E '^(RESULT|ERROR|exit=[^0]|mpv\[)'
  done
  echo "##### $P: Metal through MoltenVK"
  go $PR metal $A 14 $ROOT/build/$P-metal.ppm | grep -E '^(RESULT|ERROR|exit=|drawable|blit|mpv\[|metal device)'
  go $PR metal $REF/hevc_main10.mkv 14 | grep -E '^(RESULT|ERROR|exit=[^0]|drawable|blit|mpv\[)'
  echo "##### $P: OpenGL ES"
  go $PR gles $A 14 $ROOT/build/$P-gl.ppm | grep -E '^(RESULT|ERROR|exit=|gl |mpv\[)'
  xcrun simctl shutdown $ID
done
