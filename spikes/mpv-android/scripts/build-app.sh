#!/bin/zsh
# usage: build-app.sh [abi ...] - links Media3's JNI wrapper to the shared FFmpeg libraries, builds the probe and the APKs.
# Needs: build-stack.sh for each ABI, ANDROID_HOME, JAVA_HOME, GRADLE (a Gradle 9.8.2 binary).
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD; API=28; ABIS=($@); (( $#ABIS )) || ABIS=(arm64-v8a armeabi-v7a)
NDK=$ANDROID_HOME/ndk/30.0.16248370; TC=$NDK/toolchains/llvm/prebuilt/darwin-x86_64/bin
D=$ROOT/src/media3/libraries/decoder_ffmpeg/src/main/jni
PAGE=(-Wl,-z,max-page-size=16384 -Wl,-z,common-page-size=16384)
for T in $ABIS; do
  case $T in
    arm64-v8a)   CL=aarch64-linux-android$API; SYM=(-Wl,-Bsymbolic) ;;   # Media3's CMakeLists adds -Bsymbolic for arm64 only.
    armeabi-v7a) CL=armv7a-linux-androideabi$API; SYM=() ;;
    *) echo "no app build for $T"; exit 2 ;;
  esac
  P=$ROOT/build/$T/prefix; O=$ROOT/build/jniLibs/$T; rm -rf $O; mkdir -p $O results/$T
  cp $P/lib/libav*.so $P/lib/libsw*.so $P/lib/libmpv.so $O/
  # The Media3 change: same source and flags as its CMakeLists.txt, but -lavcodec etc. resolve to .so files, not .a.
  $TC/$CL-clang++ -std=c++11 -shared -O2 -fPIC -fvisibility=hidden -fvisibility-inlines-hidden -I$P/include $D/ffmpeg_jni.cc \
    -L$P/lib -lswresample -lavcodec -lavutil -landroid -llog -static-libstdc++ -Wl,--exclude-libs,ALL $SYM $PAGE -o $O/libffmpegJNI.so
  $TC/$CL-clang -O2 -fPIC -fvisibility=hidden -I$P/include $ROOT/harness/android/probe_jni.c -shared \
    -L$P/lib -lmpv -lavcodec -lavfilter -lavformat -lavutil -lswresample -lswscale -ldl $PAGE -o $O/libmpvprobe.so
  $TC/llvm-strip --strip-unneeded $O/libffmpegJNI.so $O/libmpvprobe.so
done
cd android
printf 'sdk.dir=%s\n' "$ANDROID_HOME" > local.properties
$GRADLE --no-daemon assembleRelease --console=plain || exit 1
find app/build/outputs/apk -name '*.apk' -exec ls -l {} \;
