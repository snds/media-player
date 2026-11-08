#!/usr/bin/env bash
# CORE-092. Builds the Kotlin smoke-test app (core/smoke-apps/kotlin) against the Android
# package and runs it on a JVM, the way an app consumes it:
#   - the Kotlin classes come out of the AAR (classes.jar), never from generated sources
#   - JNA and coroutines are the versions the AAR's POM declares (JVM jars from Maven Central)
#   - the native library is the host build that package-android.sh puts next to the AAR
#     (target/android/host); the AAR's Android .so files are checked there, never run here
# Stdout is only the scenario's lines, so CI can compare it with the other bindings.
#
# Needs target/android from scripts/package-android.sh, or the `core-android` CI artifact
# downloaded into target/android; a JDK; and kotlinc in KOTLIN_TOOLS (fetch-kotlin-tools.sh).
set -euo pipefail
cd "$(dirname "$0")/../.."
A=${ANDROID_PACKAGE:-target/android}
AAR=$A/core-release.aar
POM=$A/core-release.pom
for f in "$AAR" "$POM"; do [[ -f $f ]] || { echo "missing $f: run scripts/package-android.sh first" >&2; exit 1; }; done
HOST=$(cd "$A/host" && pwd)
ls "$HOST"/libcore_uniffi.* >/dev/null 2>&1 || { echo "no host library in $A/host" >&2; exit 1; }
K=${KOTLIN_TOOLS:-build-tools/kotlin}
B=target/smoke/android-app
rm -rf "$B"
mkdir -p "$B"

# The POM's dependency versions. JNA is an `aar` there (Android); on a JVM it is the jar.
version() {
  python3 - "$POM" "$1" <<'PY'
import sys, xml.etree.ElementTree as ET
ns = {"m": "http://maven.apache.org/POM/4.0.0"}
for d in ET.parse(sys.argv[1]).getroot().iterfind("m:dependencies/m:dependency", ns):
    if d.findtext("m:artifactId", namespaces=ns) == sys.argv[2]:
        print(d.findtext("m:version", namespaces=ns)); break
else:
    sys.exit(f"{sys.argv[2]} is not in the POM")
PY
}
JNA=$(version jna)
COROUTINES=$(version kotlinx-coroutines-core)
M=$K/maven
mkdir -p "$M"
fetch() { [[ -f $M/$2 ]] || curl -fsSL -o "$M/$2" "https://repo1.maven.org/maven2/$1/$2"; }
fetch "net/java/dev/jna/jna/$JNA" "jna-$JNA.jar"
fetch "org/jetbrains/kotlinx/kotlinx-coroutines-core-jvm/$COROUTINES" "kotlinx-coroutines-core-jvm-$COROUTINES.jar"
echo "POM: jna $JNA, coroutines $COROUTINES" >&2
CP="$B/classes.jar:$M/jna-$JNA.jar:$M/kotlinx-coroutines-core-jvm-$COROUTINES.jar"

unzip -q -o "$AAR" classes.jar -d "$B"
"$K/kotlinc/bin/kotlinc" -nowarn -cp "$CP" smoke-apps/kotlin/src/*.kt -d "$B/app.jar" 2>&1 \
  | { grep -vE '^warning|JAVA_TOOL' || true; } >&2
[[ -f $B/app.jar ]] || { echo "the Kotlin app did not compile" >&2; exit 1; }
java --enable-native-access=ALL-UNNAMED -Djna.library.path="$HOST" -Djna.tmpdir="$B" \
  -cp "$B/app.jar:$CP:$K/kotlinc/lib/kotlin-stdlib.jar" SmokeAppKt scripts/smoke
