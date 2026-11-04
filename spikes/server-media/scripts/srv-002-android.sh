#!/bin/zsh
# usage: srv-002-android.sh phone|tv [comma-separated playlist paths] - plays HLS output in ExoPlayer on an emulator.
set -uo pipefail
cd "$(dirname "$0")/.."
CB=../core-bindings/build/tools
export JAVA_HOME=$PWD/$CB/jdk21/Contents/Home ANDROID_HOME=$PWD/$CB/android-sdk ANDROID_SDK_ROOT=$PWD/$CB/android-sdk ANDROID_AVD_HOME=$PWD/$CB/avd
case $1 in phone) PORT=5554 ;; tv) PORT=5556 ;; *) exit 2 ;; esac
adb_() { "$ANDROID_HOME/platform-tools/adb" -s emulator-$PORT "$@"; }
python3 -I -m http.server 8765 --bind 0.0.0.0 --directory build/srv002/hls >/dev/null 2>&1 &
SRV=$!
$ANDROID_HOME/emulator/emulator -avd spike_$1 -port $PORT -no-window -no-audio -no-snapshot -no-boot-anim -gpu swiftshader_indirect > build/emu-$1.log 2>&1 &
EMU=$!
for i in {1..120}; do
  [[ "$(adb_ shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
  perl -e 'select(undef,undef,undef,5)'
done
adb_ install -r android/app/build/outputs/apk/release/app-release.apk 2>&1 | tail -1
adb_ logcat -c
U=http://10.0.2.2:8765
LIST=${2:-master.m3u8,video/index.m3u8,eac3/index.m3u8,truehd/index.m3u8,truehd.m3u8,c4/index.m3u8}
adb_ shell am start -n design.snds.hls/.MainActivity --es urls "$U/${LIST//,/,$U/}" >/dev/null
for i in {1..60}; do
  adb_ logcat -d -s HLSPROBE:I | grep -q PROBE-DONE && break
  perl -e 'select(undef,undef,undef,3)'
done
adb_ logcat -d -s HLSPROBE:I | sed -E 's/^.*HLSPROBE *: //'
adb_ shell dumpsys media.player 2>/dev/null | head -0
adb_ emu kill >/dev/null 2>&1
perl -e 'select(undef,undef,undef,3)'; kill $EMU $SRV 2>/dev/null
