#!/usr/bin/env bash
# Compiles the generated Kotlin with the Kotlin smoke app's sources (core/smoke-apps/kotlin)
# and runs the shared scenario on the JVM. Run generate-bindings.sh first. Expects kotlinc,
# JNA and coroutines in KOTLIN_TOOLS (see fetch step in core.yml).
set -euo pipefail
cd "$(dirname "$0")/../.."
K=${KOTLIN_TOOLS:-build-tools/kotlin}
B=target/smoke/kotlin; rm -rf "$B"; mkdir -p "$B"
"$K/kotlinc/bin/kotlinc" -nowarn -cp "$K/coroutines.jar:$K/jna.jar" \
  generated/kotlin/uniffi/core_api/core_api.kt generated/kotlin/uniffi/core_uniffi/core_uniffi.kt smoke-apps/kotlin/src/*.kt -d "$B/smoke.jar" 2>&1 | grep -vE '^warning|JAVA_TOOL' || true
java --enable-native-access=ALL-UNNAMED -Djna.library.path=target/debug -Djna.tmpdir="$B" \
  -cp "$B/smoke.jar:$K/coroutines.jar:$K/jna.jar:$K/kotlinc/lib/kotlin-stdlib.jar" SmokeAppKt scripts/smoke
