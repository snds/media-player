package design.snds.spike.iroh

import android.app.Activity
import android.os.Bundle
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import uniffi.remote_iroh.runClient
import java.io.File

/** SRV-008 hello-world: reads a ticket and options from the app's files folder, runs one client session. */
class MainActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val ticket = File(getExternalFilesDir(null), "ticket.json").readText().trim()
        val opts = intent.getStringExtra("opts") ?: "{}"
        val out = File(getExternalFilesDir(null), "report.json")
        CoroutineScope(Dispatchers.IO).launch {
            val line = try { runClient(ticket, opts) } catch (e: Exception) { "{\"failed\":\"${e.message}\"}" }
            out.writeText(line)
            line.chunked(3000).forEach { Log.i("SPIKE", it) }
            Log.i("SPIKE", "HELLO-DONE")
        }
    }
}
