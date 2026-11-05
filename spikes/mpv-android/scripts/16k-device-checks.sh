# Sourced by run-android.sh while the emulator is up (EXTRA_CHECKS). Uses its adb_, ROOT and PKG.
# Records what the device says about page size, then loads each shipped library with the real linker, with a control that must be refused.
D=$ROOT/build/pull/device.txt
{
  echo "getconf PAGE_SIZE: $(adb_ shell getconf PAGE_SIZE | tr -d '\r')"
  echo "uname -a: $(adb_ shell uname -a | tr -d '\r')"
  for p in ro.build.version.sdk ro.build.version.release ro.build.fingerprint ro.product.cpu.abilist ro.product.cpu.pagesize.max bionic.linker.16kb.app_compat.enabled; do
    echo "$p: $(adb_ shell getprop $p | tr -d '\r')"
  done
  echo "KernelPageSize values in a shell process: $(adb_ shell 'cat /proc/self/smaps' | tr -d '\r' | awk '/^KernelPageSize/{print $2 $3}' | sort -u | tr '\n' ' ')"
  APP_PID=$(adb_ shell pidof $PKG | tr -d '\r')
  echo "app pid: ${APP_PID:-not running}"
  echo "--- dumpsys package, page size and ABI lines"
  adb_ shell dumpsys package $PKG | tr -d '\r' | grep -iE 'pagesize|page_size|16 ?kb|primaryCpuAbi|targetSdk|extractNativeLibs' | sed 's/^ *//'
  echo "--- log lines, whole system: alignment or page size complaints"
  adb_ logcat -d | tr -d '\r' | grep -iE 'program alignment|cannot be smaller|page size|page_size|pagesize|16 ?kb ' | grep -v ' SPIKE ' | cut -c1-240 | head -40
  echo "--- log lines, this app's process only: load failures or crashes"
  adb_ logcat -d --pid=${APP_PID:-0} | tr -d '\r' | grep -iE 'dlopen failed|cannot locate symbol|UnsatisfiedLink|FATAL EXCEPTION|fdsan|signal [0-9]+' | cut -c1-240 | head -40
} > $D 2>&1
L=/data/local/tmp/mpv16k; DL=$ROOT/build/dlopen-check
adb_ shell rm -rf $L; adb_ shell mkdir -p $L
adb_ push $DL/dlopen_check $DL/libcontrol16k.so $DL/libcontrol4k.so $L/ 2>&1 | tail -1
adb_ push $ROOT/build/apk-libs/arm64-v8a/. $L/ 2>&1 | tail -1
adb_ shell chmod 755 $L/dlopen_check
{
  echo "# Control: a tiny library built with 4 KB alignment must be refused, and the same one at 16 KB must load."
  adb_ shell "cd $L && LD_LIBRARY_PATH=$L ./dlopen_check $L/libcontrol16k.so $L/libcontrol4k.so" | tr -d '\r'
  echo "# Each library from the APK, loaded by the Android linker in a shell process, without the app."
  for f in $ROOT/build/apk-libs/arm64-v8a/*.so; do
    adb_ shell "cd $L && LD_LIBRARY_PATH=$L ./dlopen_check $L/${f:t}" | tr -d '\r'
  done
} > $ROOT/build/pull/dlopen.txt 2>&1
adb_ logcat -d > $ROOT/build/pull/logcat.txt
