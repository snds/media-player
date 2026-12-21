// CORE-127: the generated adapter interfaces compile, implemented the way an app would, for a
// device that has nothing ("not supported here" is a valid adapter, core/05 section 1). Prints
// nothing, so the smoke lines stay the same in every language.
import uniffi.core_api.*

private val unknown = FactFlag(FactState.UNKNOWN, FactSource.DEFAULT)

class NoPlayerEngine : PlayerEngine {
    override fun capabilities() =
        PlayerEngineCaps("none", listOf(), listOf(), listOf(), listOf(), false, false)
    override fun listen(events: AdapterEvents) {}
    override fun load(request: EngineLoad): UInt = throw AdapterException.Failed("nothing to play with")
    override fun play() {}
    override fun pause() {}
    override fun seek(positionMs: UInt) {}
    override fun selectAudio(track: String) = throw AdapterException.NotSupported()
    override fun selectSubtitle(track: String?) = throw AdapterException.NotSupported()
    override fun setRate(rate: Float) = throw AdapterException.NotSupported()
    override fun stop() {}
}

class NoDisplayCaps : DisplayCaps {
    override fun capabilities() = DisplayCapsReport(DisplayControl.NO_CONTROL, listOf(), unknown, null)
    override fun listen(events: AdapterEvents) {}
    override fun request(request: DisplayRequest): UInt = throw AdapterException.NotSupported()
    override fun restore() {}
}

class NoAudioOutputCaps : AudioOutputCaps {
    override fun capabilities() = AudioOutputReport(
        AudioControl.NO_CONTROL, "speaker", listOf(),
        FactCount(2u, FactState.UNKNOWN, FactSource.DEFAULT), unknown, unknown,
    )
    override fun listen(events: AdapterEvents) {}
    override fun prepare(request: AudioRequest): UInt = throw AdapterException.NotSupported()
}

class NoMediaSession : MediaSession {
    override fun capabilities() = MediaSessionCaps(false, listOf())
    override fun listen(events: AdapterEvents) {}
    override fun publish(now: NowPlaying) = throw AdapterException.NotSupported()
    override fun clear() {}
}

class NoFileStore : FileStore {
    override fun capabilities() = FileStoreCaps(
        StoreLocation(null, Durability.PURGEABLE), StoreLocation(null, Durability.TEMPORARY), null, 500u,
    )
    override fun listen(events: AdapterEvents) {}
    override fun freeMib(): UInt = 0u
}

class NoNetworkAccess : NetworkAccess {
    override fun capabilities() = NetworkCaps(false, false, false, false, false, listOf())
    override fun listen(events: AdapterEvents) {}
    override fun localNetworkStatus() = LocalNetworkStatus.NOT_NEEDED
    override fun requestLocalNetwork(): UInt = throw AdapterException.NotSupported()
    override fun reachability() = NetState(NetKind.OTHER, false, false)
}

class NoBackgroundWork : BackgroundWork {
    override fun capabilities() = BackgroundCaps(listOf(), false)
    override fun listen(events: AdapterEvents) {}
    override fun schedule(task: BgTask): UInt = throw AdapterException.NotSupported()
    override fun cancel(work: UInt) {}
}

class NoLauncherIntegration : LauncherIntegration {
    override fun capabilities() = LauncherCaps(listOf(), false)
    override fun listen(events: AdapterEvents) {}
    override fun publish(feed: BrowseFeed) = throw AdapterException.NotSupported()
}

class NoInputModel : InputModel {
    override fun capabilities() =
        InputCaps(unknown, unknown, unknown, unknown, unknown, unknown, unknown, unknown, unknown, unknown, unknown)
    override fun keyMap() = listOf<KeyBinding>()
    override fun textEntryRoutes() = listOf(TextEntryRoute.ON_SCREEN_KEYBOARD)
}

class NoA11yBridge : A11yBridge {
    override fun capabilities() = A11yCaps(false, false)
    override fun listen(events: AdapterEvents) {}
    override fun settings(): A11ySettings = throw AdapterException.NotSupported()
    override fun announce(text: String, politeness: Politeness) = throw AdapterException.NotSupported()
}

class NoNotifications : Notifications {
    override fun capabilities() = NotificationCaps(false, PushChannel.NO_PUSH)
    override fun notify(notification: LocalNotification) = throw AdapterException.NotSupported()
    override fun cancel(id: String) = throw AdapterException.NotSupported()
}

class NoCastHandoff : CastHandoff {
    override fun capabilities() = CastCaps(false, false, listOf())
    override fun listen(events: AdapterEvents) {}
    override fun targets(): List<CastTarget> = throw AdapterException.NotSupported()
    override fun send(sessionId: String, targetId: String): UInt = throw AdapterException.NotSupported()
}

class NoEntitlements : Entitlements {
    override fun capabilities() = EntitlementCaps(false)
    override fun current(): Entitlement = Entitlement.Free
}

class LocalTelemetrySink : TelemetrySink {
    override fun capabilities() = TelemetryCaps(TelemetryDestination.LOCAL_RING)
    override fun emit(eventJson: String) {}
}

class NoLifecycle : Lifecycle {
    override fun capabilities() = LifecycleCaps(false, false, false)
    // `Started` comes after `listen` returns, never from inside it.
    override fun listen(events: AdapterEvents) {
        Thread { events.onEvent(AdapterEvent.Lifecycle(LifecycleEvent.Started(true, null))) }.start()
    }
}
