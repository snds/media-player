# Backlog: Android apps (phone, tablet, Android TV, Google TV, Fire TV on Fire OS)

Plan: [plans/06-android.md](../plans/06-android.md). Format: [program plan §8](../plans/00-program-plan.md#8-backlog-structure).
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split before starting.
Fire TV devices on **Vega OS** are not in this backlog; they are covered by the TV-web package (`TVW`).
Cross-team IDs (`SRV-`, `CORE-`, `DS-`, `WEB-`, `TVW-`, `CLD-`) point to other backlogs; exact numbers are assigned there.

### Epic AND-E01 — Phase 0 spikes and decisions
Goal: prove Android playback on real devices and settle store, key and SDK decisions.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-001 | Spike: Media3 matrix on Shield, Google TV Streamer, CCwGTV HD, Fire TV 4K Max | spike | P0 | 0 | L | AND-131 | D1, D2, D3 | Results table per device: DV, tunneling, passthrough, frame-rate switching; pass/fail report. |
| AND-002 | Spike: libmpv LGPL fallback sharing one FFmpeg build with Media3 | spike | P0 | 0 | M | PGM-021 | D1, A8, spikes/mpv-android/RESULT.md | VC-1, MPEG-2 and styled ASS play; one shared set of FFmpeg `.so` files serves both engines, with no second copy in Media3's JNI library. |
| AND-003 | Spike: Rust core via UniFFI in Compose mobile + TV apps | spike | P0 | 0 | M | CORE UniFFI spike | A2 | Flow callbacks work; adds ≤ 8 MB per ABI; runs on armeabi-v7a. |
| AND-004 | Spike: Compose for TV home performance on the cheap reference device | spike | P0 | 0 | M | — | D5 | 8 rails × 40 posters: focus ≤ 100 ms, no dropped frames on CCwGTV HD. |
| AND-005 | Spike: libass overlay during tunneled HDR playback | spike | P0 | 0 | M | AND-001 | D7 | Styled subtitles visible and synced in tunneled HDR on two devices, or a documented fallback. |
| AND-006 | Open Google Play developer account (organization) | decision | P0 | 1 | S | Program decision: legal entity | — | Org account verified; owner and admin roles set. |
| AND-007 | Open Amazon Appstore developer account | decision | P0 | 1 | S | AND-006 | — | Account active; Live App Testing available. |
| AND-008 | Decide minimum SDK for mobile and TV | decision | P0 | 0 | S | — | — | Decision with device-share data (proposal: TV API 26, mobile API 28). Met on 2026-11-09: Sean accepted API 28 on phone, tablet, Android TV and Fire OS (`docs/adr/AND-008-minimum-sdk.md`). |
| AND-009 | Decide 32-bit (armeabi-v7a) support for TV sticks | decision | P0 | 0 | S | AND-003 | D5 | Decision with list of affected reference devices. |
| AND-010 | Decide application IDs and Play listing structure | decision | P0 | 0 | S | — | — | IDs and one-vs-two listings recorded in plan. Update 2026-11-09: Sean accepted the structure (one ID and one Play listing with a TV track; a separate libre ID). Final IDs wait on the name. |
| AND-011 | Decide libre-flavour distribution (F-Droid vs own repo) | decision | P1 | 0 | S | Program decision: business model | D17 | Decision recorded with licence implications. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Skip F-Droid's main catalogue, because it takes only open-source apps and ours are closed; publish the `libre` build from our own repo, with reproducible build notes. |
| AND-012 | Write signing-key and secret management plan | docs | P0 | 0 | S | AND-010 | — | Plan covers Play App Signing, Amazon key, libre key, storage and rotation. Update 2026-11-09: Sean accepted `engineering/surfaces/android-signing.md`; key storage is chosen when the keys are made. |
| AND-013 | Decide in-app purchase abstraction (Play Billing + Amazon IAP) | decision | P2 | 1 | S | Program decision: business model | — | Decision or explicit deferral recorded. |

### Epic AND-E02 — Project foundation
Goal: a Gradle project, build pipeline and core bridge every feature builds on.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-014 | Create Gradle project with modules, flavours and two app modules | infra | P0 | 1 | M | AND-003 | — | `app-mobile`, `app-tv`, shared modules and `standard`/`libre`/`amazon` flavours build. |
| AND-015 | Add UniFFI binding compatibility tests in CI | test | P0 | 1 | S | AND-016 | A2 | CI fails when bindings change shape without a version bump. |
| AND-016 | Build Rust core `.so` per ABI in CI | infra | P0 | 1 | M | CORE build pipeline | A2 | arm64-v8a, armeabi-v7a, x86_64 artifacts produced on every main build. |
| AND-017 | Wrap core callbacks as Kotlin Flows | feature | P0 | 1 | M | AND-016 | A2 | Sync events and download progress are Flows; cancellation propagates. |
| AND-018 | Store tokens in Keystore-backed encrypted storage | feature | P0 | 1 | S | AND-017 | R7 | Tokens encrypted at rest; cleared on sign-out and device revocation. |
| AND-019 | Set up CI: builds, unit, screenshot and UI tests for both apps | infra | P0 | 1 | M | AND-014 | — | Every PR runs all checks in ≤ 25 min. |
| AND-020 | Set up string resources and localization pipeline | infra | P0 | 1 | S | AND-014 | — | All strings in resources; pseudo-locale and RTL builds run in CI. |
| AND-021 | Add licence check (no GPL in app builds) and licence screen | infra | P0 | 1 | S | AND-014 | A8 | CI fails on GPL dependencies; in-app screen lists all libraries. |
| AND-022 | Verify libre flavour has no Play Services or proprietary SDKs | test | P1 | 1 | S | AND-014 | D17 | Dependency scan of libre build finds no `com.google.android.gms` or Firebase. |

### Epic AND-E03 — Design system on Android
Goal: generated tokens, Compose components and a tested TV focus contract.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-023 | Design: TV information architecture (left drawer, pinned libraries) | design | P0 | 0 | M | DS foundations | D5, D6 | Approved flows for home, drawer, libraries, search, settings. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Use the drafted flows in `experience/ia/android-tv.md` as they stand: a left drawer that collapses to icons, with Home, Search, pinned libraries, All libraries, Music when on, then Profile and Settings; check them on a real device later. |
| AND-024 | Design: phone, tablet and foldable information architecture | design | P0 | 1 | M | DS foundations | D6 | Bottom bar, rail and list-detail layouts approved for each window size class. |
| AND-025 | Consume generated Kotlin tokens | feature | P0 | 1 | S | DS token build | A9 | Lint blocks hard-coded colours, dimensions and durations. |
| AND-026 | Build core Compose components | feature | P0 | 1 | L | AND-025 | A9 | Core set matches DS inventory; screenshot test per state. |
| AND-027 | Build media components (poster card, rail, hero, episode row) | feature | P0 | 1 | L | AND-026 | D5 | Rails lazily render 1,000+ items without jank. |
| AND-028 | Build Compose-for-TV components and the focus contract | feature | P0 | 2 | L | AND-027 | D5 | Focus look, focus memory per rail and edge rules match spec. |
| AND-029 | Implement motion tokens with reduced-motion variants | feature | P0 | 1 | S | AND-025 | D5 | "Remove animations" swaps every animation for its reduced variant. |
| AND-030 | Apply server-provided artwork palettes | feature | P1 | 2 | S | SRV palette metadata | A11 | Details/player use title palette with text contrast ≥ 4.5:1. |
| AND-031 | Set up screenshot testing (Roborazzi or Paparazzi) | test | P0 | 1 | S | AND-026 | — | Snapshots for phone, tablet, TV, font scales 100–200%, focus states. |

### Epic AND-E04 — Pairing, sign-in and profiles
Goal: paired and on the right profile in under 60 seconds, no typing on the TV.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-032 | Design: pairing, sign-in and onboarding flows | design | P0 | 1 | M | AND-023 | J3 | TV device code, QR, LAN discovery and phone approval designed in all states. |
| AND-033 | Discover local servers with Network Service Discovery | feature | P0 | 2 | M | AND-017 | J3, D10 | LAN servers appear in ≤ 3 s without internet. |
| AND-034 | Pair TV with device code and QR | feature | P0 | 2 | M | SRV device-code auth | J3, A7 | Pairing completes in ≤ 60 s after approval on another device. |
| AND-035 | Approve a TV from the phone by scanning its QR | feature | P0 | 3 | S | AND-034 | J3 | Scan and confirm profile; TV signs in. Uses a small QR decoder, not ML Kit. |
| AND-036 | Sign in with passkey via Credential Manager | feature | P0 | 2 | M | SRV passkeys | A7 | Passkey sign-in works with Google Password Manager and a hardware key. |
| AND-037 | Sign in with OIDC via Custom Tabs | feature | P1 | 2 | S | SRV OIDC | A7 | Flow completes with a test provider; libre flavour uses any browser. |
| AND-038 | Build profile picker with PIN entry | feature | P0 | 2 | M | AND-027 | J4, J10 | Last profile remembered; PIN entry works with D-pad and touch. |
| AND-039 | Enforce child profile limits in UI | feature | P1 | 2 | M | AND-038, SRV ratings | J10 | Nothing above the ceiling reachable via rails, search, artwork or links. |
| AND-040 | Accept invites via App Links | feature | P0 | 3 | M | AND-101, SRV invites | J6, D12 | Invite opens app or store, creates guest profile, first play in ≤ 3 min. |

### Epic AND-E05 — Home, library and details
Goal: the everyday loop is instant and in the user's control.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-041 | Design: home, library and details for TV, phone and tablet | design | P0 | 1 | L | AND-023, AND-024 | J4 | All states designed (loading, cached, empty, error, offline, child). |
| AND-042 | Build home screen with rails and hero | feature | P0 | 2 | M | AND-027 | J4, D5 | Cached home in ≤ 2.0 s on cheap TV, ≤ 1.2 s on Shield. |
| AND-043 | Cache-first loading from the offline database | feature | P0 | 2 | M | CORE offline DB | J4, D5 | Cached content shows instantly, then refreshes without layout jumps. |
| AND-044 | Let users pin, hide and reorder rails and libraries | feature | P0 | 2 | M | AND-042, SRV profile prefs | D6 | Changes sync across the profile's devices. |
| AND-045 | Show Continue Watching and Next Up correctly | feature | P0 | 2 | S | CORE sync | J4, D8 | Matches server after offline use; finished items never shown. |
| AND-046 | Build library grid with sort, filter and jump-to-letter | feature | P0 | 2 | M | AND-027 | J4 | 50,000-item library scrolls without dropped frames on Shield. |
| AND-047 | Build details pages (movie, show, season, episode) | feature | P0 | 2 | L | AND-027 | J4 | Versions, languages, cast, related; Resume/Restart work. |
| AND-048 | Support multiple versions of one title | feature | P1 | 2 | S | AND-047 | D1 | User picks a version; app suggests the best for this device. |
| AND-049 | Play trailers from details | feature | P2 | 3 | S | AND-047 | — | Local or linked trailer plays in the player. |

### Epic AND-E06 — Search
Goal: fast search with voice on TV.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-050 | Design: TV search (keyboard + voice) and mobile search | design | P1 | 2 | S | AND-023 | J14 | Approved incl. no-results and offline states. |
| AND-051 | Build search with grouped results | feature | P1 | 2 | M | SRV search | J14 | First results ≤ 150 ms on LAN. |
| AND-052 | Add in-app voice input and recent searches on TV | feature | P1 | 2 | S | AND-051 | J14 | Voice fills the query on Google TV and Fire OS; recents per profile. |

### Epic AND-E07 — Playback engines and output
Goal: the best playback on Android through Media3, with mpv as the automatic fallback.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-053 | Define PlaybackEngine interface and engine selector | feature | P0 | 2 | M | CORE playback decision | A1 | Core decision picks engine per file; engines swappable in tests. |
| AND-054 | Build Media3 engine | feature | P0 | 2 | L | AND-053, AND-001 | D1, D2 | Reference library hardware-decodable files play on all lab TVs. |
| AND-055 | Enable tunneled playback where supported | feature | P0 | 2 | M | AND-054, AND-005 | D3, D5 | Tunneling on for supported devices; A/V drift ≤ ±20 ms over 2 h. |
| AND-056 | Ship one shared FFmpeg build for Media3 extension and mpv | infra | P0 | 2 | M | AND-002 | A8 | One LGPL FFmpeg `.so` per ABI used by both engines. |
| AND-057 | Build libmpv fallback engine | feature | P1 | 2 | L | AND-056 | D1 | Files Media3 can't play fall back automatically with no user setting. |
| AND-058 | Build runtime capability probe | feature | P0 | 2 | M | AND-053 | D1, D2, D3 | Profile lists codecs/profiles, HDR types, DV profiles, encoded audio formats, tunneling; re-probes on HDMI or route change. |
| AND-059 | Build output service: frame-rate and display-mode switching | feature | P0 | 2 | M | AND-054 | D3, J5 | Seamless switch on Android 11+; mode-switch fallback on older; display restored after stop/error in 100% of lab runs. |
| AND-060 | Handle HDR and Dolby Vision paths per device | feature | P0 | 2 | M | AND-058 | D2 | DV on licensed devices; HDR10 base or server tone-map elsewhere; stream panel names the path. |
| AND-061 | Handle audio passthrough and decode paths | feature | P0 | 2 | M | AND-058 | D3 | TrueHD/DTS-HD passthrough on Shield to lab receiver; decode or server fallback elsewhere. |
| AND-062 | Fall back gracefully when an engine fails mid-play | feature | P0 | 2 | M | AND-053 | D4 | Retries next engine or server transcode and tells the user why. |
| AND-063 | Add per-format playback overrides in settings | feature | P1 | 2 | S | AND-058 | J5 | User can force passthrough on/off per format and frame-rate mode. |
| AND-064 | Maintain a device quirks table in the core | feature | P1 | 2 | S | CORE playback decision | D1 | Known device bugs handled by data, not code branches; table versioned. |
| AND-065 | Use Amazon's Media3 port on Fire OS where it helps | spike | P1 | 2 | S | AND-054 | D2, D3 | Comparison on Fire TV 4K Max; decision recorded. |

### Epic AND-E08 — Player experience
Goal: a quiet, transparent player that explains every quality change.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-066 | Design: player for TV and touch | design | P0 | 1 | L | DS player components | J4, J5 | Approved incl. stream panel and errors. |
| AND-067 | Build player chrome and transport per form factor | feature | P0 | 2 | L | AND-054, AND-066 | J4 | D-pad, media keys and touch controls work as specified. |
| AND-068 | Build trickplay scrubber with thumbnails and acceleration | feature | P0 | 2 | M | SRV trickplay | J4 | Thumbnails track scrub within 100 ms; hold-to-scrub accelerates. |
| AND-069 | Build stream details panel | feature | P0 | 2 | M | AND-058 | J5, D4 | Shows codec, HDR/DV, frame rate, display mode, audio path, engine, play method and reason. |
| AND-070 | Show skip intro, skip credits and up next | feature | P0 | 2 | M | SRV media segments | J4 | Overlays at server markers; up next countdown cancellable. |
| AND-071 | Save progress on every exit path | feature | P0 | 2 | S | CORE sync | D8 | Process death, crash and offline cases keep progress within 5 s. |
| AND-072 | Add Picture in Picture on phone, tablet and supported TVs | feature | P1 | 3 | M | AND-054 | — | Auto-enter on Home gesture; controls work in PiP. |
| AND-073 | Add "Report a problem" with diagnostics bundle | feature | P0 | 2 | M | CORE diagnostics | J12, D4, D17 | User previews the bundle before sending to their admin. |

### Epic AND-E09 — Subtitles and audio tracks
Goal: every subtitle type renders natively on both engines; choices are remembered.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-074 | Design: track pickers and subtitle style settings | design | P0 | 1 | S | AND-066 | J9 | Labels show language, forced, SDH, commentary, codec. |
| AND-075 | Build shared subtitle renderer (libass + bitmap formats) | feature | P0 | 2 | L | AND-005 | J9, D7 | Reference subtitle set renders on both engines with no server burn-in. |
| AND-076 | Build audio and subtitle pickers | feature | P0 | 2 | M | AND-074 | J9 | Track switch ≤ 1 s. |
| AND-077 | Remember track choices per show and profile | feature | P0 | 2 | S | CORE preferences | J9 | Next episode uses the same languages. |
| AND-078 | Respect system caption style (CaptioningManager) | feature | P0 | 2 | S | AND-075 | D7, P10 | System caption changes apply to text subtitles. |
| AND-079 | Search and load subtitles from the server | feature | P1 | 3 | S | SRV subtitle search | J9 | Results load in ≤ 3 s. |
| AND-080 | Adjust subtitle and audio sync offset | feature | P1 | 3 | S | AND-075 | J9 | 50 ms steps; saved per item. |

### Epic AND-E10 — Downloads and offline (phone, tablet)
Goal: downloads finish or explain why; offline progress is never lost.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-081 | Design: downloads, rules and storage screens | design | P0 | 2 | M | AND-024 | J7, D15 | All states incl. waiting for server, paused, failed with reason. |
| AND-082 | Execute core download jobs with WorkManager and a data-sync service | feature | P0 | 3 | L | CORE download manager | J7, D15 | Downloads survive app close, network loss and reboot. |
| AND-083 | Add download rules ("next 3 unwatched, keep updated") | feature | P0 | 3 | M | AND-082 | J7, D15 | New episodes download on Wi-Fi; watched ones clean up if enabled. |
| AND-084 | Choose download quality with size estimates | feature | P0 | 3 | S | SRV transcode-for-download | J7 | Estimate within 15% of actual. |
| AND-085 | Download full packages (video, audio, subs, trickplay, markers, art) | feature | P0 | 3 | M | AND-082 | J7, D15 | Offline item has the same player features as online. |
| AND-086 | Play downloads offline on both engines | feature | P0 | 3 | S | AND-085 | J7 | Airplane-mode test passes for the reference library. |
| AND-087 | Test offline progress sync across two devices | test | P0 | 3 | S | CORE sync | J7, D8 | Offline watching on two devices merges correctly. |
| AND-088 | Allow downloads to SD card / external storage | feature | P2 | 3 | S | AND-082 | D15 | Location choice persists; missing card handled gracefully. |

### Epic AND-E11 — Music mode, session and Android Auto
Goal: a dedicated music experience, including the car, built on one media-browse API.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-089 | Design: music mode for TV, phone and tablet | design | P1 | 2 | L | DS music components | J8, D16 | Home, album, artist, playlist, queue and now playing approved. |
| AND-090 | Build Media3 session service on the core media-browse API | feature | P0 | 2 | M | CORE media-browse API | J8, J14 | Notifications, lock screen, Auto, TV channels and voice read one browse tree. |
| AND-091 | Build music mode browse and now playing | feature | P1 | 3 | L | AND-089, AND-090 | J8, D16 | Albums play gapless; queue editing works. |
| AND-092 | Build gapless playback with ReplayGain | feature | P1 | 3 | M | AND-091 | J8, D16 | No audible gap on reference gapless albums. |
| AND-093 | Add mini-player and media notification controls | feature | P1 | 3 | M | AND-090 | J8 | Controls in notification, lock screen and Bluetooth devices. |
| AND-094 | Support Android Auto media browsing | feature | P1 | 3 | M | AND-090 | J8 | Recently played, playlists, albums, artists, downloads and voice search work in the Desktop Head Unit and a real car. |
| AND-095 | Download playlists and albums for offline music | feature | P1 | 3 | S | AND-083 | J8, D15 | Rule-based offline music like video downloads. |

### Epic AND-E12 — Casting and hand-off
Goal: move playback between screens in under 3 seconds.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-096 | Cast to Google Cast devices from phone (standard flavour) | feature | P1 | 3 | M | WEB cast receiver | J13 | Casting works to Google TV Streamer and Chromecast; phone becomes remote. |
| AND-097 | Decide whether our TV app acts as a Cast receiver | decision | P2 | 3 | S | AND-096 | J13 | Decision recorded with Google policy check. |
| AND-098 | Hand off playback to our other apps ("Play on…") | feature | P1 | 3 | M | SRV session commands | J13 | Target resumes within 3 s at the same second. |
| AND-099 | Use the phone as a remote for a TV session | feature | P1 | 3 | M | AND-098 | J13 | Controls reach the TV in ≤ 300 ms on LAN. |

### Epic AND-E13 — OS integrations
Goal: the app feels at home on Google TV, Fire OS and phones.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-100 | Publish TV home-screen channels and Watch Next | feature | P0 | 2 | M | AND-090, AND-133 | D5, engineering/surfaces/android-tv.md | Continue Watching appears in Google TV home and deep-links into playback. Published via Engage (up to 5 items per profile) where access is granted; Watch Next used where Engage is unavailable. |
| AND-101 | Support App Links for invites, pairing and items | feature | P0 | 2 | M | CLD smart links | J6, J3 | Verified links open the right screen or the store. |
| AND-102 | Integrate Fire OS recommendations and Recents row | feature | P1 | 2 | M | AND-090 | D5 | Items appear in Fire OS home rows on Fire TV 4K Max. |
| AND-103 | Integrate system voice search (Google Assistant, Alexa) | feature | P1 | 2 | M | AND-090, AND-051 | J14 | "Play X on [app]" starts playback on Google TV and Fire OS. |
| AND-104 | Add library-artwork screensaver (DreamService) | feature | P2 | 3 | S | AND-027 | — | Screensaver shows artwork with no burn-in risk (slow drift). |
| AND-105 | Add Continue Watching widget (Glance) | feature | P2 | 3 | M | AND-045 | — | Widget updates within 15 min of progress changes. |

### Epic AND-E14 — Accessibility
Goal: full TalkBack and system accessibility on phone, tablet and TV.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-106 | Add content descriptions and state to every component | feature | P0 | 2 | M | AND-026 | P10 | Accessibility Scanner finds no unlabeled controls. |
| AND-107 | Make TV rails and grids announce position | feature | P0 | 2 | S | AND-028 | P10 | "Continue Watching, item 3 of 12" read on focus. |
| AND-108 | Support 200% font scale without hiding actions | feature | P0 | 3 | M | AND-026 | P10 | Key flows usable at 200% on phone and tablet. |
| AND-109 | Support keyboard and Switch Access on tablets and ChromeOS | feature | P1 | 3 | S | AND-026 | P10 | All flows completable without touch. |
| AND-110 | Run TalkBack release script on phone and TV | test | P0 | 2 | S | AND-106 | P10 | Signed-off results attached to each release. |

### Epic AND-E15 — Quality, performance and device lab
Goal: budgets enforced in CI and proven on real hardware.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-111 | Enforce performance budgets with Macrobenchmark and Baseline Profiles | test | P0 | 2 | M | AND-019 | D5 | CI fails on start, scroll, focus or memory regressions beyond 10%. |
| AND-112 | Enforce APK size budget per ABI | test | P0 | 2 | S | AND-019 | D5 | CI fails if any per-ABI build exceeds 45 MB. |
| AND-113 | Automate reference-library playback runs on lab devices | test | P0 | 2 | L | QA reference library | D1, D2, D3 | Nightly report per file: engine, play method, display mode, audio path, drift, dropped frames. |
| AND-114 | Build D-pad focus test harness for every TV screen | test | P0 | 2 | M | AND-028 | D5 | Scripted D-pad paths assert focused node on every screen in CI. |
| AND-115 | Write Compose UI tests for J3, J4, J7, J9 | test | P0 | 3 | M | AND-019 | J3, J4, J7, J9 | Flows pass on emulators in CI. |
| AND-116 | Equip Android part of the device lab | infra | P0 | 0 | S | — | — | Devices listed in plan §8 bought, labelled, enrolled. |
| AND-117 | Run moderated usability tests on TV each phase | test | P1 | 2 | M | AND-042 | J3, J4 | Report per phase; findings filed as tickets. |

### Epic AND-E16 — Distribution and store readiness
Goal: closed testing early; 1.0 on Google Play and Amazon Appstore at Phase 5.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-118 | Set up Play internal/closed tracks with automated uploads | infra | P0 | 2 | S | AND-006, AND-012 | — | Every main-branch build reaches internal testers. |
| AND-119 | Set up Amazon Live App Testing for Fire OS builds | infra | P0 | 2 | S | AND-007 | — | Fire OS testers receive builds automatically. |
| AND-120 | Pass Android TV quality guidelines review | test | P0 | 5 | M | AND-028 | D5 | Internal checklist passes; Play TV review approved. |
| AND-121 | Write Play Data Safety and Amazon privacy declarations | docs | P0 | 5 | S | — | D17 | Declarations say no data collected except opt-in crash reports. |
| AND-122 | Declare foreground-service types and permissions | docs | P0 | 3 | S | AND-082 | — | Play pre-launch report shows no policy warnings. |
| AND-123 | Publish LGPL relinking materials | docs | P0 | 5 | S | AND-021 | A8 | Materials published and linked from licence screen. |
| AND-124 | Publish libre build | infra | P1 | 5 | M | AND-011, AND-022 | D17 | Libre build available from the chosen channel with reproducible build notes. |
| AND-125 | Produce store screenshots, banners and videos | design | P1 | 5 | M | Brand decision | — | Assets for phone, tablet, TV and Fire OS listings. |

### Epic AND-E17 — Diagnostics and privacy
Goal: users and admins can see what happened, with no tracking.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-126 | Add opt-in crash reporting (self-hostable endpoint) | feature | P1 | 2 | S | CORE diagnostics | D17, A12 | Off by default; destination chosen by the user. |
| AND-127 | Trust-on-first-use pinning for local self-signed servers | feature | P0 | 2 | S | AND-033 | D10 | First pairing pins the cert; a changed cert prompts the user. |

### Epic AND-E18 — Large screens
Goal: tablets, foldables and ChromeOS feel designed for, not stretched.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-128 | Build adaptive layouts for every window size class | feature | P1 | 3 | M | AND-024 | D6 | List-detail and rail layouts at medium/expanded widths; fold postures handled. |
| AND-129 | Support mouse, trackpad and keyboard shortcuts on ChromeOS | feature | P2 | 3 | S | AND-128 | — | Hover states and shortcuts for player and navigation. |

### Epic AND-E19 — Watch together (Phase 6)
Goal: synchronized playback with friends.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-130 | Build watch-together client on server sync | feature | P2 | 6 | L | SRV watch-party | J11 | Mixed Android and Apple devices stay within 0.5 s. |

### Epic AND-E20 — Device lab prerequisites
Goal: the hardware the spikes depend on is in place.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-131 | Buy Phase 0 spike devices (Shield, GT Streamer, CCwGTV HD, Fire TV 4K Max, receiver) | infra | P0 | 0 | S | — | D1, D2, D3 | Devices on hand before AND-001 starts. |
| AND-132 | Explore standalone music app sharing modules | spike | P2 | 6 | M | AND-091 | D16 | Module split plan and effort estimate. |

### AND-E21 — Planning set v2 (2026-10-29): Android TV and Google TV
Goal: Google TV home, local-network rules, Cast Connect and audio probing are ready for the TV beta.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-133 | Apply for Engage SDK access and record the outcome | decision | P0 | 1 | S | AND-006 | GP-10, D6, engineering/surfaces/android-tv.md, engineering/00-engineering-plan.md | Application sent to Google; written outcome and fallback plan (Watch Next until H2 2027) recorded. |
| AND-134 | Local-network permission (API 37): NSD picker first, runtime permission on demand | feature | P0 | 2 | M | AND-033, CORE-122, CORE-025 | J3, GP-1, A6, D10, engineering/surfaces/android-tv.md, experience/03-surface-variances.md | At target API 37, servers are found via the picker without the permission; automatic discovery asks with an explanation; denial shows a recovery screen; works on TV and phone. |
| AND-135 | CI check: 32/64-bit ABIs and 16 KB alignment for every native library | infra | P0 | 1 | S | AND-016, AND-112 | engineering/surfaces/android-tv.md | Build fails if any `.so` lacks either ABI or is not 16 KB aligned. Partly met: the core's AAR job runs `core/scripts/check-android-libs.py`, which fails on a missing ABI, a file for the wrong ABI, or a segment aligned below 16 KB. Missing the app's other libraries (mpv, JNA) once an app build exists. |
| AND-136 | Audio sink probe via getDirectProfilesForAttributes with pre-33 fallback | feature | P0 | 2 | S | AND-058 | D3, engineering/surfaces/android-tv.md | Probe lists sink encodings on API 33+ and via HDMI broadcast below; re-probes on route change; result in diagnostics. |
| AND-137 | Cast Connect receiver in the TV app | feature | P1 | 3 | M | AND-096 | J13, engineering/surfaces/android-tv.md | A cast from our phone app launches the TV app at the right position; Web Receiver used when the TV app is absent. |
| AND-138 | Spike: on-device DV P7 → P8.1 via libdovi in our extractor | spike | P2 | 3 | M | AND-060, CORE-044 | D2, engineering/surfaces/android-tv.md | P7 MEL file plays as DV P8.1 on Shield and Streamer without server conversion; written pass/fail. |
| AND-139 | Spike: picture-profile API on Android TV 16 | spike | P3 | 5 | S | AND-059 | D5, engineering/surfaces/android-tv.md | Written result on Streamer once updated: API, devices, value. |
| AND-140 | Add Realtek-based TV and HDR10+-only TV to the lab | infra | P1 | 1 | S | AND-116 | engineering/surfaces/android-tv.md | Both devices in the nightly playback run. |

### AND-E22 — Planning set v2 (2026-10-29): phone, tablet and car
Goal: signing, large screens, downloads and store policy are ready for the phone beta.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-141 | Register standard and libre signing keys with Android developer verification | infra | P0 | 1 | S | AND-012 | engineering/surfaces/android-mobile.md | Both packages registered; keys in the hardware-backed store; recovery procedure written. |
| AND-142 | Size-class and foldable-posture test suite at target API 37 | test | P0 | 3 | M | AND-128 | D6, engineering/surfaces/android-mobile.md | Screenshot tests at compact/medium/expanded/large widths and tabletop posture; no locked orientation at > 600 dp. |
| AND-143 | ChromeOS discovery test with manual-address fallback | test | P1 | 3 | S | AND-134 | GP-1, engineering/surfaces/android-mobile.md | On x86_64 and arm64 Chromebooks, discovery result recorded; manual address and cloud directory always reachable. |
| AND-144 | Evaluate user-initiated data transfer jobs for downloads | spike | P1 | 3 | S | AND-082 | J7, D15, engineering/surfaces/android-mobile.md | Written result vs dataSync foreground service on Android 14–17, with the chosen design. |
| AND-145 | Account-deletion statement and link for Play policy | docs | P1 | 5 | S | SRV-030 | A4, engineering/surfaces/android-mobile.md | Play policy check passes; in-app and web text explain that accounts live on the user's server, with a link to delete. |
| AND-146 | Decide whether to ship the Fire tablet amazon variant | decision | P3 | 5 | S | AND-151 | engineering/surfaces/android-mobile.md | Decision with build cost and device-share estimate. |
| AND-147 | Check Meta Quest 2D panel compatibility of the libre build | spike | P3 | 7 | S | AND-124 | engineering/surfaces/android-mobile.md | Written result: install path, input, playback and store rules. |
| AND-148 | Android Auto voice search and Desktop Head Unit tests in CI | test | P1 | 3 | S | AND-094 | J8, engineering/surfaces/car-audio.md | DHU test plays a voice-searched album; car quality checklist passes internally. |
| AND-149 | Admin quick actions from push (approve device, apply fix) | feature | P1 | 3 | M | CLD-050, SRV-152 | J3, J12, experience/05-roles-and-server-journeys.md | As APL-154 on Android. |

### AND-E23 — Planning set v2 (2026-10-29): Fire OS
Goal: the amazon build passes Fire TV review and works with Fire OS networking and voice.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-150 | Remove CAMERA and other phone-only permissions from the amazon build | infra | P0 | 2 | S | AND-014 | engineering/surfaces/fire-os.md | Merged manifest of the amazon variant has no CAMERA permission; CI fails if it returns. |
| AND-151 | Run the libre-dependency check on the amazon variant | test | P0 | 1 | S | AND-022 | engineering/surfaces/fire-os.md | CI fails if any Play Services or Google-only SDK appears in the amazon build. |
| AND-152 | Add a Fire OS 14 TV set to the lab | infra | P1 | 1 | S | AND-116 | engineering/surfaces/fire-os.md | Device in the nightly playback and focus runs. |
| AND-153 | Test ACCESS_LOCAL_NETWORK behaviour on Fire OS at target API 37 | test | P1 | 3 | S | AND-134 | GP-1, engineering/surfaces/fire-os.md | Written result on Fire OS 7, 8 and 14 devices; discovery works or the fallback path is documented. |
| AND-154 | Spike: Alexa voice search and playback route for third-party video apps | spike | P1 | 2 | S | AND-103 | J14, engineering/surfaces/fire-os.md | Written result naming the supported Alexa/Alexa+ integration and its requirements. |

### AND-E24 — Spike findings (2026-11-03): UniFFI bindings
Goal: replace emulator numbers from CORE-002 with real ones.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-155 | Measure boundary cost and main-thread stall on real phone and TV hardware | test | P0 | 1 | S | AND-003, PGM-049 | spikes/core-bindings/RESULT.md | Call cost, stream throughput and stall recorded on a low-end TV and a phone, with an R8 build; per-screen call budget set from the result. |
| AND-156 | Lab-check Dolby Vision with TrueHD in streamed Matroska on Shield | test | P0 | 1 | S | SRV-264, PGM-049 | DR-56 | Confirms read, Dolby Vision and TrueHD passthrough facts, and the 2-channel TrueHD question. |
| AND-157 | Map overlays correctly over HDR on Android | test | P1 | 2 | S | AND-001 | spikes/colour-scenarios/RESULT.md | UI and subtitles show at SDR reference white over PQ and HLG on a device. |
| AND-158 | Package libmpv cleanly: libc++ choice, hidden exports, no missing names | infra | P0 | 2 | S | AND-056 | spikes/mpv-android/RESULT.md | One `libc++_shared.so`, `--exclude-libs` keeps exports to `mpv_`, and a check fails on unresolved names on each ABI. |
| AND-159 | Relinking materials for static LGPL parts of libmpv | infra | P1 | 2 | S | AND-056, PGM-010 | spikes/mpv-android/RESULT.md | libplacebo and FriBidi are shared, or their object files are published. |
| AND-160 | Run the libmpv stack on real 32-bit and 16 KB devices | test | P0 | 2 | S | PGM-049 | spikes/mpv-android/RESULT.md | armeabi-v7a and a real 16 KB device play the test set, on real output paths and a TV image. Find out why the styled clip's last frame sometimes doesn't render (5 of 15 runs on the 16 KB emulator, 0 of 6 on 4 KB, cause unknown). The 16 KB emulator run on 2026-11-05 informs this ticket but doesn't close it. |

