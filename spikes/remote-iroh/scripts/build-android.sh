#!/bin/zsh
# Packages the arm64 and armv7 libraries into an APK. Run build-libs.sh and generate the Kotlin first.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$PWD/../core-bindings/build/tools
export JAVA_HOME=$T/jdk21/Contents/Home ANDROID_HOME=$T/android-sdk
mkdir -p build/jniLibs/arm64-v8a build/jniLibs/armeabi-v7a
cp build/libs/aarch64-linux-android/iroh/libremote_iroh.so build/jniLibs/arm64-v8a/
cp build/libs/armv7-linux-androideabi/iroh/libremote_iroh.so build/jniLibs/armeabi-v7a/
printf 'sdk.dir=%s\n' "$ANDROID_HOME" > android/local.properties
(cd android && $T/gradle-9.8.2/bin/gradle --no-daemon -q assembleRelease)
ls -l android/app/build/outputs/apk/release/
