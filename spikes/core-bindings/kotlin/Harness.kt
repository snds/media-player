// JVM entry point: tests the generated Kotlin only. Not Android and not Compose.
import kotlin.system.exitProcess
import kotlinx.coroutines.runBlocking

fun main(): Unit = runBlocking {
    var failed = 0
    var total = 0
    runChecks { name, passed, detail ->
        total++
        if (!passed) failed++
        println("CHECK ${if (passed) "PASS" else "FAIL"} $name: $detail")
    }
    println("SPIKE-DONE failed=$failed total=$total")
    exitProcess(if (failed == 0) 0 else 1)
}
