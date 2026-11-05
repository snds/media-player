#!/bin/zsh
# usage: android-checks.sh - static proof per ABI: links, exports, unresolved names at API 28, alignment, sizes.
set -uo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; SDK=$ANDROID_HOME; TCD=$SDK/ndk/30.0.16248370/toolchains/llvm/prebuilt/darwin-x86_64; TC=$TCD/bin; API=28
for T in arm64-v8a armeabi-v7a; do
  case $T in arm64-v8a) TR=aarch64-linux-android ;; armeabi-v7a) TR=arm-linux-androideabi ;; esac
  O=$ROOT/build/jniLibs/$T; F=$ROOT/android/app/build/outputs/apk/release/app-$T-release.apk; R=$ROOT/results/$T/static-proof.txt
  {
    echo "# $T"
    for f in $O/*.so; do
      printf '%-18s %9d align=%s needed=%s\n' ${f:t} $(stat -f %z $f) "$($TC/llvm-readelf -lW $f | awk '/LOAD/{print $NF}' | sort -u | tr '\n' ' ')" "$($TC/llvm-readelf -d $f | awk '/NEEDED/{print $NF}' | tr -d '[]' | tr '\n' ',')"
    done
    echo "libffmpegJNI: FFmpeg names defined=$($TC/llvm-nm -D --defined-only $O/libffmpegJNI.so | grep -cE ' (avcodec|avformat|av|swr|sws)_') imported=$($TC/llvm-nm -D --undefined-only $O/libffmpegJNI.so | grep -cE ' (avcodec|av|swr)_')"
    echo "libmpv: exported=$($TC/llvm-nm -D --defined-only $O/libmpv.so | wc -l | tr -d ' ') not-mpv_=$($TC/llvm-nm -D --defined-only $O/libmpv.so | awk '{print $3}' | grep -vc '^mpv_') FFmpeg names defined=$($TC/llvm-nm -D --defined-only $O/libmpv.so | grep -cE ' (avcodec|avformat|avfilter|av|swr|sws)_') imported=$($TC/llvm-nm -D --undefined-only $O/libmpv.so | grep -cE ' (avcodec|avformat|avfilter|av|swr|sws)_')"
    a=($ROOT/build/$T/prefix/lib/lib{av,sw}*.a(N)); echo "static FFmpeg archives in prefix: $#a"
    # Every imported name must exist in the app's libraries or the platform's API 28 stub libraries.
    S=$TCD/sysroot/usr/lib/$TR/$API
    defs=$(mktemp); for l in $O/*.so $S/libc.so $S/libm.so $S/libdl.so $S/liblog.so $S/libandroid.so $S/libz.so $S/libmediandk.so $S/libEGL.so $S/libOpenSLES.so; do $TC/llvm-nm -D --defined-only $l | awk '{print $NF}' | sed 's/@.*//'; done | sort -u > $defs
    for f in $O/*.so; do
      n=$($TC/llvm-nm -D --undefined-only $f | grep -v ' w ' | awk '{print $NF}' | sed 's/@.*//' | sort -u | comm -23 - $defs)
      echo "${f:t}: names not found at API $API: $(print -r -- $n | grep -c .) $(print -r -- $n | head -5 | tr '\n' ' ')"
    done
    rm -f $defs
    $SDK/build-tools/37.0.0/zipalign -c -P 16 -v 4 $F | grep -E 'Verification' | sed 's/^/zipalign -P 16: /'
    echo "apk bytes: $(stat -f %z $F)"
    echo "native bytes, all: $(cd $O && stat -f %z *.so | awk '{s+=$1}END{print s}')"
    G=0; for f in $O/*.so; do [[ $f == *libmpvprobe.so ]] || G=$((G+$(gzip -9c $f | wc -c))); done
    echo "native bytes without probe, gzip -9 each: $G"
    echo "classes.dex bytes (unminified test app): $(unzip -lv $F | awk '/classes.*\.dex$/{s+=$1}END{print s}')"
  } > $R
  cat $R
done
