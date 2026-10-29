# User roles and personas

_Answer first:_ the product has **two kinds of people** — those who **run** a library and those who **watch or listen** to it.
Most competitor pain comes from treating these as one person.
Plex optimizes for watchers and hides admin power. Jellyfin and Emby expose admin power to everyone.
We separate them cleanly, with roles for permissions and personas for design.

- **Roles** are permission sets. They decide what someone *can* do.
- **Personas** are behavior patterns. They decide what we *design for*.
- One person can hold several roles. One role can cover several personas.

## Roles (permission model)

| ID | Role | Can do | Cannot do | Notes |
|---|---|---|---|---|
| R1 | **Owner** | Everything. Billing, server identity, transfer ownership, delete server. | — | One per server. Recoverable by a recovery kit, not by our cloud. |
| R2 | **Admin** | Manage libraries, users, devices, transcoding, plugins, remote access. | Billing, ownership transfer. | Delegated by the owner. |
| R3 | **Curator** | Edit metadata, artwork, collections, playlists, tags. Merge or split items. | Users, server settings. | New role. Today this needs full admin in Jellyfin/Emby. |
| R4 | **Member (household)** | Watch/listen to granted libraries. Own profile, watch state, downloads, requests. | Settings beyond their own profile. | Default for people in the home. |
| R5 | **Guest (remote friend)** | Watch granted libraries remotely, within quality and stream limits set by the owner. | Download (unless granted), see other users. | Plex's "shared user". Must be easy to invite without a forced cloud account. |
| R6 | **Child profile** | Watch content within a rating ceiling and time budget. | Search outside the ceiling, change profile, see adult artwork. | Profile under a member; PIN-protected exit. |
| R7 | **Device (unattended)** | A TV or kiosk that plays without a person signing in, bound to a profile. | Admin actions. | Token per device, revocable. Paired by code or QR. |
| R8 | **Automation / integration** | Scoped API access (for example *arr tools, Home Assistant, Tautulli-like dashboards). | Anything outside its scopes. | Scoped tokens, never the owner's password. |

Permission dimensions we enforce per role: library access, max quality / bitrate, simultaneous streams, download rights, transcoding rights, request rights, rating ceiling, time windows, and remote vs local only.

## Personas (design targets)

Ordered by design priority. P1–P4 shape the first release.

### P1 — "The Home-Theater Enthusiast" (primary)
- Owns a good TV, an AV receiver, and a large high-quality library (4K remux, Dolby Vision, Atmos, lossless audio).
- **Job:** play the file exactly as made. Right frame rate, right dynamic range, untouched audio.
- **Today:** uses Infuse, Kodi, or a Shield with Plex/Jellyfin and fights direct-play and passthrough bugs.
- **Wins us over with:** correct playback on the first try, a clear "what is happening to this stream" panel, and no transcoding unless asked.

### P2 — "The Family Admin" (primary)
- Runs the server for a household of 2–6 people, and maybe a few remote friends and parents.
- **Job:** set it up once and stop being tech support.
- **Today:** Plex because it is easy for the family, resentful of price rises, paywalls and cloud dependence. Or Jellyfin and then answers "why does it buffer" calls.
- **Wins us over with:** a guided setup, invites that just work, health alerts that explain the fix, and self-healing remote access.

### P3 — "The Casual Watcher" (primary, largest by headcount)
- A household member or remote guest. Did not choose the app.
- **Job:** find something and press play. Continue where they left off.
- **Today:** judges the product against Netflix and the Apple TV app.
- **Wins us over with:** a fast, beautiful home screen, "continue watching" that is always right, and zero technical words.

### P4 — "The Music Collector" (primary for music)
- Large FLAC/ALAC library, cares about tags, album artists, multi-disc sets, gapless playback and ReplayGain.
- **Job:** a great music app, not a video app with a music tab.
- **Today:** Plexamp, Symfonium, Navidrome with Feishin, Roon.
- **Wins us over with:** a dedicated music experience, bit-perfect output, offline sync to phone, car integration.

### P5 — "The Curator / Data Hoarder"
- Uses the *arr stack (Sonarr, Radarr, Lidarr), cares about metadata correctness, collections and file naming.
- **Job:** a library that is perfectly organized and stays that way.
- **Wins us over with:** fast scans, editable metadata with locks, bulk edit, collection rules, and webhooks/APIs.

### P6 — "The Mobile Commuter"
- Watches and listens on a phone, often offline.
- **Job:** download tonight, watch on the train, sync progress back.
- **Wins us over with:** reliable downloads with smart quality, background audio, CarPlay/Android Auto, and offline-first sync.

### P7 — "The Anime / Foreign-Film Fan"
- Needs styled subtitles (ASS/SSA) rendered correctly, multiple audio languages, and per-show language memory.
- **Wins us over with:** perfect subtitle rendering on every platform, and "remember my audio and subtitle choice for this show".

### P8 — "The Parent"
- Wants a safe kids' space and screen-time limits.
- **Wins us over with:** child profiles that are actually locked, and a kid-friendly UI.

### P9 — "The Watch-Party Host"
- Watches with remote friends or family at the same time.
- **Wins us over with:** synchronized playback with chat or voice, that tolerates mixed devices.

### P10 — "The Accessibility-Reliant User"
- Uses a screen reader, switch control, captions, or large text.
- **Wins us over with:** full screen-reader support on all platforms, including TV. Most competitors fail here, especially on TV.

## Role × persona map

| Persona | Usual roles |
|---|---|
| P1 Enthusiast | Owner, Admin |
| P2 Family Admin | Owner, Admin |
| P3 Casual Watcher | Member, Guest |
| P4 Music Collector | Owner or Member |
| P5 Curator | Admin, Curator, Automation |
| P6 Commuter | Member, Guest |
| P7 Anime fan | Member |
| P8 Parent | Member + manages Child profiles |
| P9 Watch-party host | Member, Guest |
| P10 Accessibility-reliant | Any |

## What this means for design

1. **Two surfaces, one product.** A "watch" surface with zero jargon, and a separate "manage" surface with full power. Admin settings never leak into the watch surface.
2. **Progressive disclosure for P1.** The technical stream panel exists, one press away, never in the way of P3.
3. **The owner's server is the source of truth.** Our cloud is optional (discovery, relay, push). A server with no internet still works for everyone at home.
