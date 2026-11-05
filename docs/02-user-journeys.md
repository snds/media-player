# User journeys

_Answer first:_ 16 journeys cover the product. Six of them decide whether people stay: **J1 server setup, J3 pairing a TV, J4 browse-and-play, J5 enthusiast playback, J6 inviting a guest, and J12 "why did that buffer?"**.
Each journey lists the steps, where competitors fail today, our target, and how we measure it.
Persona and role IDs (P1, R2…) come from [01-user-roles-and-personas.md](01-user-roles-and-personas.md).
Competitor failure points are summarized here; the evidence lives in `research/`.

Journey priority: **Must (M)** = first public release. **Should (S)** = soon after. **Could (C)** = later.

---

## J1 — Set up a server for the first time · M
**Who:** P2 Family Admin, P1 Enthusiast (R1 Owner). **Trigger:** "I want my files on my TV."

| Step | Person does | System does | Target feeling |
|---|---|---|---|
| 1 | Installs the server (Windows/macOS installer, Docker, NAS package). | Starts, opens a local setup page, shows a QR code for phone setup. | "That was quick." |
| 2 | Names the server, creates the owner on the server itself. | Optional: link a cloud account for remote access and discovery. Never required. | "I'm in control." |
| 3 | Points at folders. | Detects content type per folder (movies, shows, music, photos, audiobooks) and proposes it. | "It understood my folders." |
| 4 | Confirms. | Scans in the background. Shows items as they appear, not after a long wait. | "It's already working." |
| 5 | Turns on remote access. | Tests reachability. Chooses direct, or relay, or guided port/tunnel. Explains in one sentence. | "It told me it works." |
| 6 | Gets "next steps": install a TV app, invite family. | Shows pairing codes and invite links. | "I know what to do next." |

**Competitors fail at:** forced cloud sign-in (Plex); confusing networking and port-forward docs (Jellyfin, Emby); hardware-transcoding setup buried in settings; scans that block the UI.
**Our target:** working library on a TV in **under 10 minutes**, with no cloud account required.
**Measure:** time-to-first-play (telemetry is opt-in only, plus moderated tests); setup abandonment rate.

## J2 — Fix wrong metadata or artwork · S
**Who:** P5 Curator, P2 Admin (R3 Curator).
Steps: notice wrong match → "Fix match" from the item → search by title/year/ID → preview → apply → lock fields → optionally fix the file name. Bulk mode for a whole folder.
**Competitors fail at:** buried "identify" menus, re-scans that undo manual edits, no bulk edit, slow artwork pickers.
**Target:** fix a mismatch in **3 actions**; locked fields survive every rescan.

## J3 — Pair a TV or new device · M
**Who:** P3 Casual Watcher, P2 Admin.
Steps: open the TV app → app shows a short code and QR → admin or member approves on phone/web → choose profile → home screen.
Local-only option: the TV finds servers on the LAN automatically and asks the admin to approve.
**Competitors fail at:** typing passwords with a remote; cloud outages that block local playback; profile pickers that forget the last user.
**Target:** paired in **under 60 seconds**, no typing on the TV.

## J4 — Browse and play (the everyday loop) · M
**Who:** P3 Casual Watcher (R4/R5).

| Step | Person does | System does |
|---|---|---|
| 1 | Opens app. | Home loads from local cache instantly, then refreshes. Continue Watching first. |
| 2 | Browses rails or searches. | Rails are personal and fast. Artwork loads progressively with color placeholders from the artwork. |
| 3 | Opens a title. | Details: synopsis, cast, trailer, versions, audio/subtitle languages, "where you left off". |
| 4 | Presses Play. | Video starts in **under 2 s** on LAN direct play. Remembers language choices. |
| 5 | Stops halfway. | Progress saves instantly and syncs to every device, even after offline use. |
| 6 | Finishes an episode. | Skips credits, offers next episode with a countdown that can be cancelled. |

**Competitors fail at:** slow TV home screens (web views on low-power hardware); redesigns that buried personal libraries under ads/streaming content (Plex 2024 redesign); wrong or lost "continue watching"; spinner before play.
**Target:** cold start to home screen < 1.5 s on mid-range TV hardware; play-start < 2 s.

## J5 — Enthusiast playback: "play it exactly as made" · M
**Who:** P1 Enthusiast.
Steps: press play on a 4K Dolby Vision + TrueHD Atmos remux → display switches to the right frame rate and dynamic range → audio goes bit-perfect to the receiver → person opens the stream panel and sees "Direct play · DV profile 7 FEL → played as… · TrueHD Atmos passthrough · 23.976 Hz".
Fallback: if the device can't do something, we pick the best route and play, with nothing presented ([DR-55](../product/00-product-plan.md#120-decision-log)). The stream details panel records *what* and *why*. Only a stream that can't play at all shows anything.
**Competitors fail at:** silent transcoding; no refresh-rate matching on desktop or web; DV profile 7 handled differently per device; Atmos/DTS:X passthrough missing on some platforms; web-wrapped desktop apps that cannot output HDR.
**Target:** zero silent quality changes. Every quality change is visible and has a reason.

## J6 — Invite a remote friend or family member · M
**Who:** P2 Admin invites; P3 Guest accepts.
Steps: admin picks libraries and limits → creates a link or QR → guest opens it on any device → creates a profile on the owner's server (or signs in with an optional cloud account) → installs the app via smart link → plays.
**Competitors fail at:** Plex requires a Plex account and, since 2025, a paid pass for remote streaming in many cases; Jellyfin/Emby require the admin to expose and explain a URL.
**Target:** guest is watching in **under 3 minutes** without phoning the admin.

## J7 — Download for offline and sync back · M (mobile)
**Who:** P6 Commuter.
Steps: tap Download on a show → choose "next 3 unwatched episodes, keep updated" → system picks quality for storage → downloads on Wi-Fi in the background → watch offline → progress syncs when back online → watched episodes auto-delete (setting).
**Competitors fail at:** downloads that silently fail or expire; progress not syncing back; transcoding queues on the server stalling.
**Target:** a download either finishes or explains why. Offline progress is never lost.

## J8 — Listen to music · S (M if music launches with v1)
**Who:** P4 Music Collector.
Steps: open music mode → home with recent albums, mixes, playlists → play album gapless → queue from search → lock screen and car controls → offline sync of playlists → bit-perfect output on desktop with exclusive mode.
**Competitors fail at:** music as an afterthought in video apps; poor album-artist handling; no gapless on some clients; cloud dependence (Plexamp needs Plex account).
**Target:** a music experience that stands alone. Treat it as its own app if research says so (see plans).

## J9 — Pick audio and subtitles · M
**Who:** P7 Anime/foreign-film fan, P3.
Steps: during playback, open tracks → see languages with clear labels (forced, SDH, commentary, codec) → choose → choice is remembered per show and per profile → optional online subtitle search → style subtitles (size, background) except when the file has styled ASS, which renders as authored.
**Competitors fail at:** ASS rendering differs per client; PGS subtitles force a transcode; choices not remembered; cryptic track names.
**Target:** subtitle tracks render natively on every client with no transcode.

## J10 — Set up and use a child profile · S
**Who:** P8 Parent. Steps: create child profile → set rating ceiling and time budget → optional PIN → child sees a simplified, artwork-led UI → exiting needs the PIN.
**Target:** a child cannot reach content above the ceiling through search, recommendations, artwork or deep links.

## J11 — Watch together · C
**Who:** P9 Host. Steps: start a watch party from the details page → share a link → guests join from any device → playback stays in sync within 0.5 s → anyone can pause → host can hand over control.
**Competitors fail at:** Plex dropped and reshaped Watch Together; Jellyfin SyncPlay is fragile across mixed clients.

## J12 — "Why did that buffer?" (diagnose playback) · M
**Who:** P2 Admin, P1 Enthusiast.
Steps: viewer taps "Report a problem" or admin sees an alert → admin opens the session → sees a plain-language timeline: "Phone on cellular asked for 4K → server transcoded with CPU because GPU encoding is off → server CPU hit 100% → buffering" → one-tap fix ("Turn on GPU encoding" or "Limit remote quality").
**Competitors fail at:** logs only; Tautulli is a separate app; no actionable advice.
**Target:** the top 10 playback failure causes are detected and explained with a fix.

## J13 — Hand off or cast between devices · S
Steps: playing on phone → "Play on Living Room TV" → TV resumes at the same second; the phone becomes a remote. Also Chromecast and AirPlay where the platform allows.
**Target:** handoff in < 3 s, from any client to any client of ours.

## J14 — Search everything, including by voice on TV · S
Steps: search field or voice → results grouped by type (movies, shows, episodes, people, music, collections) → typo-tolerant → instant results from a local index.
**Target:** first results < 150 ms on LAN.

## J15 — Live TV and DVR · C
Steps: add a tuner (HDHomeRun) or IPTV source → guide data → watch live → schedule recordings → recordings land in the library with metadata.
**Note:** valuable to a segment (Channels DVR users), big scope. Defer until the core is excellent.

## J16 — Move, back up, or recover a server · S
Steps: owner exports a backup (database, settings, watch history, artwork cache optional) → installs on new hardware → restores → clients reconnect automatically because the server identity is kept.
Recovery: the owner keeps a printable recovery kit. Losing the cloud account never locks the owner out.
**Competitors fail at:** painful migrations (Plex database moves), path remapping, lost watch history.

---

## Journey priority summary

| Must (v1) | Should | Could |
|---|---|---|
| J1, J3, J4, J5, J6, J7, J9, J12 | J2, J8, J10, J13, J14, J16 | J11, J15 |
