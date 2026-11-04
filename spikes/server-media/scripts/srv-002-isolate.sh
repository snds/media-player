#!/bin/zsh
# Tests 4K, E-AC-3 and the multivariant playlist one at a time.
set -uo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
IP=7CC000E9-F9D5-47F8-A03D-F122EA34DCAD; TV=0777EDF8-1D02-41E3-A152-8CAEE70AE6ED
python3 -I -m http.server 8765 --bind 127.0.0.1 --directory build/srv002/hls >/dev/null 2>&1 &
SRV=$!
perl -e 'select(undef,undef,undef,1)'
U=http://127.0.0.1:8765
for pair in "$IP ios" "$TV tvos"; do
  set -- ${=pair}
  xcrun simctl boot $1 2>/dev/null; xcrun simctl bootstatus $1 -b >/dev/null 2>&1
  echo "##### $2 simulator"
  perl -e 'alarm 120; exec @ARGV' xcrun simctl spawn $1 $PWD/build/probe/$2 $U/video/index.m3u8 $U/t720-aac.m3u8 $U/t4k-aac.m3u8 $U/t720-ec3.m3u8 2>&1
  xcrun simctl shutdown $1
done
kill $SRV
