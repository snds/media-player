// CORE-002 spike checks: the same set as apple/Harness.swift.
// Shared by the JVM run (Harness.kt) and the Compose app on Android.
import java.util.concurrent.atomic.AtomicInteger
import kotlinx.coroutines.*
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.flow.*
import uniffi.core_spike.*

/** Bridges the Rust callback to a Flow, the shape the plan calls for. */
fun coreEvents(core: Core, count: UInt, intervalMs: ULong): Flow<CoreEvent> = callbackFlow {
    val sub = core.subscribe(count, intervalMs, object : EventListener {
        override fun onEvent(event: CoreEvent) {
            trySend(event)
            if (event is CoreEvent.Done) close()
        }
    })
    awaitClose { sub.cancel() }
}.buffer(Channel.UNLIMITED)

suspend fun runChecks(check: (String, Boolean, String) -> Unit) = coroutineScope {
    val core = Core()

    val item = core.fetchItem("abc")
    check("async-record", item.id == "abc" && item.tags == listOf("hdr10", "atmos") && item.rating == 8.5f && item.durationMs == 7_200_000uL, "${item.title}, ${item.tags.size} tags")

    try { core.fetchItem("missing"); check("error-with-field", false, "no error") }
    catch (e: CoreException.NotFound) { check("error-with-field", e.id == "missing", "NotFound(id=${e.id})") }

    try { core.fetchItem("offline"); check("error-no-field", false, "no error") }
    catch (e: CoreException.Offline) { check("error-no-field", true, "Offline") }

    try { core.fetchItem("server"); check("error-many-fields", false, "no error") }
    catch (e: CoreException.Server) { check("error-many-fields", e.code.toInt() == 503 && e.detail == "busy", "Server(${e.code})") }

    val seqs = mutableListOf<UInt>()
    var sawItem = false
    var sawDone = false
    coreEvents(core, 100u, 1uL).collect { e ->
        when (e) {
            is CoreEvent.Progress -> seqs.add(e.seq)
            is CoreEvent.Item -> sawItem = true
            is CoreEvent.Done -> sawDone = true
            else -> {}
        }
    }
    check("callback-stream", seqs == (0u until 100u).toList() && sawItem && sawDone, "${seqs.size} ordered, item $sawItem, done $sawDone")

    val seen = AtomicInteger()
    val job = launch(Dispatchers.Default) { coreEvents(core, 100_000u, 5uL).collect { seen.incrementAndGet() } }
    delay(100)
    job.cancelAndJoin()
    delay(100)
    val atCancel = seen.get()
    delay(200)
    check("flow-cancel-stops-rust", atCancel in 1 until 100_000 && seen.get() == atCancel, "stopped at $atCancel, still ${seen.get()} later")

    val stream = core.openStream(1000u)
    val pulled = mutableListOf<UInt>()
    while (true) {
        val e = stream.next() ?: break
        if (e is CoreEvent.Progress) pulled.add(e.seq)
    }
    check("pull-stream", pulled == (0u until 1000u).toList(), "${pulled.size} ordered, ended with null")

    // Swift needs a token for this. Does a Kotlin cancel reach Rust on its own?
    val before = core.droppedFutures()
    val slow = launch(Dispatchers.Default) { core.slowCall(600uL) }
    delay(50)
    val t0 = System.nanoTime()
    slow.cancel()
    var after = core.droppedFutures()
    while (after == before && System.nanoTime() - t0 < 2_000_000_000L) { delay(5); after = core.droppedFutures() }
    check("coroutine-cancel-reaches-rust", after == before + 1uL, "future dropped after ${(System.nanoTime() - t0) / 1_000_000} ms")

    try { core.triggerPanic(); check("panic-is-error", false, "no error") }
    catch (e: Exception) { check("panic-is-error", true, "caught: ${e.javaClass.simpleName}") }
    check("alive-after-panic", core.ping(1uL) == 2uL, "core still answers")

    val t1 = System.nanoTime()
    val ok = (0 until 500).map { i -> async(Dispatchers.Default) { core.fetchItem("item-$i").id == "item-$i" } }.awaitAll().count { it }
    check("concurrent-async", ok == 500, "$ok/500 in ${(System.nanoTime() - t1) / 1_000_000} ms")

    val t2 = System.nanoTime()
    var received = 0
    coreEvents(core, 10_000u, 0uL).collect { received++ }
    val elapsed = (System.nanoTime() - t2) / 1e6
    check("stream-throughput", received == 10_002, "$received events in ${elapsed.toInt()} ms, ${(received / elapsed * 1000).toInt()} per s")

    val n = 100_000
    val t3 = System.nanoTime()
    var v = 0uL
    repeat(n) { v = core.ping(v) }
    check("sync-call-cost", v == n.toULong(), "${(System.nanoTime() - t3) / n} ns per call")
}
