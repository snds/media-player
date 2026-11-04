#!/usr/bin/env bash
# Downloads the Kotlin compiler, JNA and coroutines into build-tools/kotlin. Versions come
# from docs/adr/CORE-005-bindings.md (Kotlin, JNA). These are only used to check the
# generated Kotlin compiles and runs on a JVM.
set -euo pipefail
cd "$(dirname "$0")/.."
K=build-tools/kotlin
mkdir -p "$K"
[[ -x $K/kotlinc/bin/kotlinc ]] || {
  curl -fsSL -o "$K/kotlin.zip" https://github.com/JetBrains/kotlin/releases/download/v2.4.21/kotlin-compiler-2.4.21.zip
  unzip -q "$K/kotlin.zip" -d "$K"
  rm "$K/kotlin.zip"
}
[[ -f $K/jna.jar ]] || curl -fsSL -o "$K/jna.jar" https://repo1.maven.org/maven2/net/java/dev/jna/jna/5.19.1/jna-5.19.1.jar
[[ -f $K/coroutines.jar ]] || curl -fsSL -o "$K/coroutines.jar" https://repo1.maven.org/maven2/org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm/1.10.2/kotlinx-coroutines-core-jvm-1.10.2.jar
