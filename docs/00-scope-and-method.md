# Scope and method

_Status: research and planning only. Nothing is built in this phase._
_Owner: Sean Sands · Started 2026-10-28 · Working name: "media-player" (rename later)._

## What this project is

A new, top-of-the-line media player and media server family.
It should avoid the framework and design flaws of today's players.

Targets:

- Desktop apps that run natively on Windows, macOS and Linux.
- A web app that shares infrastructure and frameworks with the desktop apps.
- Mobile apps (iOS, Android), designed and engineered from day one. Store signing comes later.
- TV apps (Apple TV, Android TV / Google TV, and the big smart-TV platforms).
- A self-hosted server, comparable in role to Plex Media Server, Jellyfin or Emby.

## How the teardown works (and its limits)

The goal is **insight only**. We learn how others are built so we can choose better.
We never copy their code, assets or text into our product.

We use three levels of inspection, from lightest to heaviest:

1. **Fingerprinting.** Unpack the official installer and list what is inside.
   Bundled frameworks, native libraries, runtime (Electron, Qt, CEF, Flutter, React Native, .NET, Kotlin, Swift), media engines (mpv, FFmpeg, ExoPlayer/Media3, VLC), app size, and licenses shipped.
   This tells us the architecture without reading anyone's logic.
2. **Source reading.** For open-source apps (Jellyfin, Kodi, VLC, mpv, IINA, Swiftfin, Findroid, Finamp and others) the source is public, so we read it directly. This is far better than decompiling.
3. **Decompiled structure.** For Android apps from official download sources, we use jadx/apktool to see the package and module layout, libraries used, and manifest. We record structure, not proprietary logic.

Limits we hold to:

- **Official sources only.** Vendor websites, vendor GitHub releases, F-Droid. No mirror or warez sites.
- **No running downloaded binaries.** Static inspection only. Downloads live in `_teardown-cache/` (git-ignored).
- **Proprietary apps (Plex, Emby, Stremio, Channels and others).** _Changed 2026-10-29 by Sean's decision._ We now decompile these too: jadx/apktool for Android, ILSpy for .NET, and asar/bundle unpacking plus symbol, string and linked-library inspection for native builds. Sean accepts the terms-of-service risk; most of these terms forbid reverse engineering. We record findings as plain-language notes. We still never copy their code, assets or text into the product. We never record keys, tokens or credentials found inside a build. We also never bypass licence checks or paywalls.
- **iOS / tvOS / smart-TV store apps** ship encrypted (Apple FairPlay) or sealed. Opening them would mean breaking DRM, which we do not do. We rely on public info and open-source equivalents.
- **Tools.** jadx 1.5.6, apktool 3.0.3, ILSpy CLI 8.2 (on .NET 8, installed in `_teardown-cache/tools/`), 7-Zip, otool, nm, strings. Decompiled output lives in `_teardown-cache/decomp/` and never enters git. Findings: `research/teardown/decompile/`.
- **"Every version."** We record the full version history from release pages. We download the current version plus one version at each major architecture change (for example Plex Media Player on Qt → Plex HTPC → new Plex Desktop). Older point releases add gigabytes and little insight.

## Clean-room rule for the build phase

Jellyfin, Kodi and mpv are GPL. VLC is mostly LGPL.
Engineers who read GPL source should write findings as plain-language notes, not code.
Product code is written from our own specs.
The dev team is Sean and Claude, so the team that read this material also writes the code (DR-50, recommended, pending Sean and counsel). Until that is settled: sessions writing product code do not open `_teardown-cache/` or the raw teardown reports, and work from `plans/`, `engineering/` and `experience/`. Those plans cite teardown findings as concepts, and counsel should confirm this is enough. Library use (for example linking libmpv under LGPL) is a separate, deliberate licensing decision. See the tech-stack evaluation.

## Document map

| Area | File |
|---|---|
| App teardowns: desktop, web, server | `research/teardown/desktop-web-server.md` |
| App teardowns: mobile and TV | `research/teardown/mobile-tv.md` |
| Decompile pass (all apps, incl. proprietary) — start with the summary | `research/teardown/decompile/00-summary.md` |
| Competitive analysis: major players | `research/competitive/major-players.md` |
| Smaller players, valuable features, user pain | `research/competitive/niche-players-and-pain-points.md` |
| Tech-stack evaluation | `docs/tech-stack-evaluation.md` |
| Design-system evaluation | `design-system/evaluation.md` |
| User roles and personas | `docs/01-user-roles-and-personas.md` |
| User journeys | `docs/02-user-journeys.md` |
| Experience deltas | `docs/03-experience-deltas.md` |
| Program plan (start here for decisions and phases) | `plans/00-program-plan.md` |
| Design and engineering plan per app | `plans/01-server.md` … `plans/08-cloud-services.md` |
| Surface & store research (every device, OS and store) | `research/surfaces/*.md` |
| **Product plan, roadmap, checkpoints, checklists** (start here for tracking) | `product/00-product-plan.md`, `product/01-roadmap.md`, `product/02-checklist-map.md`, `product/checkpoints.csv`, `product/03-device-lab-pricing.md` |
| **Engineering plan** (core + per-surface plans, parity matrix) | `engineering/00-engineering-plan.md`, `engineering/core/`, `engineering/surfaces/`, `engineering/parity-matrix.md` |
| **Experience plan** (TV-first golden path, context of use, variances, journeys, roles and server setup) | `experience/00-experience-plan.md` … `experience/05-roles-and-server-journeys.md` |
| Prioritized backlog (1095 tickets) | `backlog/00-index.md`, `backlog/tickets.csv` |
| Phase 0 status, ticket by ticket | `product/04-phase-0-status.md` |
| Claude's calls on every open decision | `product/05-decision-recommendations.md` |
| Legal assumptions to check before release | `docs/legal-check-list.md` |
| Decision drafts awaiting Sean | `docs/adr/` |
