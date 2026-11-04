#!/bin/zsh
# Runs the probe on macOS for each App Transport Security variant. Needs serve.py running.
set -uo pipefail
cd "$(dirname "$0")/.."
NAME=$(scutil --get LocalHostName).local
export PROBE_IP=${PROBE_IP:-10.42.1.156} PROBE_NAME=$NAME PIN_SELF=$(<build/certs/self.sha256) PIN_LEAF=$(<build/certs/leaf.sha256)
VARIANTS=("$@"); (( $# )) || VARIANTS=(default local media arbitrary exception)
for V in $VARIANTS; do
  ./scripts/build-probe.sh macos $V $NAME 2>/dev/null | tail -1
  PROBE_LABEL=macos-$V perl -e 'alarm 420; exec @ARGV' build/macos/$V/Probe.app/Contents/MacOS/Probe > results/macos-$V.jsonl 2>results/macos-$V.stderr
  echo "$V exit $?"
done
