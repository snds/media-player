#!/bin/zsh
# Runs the Kotlin bindings on the Mac's JVM. Needs build-macos.sh first.
set -euo pipefail
cd "$(dirname "$0")/.."
K=build/tools/kotlin
export JAVA_HOME=/opt/homebrew/opt/openjdk
mkdir -p build/jvm
./target/debug/uniffi-bindgen generate --library target/aarch64-apple-darwin/release/libcore_spike.dylib --language kotlin --out-dir gen/kotlin >/dev/null 2>&1
$K/kotlinc/bin/kotlinc -nowarn -cp $K/coroutines.jar:$K/jna.jar gen/kotlin/uniffi/core_spike/core_spike.kt kotlin/shared/Checks.kt kotlin/Harness.kt -d build/jvm/spike.jar 2>&1 | grep -vE '^warning|JAVA_TOOL' || true
perl -e 'alarm 120; exec @ARGV' $JAVA_HOME/bin/java --enable-native-access=ALL-UNNAMED -Djna.library.path=target/aarch64-apple-darwin/release \
  -cp build/jvm/spike.jar:$K/coroutines.jar:$K/jna.jar:$K/kotlinc/lib/kotlin-stdlib.jar HarnessKt
