#!/bin/zsh
# Builds the Rust library with iroh and without it for each target, to measure the bytes iroh adds.
# VARIANTS="slim" builds the client without router port mapping.
set -euo pipefail
cd "$(dirname "$0")/.."
export CARGO_HOME=$PWD/build/cargo DEVELOPER_DIR=${DEVELOPER_DIR:-/Applications/Xcode_26.1.1.app/Contents/Developer}
T=$PWD/../core-bindings/build/tools
export ANDROID_HOME=$T/android-sdk
NDK=$ANDROID_HOME/ndk/30.0.16248370/toolchains/llvm/prebuilt/darwin-x86_64
API=28
export AR_aarch64_linux_android=$NDK/bin/llvm-ar AR_armv7_linux_androideabi=$NDK/bin/llvm-ar
export CC_aarch64_linux_android=$NDK/bin/aarch64-linux-android$API-clang
export CC_armv7_linux_androideabi=$NDK/bin/armv7a-linux-androideabi$API-clang
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$CC_aarch64_linux_android
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER=$CC_armv7_linux_androideabi
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384"
TARGETS=("$@")
(( $# )) || TARGETS=(aarch64-apple-ios-sim aarch64-apple-tvos-sim aarch64-apple-ios aarch64-apple-tvos aarch64-linux-android armv7-linux-androideabi)
for t in $TARGETS; do
  for v in ${=VARIANTS:-iroh base}; do
    F=(); [[ $v == base ]] && F=(--no-default-features)
    [[ $v == slim ]] && F=(--no-default-features --features with-iroh)
    echo "=== $t $v $(date +%T)"
    if cargo build --release --lib --target $t $F > build/last.log 2>&1; then
      D=build/libs/$t/$v; mkdir -p $D
      L=target/$t/release
      cp $L/libremote_iroh.a $D/libremote_iroh_static.a 2>/dev/null || true
      cp $L/libremote_iroh.so $D/ 2>/dev/null || true
      cp $L/libremote_iroh.dylib $D/ 2>/dev/null || true
      echo "built $D"
    else
      echo "FAILED $t $v"; tail -15 build/last.log
    fi
  done
done
echo LIBS-DONE
