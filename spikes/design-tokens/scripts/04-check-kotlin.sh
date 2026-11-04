#!/bin/zsh
# Compile the generated Kotlin against real Compose classes from the Gradle cache, then run it on the JVM.
cd "$(dirname "$0")/.."
T=../core-bindings/build/tools
export JAVA_HOME=$PWD/$T/jdk21/Contents/Home PATH=$PWD/$T/jdk21/Contents/Home/bin:$PATH
C=$HOME/.gradle/caches/modules-2/files-2.1
mkdir -p build/kotlin/libs
cp=""
for art in androidx.compose.ui/ui-graphics-android androidx.compose.ui/ui-unit-android androidx.compose.animation/animation-core-android androidx.compose.runtime/runtime-android androidx.compose.ui/ui-geometry-android androidx.compose.ui/ui-util-android androidx.annotation/annotation-jvm androidx.collection/collection-jvm; do
  f=$(find $C/$art -name "*.aar" -o -name "*.jar" | grep -v sources | sort | tail -1)
  [ -z "$f" ] && { echo "missing $art"; continue; }
  n=${art##*/}
  if [[ $f == *.aar ]]; then unzip -qo "$f" classes.jar -d build/kotlin/libs/$n; cp="$cp:build/kotlin/libs/$n/classes.jar"; else cp="$cp:$f"; fi
  echo "using $n $(basename $(dirname $(dirname $f)))"
done
K=$PWD/$T/kotlin/kotlinc/bin/kotlinc
cat > build/kotlin/Main.kt <<'S'
import ds.tokens.*
import androidx.compose.ui.graphics.toArgb
fun main() { for (f in DSForm.values()) for (t in DSTheme.values()) for (m in DSMotion.values()) {
  if (!isAllowed(t, f)) continue
  val d = dsTokens(f, t, m)
  println("$f|$t|$m surface=${"%08x".format(d.colorSurfaceRaised.toArgb())} scrim=${"%08x".format(d.colorScrim.toArgb())} ring=${d.focusRingWidth.value} scale=${d.focusScale} rail=${d.motionRailDistance.value} enter=${d.motionFocusEnter.durationMillis} gap=${d.posterCardGap.value}")
}}
S
$K -nowarn -jvm-target 17 -classpath "${cp#:}" build/generated/DSTokens.kt build/kotlin/Main.kt -d build/kotlin/out 2>&1 | grep -v "^warning" | head -20
ls build/kotlin/out/ds/tokens | wc -l
RT=$(dirname $K)/../lib/kotlin-stdlib.jar
java -cp "build/kotlin/out:$RT:${cp#:}" MainKt > build/kotlin/dump.txt 2> build/kotlin/run.err; echo "run exit $?"; wc -l build/kotlin/dump.txt; head -3 build/kotlin/dump.txt; head -5 build/kotlin/run.err
