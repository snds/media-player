package design.snds.spike

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.lifecycleScope
import coreEvents
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import runChecks
import uniffi.core_spike.Core
import uniffi.core_spike.CoreEvent

private const val TAG = "SPIKE"

/** Measures the longest gap between main-thread ticks while the checks run. */
private class StallMonitor {
    private val handler = Handler(Looper.getMainLooper())
    private val intervalMs = 4L
    private var last = 0L
    @Volatile var worstMs = 0.0
    private val tick = object : Runnable {
        override fun run() {
            val now = SystemClock.elapsedRealtimeNanos()
            worstMs = maxOf(worstMs, (now - last) / 1e6 - intervalMs)
            last = now
            handler.postDelayed(this, intervalMs)
        }
    }
    fun start() { last = SystemClock.elapsedRealtimeNanos(); handler.post(tick) }
    fun stop() = handler.removeCallbacks(tick)
}

class MainActivity : ComponentActivity() {
    private val lines = mutableStateListOf<String>()
    private val ticks = mutableStateOf(0)
    private val summary = mutableStateOf("Running…")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme {
                Surface(Modifier.fillMaxSize()) {
                    Column(Modifier.padding(48.dp)) {
                        Text("UniFFI spike", style = MaterialTheme.typography.titleLarge)
                        Text(summary.value)
                        Text("Live ticks from Rust: ${ticks.value}")
                        LazyColumn {
                            items(lines) { line -> Text(line, Modifier.padding(vertical = 4.dp).focusable()) }
                        }
                    }
                }
            }
        }
        lifecycleScope.launch { run() }
    }

    private suspend fun run() {
        delay(1000) // Skip launch work.
        // Control: same update rate with no Rust, so emulator cost can be told apart.
        val control = StallMonitor()
        control.start()
        repeat(300) { ticks.value += 1; delay(2) }
        control.stop()
        Log.i(TAG, "STALL control, no Rust: worst %.1f ms".format(control.worstMs))
        ticks.value = 0
        delay(500)

        val monitor = StallMonitor()
        monitor.start()
        val core = Core()
        var failed = 0
        var total = 1
        coreEvents(core, 300u, 2uL).collect { if (it is CoreEvent.Progress) ticks.value += 1 }
        val uiOk = ticks.value == 300
        if (!uiOk) failed++
        Log.i(TAG, "CHECK ${if (uiOk) "PASS" else "FAIL"} compose-live-updates: ${ticks.value}/300 state updates")
        val streamStall = monitor.worstMs
        Log.i(TAG, "STALL during stream to Compose: worst %.1f ms".format(streamStall))

        withContext(Dispatchers.Default) {
            runChecks { name, passed, detail ->
                total++
                if (!passed) failed++
                val line = "CHECK ${if (passed) "PASS" else "FAIL"} $name: $detail"
                Log.i(TAG, line)
                runOnUiThread { lines.add("${if (passed) "✅" else "❌"} $name: $detail") }
            }
        }
        monitor.stop()
        Log.i(TAG, "STALL over all checks (run off main): worst %.1f ms".format(monitor.worstMs))
        summary.value = "${total - failed}/$total passed · stall %.1f ms".format(streamStall)
        Log.i(TAG, "SPIKE-DONE failed=$failed total=$total")
    }
}
