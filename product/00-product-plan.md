# Product plan

_Status: plan for Sean's review. Nothing is built. Written 2026-10-29._
_This file sits above the engineering set ([engineering/00](../engineering/00-engineering-plan.md)), the experience set ([experience/00](../experience/00-experience-plan.md)) and the component plans ([plans/00–08](../plans/00-program-plan.md)). It owns three things nobody else owns: **the final surface tier table** (§6), **scope by release** (§7) and **the decision register** (§12)._
_Companion files: [01-roadmap.md](01-roadmap.md) (phases, checkpoints, critical path) · [02-checklist-map.md](02-checklist-map.md) (what to tick) · [checkpoints.csv](checkpoints.csv) (tracker import)._

## 1. The answer first

We are building **one self-hosted media product that feels like Netflix on the TV, plays files like Infuse, and stays owned like Jellyfin**, on every big screen and every pocket screen.

- **Who buys it:** the family admin who runs the server (P2) and the home-theatre enthusiast (P1). **Who decides if it works:** the casual watcher on the sofa (P3) ([niche-players Part C](../research/competitive/niche-players-and-pain-points.md#part-c--jobs-to-be-done-and-user-segments)).
- **Why now:** Plex is spending trust (remote paywall, $749.99 lifetime pass, a disliked TV redesign, a 2025 breach). Jellyfin is free but uneven and lost its founding leaders in July 2026. Nobody is owned **and** polished **and** faithful on every screen ([major-players §1](../research/competitive/major-players.md#1-executive-summary)).
- **How we win:** a TV-first golden path that is identical in content on every surface, native video engines everywhere, playback that explains itself, and a written promise that free things stay free.
- **Tier decision (this file settles it):** 11 surfaces are **Tier 1** at 1.0, including **`windows` and `macos`**. `linux` and `vega-os` are **Tier 2**. Reasons in §6.
- **When:** public 1.0 at **month 20 from the start of Phase 0** (window M18–M22), the same 18–22 months as the program plan ([plans/00 §4](../plans/00-program-plan.md#4-phases)). The checkpoints are in [01-roadmap.md](01-roadmap.md).
- **What blocks everything:** the business model and funding decisions ([PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope)). They must close at checkpoint CP-0.2 (month 1.5). §9 lists what each answer changes.

---

## 2. Vision and intent

**Vision.** Your own films, shows and music, on any screen in the house or away from it, played exactly as they were made, with no account at a company and no surprise bills.

**Intent, in five promises.** Each promise maps to a measurable target in §8.

| # | Promise | What it means in practice | Measured by |
|---|---|---|---|
| I-1 | **Press play and it plays right.** | The right version, tracks, frame rate and HDR mode are picked automatically. Nothing blocks play. | Playback correctness rate; time to first frame |
| I-2 | **Quiet about quality, never hidden.** | Nothing is presented during play unless a stream fails ([DR-55](#120-decision-log)). Every downgrade still carries a reason code and a one-sentence explanation, in the stream details panel ([E5](../engineering/00-engineering-plan.md#62-new-engineering-decisions-e1e16), notice levels in [experience/01](../experience/01-golden-path-tv.md#what-we-do-silently-and-what-we-tell-the-user)). | Zero degraded plays without a reason code |
| I-3 | **One product, every screen.** | Same rails, words, Continue Watching and track memory everywhere. Only density and input change ([EX-1…EX-8](../experience/00-experience-plan.md#experience-invariants)). | Golden-path acceptance per surface |
| I-4 | **Set up once, then forget it.** | Install to first play in ten minutes; remote access that just works; family never calls the admin. | Setup-to-first-play time; support-call proxies |
| I-5 | **Yours, for good.** | Works without our cloud; no telemetry unless opted in ([A12](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together)); a public free-forever charter ([A13](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together)). | Charter published; offline-cloud CI green ([CLD-070](../backlog/cloud.md)) |

---

## 3. Who it is for

### 3.1 Personas (design targets)

Source: [docs/01 §Personas](../docs/01-user-roles-and-personas.md#personas-design-targets). The "first surface" column is where each persona meets the product first, which drives launch order.

| Persona | What they need from us | First surface | Golden-path steps they stress |
|---|---|---|---|
| **P1 Home-theatre enthusiast** (primary) | Dolby Vision, lossless audio, frame-rate match, honest stream details | `tvos`, `android-tv` (Shield), `windows` HTPC | GP-6, GP-7, GP-8 |
| **P2 Family admin** (primary; the buyer) | One-installer setup, remote access, roles, few support calls | `web` admin console, then phone | GP-1, GP-2 and the server journeys ([experience/05](../experience/05-roles-and-server-journeys.md)) |
| **P3 Casual watcher** (primary; largest group) | Open the TV app, press play, no jargon | Any TV surface | GP-3, GP-4, GP-7 |
| **P4 Music collector** (primary for music) | Dedicated music mode, gapless, offline, car | `ios`, `android-mobile`, `car-audio` | Music mode rows in the [parity matrix](../engineering/parity-matrix.md) |
| **P5 Curator / data hoarder** | Metadata tools, *arr integrations, scoped tokens | `web` | Admin and curator journeys |
| **P6 Mobile commuter** | Downloads that sync back, PiP, background audio | `ios`, `android-mobile` | GP-10 and offline (J7) |
| **P7 Anime / foreign-film fan** | Styled ASS subtitles, episode orders, track memory | All, TV first | GP-8 |
| **P8 Parent** | Child profiles locked in, hidden artwork, time limits | Shared TV | GP-3 (EX-6 child ceiling) |
| **P9 Watch-party host** | Watch together (Phase 6) | All | Phase 6 rows |
| **P10 Accessibility-reliant user** | Screen readers on every surface including TV, captions, large text | All | Every step |

### 3.2 Roles (permission model)

Source: [docs/01 §Roles](../docs/01-user-roles-and-personas.md#roles-permission-model). Where each role works is in [experience/05 §2](../experience/05-roles-and-server-journeys.md#2-roles-across-surfaces).

| Role | Main surface for the role's work | Ships at |
|---|---|---|
| R1 Owner | `web` admin console; quick actions on phone | Alpha (CP-1.3) |
| R2 Admin | `web` admin console; approvals from phone push | Alpha; push quick actions at mobile beta |
| R3 Curator | `web` (metadata, collections) | Alpha (basic), 1.0 (bulk edit) |
| R4 Member | Every viewing surface | Alpha |
| R5 Guest (remote friend) | Any surface, reached by invite link | Alpha (web), TV beta (TV apps) |
| R6 Child profile | Every viewing surface | TV beta |
| R7 Device (unattended) | TVs and kiosks paired by code or QR | TV beta |
| R8 Automation / integration | Scoped API tokens ([SRV-221](../backlog/server.md)) | Alpha |

**Cross-segment pattern.** Win the admin's setup and support burden, and the household follows ([niche-players Part C](../research/competitive/niche-players-and-pain-points.md#part-c--jobs-to-be-done-and-user-segments)). That is why the admin console and setup wizard ship first (Phase 1), before any native app.

---

## 4. Positioning

**One line.** Plex-level polish, Infuse-level playback and Jellyfin-level ownership, in one product, on every screen ([major-players §1](../research/competitive/major-players.md#the-answer-in-one-paragraph)).

The top-right of the market map ("user-owned **and** polished") is empty ([major-players §6](../research/competitive/major-players.md#6-positioning-map-and-white-space)). Infuse is close but Apple-only and client-only.

| Dimension | Plex | Jellyfin | Emby | Infuse | Channels DVR | **Us** |
|---|---|---|---|---|---|---|
| Ownership | Vendor account required; breaches 2025 | Fully owned, open source | Owned, closed source | Client only | Owned server | **Owned server; cloud optional (A4); no account for local use** |
| TV app polish | Slipped after 2026 redesign | Uneven (C on Apple TV, webOS) | B | A on Apple TV | A (no webOS/Tizen) | **TV-first golden path on 7 TV surfaces** |
| Playback fidelity | Transcode-happy | Improving; depends on client | Good | Best-in-class (Apple only) | Good | **Native engine per surface; remux before transcode; DV 7→8.1 on server** |
| Platform breadth | Widest | Wide but uneven | Wide | Apple only | Narrow | **Every major TV, phone, desktop and browser at 1.0** |
| Remote access | Paywalled since Apr 2025 | DIY (ports, proxies, certs) | Paid features | n/a | Included | **Free: port map → peer-to-peer → relay ladder (A6)** |
| Business model | Freemium + ads; $749.99 lifetime | Donations | Premiere sub | Paid client | $80/yr | **Decided at CP-0.2 (§9); charter guarantees no retroactive paywall** |
| Privacy | Telemetry, central social features | Private | Private | Private | Private | **No telemetry unless opted in (A12)** |
| Music | Plexamp (excellent) | Basic | Basic | None | None | **Music mode at 1.0 (if [PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope) = yes); standalone app 1.1** |
| Live TV / DVR | Yes | Plugin-grade | Paid | No | Best-in-class | **Later (Phase 7), business case first** |

Grades and facts: [major-players §2, §4, §5](../research/competitive/major-players.md#5-platform-coverage-matrix).

**Where we will not compete at 1.0.** Live TV/DVR (Channels' home turf), books and comics, a plugin marketplace, federation between servers. They are Phase 6–7 items in §7.

**Our five wedges** (from [major-players §1 top insights](../research/competitive/major-players.md#top-5-strategic-insights) and [§6 white space](../research/competitive/major-players.md#white-space-opportunities)):
1. **Trust as a product.** A published charter ([PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) before launch.
2. **Win the living room first.** Seven TV surfaces at 1.0.
3. **Fidelity you can see.** The stream-details panel names exactly what plays and why.
4. **Remote access without a toll.** The A6 ladder, relay priced at cost if at all.
5. **Migration as onboarding.** Plex and Jellyfin importers at 1.0 ([SRV-173](../backlog/server.md), [SRV-174](../backlog/server.md)); Emby in 1.1 ([SRV-175](../backlog/server.md)).

---

## 5. Product principles

These extend the experience principles in [plans/00 §6.1](../plans/00-program-plan.md#61-experience-principles) and [experience/00 §Principles](../experience/00-experience-plan.md#principles). They are the rules we use to settle arguments about scope.

1. **TV-first golden path.** A flow is not done until it works on a TV with arrows, OK and Back. The golden path GP-1…GP-10 is designed and accepted on Apple TV and Android TV first ([experience/01](../experience/01-golden-path-tv.md)). Other surfaces are judged against it.
2. **Native video everywhere.** The platform's engine owns the picture; the UI is a layer on top ([A1](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together)). The browser is the one declared exception, and the server compensates ([engineering/00 §2](../engineering/00-engineering-plan.md#2-intent)).
3. **Near-identical playback and features per surface.** Every feature has a parity level per surface: `Full`, `Adapted`, `Reduced` or `N/A` ([parity matrix](../engineering/parity-matrix.md)). `Reduced` is allowed only for hardware, OS or store reasons, never because a team ran out of time.
4. **Logic once, in the core.** If two surfaces would have to agree on something, it lives in the headless app core ([E1](../engineering/00-engineering-plan.md#62-new-engineering-decisions-e1e16)). Surfaces render and adapt; they do not re-implement.
5. **Nothing blocks play; nothing is silent.** Resume without asking. Explain afterwards, at a level that matches the loss.
6. **Never type on a TV.** Pair with a phone, a QR code or a local approval.
7. **The room is shared.** One press to switch profile; child profiles stay locked in.
8. **Cloud helps, never required.** If our cloud is down, homes keep watching. Where a surface genuinely needs our certificate helper (Vega, Cast), we say so in plain words (§12, DR-18).
9. **Ship where people watch.** Order of value: TVs, then phones, then desktops ([plans/00 §4](../plans/00-program-plan.md#4-phases)). The browser comes first only because the admin needs it to set up the server.
10. **A variance that is not written down is a bug** ([experience/00 principle 7](../experience/00-experience-plan.md#principles)).

---

## 6. Surface tiers (final)

### 6.1 The conflict

Three documents disagreed:

| Source | `windows` | `macos` | `linux` | `vega-os` |
|---|---|---|---|---|
| [engineering/00 §5](../engineering/00-engineering-plan.md#5-surfaces-tiers-and-ui-tech-families) | Tier 2 | Tier 2 | Tier 2 | Tier 2 |
| [experience/00 §Surface tiers](../experience/00-experience-plan.md#surface-tiers) | Tier 2 | Tier 2 | Tier 2 | Tier 2 (Tier 1 flagged) |
| [surfaces/windows.md §1](../engineering/surfaces/windows.md), [surfaces/macos.md §1](../engineering/surfaces/macos.md) | **Tier 1** | **Tier 1** | Tier 2 ([linux.md §1](../engineering/surfaces/linux.md)) | Tier 2 → 1 after spike ([vega-os.md §1](../engineering/surfaces/vega-os.md)) |

All three agree on the other surfaces.

### 6.2 The decision

**`windows` and `macos` are Tier 1. `linux` and `vega-os` are Tier 2.**

**Why Windows is Tier 1.**
- It ships in Phase 4, before 1.0, so it is "in the 1.0 launch" by the tier definition ([engineering/00 §5](../engineering/00-engineering-plan.md#5-surfaces-tiers-and-ui-tech-families)).
- It is our best home-theatre surface after the Shield: HDR10 output, refresh switching and WASAPI passthrough are the Phase 4 exit test ([experience/00 notes](../experience/00-experience-plan.md#surface-tiers), [plans/00 §4](../plans/00-program-plan.md#4-phases)).
- Rivals are weak there: Jellyfin's desktop client grades C with HDR gaps ([major-players §5](../research/competitive/major-players.md#5-platform-coverage-matrix)). "Infuse for everyone" names Windows explicitly ([major-players §6 white space 2](../research/competitive/major-players.md#white-space-opportunities)).
- The parity matrix already rates every Windows golden-path step `Full` or `Adapted`. Its `Reduced` cells are format rows with OS reasons (DV r36) ([parity-matrix §4](../engineering/parity-matrix.md#4-desktop-web-and-target-surfaces)). So Tier 1 costs only the acceptance run, which engineering calls "small" ([engineering/00 §10 Q5](../engineering/00-engineering-plan.md#10-open-questions-for-sean)).

**Why macOS is Tier 1.**
- It is the same SwiftUI codebase and the same App Store record as tvOS and iOS (universal purchase, [APL-010](../backlog/apple.md)). Leaving it Tier 2 would ship a weaker Mac app inside the same purchase.
- Its golden path is already `Full`/`Adapted`; its `Reduced` rows (TrueHD/DTS passthrough, refresh match, r47) are Apple OS limits, which Tier 1 allows.

**Why Linux stays Tier 2.**
- Its HDR gap comes from **our** LGPL rule (D-1), not from hardware. Tier 1 allows `Reduced` only for hardware reasons.
- Flathub accepts **stable releases only** ([linux.md §3](../engineering/surfaces/linux.md)), so a Flathub listing naturally lands just after 1.0 stable, not with it.
- HDR depends on the compositor (KDE 6.4+, GNOME 48+) ([desktop-console-web-server.md §2](../research/surfaces/desktop-console-web-server.md)).

**Why Vega stays Tier 2 at 1.0, with a promotion gate.**
- 1 GB of RAM, no Dolby Vision, and an unproven core-linking route ([google-amazon.md §7.8](../research/surfaces/google-amazon.md)).
- Whether Amazon Live App Testing covers Vega is unverified ([vega-os.md §3](../engineering/surfaces/vega-os.md)).
- But every new Amazon stick ships Vega. So we **schedule it earlier** (conditional beta at CP-3.4) and **review promotion to Tier 1 at CP-5.4** (DR-26).

### 6.3 Final tier table

| Tier | Surfaces | Promise |
|---|---|---|
| **Tier 1** (at 1.0; golden-path parity required) | `tvos`, `android-tv`, `fire-os`, `webos`, `tizen`, `ios`, `ipados`, `android-mobile` (phones, tablets, foldables), `web`, **`windows`**, **`macos`** | Every GP step `Full` or `Adapted`. Only format rows may be `Reduced`, with a hardware/OS reason. GP acceptance and a signed parity column before 1.0. |
| **Tier 2** (at or soon after 1.0; documented deviations) | `vega-os`, `linux` (incl. SteamOS desktop mode, Steam Machine), ChromeOS (inside `android-mobile`), `cast-receiver`, `airplay` (as a target), `car-audio` (CarPlay, Android Auto) | Live at 1.0 or by CP-5.4 (1.0 + ≤ 3 months). Deviations written in the parity matrix and [experience/03](../experience/03-surface-variances.md). |
| **Tier 3** (later; business case first) | `roku`, `xbox`, `vidaa`, `titan-os`, `visionos` (native), `steamos` game-mode/store, Meta Quest, watch apps | Zero-cost items only until a trigger in [tier-3-platforms.md](../engineering/surfaces/tier-3-platforms.md) fires. The iPad build runs on Vision Pro "Designed for iPad" from 1.0 ([APL-148](../backlog/apple.md)). |
| **Not pursued** | `ps5`, `switch2` | Partner-only or closed ([desktop-console-web-server.md §5–6](../research/surfaces/desktop-console-web-server.md)). |

### 6.4 What changes in other documents

None of these files is edited by this plan. Each row is a request to its owner.

| Doc | Change |
|---|---|
| [engineering/00 §5](../engineering/00-engineering-plan.md#5-surfaces-tiers-and-ui-tech-families) | `macos` and `windows`: Tier 2 → **Tier 1**. Close §10 Q5 as "settled by product/00 §6". |
| [experience/00 §Surface tiers](../experience/00-experience-plan.md#surface-tiers) | Move `windows` and `macos` into Tier 1. Keep `linux` and `vega-os` in Tier 2. Note the Vega promotion review at CP-5.4. |
| [experience/03](../experience/03-surface-variances.md) | `windows` and `macos` columns now need every A/R/N/A cell written (Tier 1 rule). |
| [parity-matrix.md](../engineering/parity-matrix.md) | Mark `windows`, `macos` columns as Tier 1 (sign-off required, [PGM-041](../backlog/program.md)). No cell changes. |
| [core/06 §2.3–2.4](../engineering/core/06-conformance-and-quality.md#23-golden-path-acceptance-tests-per-surface) | Golden-path acceptance and the human check sheet ([CORE-132](../backlog/core.md)) apply to `windows` (windowed and HTPC) and `macos` before 1.0. |
| [plans/00 §2](../plans/00-program-plan.md#2-the-apps-we-will-build) | Add the tier column from §6.3 ([PGM-036](../backlog/program.md)). |
| [vega-os.md §1](../engineering/surfaces/vega-os.md), [linux.md §1](../engineering/surfaces/linux.md), [windows.md §1](../engineering/surfaces/windows.md), [macos.md §1](../engineering/surfaces/macos.md) | Already match. No change. |

---

## 7. Scope by release

### 7.1 Release names

| Release | Checkpoint | Who gets it | Meaning |
|---|---|---|---|
| **Alpha** | CP-1.3 (M7) | Invited households | Server + web app. Proves the household loop in a browser. |
| **Betas** (MVP per surface family) | TV CP-2.3 (M10) · mobile CP-3.3 (M13) · desktop CP-4.2 (M15) · TV web CP-5.1 (M17) | Closed, then public beta (from CP-3.3) | Golden path complete on that family; feature-complete for its 1.0 scope minus polish. |
| **1.0** | CP-5.3 (M20; window M18–M22) | Everyone, in every Tier 1 store | Tier 1 surfaces live; charter, docs, migration. |
| **1.x** | CP-5.4 (≈M23) → CP-6.1 (M24–M26) | Everyone | Tier 2 completion, then should-have wave 1. |
| **2.0** | CP-6.2 (M30+, assumption) | Everyone | Social and ecosystem features; later platforms by business case (CP-7.1). |

### 7.2 Per surface

| Surface | Tier | Alpha / beta | 1.0 | 1.x | 2.0 and later |
|---|---|---|---|---|---|
| `web` | 1 | Alpha CP-1.3 (watch + admin) | GP acceptance in 4 browsers; PWA | Chrome Cast sender ([WEB-110](../backlog/web.md)) | — |
| `tvos` | 1 | Beta CP-2.3 | App Store; Top Shelf; VoiceOver | APAC Atmos path if cleared ([APL-137](../backlog/apple.md)) | Watch together (SharePlay) |
| `android-tv` | 1 | Beta CP-2.3 | Play "TV Optimized"; Engage or Watch Next; Cast Connect | Picture-profile API ([AND-139](../backlog/android.md)) | Watch together |
| `fire-os` | 1 | Beta CP-2.3 (Live App Testing) | Amazon Appstore | Alexa routes ([AND-154](../backlog/android.md)) | — |
| `ios` | 1 | Pairing approver at CP-2.3; beta CP-3.3 | Downloads, PiP, AirPlay, Cast, CarPlay, widgets | — | Watch together |
| `ipados` | 1 | Beta CP-3.3 | Sidebar, multi-window, external display | — | — |
| `android-mobile` | 1 | Approver at CP-2.3; beta CP-3.3 | Downloads, PiP, Cast, Android Auto | libre build ([AND-124](../backlog/android.md)); Fire tablet decision ([AND-146](../backlog/android.md)) | Meta Quest by business case |
| `macos` | 1 | Beta CP-4.2 | App Store + notarized direct build; EDR | — | — |
| `windows` | 1 | Beta CP-4.2 | Signed MSI, winget, Microsoft Store (Win32) | MSIX optional ([DSK-066](../backlog/desktop.md)) | Xbox by business case |
| `webos` | 1 | Optional dev-mode alpha CP-4.2; beta CP-5.1 | LG Content Store | — | — |
| `tizen` | 1 | Beta CP-5.1 | Samsung (US minimum; all countries if Partner Seller granted) | More countries if approval comes later | — |
| `vega-os` | 2 | Dev-mode alpha CP-2.3; conditional beta CP-3.4 | On the shared Amazon listing if CP-3.4 passed | Live by CP-5.4; Tier 1 review | — |
| `linux` | 2 | Beta CP-4.2 (SDR) | AppImage/deb/rpm; Flathub PR filed | Flathub listed (CP-5.4); HDR if spike passed ([DSK-092](../backlog/desktop.md)) | Steam route by business case |
| `cast-receiver` | 2 | Beta CP-3.3 | Live | — | — |
| `airplay` | 2 | Beta CP-3.3 | Live from iPhone, iPad, Mac | — | — |
| `car-audio` | 2 | Beta CP-3.3 (only if music mode is in v1) | Live | — | Parked video exploration |
| Server | — | Alpha CP-1.3; public beta CP-3.3 | Docker, Windows, macOS, Linux, winget, apt/dnf | Synology + Unraid (CP-5.4); QNAP + TrueNAS (CP-6.1) | — |

### 7.3 Per feature area

`●` = in scope · `◐` = partial or limited · `—` = not yet.

| Feature area | Alpha / betas | 1.0 | 1.x | 2.0+ | Key tickets |
|---|---|---|---|---|---|
| Playback decision, reason codes, notice levels | ● | ● | ● | ● | [CORE-046](../backlog/core.md), [CORE-116](../backlog/core.md), [CORE-136](../backlog/core.md) |
| HDR10 / HLG / Dolby Vision (incl. P7→P8.1) | ● (TV betas) | ● (per parity matrix) | Linux HDR | — | [SRV-E09](../backlog/server.md), [APL-055](../backlog/apple.md), [AND-060](../backlog/android.md) |
| Lossless audio passthrough | ● (Android TV, Windows) | ● where hardware allows | APAC on Apple if cleared | — | [AND-061](../backlog/android.md), [DSK-041](../backlog/desktop.md), [CORE-113](../backlog/core.md) |
| Styled subtitles (ASS/PGS) | ● native; ◐ TV web | ● | — | — | [APL-004](../backlog/apple.md), [TVW-036](../backlog/web.md) |
| Library, scan, metadata, fix-match | ● | ● | Smart collections | Fingerprint matching | [SRV-E05](../backlog/server.md), [SRV-055](../backlog/server.md), [SRV-212](../backlog/server.md) |
| Profiles, roles, child ceilings | ● | ● | — | — | [SRV-036](../backlog/server.md), [CORE-137](../backlog/core.md) |
| Pairing and sign-in (passkeys, OIDC, device code) | ● | ● | — | — | [SRV-031](../backlog/server.md), [SRV-034](../backlog/server.md), [APL-034](../backlog/apple.md), [AND-034](../backlog/android.md) |
| Remote access (A6 ladder) | ● port map + DNS/TLS; ◐ relay | ● | Self-hosted relay ([SRV-125](../backlog/server.md)) | — | [SRV-E12](../backlog/server.md), [CLD-E05](../backlog/cloud.md) |
| Invites and guests | ● | ● | — | Federation | [SRV-243](../backlog/server.md), [WEB-073](../backlog/web.md) |
| Search and voice | ● | ● (voice per platform) | — | — | [SRV-046](../backlog/server.md), [APL-052](../backlog/apple.md), [AND-103](../backlog/android.md) |
| Continue watching, sync, handoff, take-over | ● | ● | — | — | [CORE-062](../backlog/core.md), [CORE-124](../backlog/core.md) |
| Downloads and offline | ● (mobile beta) | ● phones, tablets, desktop | Smart music cache | — | [CORE-E08](../backlog/core.md), [SRV-E16](../backlog/server.md) |
| Casting and AirPlay | ● (mobile beta) | ● | — | — | [WEB-100](../backlog/web.md), [APL-092](../backlog/apple.md) |
| Music mode | ● (if [PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope) = yes) | ● | **Standalone music app** | Sonic radio ([SRV-215](../backlog/server.md)) | [APL-E11](../backlog/apple.md), [AND-E11](../backlog/android.md) |
| OS integrations (Top Shelf, Engage, widgets, MPRIS, SMTC) | ◐ | ● | — | — | [APL-097](../backlog/apple.md), [AND-100](../backlog/android.md) |
| Admin console, diagnostics, "why did it buffer?" | ● | ● | Viewing stats ([SRV-155](../backlog/server.md)) | — | [WEB-E05](../backlog/web.md), [SRV-E15](../backlog/server.md) |
| Backup, restore, migration (Plex, Jellyfin) | ◐ backup at CP-4.2 | ● | Emby importer | — | [SRV-170](../backlog/server.md), [SRV-173](../backlog/server.md), [SRV-174](../backlog/server.md) |
| Plugins (sandboxed) | — | ◐ (if ready; else 1.1) | ● | Marketplace | [SRV-130](../backlog/server.md)–[SRV-134](../backlog/server.md) |
| Watch together | — | — | — | ● | [SRV-211](../backlog/server.md), [APL-127](../backlog/apple.md) |
| Live TV / DVR, library channels | — | — | — | Business case | [SRV-214](../backlog/server.md), [SRV-213](../backlog/server.md) |
| Accessibility (screen readers incl. TV) | ● | ● audited | ● | ● | [WEB-095](../backlog/web.md), [APL-113](../backlog/apple.md), [AND-110](../backlog/android.md), [TVW-019](../backlog/web.md) |
| Localization (RTL-ready) | ● strings externalized | ◐ languages chosen at CP-5.2 (assumption) | More languages | — | [CORE-104](../backlog/core.md) |

---

## 8. Success metrics

**Rule:** we collect no telemetry unless the user opts in ([A12](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together)). So most targets are measured **in the lab** on the lowest device of each surface ([core/06 §5](../engineering/core/06-conformance-and-quality.md#5-performance-budgets-proposed-per-surface)). Field signals come only from what platforms already give developers, from opt-in reports and from beta cohorts who agree to share.

### 8.1 Golden-path timings (lab, per surface)

| Metric | Golden target (TV) | Ceilings | First gated at | Source |
|---|---|---|---|---|
| Launch to **playable Home** (Continue Watching drawn from cache and focusable) | ≤ 1.5 s | Apple TV ≤ 1.2 s; cheap Android/Fire OS ≤ 2.0 s; 2021 TV web ≤ 2.5 s warm, ≤ 4.0 s cold | CP-2.3 (TV), CP-5.1 (TV web) | [experience/01 §Timing budgets](../experience/01-golden-path-tv.md#timing-budgets-tv), [core/06 §5](../engineering/core/06-conformance-and-quality.md#5-performance-budgets-proposed-per-surface) |
| Focus moves after a key press | ≤ 100 ms p95 | ≤ 50 ms tap on phones/desktop | CP-2.3 | same |
| Press Play → first frame, LAN direct play | ≤ 1.5 s | ≤ 2.0 s cheap TV / TV web; ≤ 2.5 s Android TV floor device | CP-2.2 | same |
| Press Play → first frame, remote / transcode | ≤ 3 s / ≤ 4 s | — | CP-1.3 | [experience/01](../experience/01-golden-path-tv.md#timing-budgets-tv) |
| Pairing end to end | ≤ 60 s native TVs; local approval ≤ 20 s | **≤ 90 s pass bar** on webOS, Tizen, Vega ([TVW-113](../backlog/web.md)) | CP-2.3, CP-5.1 | [experience/04 §6](../experience/04-journeys-by-surface.md#6-changes-to-existing-plans) |
| Search first results | ≤ 150 ms (local index) | — | CP-1.2 | [CORE-064](../backlog/core.md) |
| Handoff / continue elsewhere | ≤ 3 s on LAN | — | CP-2.3 | [core/06 §2.3](../engineering/core/06-conformance-and-quality.md#23-golden-path-acceptance-tests-per-surface) |
| Regression gate | > 10% regression vs last release fails the release job | — | CP-2.2 | [CORE-133](../backlog/core.md) |

### 8.2 Playback correctness

| Metric | Target | How measured | Gated at |
|---|---|---|---|
| Decision golden table match (device caps × reference file → plan, engine, reasons) | **100%** on client and server | CI, every PR ([CORE-046](../backlog/core.md), [SRV-203](../backlog/server.md)) | CP-2.2 |
| **Playback correctness rate**: share of (reference file × lab device) cases that play exactly as the parity matrix predicts, including `Reduced` cells degrading as documented | ≥ 99% per Tier 1 surface at beta; **100% of P0 cases** at CP-5.2 (assumption) | Nightly lab runs ([APL-115](../backlog/apple.md), [AND-113](../backlog/android.md), [TVW-037](../backlog/web.md), [DSK-070](../backlog/desktop.md)) | CP-2.2 onward |
| Silent downgrades | **0**: every degraded play has a reason code and a notice level | Proxy test + session timeline ([CORE-114](../backlog/core.md)) | CP-1.2 |
| Direct-play share: files the hardware can decode that play without a server video transcode | ≥ 90% on Tier 1 TV surfaces (assumption) | Reference library × lab | CP-2.2 |
| Human picture/sound check (HDR badge, receiver format, display restore, subtitle legibility, screen reader) | 100% signed per Tier 1 release candidate | [CORE-132](../backlog/core.md), [DSK-071](../backlog/desktop.md) | CP-2.2 |

### 8.3 Stability

| Metric | Target | How measured |
|---|---|---|
| Crash-free sessions in lab soak (8 h golden-path loop per surface) | ≥ 99.5% (assumption) | Lab runner ([CORE-133](../backlog/core.md)) |
| Crash-free users in the field | ≥ 99.5% (assumption); Play Android vitals below Google's bad-behaviour thresholds (verify current values) | Platform consoles (Play vitals; App Store Connect crash data from users who chose to share with developers) and opt-in crash reports ([APL-124](../backlog/apple.md), [AND-126](../backlog/android.md)) |
| Server availability during scans, updates and restarts | No session dropped by a planned restart | [SRV-244](../backlog/server.md) |

### 8.4 Setup and support

| Metric | Target | Source |
|---|---|---|
| **Setup to first play** (packaged installer → first play on TV) | ≤ 10 min | [experience/05 §S13](../experience/05-roles-and-server-journeys.md#s13-time-budgets-summary) |
| Setup to first play, Docker on a NAS | ≤ 15 min (assumption) | same |
| Remote-access verdict | ≤ 20 s | [SRV-123](../backlog/server.md) |
| Guest watching from an invite | < 3 min | J6 |
| Cause of a buffer identified by the admin | ≤ 60 s (assumption) | [experience/05 §S13](../experience/05-roles-and-server-journeys.md#s13-time-budgets-summary) |
| Moderated usability: task success on golden path | ≥ 90% of participants complete GP-1…GP-7 unaided (assumption) | [PGM-032](../backlog/program.md), [PGM-043](../backlog/program.md) |

### 8.5 Retention and adoption (needs a decision, DR-46)

| Metric | Target | How we could measure it without breaking A12 |
|---|---|---|
| Beta household 4-week return | ≥ 60% of enrolled beta households still watching in week 4 (assumption) | Beta cohort agrees to share; survey + opt-in counters |
| 1.0 active servers | Trend only, no target before 1.0 | Aggregate count of servers renewing the optional DNS certificate ([CLD-020](../backlog/cloud.md)) — no user data, but Sean must approve the use |
| Store ratings | ≥ 4.5 on each Tier 1 store (assumption) | Public store data |
| Store first-submission approval | ≥ 80% of submissions approved first time | Our own submission log |

---

## 9. Business-model dependency (PGM-001, PGM-005)

The business model ([PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) and funding model ([PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) are the two decisions with the widest blast radius. They must close at **CP-0.2 (month 1.5)**. If they slip, the items below slip with them.

| What depends on it | If open source / open core | If proprietary | Deadline it hits |
|---|---|---|---|
| Licence of our code; LGPL obligations ([PGM-010](../backlog/program.md#pgm-e02--legal-and-licensing)) | OSI licence named; relink duties simple | Relinking materials and dynamic linking discipline everywhere ([APL-122](../backlog/apple.md), [AND-123](../backlog/android.md)) | CP-0.2 |
| Linux HDR option (c): GPL Linux build (D-1) | Possible if the apps are GPL-compatible | Not possible; D-1a/b only | CP-0.3 |
| Unraid Community Apps | Template repo needs an OSI licence **either way** ([server-targets.md §3.1](../engineering/surfaces/server-targets.md)) | same | CP-5.2 |
| Flathub `extra-data` rules | Not needed when built from source | Proprietary blobs face extra rules ([linux.md §3](../engineering/surfaces/linux.md)) | CP-2.1 dry run |
| Cloud scope and relay pricing ([CLD-003](../backlog/cloud.md), [CLD-004](../backlog/cloud.md)) | Relay at cost; self-hosted relay first-class | Relay may be a paid feature (charter must allow it) | CP-0.2 |
| `Entitlements` adapter and store payments ([AND-013](../backlog/android.md), [CLD-E09](../backlog/cloud.md)) | None at 1.0 | IAP on Apple, Play Billing, Amazon IAP; US link-out rules ([apple.md §8.6](../research/surfaces/apple.md), [google-amazon.md §10](../research/surfaces/google-amazon.md)) | CP-3.3 if paid at 1.0 |
| Charter content ([PGM-004](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) | "Free forever" list is broad | List must still cover playback, remote access, sharing, downloads | CP-0.2 draft, CP-5.2 final |
| Samsung Partner Seller deck, LG/Samsung company accounts | Needs legal entity + name ([PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) | same | CP-1.3 |
| Metadata licences ([SRV-059](../backlog/server.md)) | TMDB commercial licence needed before any paid launch | same, earlier | Before any revenue |
| Team sustainability | Donations alone repeat Jellyfin's burnout | Pressure toward ads/paywalls repeats Plex | — |

**Decided 2026-11-03 (§12.0); the wording below is the recommendation Sean accepted.** Open core: the server, shared core and protocol under an OSI licence chosen by counsel; first-party apps free at 1.0; funding from a **household supporter licence** (one price per household, funds new conveniences only) plus **at-cost optional relay** — options 2 and 3 in [major-players §4](../research/competitive/major-players.md#sustainable-model-options-for-us-options-not-a-decision). Nothing is sold inside store apps at 1.0, which keeps `Entitlements` out of the critical path. Guardrails from the same section become charter text: no ads in the owner's library, no account for local use, no telemetry without opt-in, no retroactive paywalls.

---

## 10. Risks

| # | Risk | Likelihood | Impact | Mitigation | Watched at |
|---|---|---|---|---|---|
| K-1 | Desktop overlay spike fails (WebView2 over mpv) | Medium | Windows/Linux slip ~2–3 months (assumption) | Three paths incl. composition swapchain ([DSK-085](../backlog/desktop.md)); Qt 6/QML fallback ([DSK-E08](../backlog/desktop.md)) | CP-0.3 |
| K-2 | Apple native pipeline or in-process remux fails | Medium | MKV direct play on Apple waits | AVPlayer + server remux keeps DV/Atmos; native moves to Phase 6 ([backlog/00](../backlog/00-index.md#2-technical-spikes-passfail-gates)) | CP-0.3, CP-2.2 |
| K-3 | WASM `tv-lite` core too heavy on 2021 TVs | Medium | TV web slow or late | TypeScript decision fallback ([CORE-048](../backlog/core.md)); raise TV floor ([TVW-004](../backlog/web.md)) | CP-0.3 |
| K-4 | Samsung Partner Seller refused or slow | Medium | Samsung US-only at 1.0 | File in Phase 1 ([TVW-099](../backlog/web.md)); DR-30 | CP-1.3 → CP-5.1 |
| K-5 | Store rejection: "minimum functionality", piracy cues, no reviewer server | Medium | 1–4 weeks per rejection | Public demo server ([SRV-236](../backlog/server.md)); discovery-first first launch; clean copy ([tvos.md §3](../engineering/surfaces/tvos.md)) | CP-2.3, CP-5.2 |
| K-6 | Google Engage not granted; Watch Next loses support H2 2027 | Medium | No Google TV home-row presence | Apply as soon as the Play account exists, CP-1.2 ([AND-133](../backlog/android.md)); in-app Continue Watching is the guaranteed path | CP-0.1 → CP-2.3 |
| K-7 | Vega: 1 GB RAM, unproven linking | Medium | Fire TV reach shrinks over time | Spikes at CP-0.3; RN fallback ([TVW-091](../backlog/web.md)); Tier 2 | CP-0.3, CP-3.4 |
| K-8 | Business model or name decided late | Medium | Blocks licences, Partner Seller, stores, brand | CP-0.2 hard date; §9 | CP-0.2 |
| K-9 | TV web ships last although TV is the golden surface | High (by design) | Late discovery of LG/Samsung issues | Phase 0 TV spikes; lab from Phase 2 ([TVW-006](../backlog/web.md)); optional LG dev-mode alpha at CP-4.2 | CP-4.2 |
| K-10 | Scope vs team (16 Tier 1–2 surfaces, written for ~19–23 people; the real team is Sean and Claude, DR-47) | High | 1.0 slips past M22 | Logic in the core once; cut list in [01-roadmap §6](01-roadmap.md#6-cut-list-if-the-date-is-at-risk) | Every CP |
| K-11 | "Cloud optional" promise vs TLS-by-default (E9) | Low–Medium | Trust damage if over-promised | Honest "what won't work" copy ([CORE-123](../backlog/core.md)); charter wording (DR-18) | CP-1.3 |
| K-12 | Security incident in remote access or invites | Low | Severe trust damage | Threat model ([PGM-030](../backlog/program.md#pgm-e04--security-and-launch)); audit and pen test ([PGM-031](../backlog/program.md#pgm-e04--security-and-launch), [SRV-183](../backlog/server.md)) | CP-1.1, CP-5.2 |
| K-13 | Dolby/DTS licensing blocks Atmos claims | Medium | Atmos on Apple TV defaults to 7.1 PCM | Option A default; counsel on B/C ([PGM-012](../backlog/program.md#pgm-e02--legal-and-licensing), [PGM-038](../backlog/program.md)) | CP-2.2 |
| K-14 | External platform deadlines move under us | High | Rework | Dated list in [01-roadmap §5](01-roadmap.md#5-external-dates-that-constrain-the-plan) | Quarterly |
| K-15 | Codec patent exposure (HEVC, AV1) | Low–Medium | Legal cost | Counsel review ([PGM-011](../backlog/program.md#pgm-e02--legal-and-licensing)) | CP-1.3 |

---

## 11. Changes to existing plans

None of these files is edited by this plan. Each row is a recommendation to the owner of that file.

| # | File / ticket | Change | Reason |
|---|---|---|---|
| P1 | [plans/00 §2](../plans/00-program-plan.md#2-the-apps-we-will-build), [engineering/00 §5](../engineering/00-engineering-plan.md#5-surfaces-tiers-and-ui-tech-families), [experience/00](../experience/00-experience-plan.md#surface-tiers) | Adopt the tier table in §6.3. | Resolves the three-way conflict. |
| P2 | [plans/00 §4](../plans/00-program-plan.md#4-phases) | Keep phases 0–7. Add the checkpoints in [01-roadmap.md](01-roadmap.md) as the gate list, with month windows. | Phases had exit tests but no dated gates. |
| P3 | plans/00 §4 Phase 5 "Fire TV Vega OS packages" | Vega becomes a **conditional Phase 3 beta** (CP-3.4) if the Vega spikes pass; otherwise Phase 5. | E11; every new Amazon stick ships Vega. |
| P4 | [APL-089](../backlog/apple.md) (Phase 2) | Request the CarPlay entitlement as soon as the Apple organisation account exists (CP-1.2). | [car-audio.md §3](../engineering/surfaces/car-audio.md). |
| P5 | Tizen Partner Seller (plans/03 Phase 5) | File in Phase 1 (CP-1.3); certificates in Phase 2 ([TVW-099](../backlog/web.md), [TVW-100](../backlog/web.md)). | Approval can take months ([tizen.md §3](../engineering/surfaces/tizen.md)). |
| P6 | Signing (plans/01 §5.17 "deferred", plans/04 §6) | Server installers signed from the **household alpha** (CP-1.3); desktop apps signed from the **desktop public beta** (CP-4.2). | Alpha households download installers; SmartScreen and Gatekeeper punish unsigned builds ([windows.md §3](../engineering/surfaces/windows.md), [server-targets.md §3.1](../engineering/surfaces/server-targets.md)). |
| P7 | Demo server: Phase 1 ([engineering/00 §11](../engineering/00-engineering-plan.md#11-proposed-tickets-program-level-imported-to-backlog-2026-10-29-ids-are-final)) vs Phase 2 ([server-targets.md §13](../engineering/surfaces/server-targets.md)) | **Built** by CP-1.3 (Phase 1); **live and monitored** by CP-2.1, before the first external beta review. | Both docs are right about different moments. |
| P8 | [SRV-194](../backlog/server.md) Synology (Phase 5) | Supported Synology Container Manager path in Phase 1 ([SRV-238](../backlog/server.md)); Package Center listing stays at CP-5.4. | P2 families often own a Synology ([experience/05 §4](../experience/05-roles-and-server-journeys.md#4-changes-to-existing-plans)). |
| P9 | TV web (plans/03 Phase 5) | Optional LG Developer Mode trusted-tester alpha at CP-4.2 (DR-31). | Cheap early signal on the golden surface ([webos.md §13](../engineering/surfaces/webos.md)). |
| P10 | Phone pairing approver | Ships with the TV beta (CP-2.3), not with the mobile beta. | The TV golden path needs a phone to pair ([ios.md §13](../engineering/surfaces/ios.md)). |
| P11 | E10 Windows floor "Windows 10 22H2 until Oct 2027" | Desktop app: **Windows 11 only** if Phase 0 starts by Jan 2027 (DR-44). Server keeps Windows 10 until Oct 2027. | The desktop beta (CP-4.2, ≈M15) lands after Windows 10 ends support (Oct 2027 ≈ M11). |
| P12 | Placeholder-ID collisions | Resolved on import: the backlog now carries final IDs. This set uses only final IDs. | Several drafts reused the same `-N01` numbers. |

---

## 12. Decision register

**How to read it.** One row per decision. "Decide by" names the checkpoint (and month) after which the decision starts to cost time. "Raised by" names the document. Items marked **Sean** need his call; others are defaults that stand unless he objects. Status of every row: **open** unless marked "adopted here".

### 12.0 Decision log

| Date | ID | Decided by Sean | Consequence |
|---|---|---|---|
| 2026-11-03 | DR-45 | **M0 = tonight, Tue 3 Nov 2026** (changed from 9 Nov the same day). The roadmap's month windows now show order, not calendar dates, until they are re-based at CP-0.3. | Device lab and company accounts are separate approvals, not part of starting. |
| 2026-11-03 | DR-01 | **Open core.** Server, shared core and protocol open source; first-party apps closed source and free at 1.0. Counsel picks the licence (PGM-010). | Charter, cloud scope and licence work can proceed. |
| 2026-11-03 | DR-02 | **Household supporter licence + optional relay at cost.** Nothing sold inside store apps at 1.0. | The team is Sean and Claude (DR-47), so build costs are accounts, devices and counsel, each approved separately. What the licence unlocks must respect Apple 3.1.1 (DR-49). |
| 2026-11-03 | DR-26 | **Tier table in §6.3 confirmed**, with a review at CP-0.3. | Windows and macOS stay Tier 1 unless the review changes it. |
| 2026-11-03 | DR-27 | **Vega in Phase 3 if TVW-108 passes:** developer alpha at CP-2.3, conditional beta at CP-3.4; otherwise Phase 5. | Depends on LAN TLS (DR via E9). AND-010 must pick an app ID that fits both Fire OS and Vega. |
| 2026-11-03 | DR-47 | **The dev team is Sean and Claude.** | The ~19–23 team and the July 2028 date no longer apply. Sean does anything needing a person, a legal identity or physical hands. Tier table review at CP-0.3 now has to fit this team. |
| 2026-11-04 | DR-51 | **Allow `dovi_tool` (MIT) and `mkvmerge` (GPL-2.0) as test-only tools.** | They're separate programs that make and check test streams, and nothing links or ships them. Whether we ship conversion code is still [SRV-005](../backlog/server.md). SRV-003 still needs real samples (PGM-021). |
| 2026-11-04 | DR-48 (partial) | **No purchase for now: no funds.** Anything bought later may be secondhand or a revision or two behind. | Which devices to buy stays open. Priced list: [03-device-lab-pricing.md](03-device-lab-pricing.md). Spikes without a device report "not run". |
| 2026-11-04 | Product code | **Hold lifted: "Continue with the product code where possible."** Phase 0 spikes and real code now run together. | Setup tickets started. DR-50's rule applies to every coding session. |
| 2026-11-04 | AND-002, APL-005 | **External libmpv and MPVKit builds approved**, LGPL only. | Spikes run in `spikes/mpv-android` and `spikes/mpv-apple`. |
| 2026-11-04 | Open DRs | **Claude makes a call on every open decision**, recorded in [05-decision-recommendations.md](05-decision-recommendations.md). | Work builds on those calls until Sean changes one. They are not listed as decided here. Name, money, counsel and visual direction stay open. |
| 2026-11-04 | DR-53 (partial) | **Sean offered a remux from their own collection as a P7 test source.** | Private local testing only: never committed, shared or used in CI. It can't fill PGM-021, so asking Dolby stands. |
| 2026-11-04 | DR-54 | **Legal answers and Dolby files count as unavailable, and must not slow or stop development.** "Once we get what we need to meet legal requirements, we'll be sure to gut check all work against that." Sean has emails out to Dolby and expects nothing within a month. | Each blocked item takes a cautious working assumption or an alternate method, recorded in the [legal check list](../docs/legal-check-list.md). Gates stay open and are never reported as passed because of this. Nothing reaches a store or the public until the list is checked. |
| 2026-11-04 | DR-55 | **"Transcoding should be a settings control and should be transparent to the user. The only time anything should be presented to the user is if a stream fails to transcode."** | No prompts, badges or notices about quality. Changes are recorded for the stream details panel. Replaces "ask before transcoding" and the badge and notice levels in experience/01, and rewrites I-2. |
| 2026-11-04 | DR-56 | **Dolby Vision and Atmos stay together when the device supports both**, and we test which scenarios show wrong colours. | The earlier "Dolby Vision wins, Atmos lost" call was withdrawn: the loss came from our packaging rule. Engine change and [colour test](../spikes/colour-scenarios/RESULT.md) in progress. |
| 2026-11-04 | DR-57 | **When a screen's HDR support is unknown, tone-map HDR10 to SDR** unless the chain is known to convert it. Keep sending HLG. Never send profile 5's raw base layer. | Some screens that could show HDR get SDR, which keeps colours right and loses highlights. If no converter or encoder exists, HDR10 is still sent, because a picture beats no picture, and profile 5 stops with a plain message (`DV.P5_NO_CONVERTER`). Evidence: [colour test](../spikes/colour-scenarios/RESULT.md), arithmetic plus macOS only. |
| 2026-11-04 | DR-58 | **Subtitles that can't be shown get an error state, and subtitle settings can connect services:** AI-generated subtitles (force a new set while watching, or add to a queue), OpenSubtitles and other libraries. | An exception to DR-55, for subtitles only. The film keeps playing. Sean added on 2026-11-05: the error always offers turning subtitles off. Tickets CORE-162, CORE-167, SRV-269, SRV-270. |
| 2026-11-04 | DR-59 | **The server converts video. No "play it washed out" workaround.** "That would be the correct solution." | Our test FFmpeg had encoders turned off by our own settings. LGPL only rules out x264 and x265. Sean approved the external FFmpeg and BSD encoder build. [It converts on this Mac](../spikes/server-transcode/RESULT.md), with no x264 or x265. N100, Quick Sync and every other encoder are untested. |
| 2026-11-05 | DR-60 | **Live Dolby Vision conversion leaves out frames a decoder must not show.** On a film opening on a keyframe followed by RASL frames, those frames are dropped, so the output can start slightly late (0.084 s on the one film tested). | Sean agreed. Every other frame stays byte-identical. Only a run's first keyframe is treated this way. Ticket SRV-249. |
| 2026-11-04 | DR-48 (Android licence) | **Sean approved using Google's Android SDK**, including its licence. | SDK reinstalled so AND-002 and DS-014 can run. |

### 12.1 Sean's original five (plans/00 §3)

| ID | Decision | Options | Recommendation | Raised by | Decide by |
|---|---|---|---|---|---|
| DR-01 | **Business model** ([PGM-001](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) **Sean** | Open source · open core · proprietary | Open core (§9) | [plans/00 §3 Q1](../plans/00-program-plan.md#open-decisions-for-sean) | **Decided 2026-11-03** (§12.0) |
| DR-02 | **Funding model** ([PGM-005](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) **Sean** | Six options in [major-players §4](../research/competitive/major-players.md#sustainable-model-options-for-us-options-not-a-decision) | Household supporter licence + at-cost relay; nothing sold in-app at 1.0 | [backlog/00](../backlog/00-index.md#1-decisions-for-sean) | **Decided 2026-11-03** (§12.0) |
| DR-03 | **Product name and brand** ([PGM-002](../backlog/program.md#pgm-e01--decisions-that-shape-scope), [DS-005](../backlog/design-system.md)) **Sean** | Shortlist from [DS-E01](../backlog/design-system.md#ds-e01--brand-and-visual-direction-pick-a-look-we-can-build-on-before-the-product-has-a-name) | Shortlist at CP-0.2; trademark cleared and legal entity formed by M5 so the Samsung request can be filed at CP-1.3 | plans/00 §3 Q2 | CP-0.2 shortlist; CP-1.3 final |
| DR-04 | **Dolby route for TrueHD Atmos on Apple TV** ([APL-011](../backlog/apple.md), [PGM-012](../backlog/program.md#pgm-e02--legal-and-licensing), [PGM-038](../backlog/program.md)); also E8 **Sean** | A: decode to 7.1 PCM · B: Dolby MAT licence · C: APAC re-render | A at 1.0; fund counsel for B and C now | plans/00 Q3; [engineering/00 §10 Q4](../engineering/00-engineering-plan.md#10-open-questions-for-sean) | CP-2.2 (M9) |
| DR-05 | **TMDB/TVDB commercial licence** ([SRV-059](../backlog/server.md)) **Sean** | Non-commercial now, commercial before revenue · commercial now · alternative sources | Decide route at CP-0.2; sign before any paid feature | plans/00 Q4 | CP-0.2 route; before revenue |
| DR-06 | **Music mode in v1** ([PGM-003](../backlog/program.md#pgm-e01--decisions-that-shape-scope)) **Sean** | Yes as a mode · no · standalone app at 1.0 | Yes, as a mode; standalone app at 1.1 | plans/00 Q5 | CP-0.2 (M1.5) |

### 12.2 Decompile decisions (D-1…D-3)

| ID | Decision | Options | Recommendation | Raised by | Decide by |
|---|---|---|---|---|---|
| DR-07 | **D-1 Linux renderer** under LGPL ([DSK-091](../backlog/desktop.md)); includes "Linux v1 SDR-only?" **Sean** | (a) mpv OpenGL render API, SDR · (b) mpv-owned window for HDR · (c) GPL Linux build | (a) for 1.0; spike (b) ([DSK-092](../backlog/desktop.md)); (c) only if DR-01 makes apps GPL anyway | [engineering/00 §6.3](../engineering/00-engineering-plan.md#63-decisions-raised-by-the-decompile-d-1-d-2-d-3), §10 Q3 | CP-0.3 (M2) |
| DR-08 | **D-2 Windows renderer** spike scope | Child HWND · WebView2 visual hosting · composition swapchain | Test all three in [DSK-001](../backlog/desktop.md#epic-dsk-e01--the-overlay-gate-phase-0) ([DSK-085](../backlog/desktop.md)); [DSK-002](../backlog/desktop.md) picks | engineering/00 §6.3 | CP-0.3 (M2) |
| DR-09 | **D-3 Apple mpv fallback** (MPVKit Metal) | Rely on MPVKit Metal · IINA-style OpenGL + EDR on Mac, MPVKit SDR-only on iOS/tvOS | **Claude's working call, after [APL-005](../spikes/mpv-apple/RESULT.md):** iOS and tvOS use MPVKit (through MoltenVK) as a fallback for standard-range video only, confirmed on one real Apple TV before closing. Mac stays on OpenGL + EDR, untested. HDR never depends on mpv on Apple | engineering/00 §6.3 | CP-0.3 (M2) |

### 12.3 Engineering decisions (E1–E16)

All are recorded by [PGM-035](../backlog/program.md). Options are "adopt" versus the alternative shown.

| ID | Decision | Alternative considered | Recommendation | Raised by | Decide by |
|---|---|---|---|---|---|
| DR-10 | **E1** Headless app core holds feature logic and view-state | Logic per surface | Adopt | [engineering/00 §6.2](../engineering/00-engineering-plan.md#62-new-engineering-decisions-e1e16) | CP-0.3 (after [CORE-095](../backlog/core.md)) |
| DR-11 | **E2** One interface definition, generated bindings, three transports | Hand-written bridges | Adopt | same | CP-0.3 ([CORE-096](../backlog/core.md)) |
| DR-12 | **E3** Whole core as WASM on JS hosts (`full`, `tv-lite`); TS port only as fallback | TS client logic | Adopt, gated by [CORE-097](../backlog/core.md) | same | CP-0.3 |
| DR-13 | **E4** Capability model = decoder + display + audio output + engines, with provenance | Decoder-only profiles | Adopt | same | CP-1.1 |
| DR-14 | **E5** Remux before transcode; reason code on every branch; same crate client and server | Server-only decision | Adopt | same | CP-1.1 |
| DR-15 | **E6** Per-file engine choice with automatic fallback | User-picked engine | Adopt | same | CP-2.1 |
| DR-16 | **E7** DV policy: P7→P8.1 on server; never claim FEL; P5 tone-mapped where DV missing | Pass-through only | Adopt | same | CP-1.1 |
| DR-17 | **E8** Atmos on Apple via AVFoundation audio path; TrueHD Atmos → 7.1 PCM default | — | See DR-04 | same | CP-2.2 |
| DR-18 | **E9** TLS by default on LAN via our optional DNS/certificate helper; signed short-lived media URLs. Merges [exp/05 Q1](../experience/05-roles-and-server-journeys.md#6-open-questions-for-sean) "secure address default on?" **Sean** | Plain HTTP / self-signed by default | Default on, one-sentence consent at setup; say exactly what breaks without it (Vega, Cast) | engineering/00 §10 Q2; experience/05 | CP-1.2 (M5.5) |
| DR-19 | **E10** OS floors: Apple 26; Android API 28 with 32+64-bit, 16 KB; Windows 10 22H2 to Oct 2027; webOS 6 / Tizen 6; Safari 17.1 | Older floors | Adopt (see DR-44 for Windows desktop) | engineering/00 §5 | CP-0.2 (M1.5) |
| DR-20 | **E11** Vega design: thin RN shell + WebView (Solid) + WASM core; timing Phase 3 vs 5. Merges [exp/00 Q4](../experience/00-experience-plan.md#open-questions-for-sean), [vega-os.md §13](../engineering/surfaces/vega-os.md), [PGM-037](../backlog/program.md) **Sean** | All-RN app ([TVW-091](../backlog/web.md)) · Phase 5 | Adopt design; Phase 3 beta if [TVW-108](../backlog/web.md) passes; Tier 2 at 1.0 | engineering/00 §10 Q1 | CP-0.3 (M2) |
| DR-21 | **E12** tvOS core DB is a rebuildable cache | Persistent DB | Adopt | same | CP-2.1 |
| DR-22 | **E13** One public demo server for every store review ([SRV-236](../backlog/server.md)) | Per-store servers | Adopt; built CP-1.3, live CP-2.1 | same | CP-1.3 |
| DR-23 | **E14** Core ABI semver + schema version; server API N and N−1 | Lockstep releases | Adopt | same | CP-1.1 |
| DR-24 | **E15** One session timeline schema client + server | Separate logs | Adopt | same | CP-1.2 |
| DR-25 | **E16** `TelemetrySink` local-only by default | Vendor analytics | Adopt | same | CP-1.1 |

### 12.4 Tier, phase and surface questions

| ID | Decision | Options | Recommendation | Raised by | Decide by |
|---|---|---|---|---|---|
| DR-26 | **Surface tiers** (final table §6.3); includes Vega Tier 1 promotion **Sean (confirm)** | As §6.1 sources | **Adopted here**: Windows + macOS Tier 1; Linux + Vega Tier 2; Vega promotion review at CP-5.4 | [engineering/00 §10 Q5](../engineering/00-engineering-plan.md#10-open-questions-for-sean); [exp/00 Q4](../experience/00-experience-plan.md#open-questions-for-sean); [PGM-036](../backlog/program.md) | **Decided 2026-11-03** (§12.0) |
| DR-27 | **Vega phase** ([PGM-037](../backlog/program.md)) **Sean** | Phase 2 with TV apps · Phase 3 · Phase 5 | Phase 3 (CP-3.4) if spikes pass; dev-mode alpha at CP-2.3 | [vega-os.md §13](../engineering/surfaces/vega-os.md) | **Decided 2026-11-03** (§12.0) |
| DR-28 | **Google Engage application** ([AND-133](../backlog/android.md)) **Sean** | Apply now · wait | Apply now; Watch Next fallback | [engineering/00 §10 Q6](../engineering/00-engineering-plan.md#10-open-questions-for-sean); [exp/00 Q5](../experience/00-experience-plan.md#open-questions-for-sean) | CP-1.2 (M5.5; needs the Play account) |
| DR-29 | **CarPlay entitlement timing** ([APL-089](../backlog/apple.md)) | Phase 2 · Phase 0 | Phase 0 | [car-audio.md §3](../engineering/surfaces/car-audio.md) | CP-1.2 (M5.5; needs the Apple account) |
| DR-30 | **Samsung if Partner Seller is refused** ([TVW-099](../backlog/web.md)) **Sean** | US-only Samsung at 1.0 · hold Samsung until approval | US-only at 1.0; keep applying | [tizen.md §13](../engineering/surfaces/tizen.md) | CP-5.1 (M17) |
| DR-31 | **LG early beta** via Developer Mode testers | Phase 5 only · Phase 3–4 alpha | Trusted-tester alpha at CP-4.2 if TV-web spikes passed | [webos.md §13](../engineering/surfaces/webos.md) | CP-3.3 (M13) |
| DR-32 | **Windows code-signing method** ([DSK-086](../backlog/desktop.md)) | Azure Artifact Signing (US/Canada individuals; companies need history) · OV certificate on HSM | Depends on legal entity's country; choose when DR-03 forms the entity | [windows.md §3](../engineering/surfaces/windows.md) | CP-3.3 (M13) |
| DR-33 | **Samsung on-screen Return/Exit** ([TVW-104](../backlog/web.md)) **Sean** | Accept if checklist requires · refuse | Accept, Tizen build only | [exp/00 Q3](../experience/00-experience-plan.md#open-questions-for-sean) | CP-5.1 (M17) |
| DR-44 | **Windows 10 for the desktop app** | Support Windows 10 22H2 · Windows 11 only | Windows 11 only for the app (beta lands after Oct 2027); server keeps Windows 10 until Oct 2027 | This plan (P11) | CP-3.3 (M13) |
| DR-45 | **Phase 0 start date (M0)** **Sean** | — | Set M0 explicitly; every month window in the roadmap is relative to it | This plan | **Decided 2026-11-03** (§12.0) |

### 12.5 Experience and server-journey questions

| ID | Decision | Options | Recommendation | Raised by | Decide by |
|---|---|---|---|---|---|
| DR-34 | **Public Home-speed promise** | ≤ 1.5 s golden with per-class ceilings · promise the slowest ceiling (2.5 s on 2021 TV web) | Promise ≤ 1.5 s on native TV apps; publish ceilings per class | [exp/00 Q1](../experience/00-experience-plan.md#open-questions-for-sean) | CP-2.3 (M10) |
| DR-35 | **"Ask who's watching on launch" default** ([CORE-137](../backlog/core.md)) | On at 3+ profiles · always off | On at 3+ profiles | exp/00 Q2 | CP-1.2 (M5.5) |
| DR-36 | **Who approves a TV pairing** | Owner/Admin only · Members for their own profile | Members may, for their own profile | [exp/04 Q1](../experience/04-journeys-by-surface.md#8-open-questions-for-sean); [exp/05 Q2](../experience/05-roles-and-server-journeys.md#6-open-questions-for-sean) | CP-1.2 (M5.5) |
| DR-37 | **Download rules scope** ([CORE-143](../backlog/core.md)) | Per device · per profile · per device + profile | Per device + profile, with "copy rule" | exp/04 Q2 | CP-3.1 (M10.5) |
| DR-38 | **Web-TV pairing bar** ([TVW-113](../backlog/web.md)) | 90 s pass bar · invest in cloud "claim by QR" for 60 s | 90 s at 1.0; revisit claim-by-QR in 1.x | exp/04 Q3 | CP-4.2 (M15) |
| DR-39 | **Phone switches a shared TV to a child profile** ([CORE-145](../backlog/core.md)) | Allow · disallow | Allow for adult members of the household; never for guests (assumption) | exp/04 Q4 | CP-3.1 (M10.5) |
| DR-40 | **Guest defaults** | 1 stream, 8 Mbps, no downloads · other | Accept as starting values; owner-editable | [exp/05 Q3](../experience/05-roles-and-server-journeys.md#6-open-questions-for-sean) | CP-1.2 (M5.5) |
| DR-41 | **Synology before Phase 5** ([SRV-238](../backlog/server.md)) | Phase 1 compose path · Phase 5 package only | Phase 1 compose path | exp/05 Q4 | CP-1.1 (M4) |
| DR-42 | **QNAP: ask before opening a router port** | Ask, default peer-to-peer · auto | Ask, default peer-to-peer | exp/05 Q5 | CP-6.1 (QNAP package) |
| DR-43 | **Raspberry Pi** ([SRV-242](../backlog/server.md)) | Official "direct play tier" · community only | Official direct-play tier with clear copy | exp/05 Q6 | CP-5.2 (M18.5) |
| DR-46 | **Retention measurement under A12** **Sean** | Beta cohorts only · plus aggregate DNS-renewal counts · plus opt-in counters in apps | Beta cohorts + aggregate DNS-renewal counts; publish what we count | This plan (§8.5) | CP-3.3 (M13) |
| DR-47 | **Staffing and money to build** ([PGM-048](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking)) **Sean** | Full team (~19–23) · small team with a cut surface list · solo/agent-led at a slower pace | Name who does the work before the CP-0.3 tier review; re-date the roadmap from the answer. Rough check: 20 people ≈ $3M a year ≈ 75,000 households at $40 a year (assumption, not a forecast). | This plan (2026-11-03) | **Decided 2026-11-03** (§12.0) |
| DR-48 | **Device lab purchase** ([PGM-049](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking)) **Sean** | Full list · only the devices the spikes need · none yet | **No purchase for now: no funds (2026-11-04).** When funds exist, buy only what the Phase 0 spikes need, secondhand or a revision or two behind, from the [priced list](03-device-lab-pricing.md) | This plan (2026-11-03) | CP-0.1 (M0.5) |
| DR-49 | **What the supporter licence unlocks** ([PGM-050](../backlog/program.md#pgm-e07--planning-set-v2-2026-10-29-product-tracking)) **Sean** | Paid features live on the server · also offer in-app purchase · apps unlock nothing | Paid features live on the server and the apps unlock nothing at 1.0. Apple 3.1.1 bars licence keys from unlocking app features, and 3.1.3(b) requires web-bought features to also be sold in-app. Counsel confirms. | This plan (2026-11-03) | CP-0.2 (M1.5) |
| DR-50 | **Clean-room separation with a two-member team** ([PGM-013](../backlog/program.md#pgm-e02--legal-and-licensing)) **Sean** | Coding sessions never open decompiled output, GPL source or raw teardown reports, and work from our plans · no separation · counsel-designed separation | **Claude's working call, in force:** first option now, and ask counsel whether it is enough. The same team did the decompile, so separate people are not possible. | This plan (2026-11-03) | Before the first line of product code |
| DR-51 | **Dolby Vision test tools** ([SRV-003](../backlog/server.md), [SRV-005](../backlog/server.md)) **Sean** | Allow `dovi_tool` (MIT) and `mkvmerge` (GPL-2.0) as test-only tools · hold until real samples exist · write our own | **Decided 2026-11-04: allow both, test-only.** They make synthetic streams only, so SRV-003 still needs real samples (PGM-021). Whether we ship `dovi_tool` is SRV-005 | This plan (2026-11-03) | Before SRV-003 |
| DR-52 | **What Start over removes** ([CORE-148](../backlog/core.md)) **Sean** | Clear everything with an earlier timestamp · clear only events the reset had seen | **Decided by Sean on 2026-11-09: clear only events it had seen** ([why](05-decision-recommendations.md#dr-52-what-start-over-removes)). [The spike](../spikes/core-sync/RESULT.md) lost no progress in any run tested. The cost is that Start over gets undone more often when another device holds unseen progress | CORE-003 spike (2026-11-04) | Before CORE-149 |
| DR-53 | **Where real P7 test samples come from** ([PGM-021](../backlog/program.md), [SRV-003](../backlog/server.md)) **Sean** | Ask Dolby for test content · counsel view on other routes · close SRV-003 on another basis | **Claude's working call:** use Sean's remux and synthetic clips now. Don't wait for Dolby: Sean has asked and expects nothing within a month ([DR-54](#120-decision-log), [details](05-decision-recommendations.md#dr-53-real-dolby-vision-samples)). [No legal source was found](../research/reference-media/00-sources.md), and SRV-003 can't close without one | Reference media research (2026-11-04) | Before SRV-003 can close |

### 12.6 Decisions by deadline

| Checkpoint | Decisions that must be closed |
|---|---|
| CP-0.1 (M0.5) | DR-45 (decided), DR-48, DR-50 |
| CP-0.2 (M1.5) | DR-01, DR-02, DR-26 (all decided), DR-03 (shortlist), DR-05 (route), DR-06, DR-19, DR-49 |
| CP-0.3 (M2) | DR-07, DR-08, DR-09, DR-10, DR-11, DR-12, DR-20, DR-27, DR-47 (both decided), tier review for the two-member team |
| CP-1.1 (M4) | DR-13, DR-14, DR-16, DR-23, DR-25, DR-41 |
| CP-1.2 (M5.5) | DR-28, DR-29, DR-18, DR-24, DR-35, DR-36, DR-40 |
| CP-1.3 (M7) | DR-03 (final), DR-22 |
| CP-2.1 (M7.5) | DR-15, DR-21 |
| CP-2.2 (M9) | DR-04 / DR-17 |
| CP-2.3 (M10) | DR-34 |
| CP-3.1 (M10.5) | DR-37, DR-39 |
| CP-3.3 (M13) | DR-31, DR-32, DR-44, DR-46 |
| CP-4.2 (M15) | DR-38 |
| CP-5.1 (M17) | DR-30, DR-33 |
| CP-5.2 (M18.5) | DR-43 |
| CP-6.1 | DR-42 |

---

## 13. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| PGM-044 | Run the decision register in product/00 §12 as a live log | docs | P0 | 0 | S | [PGM-035](../backlog/program.md#pgm-e05--planning-set-v2-2026-10-29-decisions-and-tiers) | A1–A13 | Every DR row has an owner, status and date; reviewed at every checkpoint. |
| PGM-045 | Checkpoint review ritual: one review per CP with signed exit criteria | docs | P0 | 0 | S | — | D5 | Each CP in product/01 has a dated review note with pass/fail per exit criterion. |
| PGM-046 | Product metrics plan that respects A12 (lab, store consoles, beta cohorts) | decision | P0 | 3 | S | [PGM-014](../backlog/program.md#pgm-e02--legal-and-licensing) | D17 | DR-46 decided; metric sources in product/00 §8 confirmed or replaced. |
| PGM-047 | Store-readiness tracker per store from product/02 §(d) | infra | P1 | 2 | S | [SRV-236](../backlog/server.md#srv-e24--planning-set-v2-2026-10-29-install-targets-and-store-review) | — | Every store has a live checklist; first external beta submission uses it. |
| DSK-098 | Decide Windows 11-only floor for the desktop app | decision | P1 | 3 | S | — | DR-44 | Floor recorded; DSK installer and docs match. |
