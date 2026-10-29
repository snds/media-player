# Plan: web app (browser) and TV web (LG webOS, Samsung Tizen, Fire TV Vega OS)

_Status: plan for review. Nothing is built. Backlog: [backlog/web.md](../backlog/web.md) (prefixes `WEB` for browser and shared web code, `TVW` for webOS, Tizen and Vega OS)._
_Inputs: [program plan](00-program-plan.md), [tech-stack evaluation §1, §5, §6](../docs/tech-stack-evaluation.md), [design-system evaluation §6, §8](../design-system/evaluation.md), [mobile-tv teardown §2.7, §3](../research/teardown/mobile-tv.md), [desktop-web-server teardown](../research/teardown/desktop-web-server.md)._

## 1. The answer first

We build **one SolidJS + TypeScript web app** that runs in five shells: the browser, LG webOS, Samsung Tizen, Amazon Fire TV devices on **Vega OS**, and (see [plan 04](04-desktop-windows-linux.md)) the Windows/Linux desktop.
The browser app is the **first client we ship** (Phase 1). It also hosts the **admin console** for the server.
TV web ships in Phase 5, after the native TV apps, because webOS, Tizen and Vega are slow to test and differ by model year.

**Why Vega is here.** Amazon's newer Fire TV devices run Vega OS (launched 2025), a Linux-based system that accepts only React Native or web apps ([mobile-tv teardown §3.1](../research/teardown/mobile-tv.md)). Our Android app (plan 06) still covers Fire TV devices on Fire OS. Vega devices get the TV-web package, with the same focus engine and per-model capability probes as webOS and Tizen.

**What the teardowns taught us about TV web.**
- jellyfin-webos is a thin wrapper that loads the web UI from the server; jellyfin-tizen packages a mouse-first web app. Both suffer the most common TV complaint: focus that jumps, lags or gets lost. So our focus engine is a first-class, tested system, not an afterthought.
- jellyfin-web carries legacy jQuery beside React. We keep **one UI paradigm** (Solid) across every shell.
- Platform audio limits are real: **Samsung has no Dolby Vision and no DTS (since ~2018); LG dropped DTS around the 2020 models**; TrueHD passthrough from TV apps is generally unavailable. These come from user reports, so we **probe at runtime** and keep a per-model override table.
- Stremio is the closest prior art for "one web UI, thin per-OS shells, Rust core where it helps" ([desktop-web-server teardown](../research/teardown/desktop-web-server.md)).

Three shared pieces make one codebase work across very different screens:

1. A **focus engine** (spatial navigation) that handles D-pad, keyboard, LG's pointer remote and mouse.
2. A **player adapter** with one interface (`load / play / pause / seek / tracks / events`) and one implementation per shell: browser MSE, webOS `<video>`, Tizen AVPlay, Tauri-mpv bridge.
3. A **capability probe** per shell that tells the server what this device can really play.

The browser can't do HDR switching, Dolby Vision or audio passthrough (browser limits). So the browser app is honest about it: it asks the server for a compatible stream and says so in the stream panel. TVs, by contrast, decode in hardware and switch modes themselves, so TV web can direct-play much more.

## 2. Goals and non-goals

**Goals**
1. A browser app good enough for daily watching, at home and remotely, in Phase 1.
2. A complete admin console: setup wizard, libraries, users and invites, remote access, health and diagnostics (J1, J6, J12).
3. TV web apps on LG (webOS 6+, 2021+), Samsung (Tizen 6+, 2021+) and Fire TV Vega OS devices that feel like native TV apps: home < 2.5 s, focus moves < 100 ms.
4. One codebase. Shell-specific code lives only in adapters and build targets.
5. WCAG 2.2 AA in the browser; voice-guide support on TVs.

**Non-goals**
- HDR, Dolby Vision or audio passthrough in the browser (impossible today; we transcode or remux and explain).
- Offline downloads in the browser (Phase 6 at the earliest, via service worker, if demand exists).
- Pre-2021 TVs at launch (fallback list only; Lightning renderer is a "Later" option).
- Roku and Xbox (tracked as Later).
- A React Native app for Vega OS. We use Vega's web-app path; React Native for Vega is the fallback only if the web path fails the Phase-0 spike (S-WEB-5).

## 3. Journeys and deltas covered

| Journey / delta | Browser | TV web |
|---|---|---|
| J1 Server setup (admin console) | **Primary surface** | — |
| J2 Fix metadata | Primary surface (Phase 6) | — |
| J3 Pair a device | Approve pairing codes | Show code + QR |
| J4 Browse and play | Yes | Yes |
| J5 Enthusiast playback | Stream panel explains limits | Direct play with TV's HDR/DV |
| J6 Invite a guest | Create invites; guest landing page | Guest pairing |
| J9 Tracks | Yes, ASS via libass-wasm (JASSUB) | Yes, ASS via JASSUB where CPU allows; PGS via canvas renderer |
| J12 Diagnose | **Primary surface** (session timelines, fixes) | "Report a problem" |
| J14 Search | Yes | Yes, on-screen keyboard + voice where the platform allows |
| D4, D5, D6, D7, D8, D11, D12, D13 | see sections below | |

## 4. Design plan

### 4.1 Information architecture

**Watch surface (browser, all users)**
- Top bar: Home · Movies · Shows · Music · (user-pinned libraries) · Search · Profile.
- Library-first (D6): libraries appear in the top bar in the user's order; users can pin, hide and reorder.
- Home: Continue watching → Next up → user-ordered library rails → Recently added. No outside content.
- Details page, player, search, profile and settings.

**Manage surface (browser, admins and curators only)** — a separate area with its own navigation, never mixed into watch screens:
- Overview (health, active sessions, alerts) · Libraries · Users & invites · Devices · Remote access · Playback & transcoding · Plugins (Phase 6) · Logs & diagnostics · Server settings · Backup & migration.

**TV web (10-foot)**
- Left navigation rail (collapsed to icons, expands on focus) with Home, Search, pinned libraries, Profile. Lesson from Plex 2026: libraries are always one press away.
- Rails of posters, 2–3 rows visible, 5% overscan-safe margins, designed at 1920×1080.
- Back always goes up one level; Back on Home asks to exit.

### 4.2 Key screens and their states

Every screen is designed in **five states**: loading (skeletons from cache-first data), loaded, empty, error (with fix action), offline/unreachable server.

| Screen | Browser | TV web | Notes |
|---|---|---|---|
| Home | ✓ | ✓ | Cache-first render, then refresh |
| Library grid | ✓ (sort, filter, A–Z jump) | ✓ (A–Z jump rail) | Virtualised |
| Details (movie, show, season, episode) | ✓ | ✓ | Versions picker, audio/subtitle languages listed |
| Player | ✓ | ✓ | See 4.3 |
| Search | ✓ | ✓ with on-screen keyboard | Results grouped by type |
| Profile picker ("who's watching") | ✓ | ✓ | Kids profiles, PIN entry |
| Pairing | Approve code | Show code + QR | J3 |
| Settings (personal) | ✓ | ✓ | Subtitle style, playback quality, language |
| Admin console | ✓ | — | Wizard, dashboards, forms |
| Guest landing page | ✓ | — | Opens from invite link; smart link to apps |

### 4.3 Player chrome

- **Browser:** controls fade in on mouse move and hide after 3 s; keyboard shortcuts (space, ←/→ 10 s, J/L 10 s, ↑/↓ volume, F fullscreen, C subtitles, A audio, I stream info, `,`/`.` frame step when paused). Scrubber with trickplay thumbnails. Track picker as a side panel. Picture-in-Picture via the browser API.
- **TV web:** OSD appears on any key; D-pad left/right seeks with acceleration (10 s → 30 s → 60 s after holding); up opens tracks; down opens chapters/episodes; OK toggles pause. Skip intro / skip credits / up-next overlays take focus automatically and announce themselves.
- **Stream-details panel** (both): "Direct play / Direct stream / Transcode", with reasons from the core's decision codes, source vs delivered codec, HDR format, audio format, bitrate, dropped frames, buffer health. One press away, never in the way (persona P1).

### 4.4 Focus model (TV web, also keyboard in browser)

- **Norigin Spatial Navigation** (MIT) for geometry-based focus movement, wrapped in our own Solid primitives (`<FocusRow>`, `<FocusGrid>`, `<FocusTrap>`).
- **Rules**
  1. Focus is always visible: scale 1.06 + 3 px outline + raised tone; never colour alone.
  2. Each rail remembers its last focused item when you return to it.
  3. Moving up/down between rails keeps the column position when possible.
  4. Overlays (dialogs, track panels, skip-intro) trap focus and return it to where it was.
  5. Long lists accelerate when a key is held.
  6. LG Magic Remote: pointer hover sets focus; when the pointer hides, D-pad resumes from that item.
  7. Focus is never lost: if the focused element disappears (list refresh, item removed), focus moves to its nearest neighbour, never to `<body>`. Automated tests assert this on every screen.
- **Remote keys per platform** (mapped in one key table per shell): Back (webOS `461`, Tizen `10009`, Vega platform key events), Play/Pause/Stop/FF/RW media keys, colour keys on Samsung/LG, long-press OK for context menus, voice search hand-off where the platform exposes it. Fire TV remotes on Vega have no number pad and fewer keys, so every action must be reachable with D-pad + OK + Back + Play/Pause + Menu.
- **Browser keyboard**: the same engine powers arrow-key navigation in rails and grids; Tab order follows reading order; skip links on every page.

### 4.5 Accessibility

- Browser: WCAG 2.2 AA; Ark UI behaviour for dialogs, menus, tabs, listboxes; landmarks; live regions for toasts and player state; reduced motion; captions styling per user settings.
- TV: hook into **LG Audio Guidance** and **Samsung Voice Guide** (TTS APIs) to announce focus changes and player state; high-contrast theme; large-text mode.
- Every player control has a text label; timecodes are read in words.

### 4.6 Motion

- Tokens from the design system; transform and opacity only on TV (no layout-triggering animation).
- Focus grow 150 ms; rail scroll 200 ms ease-out; poster → details shared-element only in the browser (View Transitions API), simple crossfade on TV.
- Reduced-motion: all transitions become 0–100 ms fades.

### 4.7 Performance budgets

TV web budgets also apply to the Fire TV Stick 4K Max on Vega OS.

| Metric | Browser (mid laptop, cable) | TV web (2021 LG/Samsung mid-range) |
|---|---|---|
| JS bundle (gzipped, initial) | ≤ 180 KB | ≤ 220 KB |
| Time to home (warm cache) | ≤ 1.0 s | ≤ 2.5 s |
| Time to home (cold) | ≤ 2.0 s | ≤ 4.0 s |
| Focus move response | — | ≤ 100 ms (p95) |
| Rail scroll | 60 fps | ≥ 50 fps (p95) |
| Play start, direct play on LAN | ≤ 1.5 s | ≤ 2.0 s |
| Play start, transcode | ≤ 4 s | ≤ 4 s |
| Memory | — | ≤ 250 MB |

Budgets run in CI (Lighthouse CI for browser; a scripted device run on the TV lab nightly).

## 5. Engineering plan

### 5.1 Architecture

```
web/
  apps/
    browser/          Vite entry for browsers (watch + manage surfaces)
    tv-webos/         webOS packaging, appinfo.json, Luna service hooks
    tv-tizen/         Tizen packaging, config.xml, AVPlay adapter wiring
    tv-vega/          Vega OS web-app packaging, manifest, platform key and player wiring
    desktop/          (consumed by Tauri shell — plan 04)
  packages/
    ui/               our components on Ark UI + design tokens (CSS variables)
    focus/            Solid wrappers over Norigin spatial navigation
    player/           PlayerAdapter interface + adapters: mse, webos, avplay, tauri-mpv
    capabilities/     capability probes per shell (MediaCapabilities API, webOS/Tizen APIs)
    api/              TypeScript client generated from the server OpenAPI spec + WebSocket events
    state/            app stores (Solid signals/stores); cache-first data layer (IndexedDB)
    subtitles/        JASSUB (libass-wasm) for ASS; PGS canvas renderer; WebVTT native
    i18n/             strings, plural rules, RTL
    core-wasm/        optional loader for the Rust decision/mediainfo WASM; TS fallback
  tooling/            lint, tests, bundle budgets, TV deploy scripts
```

- **SolidJS + TypeScript + Vite**; routing with `@solidjs/router`.
- **Ark UI** (MIT, on Zag.js state machines) for accessible behaviour; our own styles via generated CSS variables (decision A10).
- **Data**: cache-first. Each screen reads IndexedDB first, renders, then refreshes from the API; WebSocket events update stores live (new items, progress from other devices).
- **Build targets** strip unused adapters and polyfills per shell so TV bundles stay small; TV builds target older Chromium (webOS 6 ≈ Chromium 79; Tizen 6 ≈ Chromium 76 — verify per year in TVW-001).

### 5.2 Playback paths

| Shell | Engine | Formats played directly | When the server helps |
|---|---|---|---|
| Browser | `<video>` + **hls.js** over MSE; native HLS in Safari | H.264, HEVC (where the browser + OS support it), AV1, VP9; AAC, Opus, AC-3/E-AC-3 where supported; HDR10/HLG on HDR displays in Chromium/Safari | Remux MKV → fMP4 HLS; transcode audio (TrueHD/DTS → AAC/E-AC-3); transcode video only if the codec is unsupported |
| webOS | Platform `<video>` (HLS or direct file URL) | HEVC, AV1 (newer), H.264; HDR10, HLG, Dolby Vision (LG), MKV direct on many models | Audio formats the TV dropped (DTS on 2020+ LG), DV profile 7 (server rewrite to 8.1) |
| Tizen | **AVPlay** (preferred) or `<video>` | HEVC, AV1 (newer), H.264; HDR10, HDR10+, HLG; **no Dolby Vision** on Samsung | **No DTS** since ~2018 → server converts DTS; DV → HDR10 base layer |
| Vega OS (Fire TV) | Platform player exposed to web apps (details confirmed in S-WEB-5) | Platform-defined: probe at runtime; expect HEVC, H.264, AV1 on newer sticks; HDR10/HDR10+/DV per model | Anything the probe reports unsupported; passthrough per model |

- Capability probes: browser `MediaCapabilities.decodingInfo` + `MediaSource.isTypeSupported`; webOS, Tizen and Vega platform info APIs plus a **per-model-year table** we maintain in `capabilities/` (probes lie on some TVs; the table overrides). The webOS row pre-sets "no DTS on webOS 5+ / 2020+" (the same rule jellyfin-web applies); the Tizen row pre-sets "no DV, no DTS".
- Probes run at every app start and when the display or audio output changes (for example a soundbar is connected), and the result is sent to the server, so decisions match the hardware actually attached.
- The probe result goes to the core `decision` (WASM if available, TS port otherwise) and to the server.
- Subtitles: WebVTT natively; ASS via JASSUB (WASM libass) in browser and on TVs with enough CPU, else server burn-in with an explanation; PGS via a canvas renderer.

### 5.3 Admin console specifics

- Same app, separate route tree under `/manage`, loaded only for admin/curator roles (code-split).
- Setup wizard (J1): first-run flow served by the server on its local address; QR for phone continuation.
- Live dashboards over WebSocket: sessions, transcodes, CPU/GPU, remote access status.
- Diagnostics (J12): session timeline view built from the core's structured session log; "one-tap fix" buttons call admin API actions.

### 5.4 TV packaging and stores

| Platform | Package | Store | Notes |
|---|---|---|---|
| LG webOS | `.ipk` via `ares-package` | LG Content Store | Developer mode for lab installs; store review needs a test account |
| Samsung Tizen | `.wgt` via Tizen Studio / CLI | Samsung Apps TV (Seller Office) | Signing needs Samsung author + distributor certificates — prepare, but signing is deferred |
| Fire TV Vega OS | Vega web-app package via Amazon's Vega SDK tooling | Amazon Appstore (Vega) | Developer-mode installs on lab devices; Amazon review; app must coexist with our Fire OS (Android) listing |

Signing is deferred by program decision. We still create the certificate placeholders, CI secrets slots and packaging scripts in Phase 4 so Phase 5 isn't blocked.

### 5.5 Testing

- Unit tests (Vitest), component tests (Solid Testing Library), end-to-end (Playwright) for browser and admin console.
- **Playback matrix tests**: reference media library × browsers (Chrome, Edge, Firefox, Safari) — automated play-start, track switch, seek.
- **TV lab**: nightly scripted runs on LG 2021/2024, Samsung 2021/2024 and a Fire TV Stick 4K Max on Vega OS, using developer mode and remote-key injection; performance budgets recorded.
- **Focus tests**: every screen has an automated "walk" test that presses every direction from every focusable element and asserts focus never lands on nothing.
- Accessibility: axe in CI; manual screen-reader passes (VoiceOver, NVDA) per release; TV voice guides per release.
- Visual regression on key screens (Playwright screenshots) per theme and form factor.

## 6. Phase-0 spikes

| Spike | Question | Pass | Fail → |
|---|---|---|---|
| **S-WEB-1** Solid on old TV web | Does a Solid rail screen meet budgets on a 2021 LG and Samsung? | Focus ≤ 100 ms p95, scroll ≥ 50 fps with 6 rails × 30 posters | Try reduced DOM (virtualised rails); else plan Lightning renderer for TV (TVW-E10) |
| **S-WEB-2** Browser direct play reach | What share of the reference library direct-plays or direct-streams in Chrome/Safari/Edge/Firefox? | ≥ 70% need no video transcode | Prioritise server remux/transcode work earlier |
| **S-WEB-3** ASS on TV | Can JASSUB render a heavy anime ASS track at 24 fps on 2021 TVs? | No dropped subtitle frames on typical tracks | Server burn-in for heavy tracks, with explanation |
| **S-WEB-4** Tizen AVPlay vs `<video>` | Which handles HDR10+ and track switching reliably? | One path passes the playback matrix | Use per-model selection in the capability table |
| **S-WEB-5** Vega OS web path | Can our Solid TV build run as a Vega web app with acceptable focus, playback and HDR? | Meets TV-web budgets on Fire TV Stick 4K Max; HEVC/HDR10 direct play works; remote keys all mapped | Build a thin React Native for Vega shell that hosts the player natively and reuses tokens; record in TVW-002 |

## 7. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Old TV browser engines vary by model year | Bugs only on some TVs | Per-model capability table; nightly lab runs; clear support list |
| Vega OS is young; web-app path and docs may change | Rework on Fire TV | S-WEB-5 gate; React Native for Vega fallback; Fire OS devices still served by the Android app |
| Focus lag and lost focus (the top web-wrapper complaint) | TV app feels cheap | Focus engine as a tested system; walk tests on every screen; budgets in CI |
| Smaller SolidJS hiring pool | Slower staffing | JSX is familiar to React developers; Solid onboarding guide |
| Browser can't match native quality | Enthusiasts disappointed in browser | Honest stream panel; push native apps; browser positioned as "everywhere" client |
| TV store review delays | Launch slips | Submit early betas; keep a sideload/dev-mode lab path |
| Admin console grows into a second product | Scope creep | Separate route tree, its own backlog epics, strict P0 list |

## 8. Milestones

| Phase | Milestone | Exit test |
|---|---|---|
| 0 | Spikes S-WEB-1..4; app skeleton; token CSS output wired | Pass/fail recorded; Storybook-style catalogue renders tokens |
| 1 | **Browser alpha + admin console** | A household watches everything in a browser, at home and remotely; J1, J4, J6, J12 pass moderated tests |
| 2–3 | Browser beta: polish, search, profiles, music mode in browser | Budgets met; WCAG AA audit passes |
| 4 | Desktop shell consumes the web app (plan 04); TV packaging scripts ready | Desktop build boots the shared UI |
| 5 | **TV web 1.0** on LG and Samsung 2021+ and Fire TV Vega OS | Budgets met on lab TVs and Vega stick; store submissions accepted |
| 6 | Metadata power tools, plugin settings UI, watch-together in browser | Per-epic exit tests |
