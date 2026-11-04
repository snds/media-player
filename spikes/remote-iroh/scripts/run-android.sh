#!/bin/zsh
# Boots spike_phone headless on port 5558 and runs the hello-world in every scenario. Stops the emulator at the end.
# The UDP block is an iptables rule inside the throwaway emulator only.
set -uo pipefail
cd "$(dirname "$0")/.."
T=$PWD/../core-bindings/build/tools; S=$PWD/build/ticket-android.json
export JAVA_HOME=$T/jdk21/Contents/Home ANDROID_HOME=$T/android-sdk ANDROID_SDK_ROOT=$T/android-sdk ANDROID_AVD_HOME=$T/avd
PORT=5558; PKG=design.snds.spike.iroh
adb_() { "$ANDROID_HOME/platform-tools/adb" -s emulator-$PORT "$@"; }
wait_s() { perl -e "select(undef,undef,undef,$1)"; }
OUT=results/android.jsonl; : > $OUT
rm -f $S
target/release/iroh-server $S 900 > results/android-server.txt 2>&1 &
SRV=$!
$ANDROID_HOME/emulator/emulator -avd spike_phone -port $PORT -no-window -no-audio -no-snapshot-save -no-boot-anim -gpu swiftshader_indirect > build/emu.log 2>&1 &
EMU=$!
trap "kill $SRV 2>/dev/null; adb_ emu kill >/dev/null 2>&1; wait_s 2; kill $EMU 2>/dev/null" EXIT
for i in {1..120}; do
  [[ "$(adb_ shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
  wait_s 5
done
echo "booted: $(adb_ shell getprop ro.build.version.release) $(adb_ shell getprop ro.product.model) abi=$(adb_ shell getprop ro.product.cpu.abi)"
if [[ "$(adb_ shell getprop sys.boot_completed | tr -d '\r')" != 1 ]]; then tail -5 build/emu.log; exit 3; fi
adb_ install -r android/app/build/outputs/apk/release/app-release.apk | tail -1
for i in {1..60}; do grep -q SERVER-READY results/android-server.txt && break; wait_s 0.5; done
FILES=/sdcard/Android/data/$PKG/files
adb_ shell mkdir -p $FILES
adb_ push -q $S $FILES/ticket.json
adb_ root >/dev/null 2>&1; wait_s 3
echo "root: $(adb_ shell id -u)"
adb_ shell ip addr show 2>/dev/null | grep -E 'inet ' | head -4
run() { # opts-json, wait-seconds
  adb_ shell am force-stop $PKG; adb_ shell rm -f $FILES/report.json
  adb_ shell "am start -n $PKG/.MainActivity --es opts '$1'" >/dev/null
  for i in {1..$(( $2 * 2 ))}; do
    adb_ shell ls $FILES/report.json >/dev/null 2>&1 && break
    wait_s 0.5
  done
  wait_s 0.5
  adb_ exec-out cat $FILES/report.json >> $OUT; echo >> $OUT
}
for i in 1 2 3; do run "{\"label\":\"android-direct-$i\",\"wait_direct_secs\":15,\"pings\":20,\"download_mb\":[64]}" 90; done
for i in 1 2 3; do run "{\"label\":\"android-by-id-$i\",\"by_id\":true,\"wait_direct_secs\":15,\"pings\":10}" 60; done
for i in 1 2 3; do run "{\"label\":\"android-relay-only-$i\",\"relay_only\":true,\"pings\":20,\"download_mb\":[4]}" 90; done
B4="iptables -I OUTPUT -p udp ! --dport 53 -j DROP"
U4="iptables -D OUTPUT -p udp ! --dport 53 -j DROP"
B6="ip6tables -I OUTPUT -p udp ! --dport 53 -j DROP"
U6="ip6tables -D OUTPUT -p udp ! --dport 53 -j DROP"
adb_ shell "$B4" ; echo "iptables block exit $?"; adb_ shell "$B6" 2>/dev/null
adb_ shell iptables -L OUTPUT -n 2>&1 | head -4
for i in 1 2 3; do run "{\"label\":\"android-udp-blocked-$i\",\"wait_direct_secs\":20,\"pings\":20,\"download_mb\":[4]}" 120; done
adb_ shell "$U4"; adb_ shell "$U6" 2>/dev/null
# Live change: starts direct, UDP dies at 15 s, UDP returns at 45 s, session ends at 75 s.
adb_ shell am force-stop $PKG; adb_ shell rm -f $FILES/report.json
adb_ shell "am start -n $PKG/.MainActivity --es opts '{\"label\":\"android-live-block\",\"wait_direct_secs\":10,\"timeline_secs\":75}'" >/dev/null
wait_s 20; adb_ shell "$B4"; adb_ shell "$B6" 2>/dev/null; echo "blocked at $(date +%T)"
wait_s 30; adb_ shell "$U4"; adb_ shell "$U6" 2>/dev/null; echo "unblocked at $(date +%T)"
for i in {1..120}; do adb_ shell ls $FILES/report.json >/dev/null 2>&1 && break; wait_s 1; done
wait_s 0.5; adb_ exec-out cat $FILES/report.json >> $OUT; echo >> $OUT
adb_ logcat -d -s SPIKE:I AndroidRuntime:E 'rust:*' | cut -c1-300 | tail -5 > results/android-logcat-tail.txt
echo ANDROID-DONE
