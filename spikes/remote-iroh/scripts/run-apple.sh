#!/bin/zsh
# usage: run-apple.sh <ios-udid> <tvos-udid>. Runs the Swift hello on simulators against a server on this Mac.
set -uo pipefail
cd "$(dirname "$0")/.."
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
IOS=$1; TV=$2; S=$PWD/build/ticket-apple.json; rm -f $S
target/release/iroh-server $S 300 > results/apple-server.txt 2>&1 &
SRV=$!
trap "kill $SRV 2>/dev/null" EXIT
for i in {1..60}; do grep -q SERVER-READY results/apple-server.txt 2>/dev/null && break; perl -e 'select(undef,undef,undef,0.5)'; done
for pair in "ios $IOS aarch64-apple-ios-sim" "tvos $TV aarch64-apple-tvos-sim"; do
  set -- ${=pair}; P=$1; U=$2; RT=$3; OUT=results/$P.jsonl; : > $OUT
  run() {
    perl -e 'alarm 120; exec @ARGV' xcrun simctl spawn $U $PWD/build/apple/$RT/hello-iroh $S "$1" 2>&1 | grep -E '^\{' >> $OUT
  }
  for i in 1 2 3; do run "{\"label\":\"$P-direct-$i\",\"wait_direct_secs\":15,\"pings\":20,\"download_mb\":[64]}"; done
  for i in 1 2 3; do run "{\"label\":\"$P-by-id-$i\",\"by_id\":true,\"wait_direct_secs\":15,\"pings\":10}"; done
  for i in 1 2 3; do run "{\"label\":\"$P-relay-only-$i\",\"relay_only\":true,\"pings\":20,\"download_mb\":[4]}"; done
  python3 scripts/summarize.py $OUT
done
