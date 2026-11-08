#!/usr/bin/env bash
# Runs the Kotlin smoke script against classes.jar taken out of the AAR from
# package-android.sh, on a JVM with the host build of the core. Proves the AAR's classes
# work; the Android .so files are only checked for ABI and alignment, never run here.
# Prints the same lines as smoke-kotlin.sh, which compiles the generated Kotlin directly.
set -euo pipefail
cd "$(dirname "$0")/../.."
AAR=target/android/core-release.aar
[[ -f $AAR ]] || { echo "run scripts/package-android.sh first" >&2; exit 1; }
K=${KOTLIN_TOOLS:-build-tools/kotlin}
B=target/smoke/kotlin-aar
rm -rf "$B"
mkdir -p "$B"
unzip -q -o "$AAR" classes.jar -d "$B"
cargo build -q --locked -p core-uniffi
"$K/kotlinc/bin/kotlinc" -nowarn -cp "$B/classes.jar:$K/coroutines.jar:$K/jna.jar" \
  scripts/smoke/smoke.kt -d "$B/smoke.jar" 2>&1 | { grep -vE '^warning|JAVA_TOOL' || true; }
java --enable-native-access=ALL-UNNAMED -Djna.library.path=target/debug -Djna.tmpdir="$B" \
  -cp "$B/smoke.jar:$B/classes.jar:$K/coroutines.jar:$K/jna.jar:$K/kotlinc/lib/kotlin-stdlib.jar" SmokeKt
