# Program plan

_Status: recommendation for Sean's review. Nothing here is built yet._
_Inputs: [tech-stack evaluation](../docs/tech-stack-evaluation.md), [design-system evaluation](../design-system/evaluation.md), [competitive research](../research/competitive/), [teardowns](../research/teardown/), [roles](../docs/01-user-roles-and-personas.md), [journeys](../docs/02-user-journeys.md), [experience deltas](../docs/03-experience-deltas.md)._

## 1. The answer first

Build **one product family** on **one shared core**, with **native video on every screen**.

- A **self-hosted server** in Rust. It owns the library, the users and the truth.
- A **shared Rust core** that every app links. It holds the API client, sync, offline storage, downloads and the "can this device play this file?" logic.
- **Three native app families** for the screens where playback quality matters most:
  - **Apple**: SwiftUI for iPhone, iPad, Apple TV and Mac.
  - **Android**: Jetpack Compose for phones, tablets, Android TV, Google TV and Fire TV.
  - **Web**: one SolidJS app for browsers, LG webOS and Samsung Tizen TVs, and the Windows and Linux desktop (inside a Tauri shell over a native mpv video layer).
- **One design system** built by us: shared design values (tokens) in one file, generated into Swift, Kotlin and CSS. Behavior borrowed from free libraries. Look and motion are our own.
- **Optional cloud services** that make life easier but are never required: server directory, remote-access relay, push notifications, invite links.

**Why this shape.** Every big flaw we found traces back to one mistake: letting a web UI own the video.
That blocks HDR, Dolby Vision, refresh-rate switching and lossless audio.
Our rule is the reverse. The platform's native engine always owns the video. The UI is a layer on top.

## 2. The apps we will build

| # | App / component | Platforms | UI tech | Playback engine | Plan | Backlog prefix |
|---|---|---|---|---|---|---|
| 1 | **Server** (+ admin console inside the web app) | Windows, macOS, Linux, Docker, NAS | Admin UI = web app | FFmpeg process for transcode/remux | [plans/01-server.md](01-server.md) | `SRV` |
| 2 | **Shared core** | Linked into every app and the server | — | Playback-decision logic, subtitle prep | [plans/02-shared-core.md](02-shared-core.md) | `CORE` |
| 3 | **Web app** (browser) + **TV web** (webOS, Tizen, Fire TV Vega OS) | Chrome, Safari, Firefox, Edge; LG 2021+, Samsung 2021+; Fire TV devices on Vega OS | SolidJS + TypeScript | Browser/TV `<video>` + server remux/transcode | [plans/03-web-and-tv-web.md](03-web-and-tv-web.md) | `WEB`, `TVW` |
| 4 | **Desktop app** (Windows, Linux) | Windows 10/11, major Linux distros (Flatpak, AppImage, deb/rpm) | SolidJS in Tauri v2 | libmpv `gpu-next`, own native surface | [plans/04-desktop-windows-linux.md](04-desktop-windows-linux.md) | `DSK` |
| 5 | **Apple apps** (iOS, iPadOS, tvOS, macOS) | iOS/iPadOS 17+, tvOS 17+, macOS 14+ | SwiftUI | Custom FFmpeg-demux → VideoToolbox pipeline + AVPlayer; MPVKit (LGPL) fallback | [plans/05-apple.md](05-apple.md) | `APL` |
| 6 | **Android apps** (phone, tablet, Android TV, Google TV, Fire TV) | Android 8+ (TV), Android 9+ (mobile) | Jetpack Compose + Compose for TV | Media3/ExoPlayer; libmpv (LGPL) fallback | [plans/06-android.md](06-android.md) | `AND` |
| 7 | **Design system** | All of the above | Tokens → Swift, Kotlin, CSS | — | [plans/07-design-system.md](07-design-system.md) | `DS` |
| 8 | **Cloud services** (optional) | Hosted by us | Minimal web pages | Relay only (no media stored) | [plans/08-cloud-services.md](08-cloud-services.md) | `CLD` |

**macOS** uses the Apple family (SwiftUI), not the Tauri desktop app. That gives Mac users native HDR (EDR), AirPlay and the best accessibility.
**Windows and Linux** share the web UI in Tauri. If the Phase 0 spike fails, the fallback is a Qt 6/QML shell over the same Rust core and mpv layer.

### Music

Music ships first as a **dedicated mode** in every app (its own home, player and queue), not a tab.
A **standalone music app** (Plexamp-class) follows in the "Should" phase. It reuses the same core, server and design system.
Reason: research shows music users want a dedicated experience (D16), but the shared core makes a second app cheap once the first is solid.

### Fire TV is two platforms

Amazon's older Fire TV devices run Fire OS (Android), so the Android app covers them.
Newer devices run **Vega OS** (launched 2025), which accepts only React Native or web apps ([mobile-tv teardown](../research/teardown/mobile-tv.md)).
We cover Vega with the TV-web package of the Solid app, in Phase 5 alongside webOS and Tizen. Its playback limits get the same per-model capability probes.

### Later or optional platforms

Roku (BrightScript), Xbox, very low-end TVs (Lightning renderer), Apple Vision Pro, CarPlay/Android Auto beyond audio.
Each needs a business case first. Tracked as "Later" epics only.

## 3. Decisions that tie the plans together

These are settled for planning. Each one points to its full reasoning.

| # | Decision | Detail |
|---|---|---|
| A1 | Native engine owns video; UI overlays it | Tech-stack ADR 1 |
| A2 | One Rust core via UniFFI (Swift, Kotlin), in-process for Tauri, WebAssembly for selected web modules | Tech-stack ADR 9 |
| A3 | REST + OpenAPI + WebSocket events; clients generated from the spec | Tech-stack ADR 14 |
| A4 | Server is the source of truth; cloud is optional | Experience deltas D10 |
| A5 | Sync = event log with hybrid logical clocks (time stamps that stay ordered across devices) and per-field merge rules | Tech-stack ADR 17 |
| A6 | Remote access = port mapping + our DNS name and TLS → peer-to-peer QUIC hole punching (iroh) → relay | Tech-stack ADR 16 |
| A7 | Sign-in = passkeys + OIDC (bring your own identity provider) + device code for TVs | Tech-stack ADR 18 |
| A8 | Only LGPL builds of mpv and FFmpeg ship inside apps | Tech-stack §7 |
| A9 | Design tokens in the W3C token format, built per platform; headless behavior per stack; our own visual layer | Design-system §9 |
| A10 | Behavior layer per stack: **Ark UI (Zag.js)** for Solid web; SwiftUI native controls; Compose + Compose for TV; **Norigin Spatial Navigation** for TV web focus | Design-system §6 (Solid row reconciled here: the DS report favoured React Aria for a React web stack; the stack decision chose Solid, so Ark UI is the match) |
| A11 | Artwork-derived colour computed once on the server (Material Color Utilities) and sent with metadata | Design-system §1 |
| A12 | No telemetry unless opted in; diagnostics are a bundle the user chooses to send | Delta D17 |
| A13 | A published "free forever" charter before launch | Delta D9 |

### Open decisions for Sean

_Decided 2026-11-03: Q1 is open core. Funding, start date, tiers and Vega timing are also settled. See [product/00 §12.0](../product/00-product-plan.md#120-decision-log)._

These change scope or licensing. They are tickets in [backlog/00-index.md](../backlog/00-index.md) under "Decisions".

1. **Business model**: open source, open core, or proprietary? (Changes GPL/LGPL options, metadata licences, community strategy.) Options are in [major-players §4](../research/competitive/major-players.md).
2. **Product name and brand direction.** Blocks app-store listings and the design-system visual layer, not engineering.
3. **Dolby licensing route** for Atmos-over-MAT on Apple TV and for using "Dolby Vision" in marketing.
4. **TMDB commercial licence** before any paid launch.
5. **v1 includes music mode?** Recommended yes, as a mode; standalone app later.

## 4. Phases

Phases follow two rules. Prove the hardest playback paths first. Then ship where most people watch: TVs, then phones, then desktop.

| Phase | Name | Scope | Exit test | Rough length |
|---|---|---|---|---|
| **0** | **Spikes + foundations** | Five technical spikes (desktop overlay, tvOS pipeline, Media3 matrix, UniFFI hello-world, server scan + remux). Design direction, token pipeline, brand exploration. Decisions 1–5 above. | Every spike has a pass/fail result. Token pipeline outputs Swift, Kotlin and CSS. | 6–8 weeks |
| **1** | **Server + web (alpha)** | Server MVP, shared core v0, web app in the browser, admin console, auth, remote access v1. | A household watches everything in a browser, at home and remotely. | ~4–5 months |
| **2** | **TV apps (beta)** | Apple TV and Android TV / Google TV / Fire TV apps. | DV, HDR10, frame-rate match and passthrough pass the device test matrix. | ~4 months (overlaps 1) |
| **3** | **Mobile (beta)** | iPhone/iPad and Android phone/tablet. Downloads, PiP, casting, background audio. | Offline downloads and sync survive airplane-mode tests. | ~3–4 months |
| **4** | **Desktop** | Windows and Linux (Tauri), macOS (SwiftUI). 10-foot HTPC mode. | HDR10 output, refresh switching, passthrough on Windows. | ~3 months |
| **5** | **TV web + v1.0 launch** | webOS, Tizen and Fire TV Vega OS packages. Migration importers. Launch hardening. | Runs smoothly on 2021+ TVs. Public 1.0. | ~3 months |
| **6** | **Should-haves** | Standalone music app, federation between servers, plugin marketplace, watch-together, metadata power tools. | Per-epic exit tests. | ongoing |
| **7** | **Later** | Live TV/DVR, Roku, Xbox, Vision Pro. | Business case per item. | — |

Phases 1–3 overlap: server and TV teams start together once Phase 0 passes.
**Realistic path to a public 1.0: about 18–22 months** with the team below. That was the full-team case. The team is now Sean and Claude (product/00 DR-47), so this estimate no longer applies.

## 5. Team shape (for planning, not hiring advice)

_Superseded 2026-11-03: the dev team is Sean and Claude (product/00 DR-47). The table shows the skills the work needs, not a hiring plan._

| Group | People at peak | Notes |
|---|---|---|
| Server + core (Rust) | 4–5 | Includes one media/FFmpeg specialist and one networking specialist |
| Apple (Swift) | 3 | One playback-pipeline specialist |
| Android (Kotlin) | 3 | One playback/Media3 specialist, device-lab owner |
| Web + desktop + TV web (Solid, TypeScript, Tauri) | 3–4 | One TV-web performance specialist |
| Design (product + design system) | 3–4 | Product designer ×2, DS designer, motion/brand |
| QA + device lab | 2 | Owns the device test matrix (see §7) |
| Product / program | 1–2 | |
| **Total** | **~19–23** | Design-system build alone ≈ 260–300 person-weeks across three UI stacks (DS report: ~177 pw for one stack + web TV, +40–60 per extra stack) |

## 6. Design plan (whole product)

Design work runs one phase ahead of engineering for each app.

### 6.1 Experience principles

1. **Play it as it was made.** Keep the best the device can carry. Changes are recorded and explained in the stream details panel, and are presented only if a stream fails to play ([DR-55](../product/00-product-plan.md#120-decision-log)).
2. **Your library comes first.** Users control navigation. No outside content unless they ask.
3. **Two surfaces.** A calm "watch" surface with no jargon; a powerful "manage" surface for admins.
4. **Remote-first on TV.** Every screen works with four arrows, OK and Back. Focus is always visible and never lost.
5. **Fast is a feature.** Show cached content instantly, then refresh. Budgets are in each plan.
6. **Explain, then fix.** Every error says what happened in plain words and offers the fix.
7. **Accessible everywhere, including TV.** Screen readers, captions, large text, reduced motion.
8. **Artwork leads.** The media is the hero; chrome steps back.

### 6.2 Design workstreams

| Workstream | Output | Phase |
|---|---|---|
| Brand and visual direction | Name, logo, type, colour, motion personality | 0 |
| Design system foundations | Tokens, type scales (handheld and 10-foot), spacing, motion, focus states, iconography | 0–1 |
| Information architecture | Navigation model per form factor (phone, tablet, TV, desktop, web), library-first rails | 0–1 |
| Core flows | Journeys J1, J3, J4, J5, J6, J9, J12 designed end to end per form factor | 1 |
| Player UX | Player chrome, track pickers, stream-details panel, trickplay scrubber, skip intro/credits, up next | 1 |
| Admin console | Setup wizard, libraries, users, invites, health/diagnostics, remote access | 1 |
| TV system | Focus model, rails, details, player OSD, search with on-screen keyboard and voice | 1–2 |
| Mobile system | Tabs, downloads, mini-player, casting, PiP | 2–3 |
| Desktop system | Window chrome, keyboard shortcuts, 10-foot HTPC mode | 3 |
| Music mode | Home, album/artist, queue, now playing, car | 2–3 |
| Research | Moderated tests per phase; device-lab usability on real TVs | every phase |

Per-app design plans live inside each app plan.

## 7. Cross-cutting engineering standards

- **Device test matrix.** A physical lab: Apple TV 4K (2022), Nvidia Shield Pro, Chromecast with Google TV / Google TV Streamer, Fire TV Stick 4K Max, LG C-series (2021, 2024), Samsung (2021, 2024), a Dolby Vision + Atmos AV receiver, Windows HDR monitor, Linux (KDE Wayland, GNOME), iPhone, Pixel, a low-end Android phone.
- **Reference media library.** A legal test-file set covering codecs, HDR formats, DV profiles 5/7/8, audio formats, subtitle types and edge cases. Owned by QA. Used by automated playback tests.
- **Performance budgets.** Cold start, home-screen render, focus latency, play-start, memory. Each plan sets its numbers. CI fails when budgets regress.
- **Accessibility.** WCAG 2.2 AA on web; platform screen readers on every app including TV; tested each release.
- **Security.** Threat model for server, remote access and invites. Third-party audit before 1.0.
- **Licensing.** Licence scanner in CI. LGPL-only check on app builds.
- **Localization.** All strings externalized from day one. Right-to-left support in the design system.
- **Observability.** Server-side diagnostics the owner can see. Client crash reports only on opt-in.

## 8. Backlog structure

The backlog is in [backlog/](../backlog/). Every app has one file. [backlog/00-index.md](../backlog/00-index.md) groups and orders everything.

**Ticket format** (one row per ticket, in a table per epic):

| Column | Meaning |
|---|---|
| ID | `<PREFIX>-<NNN>`, for example `SRV-012` |
| Title | Imperative, under 70 characters |
| Type | `spike`, `feature`, `design`, `infra`, `test`, `docs`, `decision` |
| Priority | `P0` must for its phase · `P1` should · `P2` could · `P3` later |
| Phase | 0–7 from §4 |
| Size | `S` ≤ 3 days · `M` ≤ 2 weeks · `L` ≤ 4 weeks · `XL` must be split before work starts |
| Depends on | Ticket IDs |
| Links | Journey (J*), delta (D*), or decision (A*) IDs |
| Acceptance | One or two testable sentences |

A script turns these tables into a CSV for import into GitHub Issues, Linear or Jira: [backlog/tickets.csv](../backlog/tickets.csv).
