#!/bin/zsh
# usage: run-android-live.sh <path-idle-ms>. Direct at start, UDP dropped at 20 s, back at 50 s, ends at about 75 s.
set -uo pipefail
cd "$(dirname "$0")/.."
IDLE=$1
T=$PWD/../core-bindings/build/tools; S=$PWD/build/ticket-android.json
export JAVA_HOME=$T/jdk21/Contents/Home ANDROID_HOME=$T/android-sdk ANDROID_SDK_ROOT=$T/android-sdk ANDROID_AVD_HOME=$T/avd
PORT=5558; PKG=design.snds.spike.iroh
adb_() { "$ANDROID_HOME/platform-tools/adb" -s emulator-$PORT "$@"; }
wait_s() { perl -e "select(undef,undef,undef,$1)"; }
OUT=results/android-live-$IDLE.jsonl; : > $OUT
rm -f $S
SRVF=results/android-live-$IDLE-server.txt
target/release/iroh-server $S 400 --path-idle-ms $IDLE > $SRVF 2>&1 &
SRV=$!
$ANDROID_HOME/emulator/emulator -avd spike_phone -port $PORT -no-window -no-audio -no-snapshot-save -no-boot-anim -gpu swiftshader_indirect > build/emu.log 2>&1 &
EMU=$!
trap "kill $SRV 2>/dev/null; adb_ emu kill >/dev/null 2>&1; wait_s 2; kill $EMU 2>/dev/null" EXIT
for i in {1..120}; do
  [[ "$(adb_ shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
  wait_s 5
done
adb_ install -r android/app/build/outputs/apk/release/app-release.apk | tail -1
for i in {1..60}; do grep -q SERVER-READY $SRVF && break; wait_s 0.5; done
FILES=/sdcard/Android/data/$PKG/files
adb_ shell mkdir -p $FILES
adb_ push -q $S $FILES/ticket.json
adb_ root >/dev/null 2>&1; wait_s 3
B4="iptables -I OUTPUT -p udp ! --dport 53 -j DROP"; U4="iptables -D OUTPUT -p udp ! --dport 53 -j DROP"
B6="ip6tables -I OUTPUT -p udp ! --dport 53 -j DROP"; U6="ip6tables -D OUTPUT -p udp ! --dport 53 -j DROP"
for run in 1 2 3; do
  adb_ shell am force-stop $PKG; adb_ shell rm -f $FILES/report.json
  adb_ shell "am start -n $PKG/.MainActivity --es opts '{\"label\":\"live-idle-$IDLE-$run\",\"wait_direct_secs\":10,\"timeline_secs\":60,\"path_idle_ms\":$IDLE}'" >/dev/null
  wait_s 20; adb_ shell "$B4"; adb_ shell "$B6" 2>/dev/null
  wait_s 25; adb_ shell "$U4"; adb_ shell "$U6" 2>/dev/null
  for i in {1..120}; do adb_ shell ls $FILES/report.json >/dev/null 2>&1 && break; wait_s 1; done
  wait_s 0.5; adb_ exec-out cat $FILES/report.json >> $OUT; echo >> $OUT
done
echo LIVE-DONE
