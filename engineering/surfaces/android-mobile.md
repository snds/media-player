# Surface plan: Android mobile (phones, tablets, foldables, ChromeOS)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `android-mobile` · Tier 1 (phones, tablets, foldables) · ChromeOS Tier 2 · Meta Quest 2D panel Tier 3 · Owner: Android team · Backlog prefix `AND`._
_Reads with: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md), [android-tv.md](android-tv.md) (shared engines and modules), [plans/06-android.md](../../plans/06-android.md), [research/surfaces/google-amazon.md §1, §2, §9, §10](../../research/surfaces/google-amazon.md), [research/surfaces/context-of-use.md §1.2–1.3](../../research/surfaces/context-of-use.md), [experience/](../../experience/) (02 surface variances, 03 journeys by surface)._

## 1. Intent

**Same promise as the iPhone app ([ios.md](ios.md)), on Android's terms.**
The phone is personal, interrupted and often offline. It is the TV's remote and keyboard, the travel screen and the music player.
The tablet and foldable adapt by window size, not device type, and a child-locked tablet behaves like the TV.
ChromeOS is "a phone app with a big screen and a keyboard".
Content model, words and player features match the TV; input, density and timing change on purpose ([context-of-use.md §4.3](../../research/surfaces/context-of-use.md)).
The Jellyfin and Emby phone apps are WebViews with scroll jank and no offline browsing; ours is fully native with offline browsing from the core database (plans/06 §4).

**Who uses it.** Everyone; especially P6 Mobile Commuter, P4 Music Collector, P2 Family Admin (remote, approvals), children on tablets.

**Tier 1.** Phone/tablet beta in Phase 3, 1.0 in Phase 5. ChromeOS is Tier 2 (same APK, documented deviations). Meta Quest is Tier 3 (note in §8).

## 2. Targets

| Item | Decision | Source |
|---|---|---|
| Current OS | Android 17 (API 37) stable since 16 Jun 2026; QPR1 Sep 2026. Largest shares (Dec 2025 data): Android 15, 14, 13, 11 (newer data: verify in Android Studio) | [google-amazon.md §1.1](../../research/surfaces/google-amazon.md) |
| `minSdk` | **API 28** (keep). Reaches about 95% of active devices. | same |
| `targetSdk` | **API 36** now (required for new apps and updates since 31 Aug 2026); **API 37 by Aug 2027** | [google-amazon.md §1.7](../../research/surfaces/google-amazon.md) |
| ABIs | `arm64-v8a`, `armeabi-v7a` (shared with TV), `x86_64` (ChromeOS, emulators); 16 KB aligned (Play rule for native code at target 35+; exact phone date: verify) | [google-amazon.md §1.2](../../research/surfaces/google-amazon.md) |
| Hardware tiers | Low: 4 GB RAM, older MediaTek/Unisoc, often no AV1 or 10-bit HEVC in hardware. Mid: Pixel 7a-class (HEVC Main10, AV1 on Tensor). High: Snapdragon 8-class and Tensor flagships (HDR10+, often DV on Samsung/OnePlus/Xiaomi screens). | [google-amazon.md §1.1](../../research/surfaces/google-amazon.md) |
| ChromeOS | Android apps run in ARCVM; many Chromebooks x86_64, newer ones arm64. Aluminium OS (Android-based PC OS) reaches trusted testers end 2026, broad release around 2028; ChromeOS supported to at least 2034. | [google-amazon.md §2.1](../../research/surfaces/google-amazon.md) |

**Lab devices:** Pixel 7a (reference phone), a Samsung Galaxy S flagship (HDR10+, DV-capable screen, verify), a 4 GB budget phone (low phone), a Galaxy Tab, a foldable (book-style), a Chromebook (x86_64) and an arm64 Chromebook, an Android Auto head unit (see [car-audio.md](car-audio.md)), optionally one Fire HD 10.

## 3. Store & distribution

- **Google Play**, same organisation account as TV (`AND-006`). An organisation account avoids the **12 testers × 14 days closed-testing rule** for new personal accounts ([google-amazon.md §1.7](../../research/surfaces/google-amazon.md)).
- **Tracks:** internal (100 testers, minutes), closed for the Phase 3 beta, open beta before 1.0 (`AND-118`). Pre-launch reports on Google's device lab.
- **Policy items:** Data Safety form (`AND-121`); foreground-service type declarations (`AND-122`); **account deletion**: Play requires in-app and web deletion for apps that *create* accounts. Accounts live on the user's server, so we likely need a clear statement plus a link to server-side deletion (verify with Play policy) (`AND-145`). Reviewer "App access" credentials → demo server (`SRV-236`).
- **Developer verification** (sideloading and other stores): from 30 Sep 2026 on certified devices in Brazil, Indonesia, Singapore and Thailand; **global in 2027**. Enforcement covers phones and tablets. The registered signing key is tied to the package name, and losing it means the package cannot be registered. Users can still install unregistered apps via ADB or an "advanced flow" (Developer Options, authentication, restart, 24-hour wait) ([google-amazon.md §1.7](../../research/surfaces/google-amazon.md)). **The `libre` build (F-Droid or our repo, `AND-011`, `AND-124`) must be registered**, with its own key held in the hardware-backed secret store (`AND-012`, `AND-141`).
- **Payments:** none while free. US external links and alternative billing are allowed; developers in those programmes report sales and pay fees from 1 Oct 2026; the Epic settlement is in limbo (verify) ([google-amazon.md §10](../../research/surfaces/google-amazon.md)). `AND-013` stays deferred.
- **Amazon:** Fire tablets run the phone app's `amazon` variant from the Amazon Appstore (§8).

## 4. Tech stack & how the core links

- Kotlin + Jetpack Compose (Material 3 adaptive), Media3 + libmpv, same `core-bridge`, `data`, `feature-*` view models and `playback-*` modules as TV; `ui-mobile` screens; `app-mobile` module (plans/06 §6.1).
- Rust core `.so` per ABI via `cargo-ndk` and UniFFI; callbacks as `Flow` (`AND-016`, `AND-017`). Same app core as every surface.
- On mobile the core database is **durable** (app-specific storage) and is the offline store of record for downloads and queued events; the core's download manager decides what and at which quality, Kotlin executes (`CORE-071`–`CORE-075`, `AND-082`).
- Flavours: `standard` (Play Services: Cast sender) and `libre` (no Play Services). `amazon` for Fire tablets.
- No WebView-based UI, no OTA code push for the player (Streamyfin/Expo anti-pattern, [android-jellyfin-clients.md lesson 12](../../research/teardown/decompile/android-jellyfin-clients.md)).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Kotlin [`CoreAdapters.kt`](../../core/bindings/adapters/kotlin/CoreAdapters.kt), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | Android mobile implementation |
|---|---|
| `PlayerEngine` | Same `Media3Engine` / `MpvEngine` as TV, chosen per file by the core. Offline packages play through either engine (`AND-086`). |
| `DisplayCaps` | `Display.getMode().getSupportedHdrTypes()` (API 34+, `getHdrCapabilities()` below), panel refresh rates, window size class; re-read on configuration change, fold/unfold and external display. No mode switching on phones. |
| `AudioOutputCaps` | `AudioManager` device list (speaker, wired, Bluetooth codec, USB), channel count, spatial audio (`Spatializer`); passthrough treated as N/A on phones. |
| `MediaSession` | Media3 `MediaSessionService`: media notification, lock screen, Bluetooth buttons, Android Auto, Wear OS media controls (`AND-090`, `AND-093`). |
| `SecureStore` | Android Keystore-backed encrypted storage (`AND-018`). |
| `FileStore` | App-specific internal storage for DB and packages; optional SD card (`AND-088`); cache dir for images. No "all files access" unless local-file mode is approved by Play. |
| `NetworkAccess` | At target API 37, **`ACCESS_LOCAL_NETWORK`** becomes a runtime permission covering TCP, UDP, mDNS, SSDP and `.local` names in every library, including OkHttp, Cronet and our Rust sockets. **`NsdManager` picker (`FLAG_SHOW_PICKER`) first**; ask for the permission only for automatic discovery or a typed LAN address; plain-words explanation; recovery screen on denial (`AND-134`, shared with TV). WebView traffic inherits the app's permission. Apps below 37 keep the implicit grant for now ([google-amazon.md §1.6](../../research/surfaces/google-amazon.md)). Cast discovery via the Output Switcher needs no local-network permission ([google-amazon.md §4.6](../../research/surfaces/google-amazon.md)). |
| `BackgroundWork` | WorkManager first, with a `dataSync` foreground service and notification for active downloads; resumable range requests; survives reboot (`AND-082`). Android 14+ limits `dataSync` run time (verify current cap). Evaluate **user-initiated data transfer jobs** (Android 14 `JobInfo.setUserInitiated`) for "download this season" (verify fit, `AND-144`). `mediaPlayback` foreground service for music. |
| `LauncherIntegration` | App Links for invites, pairing and items (`AND-101`); Glance widget (`AND-105`); app shortcuts (Continue Watching); no Engage on phones in v1 (Engage targets TV continue-watching here). |
| `InputModel` | Touch and gestures; predictive back; keyboard, mouse and trackpad on tablets, foldables and ChromeOS with shortcuts matching desktop (`AND-109`, `AND-129`); stylus as pointer; game controllers. Rotation never restarts playback. |
| `A11yBridge` | TalkBack, font scale to 200% (nonlinear since Android 14), Remove animations → reduced-motion tokens, high-contrast text, `CaptioningManager`, Switch Access (`AND-106`–`AND-110`). |
| `Notifications` | Local notifications for downloads; remote push only through the optional cloud relay, opt-in (FCM in `standard`; `libre` push route: assumption, decide in `CLD`). |
| `CastHandoff` | `standard`: Google Cast sender (Cast SDK) to our Web Receiver or Cast Connect TV app ([cast-receiver.md](cast-receiver.md), `AND-096`). Both flavours: our hand-off and phone-as-remote via server session commands (`AND-098`, `AND-099`). |
| `Entitlements` | None in v1; Play Billing / Amazon IAP abstraction later (`AND-013`). |
| `TelemetrySink` | Off by default; opt-in crash reports to a self-hostable endpoint (`AND-126`); diagnostics bundle with capability dump, shareable via the share sheet (`AND-073`). |
| `Lifecycle` | Save progress on pause, background, call and audio-focus loss (`AND-071`); auto-PiP on Home gesture (`setAutoEnterEnabled`, phones only); `onTrimMemory` drops caches; process death restores the player position from the core. |

## 6. Playback specifics

- **Media3 1.10** (DV profile 10, VVC extraction, IAMF binaural) ([google-amazon.md §1.3](../../research/surfaces/google-amazon.md)).
- **Codecs:** H.264 everywhere; HEVC Main10 on most phones since about 2017; AV1 hardware on newer flagships, dav1d otherwise (the core asks the server for HEVC when AV1 would need software decode at high resolution on a low phone); VP9 widely.
- **HDR:** HDR10/HLG common; HDR10+ on Samsung; DV only where `MediaCodecList` reports a licensed `video/dolby-vision` decoder. P8.1 falls back to its HDR10 base; P5 needs server tone-mapping.
- **Audio:** AAC, AC-3/E-AC-3 (most), FLAC, Opus in the platform; DTS and TrueHD via the shared LGPL FFmpeg audio extension. On battery the core prefers an existing AAC/E-AC-3 track or asks for an audio-only transcode (`SRV-079`).
- **Subtitles:** Media3 renders SRT, WebVTT, TTML, SSA (weak styling) and PGS; our shared libass + bitmap renderer handles styled ASS for both engines (`AND-075`).
- **Downloads:** full packages; decision inputs stored with each download so items can be re-decided (Plex lesson); offline progress through the core event log (`AND-085`–`AND-087`).
- **Quirks:** low phones (4 GB) cap bitmap subtitle caches; some OEM battery savers kill foreground services (WorkManager resume covers it; document "don't kill my app" guidance in help).

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | Cannot host a server; discovery via NSD picker, demo server, setup guide; quick admin tasks. |
| GP-2 Pair/sign in | **Adapted** | Passkey via Credential Manager (`AND-036`), OIDC via Custom Tabs (`AND-037`), App Link invites (`AND-040`); approves TVs by QR scan (`AND-035`). |
| GP-3 Who's watching | **Adapted** | No picker on personal phones; family/child tablets keep it. |
| GP-4 Home | **Adapted** | Same rails; bottom bar on phones; navigation rail and list–detail on tablets, foldables, ChromeOS. |
| GP-5 Find | **Full** | Typed search, voice. |
| GP-6 Detail | **Adapted** | Vertical scroll; two-pane on wide screens; Download action. |
| GP-7 Start playback | **Adapted** | Same decision engine; no frame-rate switching; HDR per panel. |
| GP-8 Watching | **Adapted** | Touch transport, bottom-sheet tracks, simplified stream panel, auto-PiP. |
| GP-9 Finish | **Full** | |
| GP-10 Continue elsewhere | **Full** | Hand-off, remote mode, Cast (`standard`), offline progress sync. |

ChromeOS: same rows, except GP-1 discovery is **Reduced** where mDNS inside ARCVM fails (manual address and cloud directory offered).

## 8. Surface-specific features

- **Downloads and rules**, storage meter, SD card option (`AND-081`–`AND-088`).
- **Remote-control screen** and typing for the TV.
- **QR approval** without ML Kit (small decoder or the system camera intent; plans/06 lesson on Streamyfin's 208 MB APK).
- **Android Auto** music mode ([car-audio.md](car-audio.md)).
- **Large screens:** at target API 37 Android **ignores orientation, resizability and aspect-ratio locks on screens wider than 600 dp**; layouts must truly adapt (`AND-128`). Foldables: tabletop posture puts the video on the top half and controls on the bottom (Jetpack WindowManager fold features).
- **ChromeOS:** keyboard shortcuts matching desktop, resizable windows, x86_64 build; the web app is a second route but the Android app is preferred for offline downloads and Cast ([google-amazon.md §2.2](../../research/surfaces/google-amazon.md)).
- **Fire tablets** (Fire OS 8, Amazon Appstore, SDR): phone app `amazon` variant without Cast or Play Billing. Ship only if nearly free; one Fire HD 10 at most in the lab ([google-amazon.md §9](../../research/surfaces/google-amazon.md)).
- **Meta Quest (Horizon OS) 2D panel — note only, Tier 3.** Horizon OS runs many Android apps as flat 2D panels without Play Services, distributed through Meta's store (assumption; not covered by our research, verify). The `libre` dependency set would be the starting point. No work before a business case (Phase 7, alongside `visionos`).

## 9. Performance & resource budgets

From plans/06 §5.8; phone = Pixel 7a, low phone = 4 GB budget device.

| Metric | Phone | Low phone |
|---|---|---|
| Cold start to cached Home | ≤ 1.0 s | ≤ 2.0 s |
| Scroll | 60/120 fps | 60 fps |
| Play start, LAN direct play | ≤ 1.5 s | ≤ 2.0 s |
| Play start, offline package | ≤ 1.0 s (new) | ≤ 1.5 s (new) |
| Memory, browsing | ≤ 250 MB | ≤ 180 MB |
| Download resumes after reboot or process kill | 100% of lab runs (new) | same |
| Download size per ABI split | ≤ 45 MB | ≤ 45 MB |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| `ACCESS_LOCAL_NETWORK` blocks LAN discovery and streaming at target API 37 | **High** (Aug 2027) | `AND-134`; A6 DNS name + TLS as the default LAN path. |
| Developer verification makes the `libre` build harder to install from 2027 | Medium | Register keys (`AND-141`); document the install path. |
| Foreground-service limits break long downloads | Medium | WorkManager-first; user-initiated transfer jobs spike (`AND-144`). |
| mDNS inside ChromeOS ARCVM unreliable (verify) | Medium | Manual address and cloud directory; Chromebook test (`AND-143`). |
| Large-screen locks ignored at API 37 | Low | Adaptive layouts already planned; test every size class (`AND-142`). |
| OEM battery savers kill background work | Medium | Resume logic; help article. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| `AND-008` | Keep mobile API 28; record **target API 37 by Aug 2027** and its local-network consequence | [google-amazon.md §1.9](../../research/surfaces/google-amazon.md) |
| `AND-033`, `CORE-025` | Local-network permission and NSD picker (shared ticket `AND-134`) | same |
| `AND-006` | Organisation account, explicitly to skip the 12 × 14 closed-testing rule | same |
| `AND-012`, `AND-124` | Register `standard` and `libre` signing keys with developer verification | [google-amazon.md §1.7](../../research/surfaces/google-amazon.md) |
| `AND-128` | Size-class layouts are mandatory, not "should", at API 37 | Android 17 large-screen change |
| plans/06 §6.3 probe | `getSupportedHdrTypes()` on API 34+ | Deprecation |
| plans/06 §1 scope | Add Fire tablets (amazon variant, low priority) and a Meta Quest note (Tier 3) | Scope clarity |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-141 | Register standard and libre signing keys with Android developer verification | infra | P0 | 0 | S | AND-012 | — | Both packages registered; keys in the hardware-backed store; recovery procedure written. |
| AND-142 | Size-class and foldable-posture test suite at target API 37 | test | P0 | 3 | M | AND-128 | D6 | Screenshot tests at compact/medium/expanded/large widths and tabletop posture; no locked orientation at > 600 dp. |
| AND-143 | ChromeOS discovery test with manual-address fallback | test | P1 | 3 | S | AND-134 | GP-1 | On x86_64 and arm64 Chromebooks, discovery result recorded; manual address and cloud directory always reachable. |
| AND-144 | Evaluate user-initiated data transfer jobs for downloads | spike | P1 | 3 | S | AND-082 | J7, D15 | Written result vs dataSync foreground service on Android 14–17, with the chosen design. |
| AND-147 | Check Meta Quest 2D panel compatibility of the libre build | spike | P3 | 7 | S | AND-124 | — | Written result: install path, input, playback and store rules. |
| AND-146 | Decide whether to ship the Fire tablet amazon variant | decision | P3 | 5 | S | AND-151 | — | Decision with build cost and device-share estimate. |
| AND-145 | Account-deletion statement and link for Play policy | docs | P1 | 5 | S | SRV-030 | A4 | Play policy check passes; in-app and web text explain that accounts live on the user's server, with a link to delete. |

## 13. Phase/milestone placement

| Phase | Android mobile milestone |
|---|---|
| 0 | Shared Android spikes; org account; key registration (`AND-141`). |
| 1 | Mobile skeleton signs in to alpha server. |
| 2 | QR approver ships with the TV beta (the TV golden path needs it); `AND-134` lands. |
| 3 | **Phone/tablet beta:** downloads, PiP, Cast, mini-player, music mode, Android Auto, adaptive layouts, ChromeOS. |
| 5 | **1.0 on Google Play**; `libre` build published and registered; Fire tablet decision. |
| 7 | Meta Quest exploration only with a business case. |
