#!/bin/zsh
# usage: run-16k.sh [runs] [tag] - the same playback checks as run-android.sh, three times from wiped data, on a 16 KB page system image.
# Set SETTLE_SECONDS to wait after boot before starting the app. Work goes to build/16k-<tag>.
# Uses its own AVD, mpv_spike_16k. Needs ANDROID_HOME, JAVA_HOME, and scripts/build-app.sh and check-16k-alignment.sh already run.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; N=${1:-3}; T=${2:-immediate}; R=$ROOT/results/arm64-v8a-16k; W=$ROOT/build/16k-$T; mkdir -p $R
TC=$ANDROID_HOME/ndk/30.0.16248370/toolchains/llvm/prebuilt/darwin-x86_64/bin; CL=$TC/aarch64-linux-android28-clang; DL=$ROOT/build/dlopen-check
mkdir -p $DL
$CL -O2 -fPIE -pie -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384 $ROOT/harness/android/dlopen_check.c -ldl -o $DL/dlopen_check
$CL -O2 -fPIC -shared -Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384 $ROOT/harness/android/control_lib.c -o $DL/libcontrol16k.so
$CL -O2 -fPIC -shared -Wl,-z,max-page-size=4096 -Wl,-z,common-page-size=4096 $ROOT/harness/android/control_lib.c -o $DL/libcontrol4k.so
$TC/llvm-readelf -lW $DL/libcontrol4k.so | awk '$1=="LOAD"{print "libcontrol4k LOAD align", $NF}' | sort -u
export AVD_NAME=mpv_spike_16k AVD_IMAGE="system-images;android-36;google_apis_ps16k;arm64-v8a" EXTRA_CHECKS=$ROOT/scripts/16k-device-checks.sh
rm -rf $W; mkdir -p $W
for i in {1..$N}; do
  echo "=== run $i"
  ./scripts/run-android.sh > $W/run$i.console.txt 2>&1
  rm -rf $W/run$i; cp -R $ROOT/build/pull $W/run$i
  cp $ROOT/build/emu.log $W/run$i/emu.log
  grep -E '^booted|^DEVICE|^SPIKE|^loadavg' $W/run$i.console.txt | cut -c1-200
done
