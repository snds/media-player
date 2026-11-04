#!/bin/zsh
# usage: run-android.sh phone|tv — boots a headless emulator, runs the app, saves the log.
set -uo pipefail
cd "$(dirname "$0")/.."
T=$PWD/build/tools
export JAVA_HOME=$T/jdk21/Contents/Home ANDROID_HOME=$T/android-sdk ANDROID_SDK_ROOT=$T/android-sdk ANDROID_AVD_HOME=$T/avd
mkdir -p $ANDROID_AVD_HOME results build/shots
case $1 in
  phone) IMG="system-images;android-36;google_apis;arm64-v8a"; DEV=pixel_8; PORT=5554 ;;
  tv)    IMG="system-images;android-36;android-tv;arm64-v8a"; DEV=tv_1080p; PORT=5556 ;;
  *) exit 2 ;;
esac
NAME=spike_$1
AVD=$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager
[[ -d $ANDROID_AVD_HOME/$NAME.avd ]] || echo no | $AVD create avd -n $NAME -k "$IMG" -d $DEV >/dev/null
adb_() { "$ANDROID_HOME/platform-tools/adb" -s emulator-$PORT "$@"; }
$ANDROID_HOME/emulator/emulator -avd $NAME -port $PORT -no-window -no-audio -no-snapshot -no-boot-anim -gpu swiftshader_indirect > build/emu-$1.log 2>&1 &
EMU=$!
for i in {1..120}; do
  [[ "$(adb_ shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
  perl -e 'select(undef,undef,undef,5)'
done
echo "booted: $(adb_ shell getprop ro.build.version.release) $(adb_ shell getprop ro.product.model) abi=$(adb_ shell getprop ro.product.cpu.abi) tv=$(adb_ shell pm has-feature android.software.leanback)"
adb_ install -r android/app/build/outputs/apk/release/app-release.apk 2>&1 | tail -1
adb_ logcat -c
adb_ shell am start -n design.snds.spike/.MainActivity >/dev/null
for i in {1..90}; do
  adb_ logcat -d -s SPIKE:I AndroidRuntime:E | grep -qE 'SPIKE-DONE|FATAL EXCEPTION' && break
  perl -e 'select(undef,undef,undef,2)'
done
adb_ logcat -d -s SPIKE:I AndroidRuntime:E 'rust:*' > results/android-$1.txt
adb_ exec-out screencap -p > build/shots/android-$1.png
grep -E 'CHECK|STALL|SPIKE-DONE|FATAL|Exception' results/android-$1.txt | sed -E 's/^.*SPIKE *: //' | cut -c1-120
adb_ emu kill >/dev/null 2>&1
perl -e 'select(undef,undef,undef,3)'; kill $EMU 2>/dev/null
exit 0
