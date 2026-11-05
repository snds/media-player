#!/bin/zsh
# usage: run-android.sh - boots a headless emulator (no window), installs the arm64 APK, runs the checks, pulls results, shuts it down.
# Needs ANDROID_HOME and JAVA_HOME. The AVD lives in the default place (~/.android/avd).
# Optional: AVD_NAME and AVD_IMAGE pick another AVD and system image. EXTRA_CHECKS names a script sourced while the emulator is still up.
# SETTLE_SECONDS waits that long after boot before starting the app, because Android's boot-time work competes with real-time playback.
# -wipe-data: the android-37.0 default image crash-looped in system_server on a later boot of a used data disk (seen once).
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; R=$ROOT/results/arm64-v8a; M=$ROOT/build/media; PORT=5560; NAME=${AVD_NAME:-mpv_spike}; PKG=design.snds.spike.mpv
IMG=${AVD_IMAGE:-"system-images;android-37.0;default;arm64-v8a"}
mkdir -p $R
AVD=$ANDROID_HOME/cmdline-tools/latest/bin/avdmanager
$ANDROID_HOME/emulator/emulator -list-avds 2>/dev/null | grep -qx $NAME || echo no | $AVD create avd -n $NAME -k "$IMG" -d pixel_8 >/dev/null
adb_() { "$ANDROID_HOME/platform-tools/adb" -s emulator-$PORT "$@"; }
$ANDROID_HOME/emulator/emulator -avd $NAME -port $PORT -no-window -no-audio -no-snapshot -wipe-data -no-boot-anim -gpu swiftshader_indirect > $ROOT/build/emu.log 2>&1 &
EMU=$!
for i in {1..120}; do
  [[ "$(adb_ shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]] && break
  perl -e 'select(undef,undef,undef,5)'
done
echo "booted: android $(adb_ shell getprop ro.build.version.release) $(adb_ shell getprop ro.product.model) abi=$(adb_ shell getprop ro.product.cpu.abi)"
adb_ install -r android/app/build/outputs/apk/release/app-arm64-v8a-release.apk 2>&1 | tail -1
X=/sdcard/Android/data/$PKG/files
# Clips sit in /data/local/tmp: scoped storage won't let the app read files the shell pushed into its own folder.
X_MEDIA=/data/local/tmp/mpvspike
adb_ shell am force-stop $PKG
adb_ shell rm -rf $X
adb_ shell mkdir -p $X_MEDIA
for f in mpeg2_10s.ts ass_font_10s.mkv styled_10s.mkv ac3_10s.mkv truehd.mkv; do adb_ push $M/$f $X_MEDIA/ 2>&1 | tail -1; done
adb_ shell chmod -R a+rX $X_MEDIA
perl -e "select(undef,undef,undef,${SETTLE_SECONDS:-0})"
echo "loadavg before app: $(adb_ shell cat /proc/loadavg)"
adb_ logcat -c
adb_ shell am start -n $PKG/.MainActivity --es media $X_MEDIA/ >/dev/null
for i in {1..150}; do
  adb_ logcat -d -s SPIKE:I AndroidRuntime:E | grep -qE 'SPIKE-DONE|SPIKE-FAILED|FATAL EXCEPTION' && break
  perl -e 'select(undef,undef,undef,2)'
done
adb_ logcat -d > $ROOT/build/logcat.txt
rm -rf $ROOT/build/pull; mkdir -p $ROOT/build/pull
adb_ pull $X/spike.txt $ROOT/build/pull/ 2>&1 | tail -1
adb_ pull $X/out $ROOT/build/pull/ 2>&1 | tail -1
[[ -n ${EXTRA_CHECKS:-} ]] && source $EXTRA_CHECKS
adb_ emu kill >/dev/null 2>&1
perl -e 'select(undef,undef,undef,4)'; kill $EMU 2>/dev/null
cat $ROOT/build/pull/spike.txt | cut -c1-260
