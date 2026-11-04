#!/bin/zsh
# usage: run-apple.sh macos|ios|tvos — runs the app against the fake server; saves log and screenshot.
# Boots a simulator if needed and leaves it running.
set -uo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"; mkdir -p build results
start_server
LOG=results/$1.txt
wait_done() { for i in {1..300}; do grep -qE 'SPIKE-DONE' $LOG 2>/dev/null && return 0; sleep 1; done; echo "TIMEOUT"; return 1; }
case $1 in
  macos)
    rm -f $LOG
    cp build/macos/home.app/home build/macos/home-bare
    SHOT_PATH="$PWD/results/macos-home.png" ./build/macos/home-bare --exit > $LOG 2>&1 &
    P=$!; wait_done; sleep 4; kill $P 2>/dev/null
    ;;
  ios|tvos)
    [[ $1 == ios ]] && UDID=7CC000E9-F9D5-47F8-A03D-F122EA34DCAD || UDID=0777EDF8-1D02-41E3-A152-8CAEE70AE6ED
    xcrun simctl boot $UDID 2>/dev/null; xcrun simctl bootstatus $UDID -b >/dev/null
    xcrun simctl terminate $UDID design.snds.spike.runtime.home 2>/dev/null
    xcrun simctl install $UDID build/$1-sim/home.app
    rm -f $LOG; touch $LOG
    xcrun simctl launch --stdout="$PWD/$LOG" --stderr="$PWD/$LOG" $UDID design.snds.spike.runtime.home --server http://127.0.0.1:$SERVER_PORT
    wait_done
    sleep 2
    xcrun simctl io $UDID screenshot results/$1-home.png 2>/dev/null
    sips --resampleHeightWidthMax 1920 results/$1-home.png >/dev/null
    ;;
  *) exit 2 ;;
esac
grep -E 'SHOT|CHECK|STALL|LOAD|SNAPSHOT|SPIKE-DONE|DIGEST Z|TIMEOUT|rror' $LOG | cut -c1-170
echo "focus changes logged: $(grep -c FOCUS $LOG)"
