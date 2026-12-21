# Surface plan: car audio (CarPlay and Android Auto)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `car-audio` · Tier 2 · Owners: Apple team (CarPlay), Android team (Android Auto) · Backlog prefixes `APL`, `AND`._
_Reads with: [research/surfaces/apple.md §6](../../research/surfaces/apple.md), [research/surfaces/google-amazon.md §5](../../research/surfaces/google-amazon.md), [research/surfaces/context-of-use.md §1.6](../../research/surfaces/context-of-use.md), [ios.md](ios.md), [android-mobile.md](android-mobile.md), [core/01-app-core.md](../core/01-app-core.md) (media-browse API)._

## 1. Intent

**Music and audiobooks in the car, safely, with almost no screens of our own.**
The driver's eyes belong on the road. We do not design the car screen: CarPlay and Android Auto draw fixed templates from data we send ([context-of-use.md §1.6](../../research/surfaces/context-of-use.md)).
So the work is making that **data car-shaped**: shallow browse trees (two levels where possible), "Continue listening" and "Recently played" first, short titles, good voice search, and downloaded music for tunnels and dead zones.
No video while driving.

**Tier 2.** Part of music mode. Ships with the phone betas in Phase 3 (`APL-090`, `AND-094`). Exists only if music mode is in v1 (`PGM-003`).

## 2. Targets

| Platform | Runs from | Notes |
|---|---|---|
| CarPlay | Our `ios` app (iOS 26+) | Wired or wireless CarPlay head units |
| Android Auto | Our `android-mobile` app (phone projection) | Android Automotive OS (built-in car OS) is a **non-goal** ([google-amazon.md §5.1](../../research/surfaces/google-amazon.md)) |

**Lab:** Xcode CarPlay simulator and Android Auto Desktop Head Unit for CI; one real CarPlay head unit and one Android Auto head unit (aftermarket units are fine) for release checks.

## 3. Store & distribution

- **CarPlay:** needs Apple's **CarPlay audio entitlement**, requested by the Account Holder (`APL-089`). Move the request from Phase 2 to **Phase 0** so it cannot block the Phase 3 beta ([apple.md §6](../../research/surfaces/apple.md)).
- **Android Auto:** opt in to the Android Auto form factor in Play Console. Google reviews against the car app quality guidelines (review time: verify). Driving-UX docs moved to docs.partner.android.com/drivingux in March 2026 ([google-amazon.md §5.7](../../research/surfaces/google-amazon.md)).
- Both ship inside the phone apps; no separate listing.

## 4. Tech stack & how the core links

- **One data source:** the core's **media-browse API** (tree + search + now playing). It also feeds Top Shelf, widgets, Siri, TV home rows and casting (plans/05 §4, plans/06 §4; `APL-131`, `AND-090`).
- **CarPlay:** `CPTemplateApplicationScene`, `CPListTemplate`, `CPGridTemplate`, `CPNowPlayingTemplate`, `CPTabBarTemplate` (reported as 4 tabs for audio, verify). Item counts come from `CPListTemplate.maximumItemCount` at runtime.
- **Android Auto:** Media3 `MediaLibraryService` + `MediaSession`; the car draws the UI from our browse tree ([google-amazon.md §5.2](../../research/surfaces/google-amazon.md)).
- The core shapes the tree for cars: a `car` browse profile with depth ≤ 2, page sizes from the head unit's limits, and titles trimmed to car-safe lengths. Both platforms call the same profile.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Swift [`CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift) (CarPlay) and Kotlin [`CoreAdapters.kt`](../../core/bindings/adapters/kotlin/CoreAdapters.kt) (Android Auto), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | CarPlay | Android Auto |
|---|---|---|
| `PlayerEngine` | Phone's audio engine (`AVPlayer` / sample-buffer audio) | Phone's Media3 audio path |
| `MediaSession` | `MPNowPlayingInfoCenter`, `MPRemoteCommandCenter`; steering-wheel buttons | `MediaSession` commands; steering-wheel buttons |
| `LauncherIntegration` | CarPlay templates from the media-browse API | `MediaLibraryService` browse tree |
| `InputModel` | Touch, rotary knob, Siri | Touch, rotary, Google Assistant voice search (required by car quality rules) |
| `NetworkAccess` | Remote route (cellular) via core connection strategy; quality rules cap bitrate | same |
| `FileStore` | Downloaded albums/playlists (`APL-091`) | same (`AND-095`) |
| `A11yBridge` | Handled by the car platform | same |
| Other rows | Inherited from the phone surface | same |

## 6. Playback specifics

- Audio only. Gapless with ReplayGain (`APL-087`, `AND-092`).
- **Load time:** Android for Cars sets a 10-second content-load limit for media apps ([context-of-use.md §1.6](../../research/surfaces/context-of-use.md)). The browse tree serves the first page from the local database, never from the network.
- **Offline first:** prefer downloaded copies; fall back to streaming with a low-bitrate audio transcode on cellular (`SRV-079`).
- **Parked video:** iOS 26 AirPlay video in CarPlay while parked (verify) and Android Auto parked video for Android 17+ phones (opt-in form, 2026 rollout) are **out of scope for v1**. Phase 6+ idea ([google-amazon.md §5.3](../../research/surfaces/google-amazon.md)).

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready, GP-2 Pair, GP-3 Who's watching | **N/A** | Done on the phone. The car uses the phone's signed-in profile. |
| GP-4 Home | **Adapted** | "Continue listening", "Recently played", playlists, albums, artists, downloads. |
| GP-5 Find | **Adapted** | Voice search only. |
| GP-6 Detail | **Reduced** | Album/playlist track list only. |
| GP-7 Start playback, GP-8 Listening | **Adapted** | Audio only; Now Playing template. |
| GP-9 Finish | **Adapted** | Queue continues; progress saved for audiobooks. |
| GP-10 Continue elsewhere | **Full** | Leave the car, continue on the phone or a speaker. |

## 8. Surface-specific features

- Car browse profile in the core (depth, page size, title length).
- "Continue listening" for audiobooks and long mixes.

## 9. Performance & resource budgets

| Metric | Budget |
|---|---|
| Browse first page shown | ≤ 1 s from local DB; hard limit 10 s (Android for Cars) |
| Tap to audio, downloaded track | ≤ 1 s |
| Tap to audio, streamed track on cellular | ≤ 3 s |
| Driver task length | Designed to stay under 2 s per glance and 12 s per task ([context-of-use.md §1.6](../../research/surfaces/context-of-use.md)) |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| CarPlay entitlement delayed | Low–Medium | Request in Phase 0. |
| Android Auto review rejects tree depth or missing voice search | Low | Car browse profile; voice search from day one. |
| Music mode cut from v1 (`PGM-003`) | — | Car audio moves with it. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| `APL-089` | Phase 2 → **Phase 0**, Account Holder action | [apple.md §6](../../research/surfaces/apple.md) |
| plans/05 §5.5, plans/06 §5.5 | Add a core "car browse profile" shared by both platforms | One data shape for both cars |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-106 | Car browse profile on the media-browse feed (depth, paging, short titles) | feature | P1 | 3 | S | CORE-105, APL-131, AND-090 | J8, D16 | CarPlay and Android Auto trees are ≤ 2 levels, first page served from local DB in ≤ 1 s. |
| AND-148 | Android Auto voice search and Desktop Head Unit tests in CI | test | P1 | 3 | S | AND-094 | J8 | DHU test plays a voice-searched album; car quality checklist passes internally. |

## 13. Phase/milestone placement

- Phase 0: CarPlay entitlement requested.
- Phase 3: CarPlay and Android Auto in the phone betas (music mode).
- Phase 6+: parked video exploration.
