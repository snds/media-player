#!/bin/zsh
# Builds the core for arm64 Android, generates Kotlin and assembles the APK.
set -euo pipefail
source "$(dirname "$0")/common.sh"
cd "$SPIKE"
export JAVA_HOME=$TOOLS/jdk21/Contents/Home ANDROID_HOME=$TOOLS/android-sdk
NDK=$ANDROID_HOME/ndk/30.0.16248370/toolchains/llvm/prebuilt/darwin-x86_64
export AR=$NDK/bin/llvm-ar
export CC_aarch64_linux_android=$NDK/bin/aarch64-linux-android28-clang
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
cargo build --release --lib --target aarch64-linux-android -q
mkdir -p build/jniLibs/arm64-v8a
cp target/aarch64-linux-android/release/libcore_runtime.so build/jniLibs/arm64-v8a/
cargo build --release --lib --target aarch64-apple-darwin -q
cargo build --bin uniffi-bindgen -q
./target/debug/uniffi-bindgen generate --library target/aarch64-apple-darwin/release/libcore_runtime.dylib --language kotlin --out-dir gen/kotlin >/dev/null 2>&1
printf 'sdk.dir=%s\n' "$ANDROID_HOME" > android/local.properties
(cd android && $TOOLS/gradle-9.8.2/bin/gradle --no-daemon -q assembleRelease)
APK=android/app/build/outputs/apk/release/app-release.apk
{
  echo "libcore_runtime.so arm64-v8a: $(stat -f %z build/jniLibs/arm64-v8a/libcore_runtime.so) bytes"
  echo "apk (unminified, includes Compose): $(stat -f %z $APK) bytes"
} | tee results/sizes-android.txt
