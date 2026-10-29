# Experience deltas

_Answer first:_ an **experience delta** is the gap between what people get today and what we will give them.
We found 18 deltas. Five of them are big enough to build the product around:

1. **Faithful playback everywhere** (D1–D3). Infuse and Kodi play files as made; almost nobody else does, and nobody does it on every TV.
2. **Trust and ownership** (D9–D10). Plex charges for things that were free and needs its cloud; we never do either.
3. **Remote access that just works** (D11). Jellyfin's biggest setup pain, and Plex's paywall.
4. **TV apps that feel like Netflix** (D5–D6). The most-criticised surface in the market.
5. **Explain every problem** (D4). No one tells people *why* something buffered or transcoded.

Sources: [major players](../research/competitive/major-players.md), [niche players and pain points](../research/competitive/niche-players-and-pain-points.md), and the teardowns in `research/teardown/`.
Journey IDs (J1…) come from [02-user-journeys.md](02-user-journeys.md). Persona IDs (P1…) from [01-user-roles-and-personas.md](01-user-roles-and-personas.md).

**How to read the table.** "Best today" is the strongest competitor experience. "Typical today" is what most people get. "Our target" is the bar we commit to. The "Lever" column says whether the fix is mainly **engineering (E)**, **design (D)** or **business (B)**.

## Delta table

| ID | Area | Typical today | Best today | Our target | Lever | Journeys | Priority |
|---|---|---|---|---|---|---|---|
| D1 | **Direct play coverage** | Weak client decoders force the server to transcode (re-encode on the fly). Web, Roku and many TV apps are the worst. | Infuse (Apple), Kodi: play nearly anything locally. | One strong playback engine in every client where the platform allows it. Server transcode is the fallback, not the default. Target: ≥ 95% direct play on our reference library for desktop, Android TV and Apple TV. | E | J4, J5 | Must |
| D2 | **HDR and Dolby Vision** | Wrong colours, DV profile 7 dropped or mis-handled, no tone mapping on the client. | Infuse (DV P5/P8 on Apple TV), Kodi on Shield/webOS. | Per-device capability map. Correct DV/HDR10+/HDR10/HLG output where hardware can. Client-side tone mapping where it can't. Never silent. | E | J5 | Must |
| D3 | **Audio passthrough and frame-rate match** | TrueHD/DTS-HD often decoded or dropped. Desktop and web apps can't switch the display's refresh rate. | Kodi (bitstream + refresh switching), Infuse (Atmos via E-AC3). | Bit-perfect passthrough where hardware allows. Automatic refresh-rate and dynamic-range switching on desktop, Android TV and Apple TV. | E | J5, J8 | Must |
| D4 | **Explaining problems** | "Fatal player error". Logs only. Tautulli is a separate app. | Plex dashboard shows "transcoding" but not why. | A plain-language session timeline with a one-tap fix for the top 10 causes. A "stream details" panel for enthusiasts. | D + E | J5, J12 | Must |
| D5 | **TV app quality** | Web views on slow TV chips; laggy focus; inconsistent remote behaviour. | Infuse and Channels on Apple TV; Plex pre-2026. | Native or near-native TV clients on Apple TV, Android/Google TV, Fire TV; a fast lightweight web client for webOS/Tizen. Home screen < 1.5 s, focus moves < 100 ms. | E + D | J3, J4 | Must |
| D6 | **Navigation the user controls** | Plex 2026 redesign buried libraries; partial rollback. | Plex pre-2026 sidebar; Kodi skins' customisable home. | Library-first navigation. Users pin, order and hide rails and libraries. Discovery of outside content is optional and off by default. | D | J4 | Must |
| D7 | **Subtitles** | PGS and ASS force a server burn-in; styling varies by client; choices forgotten. | Kodi, Infuse, mpv (libass). | Native ASS and PGS rendering in every client we build. Per-show, per-profile language memory. Clear track labels. | E + D | J9 | Must |
| D8 | **Continue watching and sync** | Lost or wrong progress across devices; offline progress lost. | Plex (good), Infuse iCloud sync. | Event-log sync that merges offline progress safely. "Continue watching" is always right. | E | J4, J7 | Must |
| D9 | **Trust and pricing** | Plex: remote streaming paywalled (2025), lifetime pass $749.99 (2026), two breaches. | Jellyfin (free, no account); Emby (stable pricing). | A published "free forever" charter. No paywall on reaching your own media. No ads in your library. Pricing never takes back a feature. | B | J1, J6 | Must |
| D10 | **Account and cloud dependence** | Plex needs its cloud for sign-in and sharing; local play breaks in outages. | Jellyfin: no cloud at all (but also no easy remote). | Server is the source of truth. Cloud is optional (discovery, relay, push). Home use never needs an account or internet. | B + E | J1, J3, J16 | Must |
| D11 | **Remote access** | Jellyfin: port forwarding, reverse proxy, certificates; CGNAT blocks it. Plex: easy but paid for viewers. | Plex relay (pre-paywall); Tailscale-style tunnels for experts. | Automatic: direct → peer-to-peer tunnel → relay at cost. End-to-end encrypted. A health check that says "works" or names the fix. | E + B | J1, J6 | Must |
| D12 | **Inviting friends and family** | Plex: needs a Plex account (and a pass in many cases). Jellyfin: admin builds accounts and explains URLs. | Plex friend invites (pre-paywall). | Link or QR invite, guest profile on the owner's server, no vendor account required. Watching in < 3 min. | D + E | J6 | Must |
| D13 | **Setup** | Jellyfin/Kodi: many manual steps; hardware transcode buried; scans block the UI. | Plex first-run wizard. | First play on a TV in < 10 min. Folder type detection. Background scanning with items appearing live. Hardware encode auto-detected and tested. | D + E | J1 | Must |
| D14 | **Metadata accuracy** | Filename-based matching; anime episode order wrong; rescans undo edits. | Shoko (anime hashing), Stash (fingerprints), Kodi NFO. | Hash + filename + NFO matching. Field locks that survive rescans. Bulk fix. Alternate episode orders. | E + D | J2 | Should |
| D15 | **Offline downloads** | Downloads fail silently; full copies only; server transcode queue stalls. | Symfonium rule-based caching; Plex downloads (paid). | "Keep next 3 episodes" rules, storage-aware quality, resumable background downloads, auto-cleanup. | E + D | J7 | Must (mobile) |
| D16 | **Music** | A tab inside a video app. Poor album-artist handling; gapless not everywhere. | Plexamp (crossfade, loudness, sonic radio), Symfonium, Feishin. | A dedicated music app sharing our core: gapless, ReplayGain, bit-perfect desktop output, offline rules, car integration. | D + E | J8 | Should |
| D17 | **Privacy and telemetry** | Plex analytics and "Discover Together" scare. | Jellyfin/Kodi: no telemetry. | No telemetry unless opted in. On-device diagnostics bundle the user chooses to send. No central social graph. | B + E | all | Must |
| D18 | **Migration** | Manual. Watch history often lost. | Community scripts only. | One-click import from Plex, Jellyfin and Emby: libraries, users, watch history, ratings, collections. | E | J1, J16 | Should |

## Deltas by persona

| Persona | Deltas that win them |
|---|---|
| P1 Enthusiast | D1, D2, D3, D4, D7 |
| P2 Family Admin | D4, D9, D10, D11, D12, D13, D18 |
| P3 Casual Watcher | D5, D6, D8, D12 |
| P4 Music Collector | D16, D15, D3 |
| P5 Curator | D14, D18 |
| P6 Commuter | D15, D8 |
| P7 Anime fan | D7, D14 |
| P8 Parent | D6 (child mode), D17 |
| P9 Watch-party host | D12, D8 |
| P10 Accessibility | D5 (screen reader on TV), D7 |

## Ideas worth borrowing (as ideas, never code)

| Idea | Seen in | Applies to |
|---|---|---|
| Controls that appear only when the cursor is near; minimal player chrome | mpv skins (uosc, ModernX), IINA | Desktop player UI |
| Crossfade, loudness levelling, sound-based radio | Plexamp | Music app |
| Rule-based offline caching | Symfonium | Mobile downloads |
| Request and approve inside the app | Seerr, Streamyfin | Should-have integration |
| Built-in intro and credit skip | Jellyfin media segments, Emby | Player |
| "TV channels" built from your library | Tunarr, ErsatzTV | Could-have |
| Commercial detection, Multiview | Channels DVR | Live TV (later) |
| File fingerprint matching | Stash, Shoko | Metadata |
| Viewing stats and newsletters | Tautulli | Admin dashboard |
| Sandboxed plugins | Navidrome (WebAssembly), IINA (JavaScript) | Plugin system |

## What we deliberately will *not* chase in v1

- **Content aggregation from the internet** (Stremio-style add-ons). Legal and app-store risk.
- **Live TV / DVR.** Valuable, but a large separate product (Channels DVR proves it). Planned after v1.
- **Ad-supported free channels.** Conflicts with D9.
