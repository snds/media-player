#!/bin/zsh
# usage: run-sim.sh ios|tvos <udid> <tag> <variant...>. Installs and launches the probe as a real app on a throwaway simulator.
set -uo pipefail
cd "$(dirname "$0")/.."
P=$1; U=$2; TAG=$3; shift 3
NAME=$(scutil --get LocalHostName).local
export DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
export SIMCTL_CHILD_PROBE_IP=10.42.1.156 SIMCTL_CHILD_PROBE_NAME=$NAME
export SIMCTL_CHILD_PIN_SELF=$(<build/certs/self.sha256) SIMCTL_CHILD_PIN_LEAF=$(<build/certs/leaf.sha256)
for V in "$@"; do
  ./scripts/build-probe.sh $P $V $NAME 2>/dev/null | tail -1
  xcrun simctl install $U build/$P/$V/Probe.app
  SIMCTL_CHILD_PROBE_LABEL=$P-$V-$TAG perl -e 'alarm 420; exec @ARGV' xcrun simctl launch --console-pty --terminate-running-process $U design.snds.spike.lantls.$V 2>&1 \
    | tr -d '\r' | grep -E '^\{|PROBE-DONE' > results/$P-$V-$TAG.jsonl
  echo "$P $V $TAG: $(grep -c '"ok":true' results/$P-$V-$TAG.jsonl) ok, done=$(grep -c PROBE-DONE results/$P-$V-$TAG.jsonl)"
  xcrun simctl uninstall $U design.snds.spike.lantls.$V
done
