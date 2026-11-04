#!/bin/zsh
# Boots the spike_tv AVD on port 5556, runs the app, drives it with real D-pad key events, saves logs and screenshots.
set -uo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"; mkdir -p build results
start_server
export JAVA_HOME=$TOOLS/jdk21/Contents/Home ANDROID_HOME=$TOOLS/android-sdk ANDROID_SDK_ROOT=$TOOLS/android-sdk ANDROID_AVD_HOME=$TOOLS/avd
PORT=5556
adb_() { "$ANDROID_HOME/platform-tools/adb" -s emulator-$PORT "$@"; }
$ANDROID_HOME/emulator/emulator -avd spike_tv -port $PORT -no-window -no-audio -no-snapshot -no-boot-anim -gpu swiftshader_indirect > build/emu-tv.log 2>&1 &
EMU=$!
for i in {1..120}; do
  [[ "$(adb_ shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
  sleep 5
done
echo "booted: $(adb_ shell getprop ro.build.version.release) $(adb_ shell getprop ro.product.model) abi=$(adb_ shell getprop ro.product.cpu.abi) tv=$(adb_ shell pm has-feature android.software.leanback)"
adb_ install -r android/app/build/outputs/apk/release/app-release.apk 2>&1 | tail -1
adb_ logcat -c
adb_ shell am start -n design.snds.spike.runtime/design.snds.runtimespike.MainActivity --es server http://10.0.2.2:$SERVER_PORT >/dev/null
for i in {1..150}; do
  adb_ logcat -d -s SPIKE:I AndroidRuntime:E | grep -qE 'SPIKE-DONE|FATAL EXCEPTION' && break
  sleep 2
done
sleep 2
adb_ exec-out screencap -p > results/android-tv-home.png
# Real D-pad input: right, right, down, then select. The core should answer with a banner.
for k in DPAD_RIGHT DPAD_RIGHT DPAD_DOWN DPAD_CENTER; do adb_ shell input keyevent KEYCODE_$k; sleep 1; done
sleep 1
adb_ exec-out screencap -p > results/android-tv-dpad.png
adb_ logcat -d -s SPIKE:I AndroidRuntime:E 'rust:*' | sed -E 's/^.* SPIKE *: //' > results/android-tv.txt
grep -E 'CHECK|STALL|LOAD|SNAPSHOT|SPIKE-DONE|DIGEST Z|FOCUS|BANNER|FATAL|Exception' results/android-tv.txt | cut -c1-170 | tail -60
adb_ emu kill >/dev/null 2>&1
sleep 3; kill $EMU 2>/dev/null
exit 0
