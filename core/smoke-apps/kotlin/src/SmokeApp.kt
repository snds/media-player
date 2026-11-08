// The Kotlin smoke-test app (CORE-092). It uses the core the way an Android app's code does:
// the Kotlin classes from the AAR (classes.jar), JNA and coroutines at the versions the AAR's
// POM asks for, and the core's native library. On a JVM that library is the host build (the
// AAR's Android .so files cannot load here); scripts/smoke/smoke-android-app.sh wires it up.
// Prints the scenario's lines, one per check.
// Usage: SmokeAppKt [fixtures folder, default scripts/smoke]
fun main(args: Array<String>) {
    runSmokeScenario(args.firstOrNull() ?: "scripts/smoke").forEach { println(it) }
}
