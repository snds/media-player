# Decompile pass — summary

_Status: research. Written 2026-10-29. Insight only — no code, assets or text copied into our product._
_Method, tools and limits: [`docs/00-scope-and-method.md`](../../../docs/00-scope-and-method.md). This pass goes deeper than the fingerprint teardowns in [`../desktop-web-server.md`](../desktop-web-server.md) and [`../mobile-tv.md`](../mobile-tv.md)._

## The short answer

We decompiled or statically read 31 builds of 24 apps, including the proprietary ones (Plex, Emby, Stremio, Channels DVR).
The decompile confirms the plan's core bet: **the best video comes from apps that own the whole native video path**, and every server-ecosystem client falls short there.
It also changes three things in the plan:
- Linux desktop needs a new decision.
- Windows has a new rendering option.
- Our playback decision engine needs one more input: what the TV and the receiver can actually do, not just the decoder.

Most of the flaws we planned to avoid are real and visible in the code: frozen 2015-era shells, one-class FFmpeg command builders, tokens that never expire, plug-ins inside the server process, and playback logic re-written in every client.

## What we looked at

| Group | Builds | Report |
|---|---|---|
| Plex | Media Server 1.43.5 (mac + Linux), Desktop 1.115 (mac + Windows), HTPC 1.71, Media Player 2.58 | [plex.md](plex.md) |
| Emby and Jellyfin | Emby Server 4.10.2 (ILSpy, 21 assemblies), Emby Android 3.5.72, Emby Android TV 2.5.03g, Emby Theater 3.0.21, Jellyfin Server 12.4, Jellyfin Media Player 1.12 | [emby-jellyfin.md](emby-jellyfin.md) |
| Jellyfin Android clients | Jellyfin Android 2.7.3, Jellyfin Android TV 0.11.5 and 0.19.10, Findroid 1.1.0, Wholphin 1.0.9, Fladder 0.11.1, Finamp 0.6.27, Streamyfin 0.55.2 | [android-jellyfin-clients.md](android-jellyfin-clients.md) |
| Stremio and Channels | Stremio Android 2.3.2 + TV 1.10.4, Stremio desktop 4.4.106 / 5.1.26 / 5.0.24, Channels DVR 2026.10.24 | [stremio-channels.md](stremio-channels.md) |
| Standalone players | VLC 3.0.24 mac + Android 3.7.2, mpv 0.41 mac + Windows, IINA 1.5.0, MPC-HC 2.8.4, MPC-BE 1.9.2, Just Player 0.219, Kodi 21.3 Android | [standalone-players.md](standalone-players.md) |

New downloads this pass (official sources, logged with SHA-256 in `_teardown-cache/evidence.log`): Plex Desktop for Windows, Emby Theater 3.0.21.

## Ten findings that matter most

1. **The server should decide playback, from capabilities the client reports, with a reason for every choice.**
   - Plex's "Media Decision Engine" does this well. Clients add their capabilities to a request in a small rule language, and the server logs a reason for every branch.
   - Channels DVR does it with simple flags and tries remux (repackaging without re-encoding) before transcoding.
   - Emby and Jellyfin still use a device-profile format shaped for DLNA (the old home-network streaming standard).
   - → [plans/01-server.md](../../../plans/01-server.md), SRV-218, CORE-042.
2. **Clients report what the decoder can do, not what the screen or receiver can do.** No Jellyfin client checks whether the TV can show HDR or whether the receiver accepts Dolby Atmos. Findroid and Fladder simply claim they can play everything. → CORE-040, AND-058, AND-060, AND-061.
3. **Playback logic is re-written in every client.**
   - We counted five separate Jellyfin device-profile builders.
   - At least three clients wrap libmpv inside Media3 separately.
   - About 30–55% of each client is the same plumbing.
   - This is exactly what our shared Rust core is for. → [plans/02-shared-core.md](../../../plans/02-shared-core.md), CORE-042/043/046.
4. **Every official mpv, VLC, IINA and Kodi build is GPL.** Under decision A8 (ship only LGPL builds), we must build our own LGPL FFmpeg and libmpv and check the licence in CI using FFmpeg's own embedded licence string. → AND-002, AND-056, PGM-010.
5. **The libmpv render API always uses mpv's older `gpu` renderer, never `gpu-next`.** So every app that embeds mpv gets older scaling and tone mapping. This includes IINA, Plex and Jellyfin Media Player. Owning the window (or the swapchain) is the only way to get the best renderer.
6. **Linux desktop is blocked as planned.** An LGPL mpv build drops all X11 code, and mpv never attaches to a foreign window on Wayland. So DSK-022 (X11 child window / Wayland subsurface) cannot work as written. See decision D-1 below.
7. **Windows has a new route.** mpv 0.41 can render to a swapchain with no window (`--d3d11-output-mode=composition`), aimed at WinUI hosts. We should add it to the DSK-001 spike next to the child-window approach. Whether it works under WebView2 is not yet tested.
8. **macOS HDR works through mpv's OpenGL path when the app sets the layer to PQ + EDR.** IINA does this, which corrects the earlier teardown. VLC 4 moved its Apple output to `AVSampleBufferDisplayLayer`, which supports our planned Apple pipeline. Upstream mpv has no Metal embedding, so the MPVKit Metal path needs checking (APL-005).
9. **Shells loaded from the web, and missing update signing, are recurring risks.**
   - Jellyfin Android, Jellyfin Media Player, Emby Android and Emby Theater all run server- or internet-loaded web code that can call native APIs.
   - Emby Theater runs with web security and the sandbox switched off.
   - Stremio v5 checks only a hash on updates.
   - → bundle our UI, freeze a versioned shell ↔ UI message contract, sign every update (DSK-010, WEB-013, DSK-063, SRV-196).
10. **The servers show us which database and job designs to copy.**
    - Emby's typed, fully split item table with FTS5 search is ahead of Jellyfin's JSON-in-a-column.
    - Plex stores watch state per account and stable content ID, which is worth copying.
    - Channels' durable job queue can hold heavy work until the server is idle (SRV-015).
    - Emby's staged, typed FFmpeg command builder is the model for our transcoder (SRV-070/071/072). Jellyfin's 8,093-line single class is the anti-pattern.

## Flaws to avoid (seen in code)

- **Old runtimes.** Emby on .NET 6, Plex Desktop on Qt 6.2.4, Emby Theater stuck on Electron 9, and Stremio's Node 8/16/18 are all out of support.
- **Login tokens** that never expire and are accepted in the URL (Emby, Jellyfin).
- **Plug-ins loaded inside the server process** (Emby, Jellyfin; Plex keeps a Python 2.7 host).
- **Huge controller classes:**
  - MPC-HC `MainFrm.cpp`: 25,654 lines.
  - Jellyfin's FFmpeg command builder: 8,093 lines.
  - IINA, VLC Android and Just Player: 2,000–3,000-line player classes.
- **Bloated packaging.**
  - Streamyfin's 208 MB APK.
  - Fladder ships three players and three FFmpeg copies.
  - Stremio Android carries about 150 MB of native code per CPU type.
  - Plex Windows needs a 58 MB runtime just to keep a single app instance.
- **Licence leaks:**
  - GPL FFmpeg inside an MPL-licensed app (Streamyfin).
  - AGPL Essentia and GPL libcec inside Plex, which implies commercial licences.
  - Fladder uses MDK, a commercially licensed player SDK.
- **Two half-finished UI stacks shipped side by side:**
  - Plex Web mixes React with Backbone and jQuery.
  - Jellyfin Android TV ships Leanback and Compose.
  - jellyfin-web is half React, half legacy code.

## Ideas to borrow (as concepts only)

- **Plex:** a decision engine with reason codes, a slimmed-down "nano server" inside the desktop app that drives offline playback, and switching HDR per monitor.
- **Emby:** a staged, typed FFmpeg command builder with one builder per GPU vendor, and a transcoder that runs a self-test.
- **Channels:** a single binary, versioned install folders with a `latest` pointer and a swappable FFmpeg, an encoder that pauses when nobody is watching, embedded Tailscale, and commercial detection from audio fingerprints.
- **Wholphin:** choose the player per file (Media3 for HDR/4K, mpv otherwise), and one service for refresh-rate switching.
- **Findroid:** a simple queue of offline changes waiting to sync.
- **Official Android TV app:** a capability dump for bug reports.
- **VLC Android:** its frame-rate rules.
- **Kodi:** its passthrough order (IEC61937 first, AC-3 sent as E-AC-3, PCM last), and converting Dolby Vision profile 7 to profile 8 with libdovi (MIT-licensed).
- **MPC-HC:** a separate audio delay saved for each display mode.

## Decisions this pass raises

- **D-1 — Linux desktop renderer (affects A8, DSK-003, DSK-022).** Options:
  - (a) mpv's OpenGL render API under our UI. It works with LGPL but is SDR-only and uses the older renderer.
  - (b) A separate window owned by mpv, with our controls drawn by mpv's own OSD or in a second window.
  - (c) A GPL exception for the Linux build only.
  - Recommendation: (a) for v1, and spike (b) for HDR.
- **D-2 — Windows renderer spike scope (DSK-001).** Add mpv's composition swapchain as a third path to test against WebView2.
- **D-3 — Apple mpv fallback (APL-005).** Confirm MPVKit's Metal patch before relying on it. Otherwise use IINA's OpenGL + EDR approach on macOS.

## Not covered, and why

- **iOS, tvOS and smart-TV store apps (Infuse, Plex mobile, and others):** they're encrypted (FairPlay) or sealed. Opening them would mean breaking DRM, so we don't.
- **Plex for Android, Channels client apps and Emby for Windows:** there's no official direct download.
- **Kodi desktop:** its mirror network kept redirecting to new hosts.
- **Stremio Windows installer:** Inno Setup 6.4.3 is too new for the local extractor, so we used the source instead.
- **Plex Desktop/HTPC Qt resources:** mostly compressed, so only fragments were read.
- **Whether Plex on Windows lets mpv own a D3D11 window:** this needs disassembly.
- **Not proven:** whether Emby's FFmpeg build is GPL or LGPL, and Jellyfin's decoder licence.
- **Hard-coded keys:** several were found (Firebase, TMDb, Sentry, an Emby TV app key, and probably Channels' content API). As the rules require, they're recorded by kind only.
