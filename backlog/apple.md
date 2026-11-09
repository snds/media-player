# Backlog: Apple apps (iPhone, iPad, Apple TV, Mac)

Plan: [plans/05-apple.md](../plans/05-apple.md). Format: [program plan §8](../plans/00-program-plan.md#8-backlog-structure).
Priority: `P0` must for its phase · `P1` should · `P2` could · `P3` later. Size: `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` split before starting.
Cross-team IDs (`SRV-`, `CORE-`, `DS-`, `WEB-`, `CLD-`) point to other backlogs; exact numbers are assigned there.

### Epic APL-E01 — Phase 0 spikes and decisions
Goal: prove the hardest Apple playback paths and settle Apple-specific decisions before building.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-001 | Spike: native pipeline plays DV 8.1 + TrueHD MKV on Apple TV | spike | P0 | 0 | L | — | D1, D2, D3, A1 | DV badge shows, 23.976 Hz switch, A/V drift ≤ ±20 ms over 2 h, seek ≤ 1 s, TrueHD → 7.1 PCM. Written pass/fail report. |
| APL-002 | Spike: AVPlayer plays server fMP4 HLS remux with DV and Atmos | spike | P0 | 0 | M | SRV remux spike | D2, D3 | Same test file plays with DV badge and E-AC-3 Atmos; start ≤ 2 s on LAN. |
| APL-003 | Spike: Rust core via UniFFI in SwiftUI on iOS, tvOS, macOS | spike | P0 | 0 | M | CORE UniFFI spike | A2 | Async calls and callback streams work on all three; adds ≤ 8 MB; no main-thread stall > 16 ms. |
| APL-004 | Spike: libass overlay synced to AVPlayer and native pipeline | spike | P0 | 0 | M | APL-001 | D7 | Reference anime ASS file matches mpv reference frames; no dropped frames on Apple TV 4K. |
| APL-005 | Spike: MPVKit LGPL build on tvOS and iOS | spike | P1 | 0 | M | PGM-021, APL-006 | D1, A8, spikes/mpv-apple/RESULT.md | VC-1 and MPEG-2 play; App Store validation passes with dynamic frameworks. |
| APL-006 | Enrol Apple Developer Program as an organization | decision | P0 | 1 | S | Program decision: legal entity | — | Org account active with D-U-N-S; owner and admin roles assigned. |
| APL-007 | Decide minimum OS versions (iOS, iPadOS, tvOS, macOS) | decision | P0 | 0 | S | — | — | Written decision with device-share data; recorded in plan. Met on 2026-11-09: Sean accepted `docs/adr/APL-007-minimum-os.md` with the rule current major plus one back (26 everywhere today); tvOS reviewed at the Phase 2 TV gate. |
| APL-008 | Decide whether to support Apple TV HD (A8 chip) | decision | P1 | 0 | S | APL-007 | D5 | Decision with performance test of a prototype rail screen. |
| APL-009 | Write bundle ID, extension and entitlement plan | docs | P0 | 0 | S | — | — | Document lists IDs, extensions, entitlements, App Groups; reviewed. Update 2026-11-09: Sean accepted `engineering/surfaces/apple-identifiers.md`. Registration waits on the name, prefix and Apple account. |
| APL-010 | Decide universal purchase vs separate App Store records | decision | P1 | 0 | S | Program decision: business model | — | Decision recorded with pricing implications. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Working assumption only: one universal App Store record for iPhone, iPad, Apple TV and Mac, since the apps are free and sell nothing at 1.0; nothing is registered. |
| APL-011 | Decide Dolby MAT route for TrueHD Atmos on Apple TV | decision | P1 | 0 | S | Program open decision 3 | D3 | Decision: licence pursued or PCM-only, with cost and timeline. |
| APL-012 | Re-check this plan against the mobile/TV teardown | docs | P1 | 0 | S | Teardown report | — | Plan updated with any new lessons; changes listed in a short note. |

### Epic APL-E02 — Project foundation
Goal: a workspace, build pipeline and core bridge every feature can build on.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-013 | Create Xcode workspace with SPM modules and three app targets | infra | P0 | 1 | M | APL-003 | — | iOS, tvOS, macOS targets build; modules CoreBridge, DesignSystem, Features, Playback, Platform exist. |
| APL-014 | Build Rust core as xcframework in CI | infra | P0 | 1 | M | CORE build pipeline | A2 | CI produces signed-off xcframework for device + simulator on all three OSes. |
| APL-015 | Add UniFFI binding compatibility tests in CI | test | P0 | 1 | S | APL-014 | A2 | CI fails when bindings change shape without a version bump. |
| APL-016 | Wrap core callbacks as Swift async streams | feature | P0 | 1 | M | APL-014 | A2 | Sync events and download progress arrive as `AsyncStream`; cancellation works. |
| APL-017 | Store auth tokens in Keychain via core callback | feature | P0 | 1 | S | APL-016 | R7 | Tokens survive reinstall rules as designed; never written to disk in plain text. |
| APL-018 | Set up CI: build, unit, snapshot and UI tests for all targets | infra | P0 | 1 | M | APL-013 | — | Every PR runs builds and tests for iOS, tvOS, macOS in ≤ 25 min. |
| APL-019 | Set up string catalogs and localization pipeline | infra | P0 | 1 | S | APL-013 | — | All user-facing strings come from String Catalogs; pseudo-locale build runs in CI. |
| APL-020 | Add local feature flags tied to server capabilities | infra | P1 | 1 | S | APL-016 | — | Features can be toggled per build and per server version. |
| APL-021 | Add LGPL/licence check and in-app licence screen | infra | P0 | 1 | S | APL-013 | A8 | CI fails on GPL components in app builds; licence screen lists every library. |

### Epic APL-E03 — Design system on Apple
Goal: generated tokens and our components in SwiftUI, with first-class TV focus.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-022 | Design: Apple TV information architecture and navigation | design | P0 | 0 | M | DS foundations | D5, D6 | Approved flows for home, pinned libraries, search, settings on TV. Provisional 2026-11-09 (Claude's first stab, Sean to refine): Use the drafted flows in `experience/ia/apple-tv.md`: keep the top tab bar, keep the new All libraries entry, and test the bar with six or more libraries. |
| APL-023 | Design: iPhone and iPad information architecture | design | P0 | 1 | M | DS foundations | D6 | Tab and sidebar models approved, incl. Stage Manager sizes. |
| APL-024 | Design: Mac information architecture, menus and shortcuts | design | P1 | 3 | M | APL-023 | — | Window model, full menu map and shortcut list approved. |
| APL-025 | Consume generated Swift tokens in DesignSystem module | feature | P0 | 1 | S | DS token build | A9 | No hard-coded colours, sizes or durations in app code (lint enforced). |
| APL-026 | Build core components in SwiftUI (buttons, fields, sheets, toasts…) | feature | P0 | 1 | L | APL-025 | A9 | Core component set matches DS inventory; snapshot tests per state. |
| APL-027 | Build media components (poster card, rail, hero, episode row) | feature | P0 | 1 | L | APL-026 | D5 | Components render all variants; rails virtualize 1,000+ items smoothly. |
| APL-028 | Implement tvOS focus styles and focus memory per rail | feature | P0 | 2 | M | APL-027 | D5 | Focus look matches spec; returning to a rail restores last item. |
| APL-029 | Implement motion tokens with reduced-motion variants | feature | P0 | 1 | S | APL-025 | D5 | Every animation has a reduced variant; toggling Reduce Motion swaps them. |
| APL-030 | Apply server-provided artwork palettes to screens | feature | P1 | 2 | S | SRV palette metadata | A11 | Details and player backgrounds use title palette with contrast ≥ 4.5:1. |
| APL-031 | Set up component snapshot test harness | test | P0 | 1 | S | APL-026 | — | Snapshots cover light/dark, Dynamic Type XS–AX5, TV focus states. |

### Epic APL-E04 — Pairing, sign-in and profiles
Goal: a device is paired and on the right profile in under 60 seconds, with no typing on the TV.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-032 | Design: pairing, sign-in and onboarding flows | design | P0 | 1 | M | APL-022 | J3 | Flows for TV device code, QR, local discovery and phone approval approved. |
| APL-033 | Discover local servers via Bonjour (multicast entitlement) | feature | P0 | 2 | M | APL-009 | J3, D10 | Servers on the LAN appear in ≤ 3 s; works without internet. |
| APL-034 | Pair Apple TV with device code and QR | feature | P0 | 2 | M | SRV device-code auth | J3, A7 | TV shows code + QR; approval on phone completes pairing in ≤ 60 s. |
| APL-035 | Approve a device from iPhone (scan QR) | feature | P0 | 3 | S | APL-034 | J3 | Scanning the QR on iPhone approves the TV after confirming the profile. |
| APL-036 | Sign in with passkey on iPhone, iPad, Mac | feature | P0 | 2 | M | SRV passkeys | A7 | Passkey sign-in works with iCloud Keychain and a hardware key. |
| APL-037 | Sign in with OIDC (external identity provider) | feature | P1 | 2 | S | SRV OIDC | A7 | `ASWebAuthenticationSession` flow completes with a test provider. |
| APL-038 | Build profile picker with PIN entry | feature | P0 | 2 | M | APL-027 | J4, J10 | Last profile remembered; PIN entry works with remote and touch. |
| APL-039 | Enforce child profile limits in UI | feature | P1 | 2 | M | APL-038, SRV ratings | J10 | No content above the ceiling appears in rails, search, artwork or deep links. |
| APL-040 | Accept invites via universal link | feature | P0 | 3 | M | APL-101, SRV invites | J6, D12 | Invite link opens app (or App Store), creates guest profile, first play in ≤ 3 min. |

### Epic APL-E05 — Home, library and details
Goal: the everyday loop is instant, beautiful and in the user's control.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-041 | Design: home, library and details screens for TV and iPhone | design | P0 | 1 | L | APL-022, APL-023 | J4 | All states designed (loading, cached, empty, error, offline, child). |
| APL-042 | Build home screen with rails and hero | feature | P0 | 2 | M | APL-027 | J4, D5 | Home renders from cache in ≤ 1.2 s on Apple TV 4K. |
| APL-043 | Cache-first loading from the offline database | feature | P0 | 2 | M | CORE offline DB | J4, D5 | Home and library show cached data instantly, then refresh without layout jumps. |
| APL-044 | Let users pin, hide and reorder rails and libraries | feature | P0 | 2 | M | APL-042, SRV profile prefs | D6 | Changes sync across the profile's devices. |
| APL-045 | Show Continue Watching and Next Up correctly | feature | P0 | 2 | S | CORE sync | J4, D8 | Matches server state after offline use; never shows finished items. |
| APL-046 | Build library grid with sort, filter and jump-to-letter | feature | P0 | 2 | M | APL-027 | J4 | 50,000-item library scrolls at 60 fps on Apple TV 4K. |
| APL-047 | Build details pages (movie, show, season, episode) | feature | P0 | 2 | L | APL-027 | J4 | Shows versions, languages, cast, related; Resume/Restart work. |
| APL-048 | Support multiple versions of one title | feature | P1 | 2 | S | APL-047 | D1 | User can pick a version; app suggests the best for this device. |
| APL-049 | Play trailers from details | feature | P2 | 3 | S | APL-047 | — | Local or linked trailer plays in the player. |

### Epic APL-E06 — Search
Goal: fast, typo-tolerant search including voice on Apple TV.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-050 | Design: search on TV (keyboard + dictation) and touch | design | P1 | 2 | S | APL-022 | J14 | Approved designs incl. empty and no-results states. |
| APL-051 | Build search with grouped results | feature | P1 | 2 | M | SRV search, APL-027 | J14 | First results ≤ 150 ms on LAN; grouped by type. |
| APL-052 | Support Siri dictation and recent searches on TV | feature | P1 | 2 | S | APL-051 | J14 | Dictation fills the query; recent searches shown per profile. |

### Epic APL-E07 — Playback engines
Goal: Infuse-level playback through native engines.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-053 | Define PlaybackEngine protocol and engine selector | feature | P0 | 2 | M | CORE playback decision | A1 | Core decision chooses engine per item; engines are swappable in tests. |
| APL-054 | Build AVPlayerEngine for server HLS and native files | feature | P0 | 2 | L | APL-053, APL-002 | D1, D2 | Reference library HLS items play with correct HDR mode and audio. |
| APL-055 | Build NativePipelineEngine (FFmpeg demux → VideoToolbox → display layer) | feature | P0 | 2 | XL | APL-001 | D1, D2 | Split into demux, decode, render, A/V sync, seek tickets before work starts. |
| APL-056 | Build MPVEngine fallback via MPVKit | feature | P1 | 2 | M | APL-005 | D1 | Codecs without hardware decode play locally instead of transcoding. |
| APL-057 | Probe device capabilities and report to core | feature | P0 | 2 | M | APL-053 | D1, D2, D3 | Profile lists HDR modes, hardware codecs, audio route, channels; refreshes on display or route change. |
| APL-058 | Match frame rate and dynamic range on Apple TV | feature | P0 | 2 | M | APL-055 | D3 | Display switches before first frame; honours Match Content settings. |
| APL-059 | Handle audio paths (E-AC-3 Atmos, TrueHD and DTS to PCM) | feature | P0 | 2 | M | APL-055, APL-011 | D3 | Each path produces the expected output on the lab receiver; stream panel names it. |
| APL-060 | Add Dolby MAT output for TrueHD Atmos (if licensed) | feature | P2 | 5 | L | APL-011 | D3 | Receiver shows Dolby Atmos for TrueHD Atmos sources. |
| APL-061 | Configure audio session, interruptions and route changes | feature | P0 | 2 | S | APL-054 | J8 | Calls, AirPods and HDMI changes pause/resume correctly. |
| APL-062 | Fall back gracefully when an engine fails mid-play | feature | P0 | 2 | M | APL-053 | D4 | Engine failure retries with next engine or server transcode and tells the user why. |
| APL-130 | Build the output service (frame rate, dynamic range, audio route) | feature | P0 | 2 | M | APL-053 | D3, J5 | One module owns display and audio-route changes; display is restored after stop, error or early exit in 100% of lab runs. |

### Epic APL-E08 — Player experience
Goal: a quiet, transparent player that explains every quality change.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-063 | Design: player chrome for TV, touch and Mac | design | P0 | 1 | L | DS player components | J4, J5 | Approved designs for all three, incl. stream panel and errors. |
| APL-064 | Build player chrome and transport controls per form factor | feature | P0 | 2 | L | APL-054, APL-063 | J4 | Siri Remote, touch and keyboard controls all work as specified. |
| APL-065 | Build trickplay scrubber with thumbnails | feature | P0 | 2 | M | SRV trickplay | J4 | Thumbnails track scrub position within 100 ms. |
| APL-066 | Build stream details panel ("what is happening") | feature | P0 | 2 | M | APL-057 | J5, D4 | Shows codec, HDR/DV profile, frame rate, display mode, audio path, play method and reason. |
| APL-067 | Show skip intro, skip credits and up next | feature | P0 | 2 | M | SRV media segments | J4 | Overlays appear at server markers; up next countdown can be cancelled. |
| APL-068 | Save progress instantly and on every exit path | feature | P0 | 2 | S | CORE sync | D8 | Force-quit, crash and offline cases all keep progress within 5 s. |
| APL-069 | Add Picture in Picture on all form factors | feature | P1 | 3 | M | APL-054 | — | PiP works on iPhone, iPad, Apple TV and Mac with both main engines. |
| APL-070 | Add "Report a problem" with diagnostics bundle | feature | P0 | 2 | M | CORE diagnostics | J12, D4, D17 | User previews bundle contents before sending to their server admin. |

### Epic APL-E09 — Subtitles and audio tracks
Goal: every subtitle type renders natively; choices are remembered.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-071 | Design: track pickers and subtitle style settings | design | P0 | 1 | S | APL-063 | J9 | Approved; labels show language, forced, SDH, commentary, codec. |
| APL-072 | Build shared subtitle overlay (text, ASS via libass, PGS bitmaps) | feature | P0 | 2 | L | APL-004 | J9, D7 | Reference subtitle set renders correctly on all engines with no server burn-in. |
| APL-073 | Build audio and subtitle pickers | feature | P0 | 2 | M | APL-071 | J9 | Switching tracks takes ≤ 1 s without restarting playback where the engine allows. |
| APL-074 | Remember track choices per show and per profile | feature | P0 | 2 | S | CORE preferences | J9 | Next episode uses the same languages automatically. |
| APL-075 | Respect system caption style (MediaAccessibility) | feature | P0 | 2 | S | APL-072 | D7, P10 | Changing system caption settings changes our text subtitles. |
| APL-076 | Search and download subtitles from the server | feature | P1 | 3 | S | SRV subtitle search | J9 | Online subtitle results appear in picker and load in ≤ 3 s. |
| APL-077 | Adjust subtitle and audio sync offset | feature | P1 | 3 | S | APL-072 | J9 | Offset in 50 ms steps; saved per item. |

### Epic APL-E10 — Downloads and offline (iPhone, iPad, Mac)
Goal: downloads finish or explain why; offline progress is never lost.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-078 | Design: downloads, rules and storage screens | design | P0 | 2 | M | APL-023 | J7, D15 | All states designed: queued, waiting for server, paused, failed with reason. |
| APL-079 | Execute core download jobs with background URLSession | feature | P0 | 3 | L | CORE download manager | J7, D15 | Downloads continue with app closed; resume after network loss. |
| APL-080 | Add download rules ("next 3 unwatched, keep updated") | feature | P0 | 3 | M | APL-079 | J7, D15 | New episodes download automatically on Wi-Fi; watched ones clean up if enabled. |
| APL-081 | Choose download quality with size estimates | feature | P0 | 3 | S | SRV transcode-for-download | J7 | Size estimate within 15% of actual. |
| APL-082 | Play downloaded files offline with full engine support | feature | P0 | 3 | S | APL-055 | J7 | Airplane-mode test passes for the reference library. |
| APL-083 | Sync offline progress when back online | test | P0 | 3 | S | CORE sync | J7, D8 | Airplane-mode watch on two devices merges correctly. |
| APL-084 | Let Mac users choose a download folder | feature | P2 | 4 | S | APL-079 | — | Folder choice persists with security-scoped bookmark. |

### Epic APL-E11 — Music mode and CarPlay
Goal: a dedicated music experience, including the car.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-085 | Design: music mode for TV, iPhone, iPad, Mac | design | P1 | 2 | L | DS music components | J8, D16 | Home, album, artist, playlist, queue and now playing approved. |
| APL-086 | Build music mode browse and now playing | feature | P1 | 3 | L | APL-085 | J8, D16 | Album plays gapless; queue editing works. |
| APL-087 | Build gapless audio playback with ReplayGain | feature | P1 | 3 | M | APL-086 | J8, D16 | No audible gap on reference gapless albums; ReplayGain track/album modes. |
| APL-088 | Add mini-player and lock-screen Now Playing | feature | P1 | 3 | M | APL-086 | J8 | Artwork and controls on lock screen, Control Center, AirPods. |
| APL-089 | Request CarPlay audio entitlement | decision | P1 | 2 | S | APL-006 | J8 | Entitlement granted or request status tracked. |
| APL-090 | Build CarPlay audio app | feature | P1 | 3 | M | APL-089, APL-086 | J8 | Recently played, playlists, albums, artists, downloads work in CarPlay simulator and a real car. |
| APL-091 | Download playlists and albums for offline music | feature | P1 | 3 | S | APL-080 | J8, D15 | Rule-based offline music like video downloads. |

### Epic APL-E12 — Casting, AirPlay and hand-off
Goal: move playback between screens in under 3 seconds.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-092 | Support AirPlay video and audio | feature | P0 | 3 | S | APL-054 | J13 | Route picker works; resumes at same position on the AirPlay device. |
| APL-093 | Cast to Google Cast devices from iPhone and iPad | feature | P1 | 3 | M | WEB cast receiver | J13 | Casting works to Google TV Streamer and Chromecast; phone becomes remote. |
| APL-094 | Hand off playback to our other apps ("Play on…") | feature | P1 | 3 | M | SRV session commands | J13 | Target device resumes within 3 s at the same second. |
| APL-095 | Use the phone as a remote for a TV session | feature | P1 | 3 | M | APL-094 | J13 | Play/pause, seek, tracks control the TV with ≤ 300 ms delay on LAN. |
| APL-096 | Support Apple Handoff between iPhone, iPad and Mac | feature | P2 | 4 | S | APL-094 | J13 | "Continue on Mac" appears in the Dock. |

### Epic APL-E13 — OS integrations
Goal: the app feels at home on each Apple platform.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-097 | Build Top Shelf extension (Continue Watching, Recently Added) | feature | P0 | 2 | M | APL-045 | D5 | Top Shelf shows items and deep-links into playback. |
| APL-098 | Build Continue Watching widget | feature | P2 | 3 | M | APL-045 | — | Widget updates within 15 min of progress changes. |
| APL-099 | Add App Intents and Siri phrases | feature | P2 | 3 | M | APL-053 | J14 | "Play the next episode of X" works on iPhone and Apple TV. |
| APL-100 | Index library items in Spotlight | feature | P2 | 4 | S | CORE offline DB | J14 | Searching a title in Spotlight opens its details page. |
| APL-101 | Support universal links and the custom URL scheme | feature | P0 | 2 | M | CLD smart links | J6, J3 | Invite, pairing and item links open the right screen or the App Store. |
| APL-131 | Feed Top Shelf, widgets, CarPlay and Siri from the core media-browse API | feature | P0 | 2 | M | CORE media-browse API | J8, J14 | Every integration reads one tree + search + now-playing API; no integration has its own server calls. |

### Epic APL-E14 — Mac app
Goal: a real Mac app with windows, menus and keyboard control.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-102 | Build Mac window model (library + player windows) | feature | P0 | 4 | M | APL-024 | — | Multiple windows; state restores on relaunch. |
| APL-103 | Build full menu bar and keyboard shortcuts | feature | P0 | 4 | M | APL-024 | P10 | Every player action has a menu item and shortcut; cheatsheet on ⌘/. |
| APL-104 | Support EDR output on XDR and HDR displays | feature | P0 | 4 | S | APL-055 | D2 | HDR10 and DV titles show extended range on MacBook Pro XDR. |
| APL-105 | Play local files by drag and drop without a server | feature | P1 | 4 | M | APL-055 | D1 | Dropped MKV plays with full engine features and no server. |
| APL-106 | Add menu-bar mini-player for music | feature | P2 | 4 | S | APL-086 | J8 | Music controls in menu bar extra. |
| APL-107 | Ship notarized direct-download build alongside Mac App Store | infra | P1 | 4 | M | APL-006 | — | Notarized DMG builds in CI; auto-update via Sparkle. |
| APL-108 | Add 10-foot mode for Mac connected to a TV | feature | P2 | 4 | M | APL-028 | D5 | Mac app shows TV layout with remote/keyboard focus. |

### Epic APL-E15 — Accessibility
Goal: full VoiceOver and system accessibility support on all four form factors.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-109 | Add VoiceOver labels, values and hints to every component | feature | P0 | 2 | M | APL-026 | P10 | Accessibility audit finds no unlabeled controls. |
| APL-110 | Make rails and grids announce position on Apple TV | feature | P0 | 2 | S | APL-028 | P10 | "Row: Continue Watching, 3 of 12" read on focus. |
| APL-111 | Support Dynamic Type, Bold Text, Increase Contrast | feature | P0 | 3 | M | APL-026 | P10 | Layouts hold at AX5 without truncating key actions. |
| APL-112 | Support Full Keyboard Access and Switch Control | feature | P1 | 4 | S | APL-103 | P10 | All flows completable without touch or pointer. |
| APL-113 | Run VoiceOver release script on all four form factors | test | P0 | 2 | S | APL-109 | P10 | Signed-off script results attached to every release. |

### Epic APL-E16 — Quality, performance and device lab
Goal: budgets enforced in CI and proven on real hardware.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-114 | Enforce performance budgets in CI | test | P0 | 2 | M | APL-018 | D5 | CI fails on start, scroll, play-start or memory regressions beyond 10%. |
| APL-115 | Automate reference-library playback runs on lab devices | test | P0 | 2 | L | QA reference library | D1, D2, D3 | Nightly report: engine, play method, display mode, drift, dropped frames per file. |
| APL-116 | Write XCUITest flows for J3, J4, J7, J9 | test | P0 | 3 | M | APL-018 | J3, J4, J7, J9 | Flows pass on iOS and tvOS simulators in CI. |
| APL-117 | Equip Apple part of the device lab | infra | P0 | 1 | S | — | — | Devices in plan §8 bought, labelled and enrolled for testing. |
| APL-118 | Run moderated usability tests on Apple TV each phase | test | P1 | 2 | M | APL-042 | J3, J4 | Report per phase with findings filed as tickets. |

### Epic APL-E17 — Distribution and store readiness
Goal: TestFlight early, App Store 1.0 at Phase 5.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-119 | Set up TestFlight groups and automated uploads | infra | P0 | 2 | S | APL-006 | — | Every main-branch build reaches internal testers. |
| APL-120 | Write App Store privacy manifest and nutrition labels | docs | P0 | 5 | S | — | D17 | Labels say "Data not collected" except opt-in crash reports. |
| APL-121 | Prepare App Review notes with a demo server | docs | P0 | 5 | S | SRV demo instance | — | Review notes and demo credentials ready; demo has only licensed content. |
| APL-122 | Publish LGPL relinking materials | docs | P0 | 5 | S | APL-021 | A8 | Materials published and linked from licence screen. |
| APL-123 | Produce store screenshots and previews per device | design | P1 | 5 | M | Brand decision | — | Screenshots for all required device sizes. |

### Epic APL-E18 — Diagnostics and privacy
Goal: users and admins can see what happened without any tracking.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-124 | Add opt-in crash reporting (self-hostable endpoint) | feature | P1 | 2 | S | CORE diagnostics | D17, A12 | Off by default; when on, reports go to the user's server or our endpoint as chosen. |
| APL-125 | Explain the local-network permission before the prompt | design | P0 | 2 | S | APL-033 | J3 | Pre-prompt screen shown once; denial path explains how to fix. |

### Epic APL-E19 — Watch together (Phase 6)
Goal: synchronized playback with friends.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-126 | Design: watch-together on Apple devices | design | P2 | 6 | M | — | J11 | Flow approved incl. SharePlay and cross-platform parties. |
| APL-127 | Build watch-together with server sync and SharePlay | feature | P2 | 6 | L | SRV watch-party | J11 | Mixed Apple and Android devices stay within 0.5 s. |

### Epic APL-E20 — Later platforms
Goal: options for later, each with a business case.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-128 | Explore Apple Vision Pro app (immersive theater) | spike | P3 | 7 | M | APL-055 | — | Prototype and business case written. |
| APL-129 | Explore standalone music app sharing modules | spike | P2 | 6 | M | APL-086 | D16 | Module split plan and effort estimate. |

### APL-E21 — Planning set v2 (2026-10-29): Apple TV
Goal: direct-play MKV through AVPlayer and handle tvOS storage, users and lab gaps.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-132 | Spike: in-process MKV → fMP4 remux into AVPlayer on tvOS | spike | P0 | 0 | M | APL-001 | J5, D1, D2, D3, engineering/surfaces/tvos.md, engineering/core/02-playback-core.md | Reference MKV (HEVC DV 8.1 + E-AC-3 JOC + PGS) plays with DV badge, MAT/Atmos at receiver, Match Content, seek ≤ 1 s; written pass/fail. |
| APL-133 | Build RemuxAVPlayerEngine (if APL-132 passes) | feature | P0 | 2 | L | APL-132, APL-053 | D1, D2, D3, engineering/surfaces/tvos.md | MKV files from the reference library direct-play through AVPlayer without server remux; engine and reason logged. |
| APL-134 | Treat tvOS core database and image cache as purgeable | feature | P0 | 2 | M | CORE-117, CORE-032 | D10, A4, engineering/surfaces/tvos.md | After a forced cache purge the app starts, rebuilds Home from server in ≤ 2.5 s on LAN, and loses no synced progress. |
| APL-135 | Spike: AVPlayer media over self-signed LAN TLS vs A6 certificate | spike | P1 | 0 | S | SRV-180, SRV-121 | A6, engineering/surfaces/tvos.md | Written result for both cert types on tvOS and iOS, with the chosen default. |
| APL-136 | Map tvOS users to profiles with user-management entitlement | feature | P1 | 2 | M | APL-038, CORE-125 | J10, GP-3, engineering/surfaces/tvos.md | When a mapped tvOS user is active, the profile picker is skipped and that user's keychain is used. |
| APL-137 | Build APAC re-render path for TrueHD Atmos (if cleared) | feature | P2 | 5 | L | PGM-038, APL-059 | D3, engineering/surfaces/tvos.md | TrueHD Atmos test files reach the lab receiver as Atmos via MAT; stream panel names the path. |
| APL-138 | Add Apple TV 4K 4th gen and HDR10+ TV to the lab | infra | P0 | 1 | S | APL-117 | engineering/surfaces/tvos.md | Devices on the lab network and in the automated playback run. |

### APL-E22 — Planning set v2 (2026-10-29): iPhone and iPad
Goal: discovery without the multicast entitlement, store-policy fixes, and iPad window and keyboard behaviour.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-139 | Browse own Bonjour type with NSBonjourServices (no entitlement) | feature | P0 | 2 | S | APL-009 | J3, GP-1, engineering/surfaces/ios.md | Our servers appear in ≤ 3 s on iOS without the multicast entitlement; Info.plist lists every type used. |
| APL-140 | Local-network denied recovery screen with manual address | design | P0 | 2 | S | APL-125 | D4, GP-1, engineering/surfaces/ios.md | With permission denied, the app explains the cause in one sentence and offers Settings, manual address and cloud directory. |
| APL-141 | Evaluate BGContinuedProcessingTask for user-started downloads | spike | P1 | 3 | S | APL-079 | J7, D15, engineering/surfaces/ios.md | Written result: fit, limits and whether it replaces or complements background URLSession. |
| APL-142 | In-app account deletion path for accounts the app creates | feature | P1 | 3 | S | SRV-030 | A4, engineering/surfaces/ios.md | Any account created from the app can be deleted from the app; App Review 5.1.1 checklist passes. |
| APL-143 | Battery and thermal budget test for local and software-decoded playback | test | P1 | 3 | S | APL-115 | D1, engineering/surfaces/ios.md | Lab run records battery per hour for HEVC hardware and TrueHD software decode; CI flags > 10% regressions. |
| APL-144 | Snapshot tests for iPad window sizes incl. free-form and 1/3 width | test | P0 | 3 | S | APL-031 | D6, engineering/surfaces/ipados.md | Every key screen has snapshots at 1/3, 1/2, 2/3, full and two free-form sizes; no clipped actions. |
| APL-145 | Keyboard focus groups across sidebar, grid and player on iPad | feature | P1 | 3 | M | APL-028 | GP-4, GP-8, engineering/surfaces/ipados.md | Tab moves between areas, arrows within; Full Keyboard Access completes J4 without touch. |
| APL-146 | Player on external display via second window scene | feature | P2 | 3 | M | APL-064 | J4, engineering/surfaces/ipados.md | Player renders on an external monitor while controls stay on the iPad; stream panel states external-display limits. |
| APL-147 | Per-device family/child mode keeping the profile picker | feature | P1 | 3 | S | APL-038 | J10, GP-3, engineering/surfaces/ipados.md | A device set to family mode shows the picker on launch and requires the PIN to leave a child profile. |
| APL-148 | Ship and verify the iPad build on Apple Vision Pro ("Designed for iPad") | infra | P2 | 3 | S | APL-013, APL-055 | APL-128, engineering/surfaces/ipados.md, engineering/surfaces/tier-3-platforms.md | App installs and plays on visionOS as a "Designed for iPad" app; golden path completes on Vision Pro; known gaps logged. |

### APL-E23 — Planning set v2 (2026-10-29): Mac
Goal: HDR, passthrough and two distribution flavours work on the Mac.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-149 | Spike: AC-3/E-AC-3 passthrough over HDMI on Apple silicon | spike | P2 | 4 | S | APL-061 | D3, engineering/surfaces/macos.md | Written result on M1 and M3 Mac mini to the lab receiver; passthrough either confirmed or dropped. |
| APL-150 | MPVEngine on macOS via OpenGL render API with PQ + EDR layer | feature | P1 | 4 | M | APL-005 | D2, D-3, engineering/surfaces/macos.md | HDR10 file shows EDR highlights through MPVEngine on an XDR display; no private APIs. |
| APL-151 | Re-probe and re-render when a window moves between HDR and SDR screens | feature | P1 | 4 | S | APL-104 | D2, engineering/surfaces/macos.md | Moving the player window between screens keeps playback and switches EDR/tone-map within 500 ms. |
| APL-152 | Run the same CI suite on App Store and direct Mac builds | test | P0 | 4 | S | APL-107 | engineering/surfaces/macos.md | Both flavours build and pass all tests on every merge. |

### APL-E24 — Planning set v2 (2026-10-29): AirPlay and admin actions
Goal: AirPlay re-decides for the receiver, and owners act on alerts from the notification.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-153 | Receiver capability profile and re-decision on AirPlay route change | feature | P1 | 3 | S | APL-092, CORE-040 | J13, engineering/surfaces/airplay.md | Picking an AirPlay route triggers a new core decision for the receiver; stream note shown on the phone. |
| APL-154 | Admin quick actions from push (approve device, apply fix) | feature | P1 | 3 | M | CLD-050, SRV-152 | J3, J12, experience/05-roles-and-server-journeys.md | Approve and one-tap fix complete from the notification without opening the console. |

### APL-E25 — Spike findings (2026-11-04): runtime and LAN TLS

Goal: carry the APL-003 and APL-135 findings to real devices and the real app.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| APL-155 | Repeat the APL-003 stall and snapshot checks on real hardware | test | P0 | 1 | S | APL-003, PGM-049 | spikes/core-runtime/RESULT.md | Stall and snapshot cost recorded on an Apple TV and an iPhone. |
| APL-156 | Pinned loopback proxy for owners who decline the certificate helper | feature | P1 | 2 | M | APL-135 | spikes/lan-tls/RESULT.md | Self-signed servers play on iOS and tvOS with the certificate pinned; AirPlay behaviour recorded. |
| APL-157 | Test AVPlayer with a public-CA certificate on devices | test | P0 | 1 | S | APL-135, PGM-049 | spikes/lan-tls/RESULT.md | A real public certificate plays on an Apple TV and an iPhone with no extra code. |
| APL-158 | Own the dynamic mpv frameworks | infra | P1 | 2 | M | APL-005, PGM-010 | spikes/mpv-apple/RESULT.md | Re-link step or source build chosen; every framework is dynamic, with a checked FFmpeg licence version. |
| APL-159 | Test profile 5 through `AVPlayerLayer` and the video output | test | P0 | 1 | S | PGM-049 | spikes/colour-scenarios/RESULT.md | Written result for both routes on a real screen; the video output returned unreshaped frames on macOS. |
| APL-160 | Map overlays correctly over HDR on Apple | test | P1 | 2 | S | APL-001 | spikes/colour-scenarios/RESULT.md | UI and subtitles show at SDR reference white over PQ and HLG on a device. |
