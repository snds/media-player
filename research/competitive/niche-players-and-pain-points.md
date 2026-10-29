# Niche media players, servers, and user pain points

Research date: 2026-10-28. Scope: smaller and niche players/servers (Part A), recurring user complaints about the big platforms (Part B), and the user segments and "jobs" we saw (Part C).

---

## The answer first

The biggest opening is trust plus playback quality.
Plex is losing goodwill through price rises, paywalls, a disliked TV redesign, and privacy scares.
Jellyfin is winning on freedom but still fails on polish: TV apps, music, offline use, and remote access for non-technical family.
The best ideas in the market live in small, scattered apps, not in the big three.

The ten ideas most worth stealing (as ideas, not code):

1. **Direct-play-first player engine everywhere.** Apps built on mpv/libmpv (IINA, Plezy, Findroid, Jellyfin Desktop) or Infuse's own engine play almost anything without asking the server to convert it. Server conversion ("transcoding") is the root of most failure reports.
2. **Plexamp-grade music.** Sweet Fades (smart crossfades), loudness leveling, sonic "radio" and DJ modes. Symfonium adds smart offline caching. No open server ships this level of music experience natively.
3. **A real offline cache, not just "download a file".** Symfonium caches whole playlists and rules automatically. Jellyfin users say its downloads "isn't a cache like Plex" ([Gardiner Bryant, Jun 2026](https://gardinerbryant.com/jellyfin-has-flaws-lets-talk-about-them.md)).
4. **Request-and-approve built into the client.** Moonfin and Streamyfin let users request titles and admins approve them in-app via Seerr ([Moonfin wiki](https://github.com/Moonfin-Client/Smart-TV/wiki/Features), [Streamyfin App Store](https://apps.apple.com/app/streamyfin/id6593660679)).
5. **Intro, recap, and credit skipping as a first-class server feature.** Today it depends on fragile plugins ([Intro Skipper](https://github.com/orgs/intro-skipper/repositories), [TheIntroDB plugin](https://github.com/TheIntroDB/jellyfin-plugin)).
6. **Your library as live TV channels.** Tunarr and ErsatzTV turn a library into scheduled "channels" with a guide. Channels DVR adds commercial skipping. This is the "I don't know what to watch" cure.
7. **Fingerprint-based matching.** Stash matches files by perceptual hash (a fingerprint of the picture) against a shared database ([Stash docs](https://docs.stashapp.cc/in-app-manual/tagger/)). Shoko does the same for anime via AniDB. This beats filename guessing, which is a top metadata complaint.
8. **Proximity UI and instant thumbnails.** The uosc skin for mpv shows controls only when your cursor gets near them, with fast scrub thumbnails ([uosc README mirror](https://git.uninsane.org/colin/uosc/raw/commit/80b767e9661342ab7bbaa08a365c28a593b979c6/README.md)).
9. **Owner dashboard and newsletters.** Tautulli tracks who watches what and emails "recently added" newsletters ([Yahoo Tech](https://tech.yahoo.com/apps/articles/tautulli-app-game-changer-plex-201515269.html)). Admins love this; it should be built in.
10. **Plugins with a safe sandbox.** IINA 1.4 shipped JavaScript plugins ([IINA plugins](https://iina.io/plugins)). Navidrome 0.60 shipped WebAssembly plugins in several languages ([AlternativeTo, Feb 2026](https://alternativeto.net/news/2026/2/navidrome-0-60-adds-webassembly-based-plugin-system-new-instant-mix-feature-and-more)). WebAssembly ("Wasm") lets plugins run walled-off from the server, which answers the "third-party plugins are a security risk" complaint.

---

## How this was researched (and its limits)

- GitHub numbers come from the GitHub API on 2026-10-28, unless marked "(page)" for a GitHub web page read the same day, or "(approx.)" where I could not verify.
- Reddit could not be read directly. Reddit evidence comes from mirrors (redlib, sentinel snapshots), Lemmy, and forums that quote Reddit.
- Many 2026 "comparison" articles come from jellywatch.app. It sells a competing Jellyfin client, so I treat its rankings as biased and use it only for facts I could cross-check.
- Quotes are short excerpts taken from search-engine extracts of the linked page. Spot-check any quote before using it publicly.
- "Frequency signal" in Part B is a judgment call: High = many large threads across several sources and years; Medium = repeated threads in one or two places; Low = scattered reports.

---

## Part A — Smaller players and servers worth learning from

Plain-language terms used below:
- **Direct play**: the device plays the file as-is. Fast and full quality.
- **Transcoding**: the server converts the file on the fly because the device can't play it. Slow, lossy, and the main source of failures.
- **Passthrough / bitstreaming**: sending surround audio (Dolby TrueHD/Atmos, DTS-HD) untouched to a receiver.
- **HDR / DV**: High Dynamic Range / Dolby Vision, brighter-and-richer picture formats. DV "Profile 7 FEL" is the hardest kind (Blu-ray dual layer).
- **libmpv**: the engine of the mpv player, embeddable in other apps.

### A1. Desktop players

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **IINA** | The modern Mac video player. | 1) JavaScript plugin system that can call the engine, network, files, and add UI ([plugins](https://iina.io/plugins)). 2) Built-in online subtitles and online media plugins. 3) Feels native to macOS (Tahoe UI refresh, media keys, gapless audio) ([1.4.0 notes](https://iina.io/release-note/1.4.0.html)). | Swift + AppKit on libmpv | GPL-3.0 | 46,941 stars; pushed 2026-10-28. 1.4 stable spring 2026 ([heise](https://heise.de/-10350790)). Very strong. |
| **mpv** | The engine-first, keyboard-driven player most enthusiasts trust. | 1) Best-in-class rendering via libplacebo; "gpu-next" default since 0.41 ([Phoronix](https://www.phoronix.com/news/MPV-0.41-Released)). 2) Scriptable with Lua/JS, so a community builds UIs. 3) Native HDR on Linux/Wayland ([AlternativeTo](https://alternativeto.net/news/2025/12/mpv-0-41-switches-to-gpu-next-by-default-improves-wayland-support-and-vulkan-decoding)). | C; FFmpeg + libplacebo; Vulkan | GPL-2.0+/LGPL mix | 37,605 stars; 0.41 Dec 2025. Core dependency for half this list. |
| **Celluloid** | GTK front end for mpv on Linux. | 1) Simple GNOME-style UI over a pro engine. 2) MPRIS desktop media control. | C + GTK4 + libmpv | GPL-3.0 | 1,485 stars; pushed 2026-10. Steady, small. |
| **Haruna** | KDE's mpv-based player. | 1) Playlist and YouTube (yt-dlp) built in. 2) Remembers per-file position and settings. | C++ + Qt6/QML (Kirigami) + libmpv | GPL-3.0 (KDE) | 324 stars on GitHub mirror (main dev on invent.kde.org); active. |
| **mpv.net** | Windows front end for mpv. | 1) Command palette and searchable settings. 2) Uses mpv's own config files, so power users keep their setup. | C# + WPF + libmpv | GPL-2.0 | 5,512 stars; last push 2026-02. Slowing. |
| **uosc** (mpv skin) | A modern on-screen UI for mpv. | 1) **Proximity-based controls** that appear as the cursor nears. 2) Fast timeline thumbnails (with thumbfast). 3) Searchable menus for tracks, subtitles, files ([mirror README](https://git.uninsane.org/colin/uosc/raw/commit/80b767e9661342ab7bbaa08a365c28a593b979c6/README.md)). | Lua | LGPL-2.1 | 3,473 stars; pushed 2026-10. |
| **ModernX** (mpv skin) | A YouTube-like OSC (on-screen controller) for mpv. | 1) Familiar "streaming app" control layout on a power player. | Lua | Varies by fork (original repo moved; several forks) | Fragmented across forks. |
| **MPC-HC / MPC-BE** | Lightweight Windows classics, favorites of home-theater PC users. | 1) Works with **madVR**, the gold-standard upscaling/tone-mapping renderer ([TechSpot](https://www.techspot.com/downloads/6750-madvr.html)). 2) Tiny, fast, no bloat. 3) MPC-BE adds dark themes and broader codecs ([Wikipedia](https://en.wikipedia.org/wiki/Media_Player_Classic)). | C++ + DirectShow + LAV Filters | GPL-3.0 | MPC-HC 16,035 stars, pushed 2026-10-27; 2.7.0 in Apr 2026. |
| **PotPlayer** | Feature-packed Windows freeware. | 1) Huge per-file settings and filters. 2) Good defaults for many anime and Asian-market formats. Downsides: cluttered UI and bundled installer offers ([Gumlet roundup](https://www.gumlet.com/learn/best-video-player-for-pc/)). | C++ (closed) | Freeware, proprietary (Kakao) | Large user base, no public repo. |
| **Plezy** (new) | Open-source Plex client that also speaks Jellyfin and Emby. | 1) **One app, several server types.** 2) mpv engine on every platform, including tvOS. 3) A rescue for people who hate the new Plex UI ([Galaxus](https://www.galaxus.de/en/page/open-source-tip-plezys-the-better-plex-client-that-also-supports-emby-and-jellyfin-44073)). | Flutter + mpv/MPVKit | GPL-3.0 | Packaged in Arch, Nix, winget; v2.13 ([Arch](https://archlinux.org/packages/extra/x86_64/plezy/)). Rising. |
| **Jellyfin Desktop** (was Jellyfin Media Player) | Official Jellyfin desktop app. | 1) Web UI shell + embedded mpv, so it plays what browsers can't. | Qt6 WebEngine + mpvqt | GPL-2.0 | v2.0, Linux first; Win/Mac stable builds lagging ([Linuxiac](https://linuxiac.com/jellyfin-marks-7-years-with-major-desktop-app-changes/)). |

### A2. Mobile and Apple TV players

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Infuse** (Firecore) | The premium Apple-platform player; reads Plex, Jellyfin, Emby, and file shares. | 1) **Plays nearly everything directly**, including DV and lossless audio on Apple TV. 2) Beautiful metadata-first library even for raw file shares. 3) Fast cadence: 8.4 "Extras, Intros, Favorites", VVC/H.266 support, 8.5 "Smarter Streaming" in 2026 ([Firecore releases](https://community.firecore.com/c/announcements/releases/22)). | Swift; own FFmpeg-based engine | Proprietary; subscription or lifetime | Market leader on Apple TV. Weakness: re-indexes server libraries (see Part B). |
| **nPlayer** | iOS/Android player built for network shares. | 1) Rich protocol list: SMB, WebDAV, FTP, UPnP/DLNA ([itc.ua review](https://itc.ua/articles/domashniy-kinoteatr-v-karmane-obzor-videopleerov-dlya-android-i-ios/amp/)). 2) Hardware decoding with wide format support. | Native, proprietary | Paid | Mature, low news flow. |
| **Just (Video) Player** | Clean, open Android player. | 1) **"No ads, tracking or excessive permissions"** as a feature. 2) Auto frame-rate matching on Android TV. 3) Tunneled playback and decoder priority controls ([GitHub](https://github.com/moneytoo/Player)). | Kotlin/Java on Media3 (ExoPlayer) + FFmpeg audio | Unlicense (public domain) | 2.8k stars (page). On F-Droid. |
| **MX Player** | Huge-install Android player, now ad-heavy. | 1) Gesture controls everyone copied (swipe to seek, brightness, volume). Anti-lesson: ads ruined trust ("nothing but ads, hence the 1 star", [App Store](https://apps.apple.com/us/app/mx-player-%E6%89%80%E6%9C%89%E5%AA%92%E4%BD%93%E6%92%AD%E6%94%BE%E5%99%A8-%E9%9F%B3%E4%B9%90%E6%92%AD%E6%94%BE%E5%99%A8-%E8%A7%86%E9%A2%91%E6%92%AD%E6%94%BE%E5%99%A8/id1594318832?l=zh)). | Proprietary, FFmpeg-based | Free with ads / paid | Ownership moved toward Amazon in 2024 (approx., not re-verified here). |
| **VidHub / SenPlayer / Fileball** | Indie Apple-platform players, popular in China; read Emby/Jellyfin, NAS, cloud drives. | 1) **Backup server address** ("backup line") so remote access fails over automatically ([Fileball listing](https://apps.apple.com/np/app/filebar-media-player/id1558391784)). 2) iCloud sync of library state ([VidHub](https://apps.apple.com/app/id1659622164)). 3) Uses server intro data to auto-skip ([SenPlayer](https://apps.apple.com/app/senplayer-hdr-media-player/id6443975850)). | Swift, proprietary | Freemium | DV claims unverified ([Perfect Media Server guide](https://perfectmediaserver.com/jellyfinjune/clients/tvos/)). |
| **Stingray** (new) | Native tvOS Jellyfin client. | 1) Feels like a system app (pause starts the screensaver, PiP, in-player episode switching) ([App Store](https://apps.apple.com/app/id6756280505)). | Swift | Open source (license not verified) | ~232 stars; small ([gittrend](https://gittrend.io/repo/benjaminRoberts01375/Stingray)). |

### A3. Third-party Jellyfin / Emby clients

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Swiftfin** | Official Jellyfin iOS/tvOS app. | 1) Lets users pick the playback engine (native AVKit vs VLCKit) ([forum](https://forum.jellyfin.org/t-swiftfin-tvos-subtitles-native-player)). | Swift/SwiftUI | MPL-2.0 | 4,239 stars; pushed 2026-10-29. tvOS finally on App Store ([discussion](https://github.com/jellyfin/Swiftfin/discussions/1294)). Users say it lagged for years. |
| **Findroid** | Native Android Jellyfin client. | 1) Material You design. 2) Offline downloads. 3) Choice of ExoPlayer or mpv engine. | Kotlin + Compose + Media3/mpv | GPL-3.0 | 4,277 stars; pushed 2026-10-26. |
| **Streamyfin** | Popular "extra features" Jellyfin app for iOS/Android. | 1) **Approve Seerr requests in-app.** 2) Background downloads. 3) Chromecast and customizable home rows ([App Store](https://apps.apple.com/app/streamyfin/id6593660679)). | React Native + Expo (TypeScript) | MPL-2.0 | 5,316 stars; pushed 2026-10-28. Strong community (Discord). |
| **Fladder** | Cross-platform Jellyfin client (mobile, desktop, web). | 1) One codebase across six platforms with sync on mobile/desktop. 2) Dev builds add music dashboard, gapless playback, normalization, frame stepping ([Flathub](https://flathub.org/apps/nl.jknaapen.fladder)). | Flutter/Dart (libmpv via media_kit reported; not verified) | GPL-3.0 | 2,704 stars; pushed 2026-10-25. |
| **Wholphin** | Android TV Jellyfin client written from scratch. | 1) **Plex-style "leanback" TV layout** aimed at Plex refugees. 2) Some DV files that fail in the official app play here ([JellyWatch comparison, biased](https://jellywatch.app/blog/moonfin-vs-wholphin-vs-streamyfin-best-jellyfin-mobile-client-2026)). | Kotlin + Compose for TV + ExoPlayer | GPL-2.0 | 3,183 stars in ~1 year; pushed 2026-10-28. Fast growth. |
| **Moonfin** | "Premium-style" Jellyfin/Emby client family. | 1) **Companion server plugin** that unlocks client features (Seerr, themes) ([Plugin repo](https://github.com/Moonfin-Client)). 2) Covers Tizen, webOS, Roku, tvOS from one org. 3) Community theme catalog. | Flutter/Dart core; JS for Tizen/webOS; BrighterScript Roku; C# plugin | GPL family (per repo) | Core 910 stars, Smart-TV 458 (page). v1.0 Mar 2026 → v2.3 Jul 2026 ([forum](https://forum.jellyfin.org/t-android-tv-moonfin-client?pid=70554)). Some process disputes. |
| **Finamp** | Jellyfin music app. | 1) **Radio modes** using sonic similarity via AudioMuse. 2) Loudness tuned "like Spotify". 3) Rebuilt download system ([1.0.1 notes](https://newreleases.io/project/github/finamp-app/finamp/release/1.0.1)). | Flutter/Dart | MPL-2.0 | 4.4k stars (page). Redesign went stable Oct 2026 after 2+ years in beta. |
| **Jellify** | Newer Jellyfin music app. | 1) Modern, Spotify-like mobile UI. | React Native (TypeScript, Tamagui) | MIT | ~1.7k stars (approx., [gittrend](https://gittrend.io/repo/Jellify-Music/App)). |

### A4. Music servers and clients

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Plexamp** | Plex's music app; the benchmark. | 1) **Sweet Fades** (smart crossfades) and **loudness leveling**. 2) **Sonic analysis** (a neural net maps how songs sound) powering radios and **Guest DJ** modes. 3) Gapless and audiophile options ([plex.tv/plexamp](https://plex.tv/plexamp/)). | React Native (approx.); proprietary | Free core; Plex Pass for DJ/sonic | Loved; sonic analysis is CPU-heavy ([forum](https://forums.plex.tv/t/sonic-analysis-do-folks-bother-with-it/937638.md)). |
| **Symfonium** | Paid Android music player for many servers. | 1) **Works with Plex, Jellyfin, Emby, Subsonic, Navidrome, Audiobookshelf, Kodi.** 2) **Rule-based auto offline cache** (by playlist, genre, artist, even smart playlists) ([docs](https://docs.symfonium.app/wiki/other/offline-media-cache-and-downloads/)). 3) Rolling, size-limited cache. | Native Kotlin (single developer) | Proprietary, one-time price | Strong niche loyalty. |
| **Navidrome** | Lightweight music server speaking the Subsonic API. | 1) **WebAssembly plugins** (Go, Rust, Python, JS) with config UI. 2) Smart playlists as rule files. 3) 0.64 added a **Jellyfin Music API**, so Jellyfin music apps can connect ([AlternativeTo, Sep 2026](https://alternativeto.net/news/2026/9/navidrome-0-64-brings-jellyfin-music-api-faster-artwork-delivery-and-performance-gains/)). | Go + React web UI | GPL-3.0 | 24,414 stars; pushed 2026-10-29. Very strong. |
| **Feishin** | Desktop/web music client for Navidrome/Jellyfin. | 1) Visual smart playlist editor that saves straight to the server ([Navidrome docs](https://navidrome.org/docs/usage/features/smart-playlists/)). 2) Modern Spotify-like desktop layout. | Electron + React/TS; mpv backend | GPL-3.0 | 10,274 stars; pushed 2026-10-25. |
| **Supersonic** | Lightweight native desktop music client. | 1) Gapless via mpv, exclusive audio mode, 15-band EQ, ReplayGain. 2) **Waveform seek bar.** 3) Primary + alternate hostnames per server ([GitHub](https://github.com/dweymouth/supersonic)). | Go + Fyne + libmpv | GPL-3.0 | 2.4k stars (page). |

### A5. Other-media servers (for library UX)

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Audiobookshelf** | Audiobook and podcast server. | 1) **Per-user progress that syncs across devices** to the second. 2) Auto podcast subscriptions with scheduled downloads. 3) Open API spawned native clients (ShelfPlayer, Still) ([GitHub](https://github.com/advplyr/audiobookshelf)). | Node.js + Vue/Nuxt; Capacitor mobile | GPL-3.0 | 14,839 stars; pushed 2026-10-23. |
| **Komga** | Comics/manga server. | 1) OPDS and **Kobo Sync** so e-readers just work. 2) Strong Mihon/Tachiyomi mobile integration ([GitHub](https://github.com/gotson/komga)). | Kotlin/Spring + Vue | MIT | 6,795 stars; pushed 2026-10-28. |
| **Kavita** | Comics/manga/ebook server. | 1) Reader with webtoon scroll, dual-page, direction options. 2) **Accessibility audits** (contrast, screen reader, keyboard only). 3) Send-to-Kindle/Kobo ([Lemmy post](https://mlmym.lemmy.dbzer0.com/post/27363103)). | C#/.NET + Angular | GPL-3.0 | 11,966 stars; pushed 2026-10-28. |
| **Stash** | Organizer for adult video; best-in-class tagging. | 1) **Perceptual-hash matching** against a shared community database (StashDB). 2) Scene markers and per-scene tagging. 3) Community scrapers ([docs](https://docs.stashapp.cc/in-app-manual/scraping/)). | Go + React + GraphQL | AGPL-3.0 | 13,308 stars; pushed 2026-10-27. |

### A6. Library automation and admin tools

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Tdarr** | Distributed library transcoder. | 1) **Health checks** (quick header check vs full frame-by-frame) that flag corrupt files. 2) Worker nodes across machines, scheduled to night hours ([homelab doc](https://gitea.kelinreij.duckdns.org/kelin/EZ-Homelab/src/tag/v0.1.0/docs/service-docs/tdarr.md)). | Node.js; core closed | Freemium, NOASSERTION on GitHub | 4,369 stars. |
| **Unmanic** | Simpler library optimizer. | 1) File-watcher that processes new files automatically. 2) Plugin-based steps. | Python | GPL-3.0 | 2,538 stars; pushed 2026-10-02. |
| **Seerr** (merged Overseerr + Jellyseerr) | Request-and-approve front end for the *arr stack. | 1) **Users request; admins approve; downloads happen.** 2) Works with Plex, Jellyfin, Emby. Merged Feb 2026 ([ElfHosted](https://store.elfhosted.com/blog/2026/02/17/overseerr-and-jellyseerr-merge-into-seerr/)). | TypeScript + Next.js | MIT | 13,057 stars; Overseerr archived. |
| **Tautulli** | Plex monitoring and stats. | 1) Per-user usage history. 2) Activity notifications. 3) **"Recently added" email newsletters** ([Yahoo Tech](https://tech.yahoo.com/apps/articles/tautulli-app-game-changer-plex-201515269.html)). | Python | GPL-3.0 | 6,621 stars; pushed 2026-10-27. |

### A7. Live TV and "channels"

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Channels DVR** | Paid DVR for antenna/cable plus great apps. | 1) **Automatic commercial skip** on recordings (three modes) ([docs](https://getchannels.com/docs/apps/usage/commercial-skipping/)). 2) Virtual channels from your recordings/library. Weak spot: detector accuracy (Comskip "not 100% accurate", [forum](https://community.getchannels.com/t/quality-of-channelsdvr-releases-is-going-down/33928/21)). | Go server (proprietary); native apps | Subscription | Strong paid niche. TiVo is moving skip to a paid add-on (Nov 2026) ([zeli](https://zeli.app/story/49593971)), raising the value of this feature. |
| **Tunarr** | Turns Plex/Jellyfin/Emby libraries into live channels. | 1) **Pretends to be an HDHomeRun tuner**, so any server sees it. 2) M3U export for any IPTV app. 3) Plays in browser ([noted.lol](https://noted.lol/tunarr/)). | TypeScript/Node | Zlib | 2,686 stars; pushed 2026-10-27. |
| **ErsatzTV** | Same idea, more scheduling depth. | 1) Rich schedule rules, EPG (program guide). 2) Hardware transcoding on all GPU types ([MakeTechEasier](https://maketecheasier.com/ersatztv-turn-media-library-into-tv-channels)). | C#/.NET | Zlib | ~3.0k stars (page). |

### A8. TV platforms, skins, and enthusiast hardware

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Kodi** | The classic open media center. | 1) Skins can fully replace the UI. 2) Mature local library plus add-ons. Kodi 22 "Piers" RC1 shipped 2026-10-10 with FFmpeg 8 ([Betanews](https://betanews.com/article/kodi-22-piers-rc-1-features/)). | C++ | GPL-2.0 | ~19k stars (approx.). Huge legacy base. |
| **Arctic Fuse 2/3** (Kodi skin) | The most popular modern Kodi skin. | 1) **Fully user-built home rows ("widgets")** pulling from any source. 2) Streaming-service look with ratings from TMDb/OMDb/MDbList via TMDb Helper ([Kodi forum](https://forum.kodi.tv/showthread.php?tid=373859)). | Kodi XML skin + Python helper | CC BY-NC-SA 4.0 | AF3 repo 186 stars (page); very active on r/Addons4Kodi. |
| **Aeon Nox (SiLVO)** | Long-running customizable Kodi skin. | 1) Deep per-view customization for collectors. | Kodi XML | CC BY-NC-SA (approx.) | Mature, slower. |
| **Nvidia Shield TV** | 2019 Android TV box still used by enthusiasts. | 1) The reference device for TrueHD/Atmos passthrough and AI upscaling. Risk: no new model in years ([BGR](https://www.bgr.com/2260284/is-nvidia-shield-worth-buying-2026/)). | Android TV | n/a | Aging; no successor. |
| **Zidoo / Dune HD / Ugoos + CoreELEC** | Dedicated players for 4K Blu-ray rips. | 1) **Full DV Profile 7 FEL** playback (Ugoos AM6B+ with CoreELEC is the 2026 pick) ([CoreELEC forum](https://discourse.coreelec.org/t/best-device-for-coreelec-in-2025-and-2026/52405)). 2) Menu-style "movie poster wall" UIs. 3) Exact frame-rate and HDR mode switching. | Android/Linux + Realtek/Amlogic SoCs | Proprietary / GPL (CoreELEC) | Small, very loyal enthusiast niche. |

### A9. Aggregators and new/alternative servers

| Product | What it is | Ideas worth stealing | Stack | License | Momentum |
|---|---|---|---|---|---|
| **Stremio** + add-ons | Catalog app where add-ons supply catalogs, metadata, and streams. | 1) **Add-on protocol**: any HTTP service can add catalogs, metadata, subtitles, or sources. 2) One watch history across sources. Legal risk: torrent/debrid add-ons; Real-Debrid filtering broke flows in May 2026 ([ElfHosted](https://store.elfhosted.com/blog/2026/05/12/real-debrid-filtering-may-2026/)). | Rust core + React web + Qt/mpv shell | GPL-2.0 (web) | stremio-web 14,929 stars. |
| **Kyoo** | Newer open server for movies, series, anime. | 1) Built for anime from day one. 2) Cloud-native (Docker/Kubernetes, OIDC login). 3) Postgres trigram search ([v5 beta notes](https://newreleases.io/project/github/zoriya/Kyoo/release/v5.0.0-beta1)). | TypeScript API + transcoder service; Expo front end | GPL-3.0 | 2,552 stars; pushed 2026-10-28. Small team. |
| **Dim** | Rust media server with a sleek UI. | 1) Showed how a fresh, minimal UI attracts stars. | Rust + React | AGPL-3.0 | 4,123 stars but **last push 2025-09-21**: stalled. |
| **Olaris** | Go media server. | Lesson: listed as discontinued ([AlternativeTo](https://alternativeto.net/software/olaris/about)). | Go + Vue | GPL-3.0 | Abandoned. |

**Take-away from Part A.** Stars flow to projects that solve one job beautifully (Navidrome, IINA, Audiobookshelf, Kavita). New all-in-one servers (Dim, Olaris) stalled. The 2025–2026 newcomers (Wholphin, Moonfin, Plezy, Stingray, Jellify) are almost all **clients** for existing servers. That says users feel the server side is "good enough" and the clients are where the pain is.

---

## Part B — User pain points

### B0. Theme summary

| # | Theme | Frequency | Main root cause | Opportunity size |
|---|---|---|---|---|
| 1 | Playback and transcoding failures | High | Framework | Very large |
| 2 | HDR / Dolby Vision | High (enthusiasts) | Framework + platform | Large |
| 3 | Audio passthrough | Medium-High | Platform + framework | Medium |
| 4 | Subtitles | High | Framework + design | Large |
| 5 | TV app quality | High | Design + resourcing | Very large |
| 6 | UI redesign backlash | High (Plex) | Business + design | Large |
| 7 | Account / cloud dependence and pricing | High (Plex) | Business | Very large |
| 8 | Privacy and telemetry | Medium | Business | Large (trust) |
| 9 | Remote access | High | Framework + network reality | Very large |
| 10 | Multi-user and sharing | Medium-High | Business + design | Large |
| 11 | Metadata errors | High | Framework (filename matching) | Large |
| 12 | Setup difficulty | High (Jellyfin/Kodi) | Design | Large |
| 13 | Performance on low-end devices / big libraries | Medium | Framework | Medium |
| 14 | Music experience | Medium-High | Design + resourcing | Large |
| 15 | Offline sync / downloads | Medium-High | Framework + design | Large |

### 1. Playback and transcoding failures

- **Frequency signal: High.** Endless "fatal player error" threads on the Jellyfin forum; Plex and Emby have the same pattern.
- **What people say:**
  - Hardware transcoding breaks after server updates or on new GPUs; a Proxmox user's AMD setup failed after an update while "None" still worked ([Jellyfin forum](https://forum.jellyfin.org/t-playback-failed-due-to-a-fatal-player-error-transcoding)).
  - Intel N100 users hit unsupported-codec errors only visible in the FFmpeg log ([Jellyfin forum](https://forum.jellyfin.org/t-gfx1150-hardware-acceleration-transcoding-error)).
  - Auto quality picks badly: Emby users find "the same complaints than on Plex forum about auto quality" ([Firecore forum thread on Emby versions](https://community.firecore.com/t/emby/60663.md)).
- **Root cause hypothesis: framework.** Clients with weak built-in decoders (web, Roku, TV-OS apps, ExoPlayer without FFmpeg) push work onto the server. Server transcoding then depends on fragile GPU driver setups. Errors surface as generic messages, not actionable ones.
- **Opportunity for us:**
  - Ship one strong playback engine (libmpv/FFmpeg-class) in every native client so direct play is the norm.
  - Make the server predict playback before pressing play: "This will direct play" vs "This needs conversion because X".
  - Turn errors into plain explanations with a one-click fix ("Your GPU driver is missing; here's how").
  - Optional pre-conversion of hard files at night (Tdarr-style) to avoid live transcoding.

### 2. HDR and Dolby Vision

- **Frequency signal: High among enthusiasts, low among casual users.**
- **What people say:**
  - Pink, green, or shifted colors when HDR/DV is converted ([ZimaSpace community write-up](https://shop.zimaspace.com/pages/jellyfin-hdr-tone-mapping-zimaos-intel-qsv)).
  - A DV stream showed "a strong red cast" in red scenes ([Jellyfin forum](https://forum.jellyfin.org/t-tone-mapping-issues)).
  - Apple TV only plays the HDR10 part of DV Profile 7 files ([Firecore thread](https://community.firecore.com/t/showing-correct-audio-and-video-codec-when-connected-to-plex-or-emby-server/40636.md)); enthusiasts buy Ugoos/CoreELEC boxes just for full FEL ([CoreELEC](https://discourse.coreelec.org/t/best-device-for-coreelec-in-2025-and-2026/52405)).
- **Root cause hypothesis: framework + platform.** DV is licensed and device-specific. Tone mapping (squeezing HDR into SDR) needs specific GPU paths. TV operating systems hide what they support.
- **Opportunity for us:**
  - Per-file "HDR passport": show exactly which DV profile, which layers, and what this device will actually display.
  - Use libplacebo-quality tone mapping (as mpv does) on the client, not the server, where possible.
  - Offer a one-time "convert DV P7 to P8" library job so files play on more devices.
  - Name supported enthusiast boxes on day one.

### 3. Audio passthrough

- **Frequency signal: Medium-High.**
- **What people say:**
  - Forum users claim "no TV passes TrueHD from TV based apps" ([Jellyfin forum, LG thread](https://forum.jellyfin.org/t-dolby-true-hd-dolby-atmos-7-1-not-working-on-lg-tv-app)).
  - The same file passes TrueHD in another player on the same TV and receiver ([GitHub issue #5595](https://github.com/jellyfin/jellyfin-androidtv/issues/5595)).
  - Users get Dolby Digital Plus fallback instead of TrueHD Atmos, and the Shield is named as the only reliable box ([Plex forum](https://forums.plex.tv/t/sony-android-tv-not-passing-through-truehd-audio-but-transcoding/895877.md)).
- **Root cause hypothesis: platform + framework.** TV makers block some formats. Apps trust what the device reports, which is often wrong. Clients don't let users override.
- **Opportunity for us:**
  - A guided "audio check" at setup: play test tones, ask what the receiver shows, save a per-device profile.
  - Manual override toggles per format ("my receiver can decode TrueHD; send it").
  - Clear on-screen badge of what is actually being sent.

### 4. Subtitles

- **Frequency signal: High.** The single most common cause of "why is it transcoding?" on Jellyfin.
- **What people say:**
  - Image subtitles (PGS) and styled ones (ASS) force the server to burn them into the picture ([ZimaSpace explainer](https://shop.zimaspace.com/blogs/support-tips/why-subtitles-trigger-transcoding-when-video-direct-plays)).
  - "PGS subs won't load, keeps failing" ([Jellyfin forum](https://forum.jellyfin.org/t-10-10-3-pgs-subs-won-t-load-keeps-failing)).
  - Jellyfin "defaults to the first track regardless of the user's language" and can't fetch subtitles without a plugin and account ([Gardiner Bryant](https://gardinerbryant.com/jellyfin-has-flaws-lets-talk-about-them.md)).
  - Swiftfin's native player "drops baked-in subtitles" ([Jellyfin forum](https://forum.jellyfin.org/t-swiftfin-tvos-subtitles-native-player)).
- **Root cause hypothesis: framework (client renderers too weak) + design (bad defaults).**
- **Opportunity for us:**
  - Render every subtitle type on the client (libass for ASS, native PGS), so subtitles never force transcoding.
  - Smart language defaults per user, plus "forced subtitles only" logic.
  - Built-in subtitle search and sync-fix (audio-based alignment), no plugin needed.
  - Anime-grade styling (fonts embedded in files) on every platform.

### 5. TV app quality

- **Frequency signal: High.** Multiple 2025–2026 Jellyfin clients exist *only* because the official TV apps disappoint.
- **What people say:**
  - Wholphin's own pitch: near feature parity with the official app but with a Plex-like UI ([Jellyfin forum](https://forum.jellyfin.org/t-wholphin-is-an-open-source-android-tv-client-for-jellyfin-written-from-scratch)).
  - Roku app "still crashes on media it cannot direct play" ([Lemmy](https://lemmy.linuxuserspace.show/comment/1926190)).
  - Jellyfin apps look different on every TV platform, a design inconsistency ([Lemmy](https://communities.stormux.org/post/13781/43326)).
  - Emby Apple TV: "forum posts that are 4+ years old asking for these things" ([Emby forum](https://emby.media/community/topic/125946-apple-tv-app-missing-basic-features)).
  - Jellyfin Tizen app only reached Samsung's store in Feb 2026 ([Notebookcheck](https://www.notebookcheck.com/Jellyfin-erhaelt-offizielle-App-fuer-Samsung-Smart-TVs.1219790.0.html)); no PlayStation app.
- **Root cause hypothesis: design + resourcing.** Volunteer projects spread thin across six TV platforms, each with a different toolkit. Web-wrapped TV apps feel slow on cheap TV chips.
- **Opportunity for us:**
  - Treat TV as the primary surface, not a port. Ten-foot UI (designed for viewing from the couch) first.
  - One shared design system across tvOS, Android TV/Google TV, Fire TV, webOS, Tizen, Roku, with platform-native feel.
  - Speed budget: home screen under one second on a cheap Fire TV stick.

### 6. UI redesign backlash

- **Frequency signal: High for Plex** (multi-hundred-post threads, Roku review drops).
- **What people say:**
  - "Less intuitive, less convenient and unnecessarily complicated" (Oct 2026, [Plex forum](https://forums.plex.tv/t/new-plex-update/944448)).
  - On Fire TV, actions "went from two clicks to around six" ([PiunikaWeb, May 2026](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/)).
  - "A broken app that seems like it's been pushed way too early" ([r/PleX mirror](https://redlib.ssps.io/r/PleX/comments/1kmtq5u/what_is_going_on_at_plex_hq/msf3i2n)).
  - Roku app "constantly lags, freezes, and often doesn't work at all" ([Trustpilot](https://www.trustpilot.com/review/plex.tv?page=3)).
  - Plex partly rolled back the TV layout ([Neowin](https://neowin.net/news/plex-reverts-tv-app-layout-after-intense-user-backlash/), [AFTVnews](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/)).
- **Root cause hypothesis: business + design.** Plex redesigned around its own streaming catalog and discovery, burying personal libraries under menus. No opt-out was offered.
- **Opportunity for us:**
  - Personal library is always the home. Any discovery content is opt-in.
  - Keep "classic layout" options and announce changes with previews and a rollback window.
  - Customizable home rows (the Arctic Fuse idea) so users fix layouts themselves.

### 7. Account / cloud dependence and pricing

- **Frequency signal: High.**
- **What people say:**
  - Remote streaming moved behind Plex Pass or a Remote Watch Pass in 2025; "a once-free feature is now locked behind a paywall" ([9to5Mac](https://9to5mac.com/2025/03/19/plex-price-increase-remote-streaming-changes/)).
  - Lifetime Plex Pass rose from $249.99 to $749.99 on 2026-07-01 ([Notebookcheck](https://notebookcheck.net/plex-lifetime-pass-price-triples-to-750-as-monthly-subscriptions-cost-unchanged.1303078.0.html), [BGR](https://www.bgr.com/2179378/major-price-hike-plex-customers-frustrated/)).
  - Remote Watch Pass up 50% from 2026-06-01 ([Digital Trends via search](https://www.digitaltrends.com/?p=5970610)).
  - Emby mobile needs Premiere for full function ([JellyWatch, biased](https://jellywatch.app/blog/emby-vs-plex-2026-which-media-server-should-you-choose)).
- **Root cause hypothesis: business.** Plex's sign-in, relay, and paywall all run through its cloud. When the business needs revenue, local features get gated.
- **Opportunity for us:**
  - Local-first: everything works with no internet and no vendor account.
  - If we charge, charge for clearly "extra" things (cloud relay, hosted backups, premium music analysis), never for streaming your own files to your own family.
  - A public, written promise ("features we will never paywall"). Trust is the product.

### 8. Privacy and telemetry

- **Frequency signal: Medium, but very high intensity.**
- **What people say:**
  - Discover Together's weekly email exposed friends' viewing; users feared it would "leak porn habits to their friends and family" ([404 Media](https://www.404media.co/plex-users-fear-discover-together-week-in-review-feature-will-leak-porn-habits-to-their-friends-and-family/)).
  - A class action alleged Plex shared viewing history with Meta (dismissed June 2025) ([Bloomberg Law](https://news.bloomberglaw.com/litigation/streaming-service-plex-sheds-video-privacy-disclosure-lawsuit)).
  - Plex breach, Sept 2025: users told to reset passwords ([BetaNews](https://betanews.com/2025/09/09/plex-suffers-data-breach-warns-customers-to-change-passwords/)).
  - Counter-signal: Just Player markets "No ads, tracking or excessive permissions" as a feature ([GitHub](https://github.com/moneytoo/Player)).
- **Root cause hypothesis: business.** Ad-supported and social features need data to leave the home.
- **Opportunity for us:**
  - Zero telemetry by default; any sharing is opt-in per feature, with a plain-language preview of what others will see.
  - No central account database to breach; auth lives on the user's server.
  - A "privacy page" in-app listing every outbound connection.

### 9. Remote access

- **Frequency signal: High.** The most common reason non-technical family can't use a Jellyfin server.
- **What people say:**
  - CGNAT (carrier-grade NAT: the ISP shares one public address among many homes) blocks port forwarding ([Jellyfin forum](https://forum.jellyfin.org/t-solved-remote-access-issues?pid=56224)).
  - Tailscale works for phones but is "not always the easiest setup for a family TV" ([NatChecker](https://natchecker.com/blog/jellyfin-remote-access)).
  - Reverse proxies are rated "difficult" for sharing with family ([ZimaSpace guide](https://shop.zimaspace.com/blogs/zima-campaign-hub/jellyfin-remote-streaming-guide)).
  - Fileball's "backup line" feature exists because one address isn't reliable ([App Store](https://apps.apple.com/np/app/filebar-media-player/id1558391784)).
- **Root cause hypothesis: framework + network reality.** Plex solved this with a cloud relay (and now charges for it). Open servers leave it to the user.
- **Opportunity for us:**
  - Built-in, end-to-end-encrypted connection broker with automatic hole-punching and relay fallback (self-hostable, optional paid hosted relay).
  - Invite link → install app → done. No VPN app on the TV.
  - Multiple addresses per server with automatic failover (LAN, WAN, relay).

### 10. Multi-user and sharing

- **Frequency signal: Medium-High.**
- **What people say:**
  - Friends were "streaming fine until the prompt started saying they need a remote watch pass" ([Plex forum, Apr 2026](https://forums.plex.tv/t/plex-tv-pass-remote-access-for-friends/938041.md)).
  - Plex's email made family think they had to pay when they didn't ([Plex forum](https://forums.plex.tv/t/friends-cant-access-plex-anymore/924059)).
  - Infuse's long library sync "locks" the Jellyfin database for other users ([Firecore forum](https://community.firecore.com/t/poor-series-loading-times-with-jellyfin-10-11/57511)).
- **Root cause hypothesis: business (Plex pricing tiers) + design (weak roles and limits).**
- **Opportunity for us:**
  - Clear roles: Owner, Family, Friend, Kid, Guest. Each has sensible defaults.
  - Per-user limits (bandwidth, simultaneous streams, libraries, ratings).
  - Seerr-style requests and Tautulli-style activity built in.
  - Privacy between users by default (no one sees anyone's history unless shared).

### 11. Metadata errors

- **Frequency signal: High,** worst for anime and long-running shows.
- **What people say:**
  - Plex: "TVDB's absolute ordering is spotty at best" ([Plex forum, One Piece thread](https://forums.plex.tv/t/absolute-order-problem-for-one-piece/718712)); forced TVDB IDs ignored ([Plex forum](https://forums.plex.tv/t/plex-agent-seemingly-ignoring-tvdb-id-forced-matching/919128.md)).
  - Jellyfin "insists on doing 3 seasons even with absolute display order" ([Jellyfin forum](https://forum.jellyfin.org/t-absolute-numbering-for-anime)).
  - Jellyfin is "particular about how your files are named"; binge-watching skipped 18 episodes ([Gardiner Bryant](https://gardinerbryant.com/jellyfin-has-flaws-lets-talk-about-them.md)).
  - Plex roadmap now promises NFO (sidecar metadata file) support ([Plex blog category](https://www.plex.tv/blog/category/plex-pass/)), showing the demand.
- **Root cause hypothesis: framework.** Matching depends on filenames and one provider's episode order. TVDB, TMDB, and AniDB disagree.
- **Opportunity for us:**
  - Match by content fingerprint and duration first (Stash/Shoko idea), filename second.
  - Multiple episode orders per show (aired, DVD, absolute, story arc), switchable per user.
  - A "fix match" screen that shows candidates side by side, with bulk fixes.
  - Read and write NFO files so metadata survives a server move.

### 12. Setup difficulty

- **Frequency signal: High** for Jellyfin, Kodi, and the *arr stack.
- **What people say:**
  - Kodi multi-room library sync "is going to be a bit involved" (MySQL) ([Kodi forum](https://forum.kodi.tv/showthread.php?tid=334694)).
  - Jellyfin needs plugins for basics (subtitles download, intro skip), and "normalizing" third-party plugin repos is a security worry ([Gardiner Bryant](https://gardinerbryant.com/jellyfin-has-flaws-lets-talk-about-them.md)).
  - Jellyfin 10.11 plugins broke on upgrade; downgrade needs a backup restore ([JellyWatch, biased](https://jellywatch.app/blog/jellyfin-10-10-10-11-upgrade-guide-new-features-2026)).
  - Moonfin's Seerr feature needs a server plugin plus URL and API key setup ([Moonfin wiki](https://github.com/Moonfin-Client/Smart-TV/wiki/Features)).
- **Root cause hypothesis: design.** Open tools expose every option and assume Docker, networking, and GPU knowledge.
- **Opportunity for us:**
  - One-command or one-installer setup, with a guided first-run that detects GPU, storage, and network.
  - The common "stack" (requests, subtitles, intro detection, stats) included and on by default.
  - Safe, signed, sandboxed plugins for the rest.

### 13. Performance on low-end devices and big libraries

- **Frequency signal: Medium.**
- **What people say:**
  - Jellyfin 10.11 scans slow on spinning disks; tuning took them "from 30-40 minutes down to 8-13min" ([PieFed](https://pie.gravitywell.xyz/post/122054/comment/1540939)).
  - Infuse: "Fetching a library of ~15000 titles took ~8 minutes" on Jellyfin 10.11 ([Firecore forum](https://community.firecore.com/t/poor-series-loading-times-with-jellyfin-10-11/57511)).
  - Jellyfin 10.11 dropped 32-bit ARM support ([Linuxiac](https://linuxiac.com/jellyfin-10-11-media-server-arrives-with-backup-support-ffmpeg-7-1-and-more/)).
- **Root cause hypothesis: framework.** Chatty database access, clients that re-index whole libraries instead of syncing changes.
- **Opportunity for us:**
  - Incremental sync API (send only what changed since last time) so third-party clients stay fast.
  - Database designed for 100k+ items on a NAS hard drive.
  - Client UIs tested on the cheapest supported TV stick.

### 14. Music experience

- **Frequency signal: Medium-High.** Many people run a second server (Navidrome) just for music.
- **What people say:**
  - Jellyfin has no Plexamp equivalent; starting music takes many steps when you just want to "press play" ([Gardiner Bryant](https://gardinerbryant.com/jellyfin-has-flaws-lets-talk-about-them.md)).
  - Plex split music into a separate app and users called it rushed ([r/PleX mirror](https://redlib.ssps.io/r/PleX/comments/1kmtq5u/what_is_going_on_at_plex_hq/msf3i2n)).
  - Users moved to Navidrome "because I don't stream video" ([Lemmy thread](https://lemmy.mariusdavid.fr/post/576028/1700987), approx. attribution).
  - Navidrome added a Jellyfin Music API so Jellyfin music apps can use it ([AlternativeTo](https://alternativeto.net/news/2026/9/navidrome-0-64-brings-jellyfin-music-api-faster-artwork-delivery-and-performance-gains/)).
- **Root cause hypothesis: design + resourcing.** Video servers treat music as a side library. Music needs different data (tags, ReplayGain, gapless) and a different app shape.
- **Opportunity for us:**
  - A dedicated music app mode on day one: gapless, loudness leveling, smart crossfades, lyrics, radio.
  - Sonic analysis that runs in the background on modest hardware (Plexamp's is CPU-heavy).
  - Speak the Subsonic/OpenSubsonic API so Symfonium, Feishin, and others work immediately.

### 15. Offline sync and downloads

- **Frequency signal: Medium-High.**
- **What people say:**
  - Plex iPad: "since the downloads rewrite, it has been consistently unreliable" ([Plex forum, Jan 2026](https://forums.plex.tv/t/ipados-downloads-broken/932875.md)).
  - Plex Android queued downloads "just sit there WAITING… forever" ([Plex forum](https://forums.plex.tv/t/android-download-is-still-broken/937299.md)).
  - Jellyfin downloads "isn't a cache like Plex"; the app used 3.27 GB of mobile data in one period ([Gardiner Bryant](https://gardinerbryant.com/jellyfin-has-flaws-lets-talk-about-them.md)).
  - Streamyfin downloads reportedly don't open without internet ([search summary of user report](https://apps.apple.com/us/app/streamyfin/id6593660679?l=en-GB)).
- **Root cause hypothesis: framework + design.** Downloads need server-side conversion to the right size, background work on iOS, and offline auth. Most apps bolt this on late.
- **Opportunity for us:**
  - Offline is a core mode: rules like "keep next 3 unwatched episodes" or "cache this playlist up to 10 GB".
  - Watch progress syncs back when online, conflict-free.
  - Works on a plane with no server contact at all.

### B-extra: Infuse-specific complaints

Infuse is loved for playback but hurt by its client-side indexing.
- It re-scans whole server libraries instead of using the server's index ([Firecore forum](https://community.firecore.com/t/infuse-sync-failing-after-jellyfin-10-11-upgrade-install/57717)).
- It can't use Jellyfin server plugins, so intro-skip buttons don't appear ([Firecore forum](https://community.firecore.com/t/jellyfin-intro-skipper-infuse-no-prompt-to-skip/58898.md)).
- Version picks don't carry to the next episode ([Firecore forum](https://community.firecore.com/t/emby/60663.md)).

**Opportunity:** a server and clients designed together avoid all three. Expose intros, versions, and sync as first-class server data any client can use.

---

## Part C — Jobs to be done and user segments

A "job to be done" is the outcome a person hires a product for, stated in their words.

| Segment | Main jobs to be done | What they use today | What breaks for them | What would win them |
|---|---|---|---|---|
| **Home-theater enthusiast** | "Play my 4K remux with full Dolby Vision and Atmos, bit-perfect, every time." | Infuse, Kodi/CoreELEC on Ugoos, Zidoo, Shield, MPC + madVR | DV P7 FEL, TrueHD passthrough, tone mapping, frame-rate switching | Honest per-file capability readout, client-side rendering at madVR/libplacebo quality, named enthusiast hardware support |
| **Family admin** (runs the server) | "Set it up once; my family uses it like Netflix; I don't get support calls." | Plex (fleeing), Jellyfin, Seerr, Tautulli | Remote access, TV app bugs, sharing paywalls, plugin breakage on update | One-installer setup, built-in remote access, roles and limits, activity dashboard, safe auto-updates |
| **Casual viewer** (family member) | "Open the app on the TV and press play." | Whatever the admin installed | Confusing redesigns, logins, "playback error" | Fast TV home screen, continue watching, no account friction, zero jargon |
| **Friends and family remote viewer** | "Watch my friend's library from my house without paying or installing VPNs." | Plex shares, Jellyfin via reverse proxy | Remote Watch Pass, CGNAT, Tailscale on TVs | Invite link that just works on any TV; no fees for being a guest |
| **Music collector** | "My lossless library with Spotify-level discovery, gapless, and offline." | Plexamp, Navidrome + Symfonium/Feishin, Finamp | Video-first servers; weak smart playlists; cache limits | Music mode with sonic radio, smart crossfades, rule-based offline cache, Subsonic API |
| **Anime fan** | "Correct episode order and perfect styled subtitles." | Jellyfin + Shoko, Plex + custom scanners, mpv, Kyoo | Absolute numbering, ASS subtitle burn-in, fonts | Multiple episode orders, AniDB/fingerprint matching, full libass rendering everywhere |
| **Audiobook and podcast listener** | "Resume at the exact second on any device; sleep timer; speed control." | Audiobookshelf + ShelfPlayer/Still | Separate server needed; video servers handle books badly | Audiobook mode with chapter-aware, per-user progress sync, or great Audiobookshelf interop |
| **Comics/manga reader** | "Read on tablet and e-reader with progress synced." | Komga, Kavita, Mihon | Another separate server | Reader mode or first-class interop (OPDS, Kobo sync) |
| **Data hoarder / *arr user** | "Request → download → organized → healthy → playable, automatically." | Sonarr/Radarr, Seerr, Tdarr/Unmanic, Bazarr, Tautulli | Five tools, five UIs, glue scripts | Built-in requests, health checks, subtitle fetch, and webhooks; clean APIs for the *arr tools |
| **Channel surfer / nostalgia viewer** | "Put something on without choosing; feel like real TV." | Tunarr, ErsatzTV, Channels DVR, Plex live channels | Separate tools; manual scheduling | Built-in library channels with a guide, plus commercial-skip for recordings |
| **Privacy-first self-hoster** | "Nothing leaves my house." | Jellyfin, Kodi, Just Player | Plex telemetry, cloud accounts, breaches | Local-only by default, no vendor account, visible outbound-connection list |
| **Desktop power user** | "Keyboard-driven, scriptable, perfect picture on my PC." | mpv + uosc, IINA, MPC-HC, PotPlayer | Media-server clients are web wrappers | A desktop client with mpv-grade engine, plugins, and keyboard-first control that also browses the library |

**Cross-segment pattern.** The family admin is the buyer and installer. The casual viewer and remote friend are the daily users who decide whether it "works". Win the admin's setup and support burden, and the household follows.

---

## Sources not linked inline (supporting context)

- Plex redesign forum threads: [New UI is an awful experience](https://forums.plex.tv/t/new-ui-is-an-awful-experience/931048?page=23), [Vote to roll back](https://forums.plex.tv/t/vote-to-roll-back-to-plex-classic/931767?page=6), [Roku release update](https://forums.plex.tv/t/roku-new-experience-release-update/931239?page=13).
- Plex 2025 pricing coverage: [MacRumors](https://www.macrumors.com/2025/03/19/plex-price-increase), [AlternativeTo](https://alternativeto.net/news/2025/3/plex-raises-subscription-prices-up-to-75-and-locks-remote-streaming-behind-a-paywall), [Android Authority opinion](https://www.androidauthority.com/plex-pass-price-increase-opinion-3539632).
- Plex enforcement: [Privacy Guides, Nov 2025](https://www.privacyguides.org/news/2025/11/26/plex-begins-enforcing-new-restrictions-on-remote-streaming-this-week/).
- Jellyfin 10.11: [GitHub release](https://github.com/jellyfin/jellyfin/releases/tag/v10.11.0).
- Emby 4.9/4.10 line: [Emby.Releases](https://github.com/MediaBrowser/Emby.Releases/releases).
- Kodi 22 timeline: [Kodi Beta 1](https://kodi.tv/article/kodi-22-piers-beta-1), [Linuxiac preview](https://linuxiac.com/kodi-22-preview-shows-ffmpeg-8-upgrade-and-new-format-support/).
- Seerr sunset of old projects: [ElfHosted](https://store.elfhosted.com/blog/2026/04/28/overseerr-jellyseerr-sunset-may-2026/).
- Shield vs Google TV Streamer: [9to5Google](https://9to5google.com/2024/09/27/google-tv-streamer-vs-nvidia-shield-tv/).

## Open questions worth a follow-up

- Exact current Plex app-store ratings by platform (forum claims only: Roku 3.99 vs iOS 4.6).
- Whether Fladder and Streamyfin use libmpv today (not verified).
- Real adoption numbers for Wholphin/Moonfin beyond GitHub stars.
- Direct r/selfhosted and r/htpc thread mining, once Reddit access is available.
