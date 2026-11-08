// The shared smoke scenario (CORE-092), the same checks as the Swift app's Scenario.swift and
// smoke.ts. Returns one line per check; every binding must return the same lines. The smoke
// scripts compile this file too, next to the generated Kotlin.
import kotlinx.coroutines.runBlocking
import uniffi.core_api.*
import uniffi.core_uniffi.*

class Counter : ChangeListener {
    var count = 0
    override fun onChange(changes: List<ScreenChange>) { count += changes.size }
}

fun play(core: CoreHandle): String {
    val v = core.snapshot(ScreenId.PlayState("film")) as ViewState.PlayState
    return "position=${v.positionSecs} watched=${v.watched} continueWatching=${v.inContinueWatching}"
}

/** Runs every check. [fixtures] is the folder holding the JSON inputs (core/scripts/smoke). */
fun runSmokeScenario(fixtures: String): List<String> = runBlocking {
    val out = mutableListOf<String>()
    fun println(line: String) { out.add(line) }
    val core = CoreHandle.start(CoreConfig("smoke", "p", "0", "smoke"))
    val counter = Counter()
    core.subscribe(counter)
    println("abi=${core.abiVersion()}")
    core.dispatch(Action.ReportProgress("film", 3000u))
    println("progress ${play(core)}")
    core.dispatch(Action.ReportProgress("film", 1200u))
    println("rewind ${play(core)}")
    core.dispatch(Action.MarkUnwatched("film"))
    println("unwatched ${play(core)}")
    println("changes=${counter.count}")
    val s = core.snapshot(ScreenId.SyncStatus) as ViewState.SyncStatus
    println("queued=${s.queuedEvents} nearlyFull=${s.queueNearlyFull}")
    val ok = core.call(DirectCall.ValidateServerAddress("media.local:8096")) as DirectReply.ServerAddress
    println("address host=${ok.host} port=${ok.port}")
    try {
        core.call(DirectCall.ValidateServerAddress("nope"))
    } catch (e: CoreException.Failed) {
        val fix = e.fix.toString().replaceFirstChar { it.lowercase() }.let { f ->
            f.split("_").mapIndexed { i, p -> if (i == 0) p.lowercase() else p.lowercase().replaceFirstChar { c -> c.uppercase() } }.joinToString("")
        }
        val code = e.code.toString().split("_").mapIndexed { i, p -> if (i == 0) p.lowercase() else p.lowercase().replaceFirstChar { c -> c.uppercase() } }.joinToString("")
        println("error code=$code fix=$fix")
    }
    val entry = (core.call(DirectCall.DescribeError("AUTH.TOKEN_REVOKED")) as DirectReply.ErrorEntry).entry
    val entryFix = entry.fix.toString().split("_").mapIndexed { i, p -> if (i == 0) p.lowercase() else p.lowercase().replaceFirstChar { c -> c.uppercase() } }.joinToString("")
    println("catalogue id=${entry.id} severity=${entry.severity.toString().lowercase()} fix=$entryFix adminOnly=${entry.adminOnly} fromServer=${entry.fromServer}")
    val requestJson = java.io.File(fixtures, "plan-request.json").readText()
    val p = (core.call(DirectCall.PlanPlayback(requestJson)) as DirectReply.PlaybackPlan).plan
    val status = p.status.toString().lowercase()
    println("plan status=$status delivery=${p.delivery} video=${p.video} step=${p.ladderStep} first=${p.reasons[0].code} alternatives=${p.alternatives.size}")
    val subsJson = java.io.File(fixtures, "plan-subtitle-error.json").readText()
    val subs = (core.call(DirectCall.PlanPlayback(subsJson)) as DirectReply.PlaybackPlan).plan
    val e = subs.subtitleError!!
    val flagged = subs.reasons.first { it.code == "SUBS.NOT_SHOWN" }.subtitleError
    println("subtitle error status=${subs.status.toString().lowercase()} subtitles=${subs.subtitles} track=${e.track} why=${e.why} steps=${e.nextSteps.size} flagged=$flagged")
    val off = e.nextSteps.filterIsInstance<SubtitleNextStepView.TurnSubtitlesOff>().first()
    val offJson = subsJson.substringBefore("\"choice\":") + "\"choice\":" + off.choiceJson + "}"
    val offPlan = (core.call(DirectCall.PlanPlayback(offJson)) as DirectReply.PlaybackPlan).plan
    println("subtitles off status=${offPlan.status.toString().lowercase()} subtitles=${offPlan.subtitles} video=${offPlan.video} audio=${offPlan.audio} error=${offPlan.subtitleError != null}")
    val settingsJson = java.io.File(fixtures, "subtitle-settings.json").readText()
    val services = (core.call(DirectCall.ReadSubtitleSettings(settingsJson)) as DirectReply.SubtitleSettings).settings.services
    println("settings services=${services.size} first=${services[0].id} audio=${services[0].canSendAudio} second=${services[1].id} audio=${services[1].canSendAudio}")
    core.dispatch(Action.Player("clip", 0u, PlayerEvent.STARTED))
    core.dispatch(Action.Player("clip", 40u, PlayerEvent.PAUSED))
    core.dispatch(Action.Player("clip", 40u, PlayerEvent.STOPPED))
    val clip = core.snapshot(ScreenId.PlayState("clip")) as ViewState.PlayState
    val logs = core.logsJsonLines()
    val lines = logs.split("\n").filter { it.isNotEmpty() }
    val playback = lines.count { it.contains("\"target\":\"playback\"") }
    println("session position=${clip.positionSecs} log lines=${lines.size} playback=$playback")
    core.restoreLogs(logs)
    println("restored lines=${core.logsJsonLines().split("\n").filter { it.isNotEmpty() }.size}")
    out
}
