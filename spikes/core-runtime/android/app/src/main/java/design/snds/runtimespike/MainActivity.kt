// One Compose for TV home screen, drawn only from the core's view-state.
package design.snds.runtimespike

import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.lifecycleScope
import androidx.tv.material3.Card
import androidx.tv.material3.MaterialTheme
import androidx.tv.material3.Surface
import androidx.tv.material3.Text
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import uniffi.core_runtime.*

private const val TAG = "SPIKE"
private fun log(s: String) { Log.i(TAG, s) }
private fun ms(ns: Long) = ns / 1e6
private val redraws = java.util.concurrent.atomic.AtomicInteger()

/** Longest gap between 4 ms main-thread ticks, same method as CORE-002. */
private class StallMonitor {
    private val handler = Handler(Looper.getMainLooper())
    private var last = 0L
    private val gaps = ArrayList<Double>()
    private val tick = object : Runnable {
        override fun run() {
            val now = SystemClock.elapsedRealtimeNanos()
            gaps.add(ms(now - last) - 4)
            last = now
            handler.postDelayed(this, 4)
        }
    }
    fun start() { last = SystemClock.elapsedRealtimeNanos(); handler.post(tick) }
    fun stop(): String {
        handler.removeCallbacks(tick)
        val s = gaps.sorted()
        if (s.isEmpty()) return "no samples"
        val p99 = s[((s.size - 1) * 0.99).toInt()]
        return "worst %.1f ms, p99 %.1f ms, over-16ms %d of %d ticks".format(s.last(), p99, s.count { it > 16 }, s.size)
    }
}

private fun LoadStatus.short() = when (this) {
    is LoadStatus.Idle -> "Idle"
    is LoadStatus.Loading -> "Loading"
    is LoadStatus.Fresh -> "Fresh"
    is LoadStatus.Failed -> "Failed"
}

class MainActivity : ComponentActivity() {
    private val empty = HomeSnapshot(0u, HomeState(LoadStatus.Idle, null, emptyList(), null))
    private val flow = MutableStateFlow(empty)
    private val snap = mutableStateOf(empty)
    private val footer = mutableStateOf("starting")
    private lateinit var core: Core
    private lateinit var server: String
    private val main = Handler(Looper.getMainLooper())
    private var events = 0
    private var failed = 0
    private var total = 0

    private fun show(s: HomeSnapshot) { flow.value = s; snap.value = s }

    private fun changed() {
        events++
        val s = core.snapshot()
        if (s.version > flow.value.version) show(s)
        val b = s.state.banner
        if (b != null) log("BANNER $b")
    }

    private suspend fun until(pred: (HomeSnapshot) -> Boolean) { flow.first(pred) }

    private fun check(ok: Boolean, name: String, detail: String = "") {
        total++; if (!ok) failed++
        log("CHECK ${if (ok) "PASS" else "FAIL"} $name $detail")
    }

    private fun render(phase: String) {
        val st = flow.value.state
        log("RENDER $phase status=${st.status.short()} profile=${st.profile?.name ?: "-"} banner=${st.banner ?: "-"}")
        for (r in st.rails) {
            log("RENDER $phase rail=${r.id}|${r.title}|${r.items.size}")
            for (c in r.items) {
                val p = c.progress?.let { "${it.percent}:${it.label}" } ?: "-"
                log("RENDER $phase card=${c.itemId}|${c.title}|${c.subtitle ?: "-"}|${c.artColor}|$p|${c.badges.joinToString(",")}|${c.primaryLabel}|${c.context.size}|${c.a11y}")
            }
        }
        log("DIGEST $phase ${core.snapshotDigest()}")
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        server = intent.getStringExtra("server") ?: "http://10.0.2.2:8810"
        core = Core(CoreConfig(server, "small"))
        core.subscribe(object : ChangeListener {
            override fun onChanged(screen: ScreenId, version: ULong) { main.post { changed() } }
        })
        setContent { HomeScreen(snap.value, footer.value) { core.dispatch(it) } }
        lifecycleScope.launch { run() }
    }

    private suspend fun run() {
        delay(1000) // Skip launch work.
        val t0 = SystemClock.elapsedRealtimeNanos()
        core.dispatch(Action.Start)
        until { it.state.status is LoadStatus.Fresh || it.state.status is LoadStatus.Failed }
        if (flow.value.state.status !is LoadStatus.Fresh) {
            log("CHECK FAIL load-fresh is the fake server running at $server?")
            log("SPIKE-DONE failed=1 total=1")
            return
        }
        log("LOAD dispatch(Start) to Fresh on main: %.1f ms".format(ms(SystemClock.elapsedRealtimeNanos() - t0)))
        check(flow.value.state.rails.map { it.items.size } == listOf(3, 4), "load-fresh", "rails ${flow.value.state.rails.map { it.items.size }}")
        render("A")
        val digestA = core.snapshotDigest()
        val snapA = flow.value

        val dune = flow.value.state.rails[0].items[0]
        var v = flow.value.version
        core.dispatch(dune.context[0])
        until { it.version >= v + 1u }
        check(flow.value.state.rails[0].items.size == 2, "remove-optimistic")
        render("B")
        val digestB = core.snapshotDigest()
        val snapB = flow.value

        v = flow.value.version
        core.dispatch(Action.Refresh)
        until { it.version >= v + 2u && it.state.status is LoadStatus.Fresh }
        render("C")
        check(core.snapshotDigest() == digestA && digestA != digestB, "refresh-restores-a")

        v = flow.value.version
        core.dispatch(flow.value.state.rails[1].items[0].primary)
        until { it.version >= v + 1u }
        check(flow.value.state.banner == "Opening Blade Runner 2049", "open-details", flow.value.state.banner ?: "nil")
        render("D")
        v = flow.value.version
        core.dispatch(Action.Refresh)
        until { it.version >= v + 2u && it.state.status is LoadStatus.Fresh }

        val pong = runCatching { core.pingServer() }.getOrNull()
        check(pong == "pong", "async-call", pong ?: "nil")
        val dead = Core(CoreConfig("http://10.0.2.2:8819", "small"))
        val mapped = try { dead.pingServer(); false } catch (e: CoreException.Unreachable) { true }
        check(mapped, "async-error-mapped")
        dead.dispatch(Action.Start)
        var deadStatus = dead.snapshot().state.status
        repeat(500) {
            if (deadStatus !is LoadStatus.Failed) { delay(10); deadStatus = dead.snapshot().state.status }
        }
        check(deadStatus is LoadStatus.Failed, "server-down-is-view-state", deadStatus.short())

        val before = events
        val cycles = 100
        val frameMs = 16L // One update per frame, so Compose really redraws each one.
        for (round in 1..2) {
            val mon = StallMonitor()
            val r0 = redraws.get()
            mon.start()
            val t1 = SystemClock.elapsedRealtimeNanos()
            repeat(cycles) {
                v = flow.value.version
                core.dispatch(dune.context[0])
                until { it.version >= v + 1u }
                delay(frameMs)
                core.dispatch(Action.Refresh)
                until { it.version >= v + 3u && it.state.status is LoadStatus.Fresh }
                delay(frameMs)
            }
            val perCycle = ms(SystemClock.elapsedRealtimeNanos() - t1) / cycles
            log("STALL rust round $round: ${mon.stop()}; ${"%.1f".format(perCycle)} ms per cycle, ${redraws.get() - r0} redraws")

            val loading = HomeSnapshot(0u, HomeState(LoadStatus.Loading, snapB.state.profile, snapB.state.rails, null))
            val ctl = StallMonitor()
            val r2 = redraws.get()
            ctl.start()
            repeat(cycles) {
                for (s in listOf(snapB, loading, snapA)) {
                    snap.value = s
                    delay(frameMs)
                }
            }
            log("STALL control round $round (same redraws, no Rust): ${ctl.stop()}; ${redraws.get() - r2} redraws")
            show(core.snapshot())
        }
        check(events - before >= cycles * 3, "callback-stream", "${events - before} events in the rust rounds")

        val big = Core(CoreConfig(server, "big"))
        big.dispatch(Action.Start)
        while (big.snapshot().state.status !is LoadStatus.Fresh) delay(5)
        for ((name, c) in listOf("small" to core, "big" to big)) {
            val times = ArrayList<Double>()
            repeat(500) {
                val t = SystemClock.elapsedRealtimeNanos()
                c.snapshot()
                times.add(ms(SystemClock.elapsedRealtimeNanos() - t))
            }
            times.sort()
            val cards = c.snapshot().state.rails.sumOf { it.items.size }
            log("SNAPSHOT $name $cards cards, json ${c.snapshotJson().toByteArray().size} bytes: mean %.3f ms, p99 %.3f ms, worst %.3f ms".format(times.average(), times[494], times[499]))
        }

        render("Z")
        footer.value = "view-state digest ${core.snapshotDigest()} · Compose for TV"
        log("SPIKE-DONE failed=$failed total=$total")
    }
}

private fun parseColor(hex: String) = Color(0xFF000000 or hex.drop(1).toLong(16))

@Composable
private fun CardTile(card: CardModel, focus: FocusRequester?, onClick: () -> Unit) {
    val base = Modifier.width(196.dp).height(110.dp)
    val mod = (if (focus != null) base.focusRequester(focus) else base)
        .onFocusChanged { if (it.isFocused) log("FOCUS ${card.itemId}") }
        .semantics { contentDescription = card.a11y }
    Column {
        Card(onClick = onClick, modifier = mod) {
            Box(Modifier.fillMaxSize().background(parseColor(card.artColor)).padding(8.dp), contentAlignment = Alignment.BottomStart) {
                Column {
                    Text(card.badges.joinToString(" · "), color = Color.White.copy(alpha = 0.85f), fontSize = 10.sp)
                    Text(card.title, color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
                }
            }
        }
        Spacer(Modifier.height(4.dp))
        val p = card.progress
        if (p != null) {
            Box(Modifier.width(196.dp).height(3.dp).background(Color.LightGray, RoundedCornerShape(2.dp))) {
                Box(Modifier.fillMaxHeight().fillMaxWidth(p.percent.toFloat() / 100f).background(Color(0xFF2962FF)))
            }
            Text("${p.label} · ${card.primaryLabel}", fontSize = 11.sp)
        } else {
            Text("${card.subtitle ?: ""} · ${card.primaryLabel}", fontSize = 11.sp)
        }
    }
}

@Composable
private fun HomeScreen(snap: HomeSnapshot, footer: String, dispatch: (Action) -> Unit) {
    val first = remember { FocusRequester() }
    val ready = snap.state.rails.isNotEmpty()
    SideEffect { redraws.incrementAndGet() }
    MaterialTheme {
        Surface(Modifier.fillMaxSize()) {
            LazyColumn(Modifier.padding(horizontal = 48.dp, vertical = 27.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
                item {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text("Home", fontSize = 28.sp, fontWeight = FontWeight.Bold)
                        Spacer(Modifier.weight(1f))
                        Text(snap.state.profile?.name ?: "", fontSize = 16.sp)
                    }
                }
                snap.state.banner?.let { b -> item { Text(b, color = Color(0xFFFFA726), fontSize = 16.sp) } }
                (snap.state.status as? LoadStatus.Failed)?.let { f -> item { Text(f.text) } }
                items(snap.state.rails, key = { it.id }) { rail ->
                    Column {
                        Text(rail.title, fontSize = 18.sp, fontWeight = FontWeight.Bold)
                        Spacer(Modifier.height(8.dp))
                        LazyRow(horizontalArrangement = Arrangement.spacedBy(16.dp), contentPadding = PaddingValues(vertical = 6.dp)) {
                            items(rail.items, key = { it.itemId }) { card ->
                                val isFirst = rail === snap.state.rails[0] && card === rail.items[0]
                                CardTile(card, if (isFirst) first else null) { dispatch(card.primary) }
                            }
                        }
                    }
                }
                item { Text(footer, fontSize = 11.sp, color = Color.Gray) }
            }
        }
    }
    LaunchedEffect(ready) { if (ready) runCatching { first.requestFocus() } }
}
