#!/usr/bin/env bash
# CORE-011. Builds the Android library (AAR) with the core for arm64-v8a, armeabi-v7a and
# x86_64, and checks every .so against AND-135 (all ABIs present, 16 KB aligned).
#
#   target/android/core-release.aar   jni/<abi>/libcore_uniffi.so, classes.jar, manifest
#   target/android/core-release.pom   what the AAR needs at run time (JNA, coroutines)
#   target/android/host/              the host build of the core, for JVM smoke runs only
#
# Needs: the NDK (ANDROID_NDK_HOME), the Rust Android targets, and for classes.jar a JDK and
# kotlinc, JNA and coroutines in KOTLIN_TOOLS (fetch-kotlin-tools.sh).
# Local runs without a JDK: SKIP_KOTLIN=1 builds and checks the native libraries only.
# ABIS="arm64-v8a armeabi-v7a" limits the ABIs, for a machine without every Rust target;
# the alignment check then only asks for those. CI always builds all three.
#
# The AAR is assembled by hand: it is a zip with a fixed layout, and the core has no
# Android resources. Versions match the CORE-002 spike and docs/adr/CORE-005-bindings.md.
set -euo pipefail
cd "$(dirname "$0")/.."

API=28 # minSdk, from docs/adr/AND-008-minimum-sdk.md
PROFILE=${PROFILE:-release-size}
ABIS=${ABIS:-"arm64-v8a armeabi-v7a x86_64"}
JNA=5.19.1
COROUTINES=1.10.2
NDK=${ANDROID_NDK_HOME:-${ANDROID_NDK_ROOT:-}}
[[ -d $NDK ]] || { echo "set ANDROID_NDK_HOME to an NDK folder" >&2; exit 1; }
case "$(uname -s)" in
  Darwin) HOST=darwin-x86_64 ;;
  *) HOST=linux-x86_64 ;;
esac
BIN=$NDK/toolchains/llvm/prebuilt/$HOST/bin
export AR=$BIN/llvm-ar

OUT=target/android
AAR=$OUT/aar
rm -rf "$OUT"
mkdir -p "$AAR/jni"

for abi in $ABIS; do
  case $abi in
    arm64-v8a) rt=aarch64-linux-android clang=aarch64-linux-android ;;
    armeabi-v7a) rt=armv7-linux-androideabi clang=armv7a-linux-androideabi ;;
    x86_64) rt=x86_64-linux-android clang=x86_64-linux-android ;;
    *) echo "unknown ABI $abi" >&2; exit 1 ;;
  esac
  up=$(echo "$rt" | tr '[:lower:]-' '[:upper:]_')
  export "CC_${rt//-/_}=$BIN/$clang$API-clang"
  export "CARGO_TARGET_${up}_LINKER=$BIN/$clang$API-clang"
  # 16 KB pages: set it explicitly rather than trust the NDK default (AND-135).
  export "CARGO_TARGET_${up}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384"
  echo "== $abi ($rt)"
  cargo build -q --locked -p core-uniffi --lib --profile "$PROFILE" --target "$rt"
  mkdir -p "$AAR/jni/$abi"
  cp "target/$rt/$PROFILE/libcore_uniffi.so" "$AAR/jni/$abi/"
done

# The bindgen tool's crates must never be in what ships: they live in core-uniffi-bindgen.
if cargo tree -q --locked -p core-uniffi -e normal,no-proc-macro --target aarch64-linux-android --prefix none \
  | grep -E '^(uniffi_bindgen|clap|goblin|askama|toml) '; then
  echo "bindgen tooling is in the Android library's dependencies; see core/bindings/uniffi-bindgen" >&2
  exit 1
fi

# shellcheck disable=SC2086
python3 scripts/check-android-libs.py "$AAR/jni" $ABIS
# Sizes for CORE-014 (scripts/size-check.py), one row per ABI.
sizes=()
for abi in $ABIS; do sizes+=("android/$abi/libcore_uniffi.so=$AAR/jni/$abi/libcore_uniffi.so"); done
python3 scripts/size-check.py measure "$OUT/sizes.tsv" "${sizes[@]}"

if [[ ${SKIP_KOTLIN:-0} == 1 ]]; then
  echo "SKIP_KOTLIN=1: native libraries built and checked; no AAR assembled"
  exit 0
fi

# Kotlin, generated from the host build (the interface is the same on every target).
cargo build -q --locked -p core-uniffi
case "$(uname -s)" in
  Darwin) HOSTLIB=target/debug/libcore_uniffi.dylib ;;
  *) HOSTLIB=target/debug/libcore_uniffi.so ;;
esac
cargo run -q --locked -p core-uniffi-bindgen --bin uniffi-bindgen -- generate --library "$HOSTLIB" \
  --language kotlin --out-dir "$OUT/kotlin" >/dev/null
# The host build, next to the AAR (not in it), so the Kotlin smoke app can run the AAR's
# classes on a JVM (CORE-092, scripts/smoke/smoke-android-app.sh).
mkdir -p "$OUT/host"
cp "$HOSTLIB" "$OUT/host/"
K=${KOTLIN_TOOLS:-build-tools/kotlin}
# JVM 17 bytecode: what current Android build tools accept from a library.
"$K/kotlinc/bin/kotlinc" -nowarn -jvm-target 17 -cp "$K/coroutines.jar:$K/jna.jar" \
  "$OUT"/kotlin/uniffi/*/*.kt -d "$OUT/classes" 2>&1 | { grep -vE '^warning|JAVA_TOOL' || true; }
[[ -f $OUT/classes/uniffi/core_uniffi/CoreHandle.class ]] || { echo "Kotlin compile failed" >&2; exit 1; }
(cd "$OUT/classes" && find . -name '*.class' | sort | zip -q -X -@ ../aar/classes.jar)

cat >"$AAR/AndroidManifest.xml" <<XML
<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="uniffi.core_uniffi">
    <uses-sdk android:minSdkVersion="$API" />
</manifest>
XML
: >"$AAR/R.txt"
# Consumer rules: R8 must keep JNA and the generated classes (CORE-002 spike, not yet tested).
cat >"$AAR/proguard.txt" <<'PRO'
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class uniffi.** { *; }
PRO
(cd "$AAR" && find . -type f | sort | zip -q -X -@ ../core-release.aar)

cat >"$OUT/core-release.pom" <<POM
<?xml version="1.0" encoding="UTF-8"?>
<!-- Generated by core/scripts/package-android.sh. Not published anywhere yet (CORE-011). -->
<project xmlns="http://maven.apache.org/POM/4.0.0">
  <modelVersion>4.0.0</modelVersion>
  <groupId>local.core</groupId>
  <artifactId>core</artifactId>
  <version>0.0.0</version>
  <packaging>aar</packaging>
  <dependencies>
    <dependency><groupId>net.java.dev.jna</groupId><artifactId>jna</artifactId><version>$JNA</version><type>aar</type></dependency>
    <dependency><groupId>org.jetbrains.kotlinx</groupId><artifactId>kotlinx-coroutines-core</artifactId><version>$COROUTINES</version></dependency>
  </dependencies>
</project>
POM

echo "contents:"
unzip -l "$OUT/core-release.aar" | sed -n '4,$p' | grep -v -- '----' | sed '$d'
echo "aar: $OUT/core-release.aar $(wc -c <"$OUT/core-release.aar" | tr -d ' ') bytes"
