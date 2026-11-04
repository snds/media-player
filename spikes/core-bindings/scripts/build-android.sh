#!/bin/zsh
# Builds the Rust core for the two Android ABIs, generates Kotlin and assembles the APK.
set -euo pipefail
cd "$(dirname "$0")/.."
T=$PWD/build/tools
export JAVA_HOME=$T/jdk21/Contents/Home ANDROID_HOME=$T/android-sdk
NDK=$ANDROID_HOME/ndk/30.0.16248370/toolchains/llvm/prebuilt/darwin-x86_64
API=28
export AR=$NDK/bin/llvm-ar
export CC_aarch64_linux_android=$NDK/bin/aarch64-linux-android$API-clang
export CC_armv7_linux_androideabi=$NDK/bin/armv7a-linux-androideabi$API-clang
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER=$CC_armv7_linux_androideabi
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
for pair in "aarch64-linux-android arm64-v8a" "armv7-linux-androideabi armeabi-v7a"; do
  set -- ${=pair}
  cargo build --release --lib --target $1
  mkdir -p build/jniLibs/$2
  cp target/$1/release/libcore_spike.so build/jniLibs/$2/
done
./target/debug/uniffi-bindgen generate --library target/aarch64-apple-darwin/release/libcore_spike.dylib --language kotlin --out-dir gen/kotlin >/dev/null 2>&1
printf 'sdk.dir=%s\n' "$ANDROID_HOME" > android/local.properties
(cd android && $T/gradle-9.8.2/bin/gradle --no-daemon -q assembleRelease)
ls -lh android/app/build/outputs/apk/release/
