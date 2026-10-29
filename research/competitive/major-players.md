# Competitive analysis: media players and personal media servers

*Research date: 2026-10-28. Scope: Plex (with Plex Pass, Plexamp, Plex HTPC/Desktop), Jellyfin, Emby, Kodi, Infuse, VLC, Channels DVR, Stremio, plus a short benchmark against Netflix, the Apple TV app, Disney+ and YouTube.*

**How to read this.** Facts with a link come from that source. Facts without a link are long-standing, widely documented product behaviour (for example, "Kodi is GPL-licensed"). Items marked **(verify)** were seen in only one source or in sources that disagreed. Reddit blocks our research tool, so community sentiment comes from vendor forums, Lemmy mirrors, review sites and news coverage that quotes Reddit.

---

## 1. Executive summary

### The answer in one paragraph

The market has a gap at the top. Plex has the most polished clients and the easiest sharing, but it is spending its goodwill fast: it moved remote streaming behind a paywall, tripled the lifetime price, and shipped a TV redesign that users call slower and harder to navigate. Jellyfin is the obvious refuge, and it just shipped a big 12.0 release, but its apps are uneven and its founding leaders left in July 2026. Emby is stable and capable but closed-source and quiet. Infuse is the best playback client, but only on Apple devices and only as a client. Nobody today offers **Plex-level polish, Infuse-level playback quality, and Jellyfin-level ownership in one product, on every screen.** That is the opening.

### Where the market is (late 2026)

- **Plex is monetising its installed base harder.** Remote streaming of your own media stopped being free on 29 April 2025 ([MacRumors](https://www.macrumors.com/2025/03/19/plex-price-increase)). Plex Pass went from $4.99 to $6.99 a month and from $39.99 to $69.99 a year. The lifetime pass went from $119.99 to $249.99 in 2025, then to $749.99 on 1 July 2026 ([9to5Mac](https://9to5mac.com/2026/05/19/plex-increasing-lifetime-plex-pass-cost-to-whopping-750/)). The cheaper Remote Watch Pass rose 50% to $2.99 a month or $29.99 a year on 1 June 2026 ([Android Authority](https://www.androidauthority.com/plex-remote-watch-pass-price-increase-3663060/)). Enforcement reached smart TVs on 23 March 2026 ([Plex forum](https://forums.plex.tv/t/changes-coming-to-plex-on-smart-tvs/937015)).
- **Plex's trust took two more hits.** It had a second account data breach in September 2025 and asked everyone to reset passwords ([TechCrunch](https://techcrunch.com/2025/09/09/plex-urges-users-to-change-passwords-after-data-breach/)). Its 2026 TV redesign drew heavy backlash, and in August 2026 Plex partly rolled back the navigation ([Neowin](https://www.neowin.net/news/plex-reverts-tv-app-layout-after-intense-user-backlash/), [Android Authority](https://androidauthority.com/plex-brings-back-left-side-menu-3700033)).
- **Jellyfin is technically strong but organisationally fragile.** Jellyfin 12.0 shipped on 8 September 2026 with a faster database, a new default web layout, FFmpeg 8.1 and better book and comic support ([free-codecs.com](https://free-codecs.com/news/jellyfin-12-0-lands-with-a-faster-library-and-a-new-default-look.htm)). In the same summer, project leader Joshua Boniface and core member Anthony Lavado left (burnout and personal reasons), and co-founder Andrew Rabert left after disputes over his desktop client rewrite and AI-assisted coding ([Linuxiac](https://linuxiac.com/jellyfin-loses-project-leader-and-core-team-member-in-major-shake-up/), [Cybernews](https://cybernews.com/tech/jellyfin-founders-step-down-future-uncertain/)).
- **Client quality is now the battleground, not server features.** The servers are close to parity on the basics. The difference people feel is in the TV and mobile apps: speed, navigation, format support, and whether the file plays without being re-encoded.
- **Third-party clients are filling the gap.** Infuse, Swiftfin, Streamyfin, Findroid, Plezy, Moonfin, Wholphin and many more exist because first-party apps fall short. One June 2026 roundup tested 16 Jellyfin clients on Apple TV alone ([Perfect Media Server](https://perfectmediaserver.com/jellyfinjune/e04/)).

### The opening for a new entrant

A new product can win if it is the first to be **all three** of these at once:

1. **Owned.** Your server, your data, works offline and on your network without an account, and remote access never gets paywalled after the fact.
2. **Polished.** Apps on every major screen that feel like Netflix or the Apple TV app: fast, consistent, designed for a remote control first.
3. **Faithful.** Plays the original file the way Infuse and Kodi do: Dolby Vision, HDR10+, lossless Atmos and DTS:X passthrough, styled ASS subtitles, with transcoding (re-encoding on the fly) as the fallback, not the default.

### Top 5 strategic insights

1. **Trust is the product.** Plex's problems come less from the price itself and more from taking away things people already had. A credible, written promise ("features that are free stay free; remote access will never be paywalled") is a real differentiator.
2. **Win the living room first.** The most-criticised surfaces are TV apps (Plex on Fire TV, Jellyfin on Apple TV and webOS). Most viewing of personal libraries happens on TVs. A great TV app on Apple TV, Android/Google TV, Fire TV, webOS and Tizen is the wedge.
3. **Playback fidelity is a visible feature, not plumbing.** Users actively shop for "direct play everything" and pay for Infuse for that alone. Showing the user what is happening ("direct play, Dolby Vision P8, Atmos passthrough") builds confidence.
4. **Remote access must be easy and safe without a vendor relay tax.** Jellyfin's biggest setup pain is remote access (port forwarding, reverse proxies, certificates). Plex solved it with a relay and then charged for it. A peer-to-peer or self-hosted tunnel that just works, at cost, is a strong wedge.
5. **Sustainability has to be designed in from day one.** Jellyfin shows that donations plus volunteer effort can burn people out. Plex shows that venture-funded growth pushes toward ads and paywalls. The model should fund the people who build the clients without making users feel held hostage (see section 4).

---

## 2. Feature matrix

Legend: **Yes** = built in · **Paid** = needs the paid tier · **Plugin** = via an add-on · **Partial** = limited or depends on client · **No** = not offered · **n/a** = not that kind of product.

Infuse, VLC and Kodi are mainly *players*. Plex, Jellyfin, Emby and Channels DVR are *server + client* systems. Stremio is an *aggregator* that pulls streams from add-ons.

| Capability | Plex | Jellyfin | Emby | Kodi | Infuse | VLC | Channels DVR | Stremio |
|---|---|---|---|---|---|---|---|---|
| Library management | Yes, strong | Yes | Yes | Yes (local DB, optional shared MySQL) | Yes (scans shares or servers) | Minimal (VLC 4 adds a media library, beta) | Yes (DVR + personal media) | No (catalogues from add-ons) |
| Metadata and artwork | Yes, own agents; NFO support on roadmap ([Plex blog](https://www.plex.tv/blog/category/plex-pass/)) | Yes (TMDB, TVDB plugin, NFO; OpenLibrary in 12.0) | Yes, NFO | Yes, scrapers + NFO, very customisable | Yes (TMDB), auto | Minimal | Yes (TV guide + movie metadata) | Yes (Cinemeta) |
| Direct play vs transcode | Both; transcodes often on weak clients | Both | Both | Direct play only (it is the player) | Direct play only (no server transcoding) | Direct play only | Both | Direct play from stream |
| Hardware transcode | Paid | Yes, free (Intel QSV, NVIDIA, AMD, VAAPI, Apple, Rockchip) | Paid | n/a | n/a | n/a | Yes (Quick Sync recommended) ([Channels](https://getchannels.com/dvr-server/)) | n/a (optional local streaming server) |
| HDR / Dolby Vision / tone mapping | HDR tone mapping on transcode (Paid HW); DV support depends on client | Yes; tone mapping incl. BT.2446 HLG in 12.0; DV in MKV on webOS 25+ ([free-codecs](https://free-codecs.com/news/jellyfin-12-0-lands-with-a-faster-library-and-a-new-default-look.htm)) | Yes, tone mapping (Paid HW) | Yes, strong on Android/Shield/webOS; DV on supported devices | Best in class on Apple: DV P5/P8 ([Firecore](https://firecore.com/infuse)) | HDR on desktop; DV limited | Partial | Depends on player |
| Audio passthrough (Atmos / DTS:X) | Partial, client-dependent | Partial, client-dependent | Partial, client-dependent | Yes, best in class (TrueHD/DTS-HD bitstream on capable hardware) | Atmos via E-AC3; TrueHD decoded to PCM on Apple TV (Apple hardware limit) | Yes on desktop (S/PDIF/HDMI) | Yes for broadcast AC-3 | Depends on player |
| Subtitles (ASS/PGS, styling, search) | Built-in search (OpenSubtitles); ASS/PGS often force a transcode to "burn in" | Yes; ASS rendering in web via libass; search via plugin | Yes; search built in | Yes, excellent ASS/PGS, styling, search add-ons | Yes, excellent ASS/PGS, styling, OpenSubtitles search | Yes, excellent; offline AI subtitles demoed, not shipped (verify) ([It's FOSS](https://itsfoss.com/news/ai-subtitles-vlc/)) | Closed captions | Yes; live subtitle sync for Supporters ([firesticktvstream](https://www.firesticktvstream.com/stremio-review/)) |
| Live TV / DVR | Paid DVR with tuner; free FAST channels | Yes, free (HDHomeRun, M3U/XMLTV) | Paid DVR | Yes via PVR back-ends (e.g. TVHeadend) | No | No (plays streams) | Yes, best in class: OTA, TV Everywhere, commercial detection | IPTV add-ons (legal grey) |
| Music | Yes; Plexamp is the standout app (free tier since 2023) | Yes (web + third-party apps like Finamp) | Yes | Yes | No | Yes, basic | No | No |
| Photos | Yes | Yes | Yes | Yes | Photos in Pro (limited) | Images, basic | No | No |
| Audiobooks / podcasts | Via third-party apps (Prologue) or Plexamp | Books, comics, audiobook chapters improved in 12.0 | Audiobooks library type | Add-ons | No | Plays files | No | No |
| Offline downloads | Paid | Partial, client-dependent (Streamyfin, Findroid, Swiftfin) | Paid | n/a (local) | Yes (download from servers/shares) | n/a | Yes ([Channels](https://getchannels.com/dvr-server/)) | Partial |
| Sync / watch state | Yes, across devices + Plex account | Yes, per user on server | Yes | Per device; shared via MySQL or Trakt | Yes, iCloud sync (Pro) and server sync | No | Yes | Yes, account + Trakt |
| Multi-user / profiles / parental controls | Yes (Plex Home, managed users); PIN | Yes, per-user libraries and ratings limits | Yes | Profiles, basic | Per device | No | Yes, Kids section | Up to 6 profiles with PIN for Supporters (verify) |
| Sharing with friends | Yes, best in class (invite by account) | Make accounts on your server; no friend graph | Yes, Emby Connect | No | No | No | No | No |
| Remote access | Easy (relay, auto-config) but Paid for remote viewers since 2025 | Manual: port forward / reverse proxy / VPN | Moderate, built in | No | Through server | No | Yes, built in | n/a (cloud streams) |
| Casting | Chromecast, AirPlay (some clients) | Chromecast from web/Android; AirPlay via iOS | Chromecast, DLNA | DLNA/UPnP, AirPlay receiver | AirPlay, Google Cast (Pro) | Chromecast from VLC | AirPlay | Chromecast |
| Plugins / extensions | No (old plugins removed 2018) | Yes, large plugin catalogue | Yes, plugin catalogue | Yes, huge add-on ecosystem | No | Lua extensions | API + automation | Yes, add-on protocol is the core |
| *arr integration (Sonarr, Radarr, Overseerr/Jellyseerr) | Yes, de facto standard target | Yes (Jellyseerr) | Yes | Partial (library update) | No | No | No | n/a |
| Intro / credit skip | Paid | Yes (media segments native since 10.10; detection via plugin) | Yes (intro detection) | Add-on | Yes (uses server markers) | No | Commercial skip | Add-on dependent |
| Trickplay (seek thumbnails) | Yes | Yes, native since 10.9 | Yes | Partial | Yes | Partial (VLC 4) | Yes | Partial |
| SyncPlay / watch together | Watch Together limited/sunset (verify) | Yes, SyncPlay | Partial (verify) | No | SharePlay on Apple (verify) | No | No | No |
| Platforms (summary) | Widest of all | Wide, quality varies | Wide | Wide (no official iOS/tvOS store app) | Apple only | Everything | Apple, Android, Fire TV, web | Wide incl. Tizen/webOS |
| Pricing / licensing | Freemium; Pass $6.99/mo, $69.99/yr, $749.99 lifetime | Free | Freemium; Premiere $4.99/mo, $54/yr, $119 lifetime ([Emby](https://emby.media/premiere.html)) | Free | Freemium; Pro $1.99/mo, $16.99/yr, $99.99 lifetime ([Firecore](https://firecore.com/infuse)) | Free | $8/mo or $80/yr ([Channels docs](https://getchannels.com/docs/getting-started/quick-start-guide/subscription/)) | Free; Supporters $39.99/yr or $199.99 one-off ([firesticktvstream](https://www.firesticktvstream.com/stremio-review/)) |
| Open source | No (server closed; some libraries open) | Yes (GPL-2.0) | No (closed since 2018) | Yes (GPL) | No | Yes (GPL/LGPL) | No | Partly (some clients open, service closed) |
| Telemetry / privacy | Account required; ads + analytics; Discover activity sharing controversy ([404 Media](https://www.404media.co/plex-users-fear-discover-together-week-in-review-feature-will-leak-porn-habits-to-their-friends-and-family/)); two breaches (2022, 2025) | No account, no telemetry | Optional Emby Connect; low | None by default | Minimal; iCloud sync optional | None | Account for licence | Account; add-ons see your requests |

---

## 3. Product profiles

### 3.1 Plex (Plex Media Server, Plex Pass, Plexamp, Plex HTPC / Desktop)

**Positioning.** The mainstream, consumer-friendly personal media server. It also tries to be a streaming aggregator: free ad-supported movies, live FAST channels (free ad-supported TV), rentals, and a "Discover" watchlist across services.

**Business model.**
- Freemium. Plex Pass is $6.99/month, $69.99/year, or $749.99 lifetime from 1 July 2026 ([9to5Mac](https://9to5mac.com/2026/05/19/plex-increasing-lifetime-plex-pass-cost-to-whopping-750/)).
- Remote Watch Pass for viewers whose server owner does not pay: $2.99/month or $29.99/year from 1 June 2026 ([Android Authority](https://www.androidauthority.com/plex-remote-watch-pass-price-increase-3663060/)). It does not include skip intro or skip credits ([Digital Trends via search](https://www.digitaltrends.com/home-theater/plex-wants-to-force-its-users-into-a-subscription-trap-and-honestly-im-a-little-mad/)).
- Advertising on free movies and live TV. Ad market swings led to cutting about 20% of staff in 2023 ([TechCrunch](https://techcrunch.com/2023/06/29/plex-layoffs-advertising-slowdown)).
- Rentals from $3.99, which need Plex Pass ([Plex rentals](https://www.plex.tv/ja/rentals/)).
- Venture funded: a $40M inside round in January 2024 aimed at reaching profitability ([TechCrunch](https://techcrunch.com/2024/01/29/streaming-media-company-plex-raises-new-funds-as-it-nears-profitability)).

**Strengths.**
- Widest platform coverage of any server, including Roku, consoles, cars, and every TV OS.
- Easiest setup and remote access; friend sharing is a true social graph.
- Plexamp is widely seen as the best self-hosted music app.
- Huge ecosystem of companion tools (Tautulli, Overseerr, Kometa) built around it.

**Weaknesses.**
- Paywall and price changes erode trust; the lifetime increase was explicitly about pushing users to recurring plans ([9to5Mac](https://9to5mac.com/2026/05/19/plex-increasing-lifetime-plex-pass-cost-to-whopping-750/)).
- Mixed focus: users say the new UI "puts everything but my own library first" ([Trustpilot, via search](https://pl.trustpilot.com/review/plex.tv)).
- Closed source, account-dependent, and has had two breaches (2022, 2025) ([Help Net Security](https://www.helpnetsecurity.com/2025/09/09/plex-tells-users-to-change-passwords-due-to-data-breach-pushes-server-owners-to-upgrade/)).
- Subtitle styles (ASS) and some HDR formats often force transcoding on its own clients.
- Plexamp appears to have slowed: a February 2026 forum thread notes no update since July 2025 ([Plex forum, via search](https://forums.plex.tv/t/plexamp-pass/920100.md)) (verify).
- Desktop story is split between "Plex Desktop" (windowed) and "Plex HTPC" (10-foot TV mode) ([Plex forum](https://forums.plex.tv/t/plex-htpc-for-mac-windows-and-linux/703783)), with no notable 2026 update found.

**Notable UX patterns.**
- Unified "home" mixing personal libraries with streaming services and watchlists.
- Pinned library sidebar on TV (removed in 2026, partly returned after backlash).
- Plexamp's "Sonic" features: sonic analysis, radio stations, mood mixes, Sonic Sage playlist builder.
- Skip intro/credits buttons, post-play "up next", seek thumbnails.
- Server owner dashboards (now playing, bandwidth) and invitation flow.

**Recent trajectory.** Monetisation is up, community trust is down. Key events: remote paywall (April 2025), password-reset breach (September 2025), smart TV enforcement (March 2026), TV redesign on Fire TV from 31 March 2026 ([PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/)), Remote Watch Pass +50% (June 2026), lifetime x3 (July 2026), partial navigation rollback (August 2026) ([AFTVnews](https://www.aftvnews.com/plex-is-rolling-back-some-of-the-changes-brought-on-by-its-recent-redesign/)). Plex's stated roadmap includes NFO metadata support, dialogue boost and loudness normalisation, more transcoding work and IPv6.

**Community sentiment.** Strongly negative in enthusiast circles in 2025-26.
- Long forum threads: "New UI is an awful experience" (23+ pages) ([Plex forum](https://forums.plex.tv/t/new-ui-is-an-awful-experience/931048?page=23)), "Vote to roll back to Plex Classic" ([Plex forum](https://forums.plex.tv/t/vote-to-roll-back-to-plex-classic/931767?page=6)), "Hate the new UI" ([Plex forum](https://forums.plex.tv/t/hate-the-new-ui-so-so-much/939733.md)).
- Fire TV users report actions going from two clicks to about six, slow scrolling, and waits of 30+ seconds for local playback; some sideload old APKs ([PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/)).
- Press framing: "subscription trap" ([Digital Trends](https://www.digitaltrends.com/home-theater/plex-wants-to-force-its-users-into-a-subscription-trap-and-honestly-im-a-little-mad/)); "Is this the beginning of the end of Plex?" ([NASCompares](https://nascompares.com/2025/04/18/plex-price-increases-the-rise-of-jellyfin-and-now-what/)); Privacy Guides' "It's time to ditch Plex" video ([Privacy Guides](https://www.privacyguides.org/videos/2026/06/23/its-time-to-ditch-plex-media-server-video.md)).
- Earlier privacy anger over "Week in Review" emails that showed friends' watch history ([Plex forum](https://forums.plex.tv/t/weekly-review-emails-data-leak/860206), [404 Media](https://www.404media.co/plex-users-fear-discover-together-week-in-review-feature-will-leak-porn-habits-to-their-friends-and-family/)).
- Mainstream, non-enthusiast users remain largely on Plex because it still "just works" on their TV.

---

### 3.2 Jellyfin

**Positioning.** The free, open-source, no-account media server. It was forked from Emby in late 2018 when Emby went closed-source.

**Business model.** None in the commercial sense. Volunteer-run, funded by donations (Open Collective, GitHub Sponsors). No paid tier, no ads, no telemetry.

**Strengths.**
- Everything is free, including hardware transcoding, Live TV/DVR, downloads and SyncPlay.
- Strong transcoding engine (jellyfin-ffmpeg, now FFmpeg 8.1) with wide hardware support and good tone mapping.
- Native trickplay (since 10.9), media segments for intro/credit skip (since 10.10), backup and restore (10.11).
- Jellyfin 12.0 (September 2026): faster large libraries, alternate versions per episode with separate resume points, books and comics overhaul, pluggable search and recommendations, Modern web layout as default ([free-codecs](https://free-codecs.com/news/jellyfin-12-0-lands-with-a-faster-library-and-a-new-default-look.htm)).
- Plugin system and big third-party client ecosystem (70+ apps by one count ([JellyWatch](https://jellywatch.app/blog/best-jellyfin-clients-apps-2026))).

**Weaknesses.**
- First-party apps are uneven. Swiftfin (Apple) is still often tagged beta; the desktop player lacked HDR, which triggered the rewrite that has now left the project as "Jellium Desktop" ([Linuxiac](https://linuxiac.com/jellyfin-loses-project-leader-and-core-team-member-in-major-shake-up/)).
- Remote access is do-it-yourself: port forwarding, reverse proxy, TLS certificates, or a VPN like Tailscale.
- No friend graph; sharing means creating accounts on your server.
- Breaking upgrades: 12.0 cannot be rolled back, drops old OS packages, and needs plugins rebuilt for .NET 10 ([free-codecs](https://free-codecs.com/news/jellyfin-12-0-lands-with-a-faster-library-and-a-new-default-look.htm)). 10.11 dropped 32-bit ARM ([Linuxiac](https://linuxiac.com/jellyfin-10-11-media-server-arrives-with-backup-support-ffmpeg-7-1-and-more/)).
- Governance risk after the July 2026 leadership exits ([Cybernews](https://cybernews.com/tech/jellyfin-founders-step-down-future-uncertain/), [AlternativeTo](https://alternativeto.net/news/2026/7/jellyfin-faces-major-leadership-changes-as-founder-and-core-members-step-down/)).

**Notable UX patterns.**
- Web client is the reference UI; new "Modern" layout replaces "Legacy".
- SyncPlay groups for watching together.
- Per-library settings (12.0 moved subtitle settings from global to per-library).
- Third-party clients compete on UX: Streamyfin (downloads, skip, trickplay), Findroid (Material 3), Moonfin, Wholphin, Stingray ([JellyWatch](https://jellywatch.app/blog/jellywatch-tv-moonfin-wholphin-streamyfin-best-jellyfin-client-2026)).

**Recent trajectory.** Fast technical progress plus a leadership shake-up. 10.11 (late 2025) rebuilt the database layer on Entity Framework Core. The project dropped the "10.x" naming and shipped 12.0 on 8 September 2026, then 12.1 and 12.2 ([Wikipedia](https://en.wikipedia.org/wiki/Jellyfin), [JellyWatch](https://jellywatch.app/blog/jellyfin-version-12-0-versioning-change-roadmap-2026)). Users report 13 will focus on library scanning, and a new Android TV client was held for 12 ([Jellyfin forum](https://forum.jellyfin.org/t-state-of-the-fin-2026-05-24)).

**Community sentiment.** The main beneficiary of Plex's moves.
- Forum threads like "Good riddance to Plex" ([Jellyfin forum](https://forum.jellyfin.org/t-good-riddance-to-plex)) and a "Jellyfin June" series from Perfect Media Server ([perfectmediaserver.com](https://perfectmediaserver.com/jellyfinjune/)).
- Common verdict in comparisons: matches or beats Plex on server tech, trails on client polish ([QuickBox](https://v3.quickbox.io/articles/plex-vs-jellyfin-2026-honest-comparison)).
- r/DataHoarder discussion of the leadership exits was worried but not panicked ([r/DataHoarder mirror](https://rl.klein.ruhr/r/DataHoarder/comments/1v2ufj9/jellyfins_entire_founding_leadership_steps_down/oz0l46f/?context=3)).
- Caution: many 2026 "Jellyfin wins" articles come from JellyWatch, which sells a Jellyfin app.

---

### 3.3 Emby

**Positioning.** The "middle path": a more polished, more featureful Jellyfin-like server with a paid tier, run by a small company. Closed source since 2018.

**Business model.** Emby Premiere: $4.99/month, $54/year, $119 lifetime, per household with a 30-device limit ([Emby](https://emby.media/premiere.html)). Black Friday lifetime deals around $99 ([Neowin](https://www.neowin.net/news/emby-premiere-lifetime-discounted-to-99-likely-the-last-time-price-will-be-so-low/)). No price rise announced in 2026 ([SmartTVs.org](https://smarttvs.org/emby-vs-plex/)).

**Strengths.**
- Stable, mature server with DVR, downloads, hardware transcoding, cinema intros, backup and restore.
- No forced account; Emby Connect is optional.
- Price now looks cheap next to Plex, especially the $119 lifetime.
- Strong live TV and good official apps on Android, Android TV and Apple.

**Weaknesses.**
- Paywalls core features (hardware transcoding, downloads, DVR, even full mobile playback in some apps).
- Small team, slow and poorly communicated releases. A 2026 forum thread complained about missing information going from 4.8 to 4.9 ([Emby community](https://emby.media/community/topic/134740-please-please-release-49)). Latest stable seen: 4.9.3, with 4.10 in beta ([Emby blog](https://emby.media/community/blogs/entry/613-emby-server-493-released)).
- Lower mindshare; few articles cover it except as "the other option".

**Notable UX patterns.** Cinema mode with trailers and intros before a film; per-user home screen sections; "Emby Theater" for desktop and TV (little recent news found).

**Recent trajectory.** Steady and quiet. Benefits indirectly from Plex refugees who want polish without Jellyfin's DIY setup.

**Community sentiment.** Generally "solid but sleepy". Users like the reliability and pricing. They criticise the closed source, slow releases, and the fact that money unlocks basics that Jellyfin gives away.

---

### 3.4 Kodi

**Positioning.** The original open-source home theater "media center". A full-screen player with its own library, built for a TV and a remote.

**Business model.** Free (GPL). The XBMC Foundation is non-profit and funded by donations and sponsors.

**Strengths.**
- Best-in-class playback fidelity on capable hardware: bitstream TrueHD Atmos and DTS:X, refresh-rate and frame-rate matching, Dolby Vision on supported Android and webOS devices.
- Excellent subtitle rendering (ASS, PGS).
- Extreme customisation: skins, add-ons, scrapers.
- Can act as a client for Plex (PlexKodiConnect) or Jellyfin (Jellyfin for Kodi, JellyCon).

**Weaknesses.**
- Not a server; syncing many devices needs a shared MySQL database or a Plex/Jellyfin back-end.
- Steep learning curve; reputation tarnished by piracy add-ons and "fully loaded" boxes.
- No App Store app for iPhone or Apple TV (sideload only).

**Notable UX patterns.** 10-foot interface built around the remote; skins that redefine the whole look; context menus for everything; "info" overlays with technical stream details.

**Recent trajectory.** Kodi 22 "Piers" reached Release Candidate 1 on 10 October 2026 ([Deskmodder](https://www.deskmodder.de/blog/2026/10/10/kodi-22-0-piers-kann-ausprobiert-werden/), [Kodi blog](https://kodi.tv/blog)). It brings FFmpeg 8, HEIF images, better multi-track handling, multiple editions of the same title, and fixes for HDR/DV brightness on LG webOS ([Linuxiac](https://linuxiac.com/kodi-22-preview-shows-ffmpeg-8-upgrade-and-new-format-support/)). Stable is still 21.x "Omega".

**Community sentiment.** Loved by enthusiasts and home theater fans for fidelity. Often recommended as the *player* paired with a Jellyfin or Plex *server*. Seen as dated and fiddly by mainstream users.

---

### 3.5 Infuse (Firecore)

**Positioning.** The premium video player for Apple devices. It plays almost anything without transcoding and connects to Plex, Emby, Jellyfin, network shares and cloud drives.

**Business model.** Freemium subscription with lifetime option: Pro is $1.99/month, $16.99/year or $99.99 lifetime ([Firecore](https://firecore.com/infuse)). Server connections are free; Pro unlocks Dolby Vision, Atmos (E-AC3), more formats, AirPlay/Google Cast, iCloud sync and more cloud services. Family Sharing is supported.

**Strengths.**
- Widely seen as the best playback on Apple TV: Dolby Vision Profile 5 and 8, HDR10+, smooth frame-rate matching.
- Beautiful, consistent, native Apple design.
- Server-agnostic: a "bring your own server" client.
- Works on iPhone, iPad, Apple TV, Mac and Apple Vision Pro.

**Weaknesses.**
- Apple only. No Android, Windows, web or non-Apple TV.
- A client only; it depends on someone else's server for sharing, remote access and transcoding.
- Apple hardware cannot bitstream TrueHD, so lossless Atmos becomes PCM. That is an Apple limit, not an Infuse bug, but it affects users.
- Subscription changes from paid upgrades caused some grumbling ([Firecore community](https://community.firecore.com/t/infuse-pricing-is-going-up/46726/3)).

**Notable UX patterns.** Poster-heavy library built automatically from file names; "favorites" across sources; detailed but tidy audio/subtitle pickers; trailers in-app; iCloud sync of watched state.

**Recent trajectory.** Infuse 8 added speed and Vision Pro support ([heise](https://heise.de/-9985923)); 8.4.x point releases through mid-2026 ([Firecore community](https://community.firecore.com/c/announcements/18)). Many Jellyfin users on Apple TV keep both Swiftfin and Infuse installed ([JellyWatch](https://jellywatch.app/blog/infuse-jellyfin-apple-tv-ios-setup-2026)).

**Community sentiment.** Very positive. It is the default answer to "best Apple TV player". The only recurring complaint is that it is Apple-only and subscription-based.

---

### 3.6 VLC

**Positioning.** The universal "plays anything" player. Free, open source, on every platform.

**Business model.** Free (GPL/LGPL). VideoLAN is a non-profit; VideoLabs (a company) does commercial work around it.

**Strengths.** Plays nearly every format; available everywhere including Android TV and Apple TV; no tracking; strong subtitles; trusted brand.

**Weaknesses.** Dated interface; weak library features; no server, sync or sharing; poor 10-foot experience.

**Notable UX patterns.** Drag and drop to play; keyboard shortcuts; advanced filters and codec controls hidden in menus.

**Recent trajectory.** VLC 4.0 has been "coming" for years. It is in beta, Apple first, with a redesigned UI, media library, and VR support, but no final date ([Linuxiac](https://linuxiac.com/vlc-4-0-coming-this-year-with-completely-redesigned-ui/), [It's FOSS](https://itsfoss.com/news/vlc-4-features/)). Offline AI subtitle generation and translation was demoed at CES 2025; we found no confirmation of a public release (verify) ([It's FOSS](https://itsfoss.com/news/ai-subtitles-vlc/)).

**Community sentiment.** Universal respect, little excitement. It is the fallback everyone keeps installed.

---

### 3.7 Channels DVR

**Positioning.** The premium live TV and DVR system for cord-cutters, with a growing personal media side.

**Business model.** Subscription: $8/month or $80/year, first month free ([Channels docs](https://getchannels.com/docs/getting-started/quick-start-guide/subscription/)).

**Strengths.**
- Best-in-class live TV: HDHomeRun tuners, TV Everywhere (cable logins), commercial detection and skip, Multiview, virtual channels ([Channels](https://getchannels.com/dvr-server/)).
- Polished native apps on Apple TV, iOS, Android, Fire TV, plus Tesla.
- Personal media library with offline downloads and playlists.
- Runs on Mac, Windows, Linux, many NAS brands and Docker.

**Weaknesses.** Narrow focus; personal media is secondary; no music or photos; no webOS/Tizen/Roku apps; US-centric.

**Notable UX patterns.** Guide-first navigation; "On Later" discovery; Multiview grid; instant channel switching; commercial-skip markers on the timeline.

**Recent trajectory.** Steady, small, loyal. Benefits whenever Plex DVR or TiVo stumble.

**Community sentiment.** Very positive among cord-cutters. Price is the usual objection ([Channels community](https://community.getchannels.com/t/cant-get-past-the-8-price-tag/1632)).

---

### 3.8 Stremio

**Positioning.** A slick "one app for everything" catalogue that pulls streams from add-ons. Not a self-hosted library server.

**Business model.** Free app. "Stremio Supporters" launched in 2026: $39.99/year or $199.99 one-off for extras such as more catalogues and live subtitle sync; Stremio says features that existed before June 2026 stay free ([firesticktvstream](https://www.firesticktvstream.com/stremio-review/), [TROYPOINT](https://troypoint.com/stremio-supporters/)) (verify on stremio.com).

**Strengths.** Netflix-like UI; add-on protocol is simple and open; Trakt sync; wide platforms including Tizen, webOS and Meta Quest ([plisio](https://plisio.net/profiles/stremio)).

**Weaknesses.** Popular add-ons (Torrentio plus "debrid" services) are piracy-adjacent, which brings legal and app-store risk ([Victoria University](https://www.vu.edu.au/about-vu/news-events/news/apps-such-as-stremio-let-you-stream-for-free-how-do-they-work-and-are-they-legal)). Google Play pulled the Android apps from 25 December 2025 to 13 January 2026 without explanation ([plisio](https://plisio.net/profiles/stremio)) (verify).

**Notable UX patterns.** Unified catalogue regardless of source; "streams" list per title with quality badges; continue watching across devices.

**Recent trajectory.** Growing user base; first direct monetisation in 2026.

**Community sentiment.** Very popular; mixed reaction to Supporters. Relevant to us as a **UX reference**, and as a warning: any add-on system needs a clear content policy.

---

### 3.9 The commercial benchmark (Netflix, Apple TV app, Disney+, YouTube)

These set what "polished" means to normal people. Keep them as the bar, not as competitors.

- **Speed and stability.** Instant focus movement, fast start, no spinners. Personal-media apps lose most here.
- **Navigation convergence on a top bar.** Netflix moved its TV app from a left rail to a top bar, first redesign since 2014 ([Tom's Guide](https://www.tomsguide.com/entertainment/netflix/netflix-is-making-a-massive-change-to-its-homepage-for-the-first-time-in-years), [9to5Mac](https://9to5mac.com/2025/08/13/netflix-just-rolled-out-a-big-tvos-redesign-for-apple-tv-4k-users/)). Lesson from Plex: copying this pattern without fast library switching angered power users. A library-first product needs both.
- **Apple TV app / tvOS 26 "Liquid Glass".** Translucent layered UI, more posters on screen, portrait art ([Apple Newsroom](https://www.apple.com/ee/newsroom/2025/06/apple-tv-brings-a-beautiful-redesign-and-enhanced-home-entertainment-experience)).
- **Disney+.** Brand hubs (Marvel, Pixar) are a model for collections; good profile and kids handling.
- **YouTube.** Best-in-class resume, chapters, seek thumbnails, and cross-device handoff.
- **Shared patterns to match:** autoplay previews (optional), skip intro/recap/credits, "continue watching" first, profiles with avatars and PINs, downloads with smart auto-delete.

---

## 4. Pricing and business model comparison

| Product | Model | Monthly | Yearly | Lifetime / one-off | What money unlocks | Other revenue |
|---|---|---|---|---|---|---|
| Plex | Freemium + ads | $6.99 | $69.99 | $749.99 (from 1 Jul 2026; was $249.99) | Remote access for others, HW transcode, downloads, DVR, skip intro, Plexamp extras | Ads (FAST + free movies), rentals |
| Plex Remote Watch Pass | Per-viewer sub | $2.99 | $29.99 | none | Watch a non-paying friend's server remotely | |
| Jellyfin | Donations | $0 | $0 | $0 | Nothing (all free) | Donations |
| Emby | Freemium | $4.99 | $54 | $119 | HW transcode, DVR, downloads, full app access | |
| Kodi | Donations | $0 | $0 | $0 | Nothing | Donations, sponsors |
| Infuse | Freemium client | $1.99 | $16.99 | $99.99 | DV, Atmos, formats, cast, iCloud sync | |
| VLC | Non-profit | $0 | $0 | $0 | Nothing | Donations; VideoLabs services |
| Channels DVR | Subscription | $8 | $80 | none | Everything (DVR server) | |
| Stremio | Free + supporter | n/a | $39.99 | $199.99 | New experimental extras | Unclear |

Sources: [9to5Mac](https://9to5mac.com/2026/05/19/plex-increasing-lifetime-plex-pass-cost-to-whopping-750/), [Android Authority](https://www.androidauthority.com/plex-remote-watch-pass-price-increase-3663060/), [Emby](https://emby.media/premiere.html), [Firecore](https://firecore.com/infuse), [Channels docs](https://getchannels.com/docs/getting-started/quick-start-guide/subscription/), [firesticktvstream](https://www.firesticktvstream.com/stremio-review/).

### What the market tells us about pricing

- **People will pay for clear value they can feel.** Infuse ($17/yr) and Channels ($80/yr) have happy paying users because the value is visible (great playback; great DVR).
- **People resent paying to access what they own.** Plex's remote paywall is framed as charging people to watch their own files.
- **Lifetime licences are a trap for the seller and a promise to the buyer.** Plex's 3x jump says lifetime revenue did not cover ongoing costs. Users read it as a bait and switch.
- **Per-viewer charges break sharing.** Remote Watch Pass makes the friend pay for the owner's choice.
- **Free open source wins mindshare but not maintainers.** Jellyfin's burnout is the cost.

### Sustainable model options for us (options, not a decision)

1. **Open core + paid apps.** Server open source and free forever. Polished first-party apps are a one-time purchase per platform family, or one household licence. *Pro:* aligns money with the hardest work (clients). *Con:* app-store fees; must keep third-party clients welcome.
2. **Household supporter licence (Emby/Infuse style, done honestly).** One price per household (for example ~$5/month, ~$40/year). It funds *new* conveniences only. A written charter guarantees: playback, transcoding, local and remote access, sharing and downloads are never paywalled. *Pro:* predictable revenue, trust message. *Con:* must keep shipping visible extras.
3. **Paid remote connectivity at cost (optional).** Direct peer-to-peer and self-hosted tunnels are free. An optional managed relay or TURN service is paid, priced near cost, with a published cost breakdown. *Pro:* pays for real infrastructure. *Con:* easy to read as "Plex again" if it is ever the only easy path.
4. **Foundation + corporate sponsors + paid support.** Like VLC/Kodi, plus paid installs for NAS vendors and integrators. *Pro:* neutral governance. *Con:* slow, unpredictable money; Jellyfin shows the burnout risk.
5. **Hardware and partner bundles.** Pre-installed on NAS (Synology, QNAP, Unraid, TrueNAS) or a branded box, with revenue share. *Pro:* distribution. *Con:* support burden, partner dependency.
6. **Marketplace for paid plugins, skins and metadata providers.** Revenue share with third-party developers. *Pro:* grows the ecosystem. *Con:* needs scale first; content-policy risk (see Stremio).

**Guardrails worth deciding early:** no ads in the owner's library, no account required for local use, no telemetry without opt-in, no retroactive paywalls, and a public "what is free forever" list.

---

## 5. Platform coverage matrix

Quality scale: **A** = excellent, first-party · **B** = good · **C** = usable with gaps · **D** = poor / beta / sideload only · **3P** = only via third-party clients · **–** = none.

| Platform | Plex | Jellyfin | Emby | Kodi | Infuse | VLC | Channels | Stremio |
|---|---|---|---|---|---|---|---|---|
| Windows desktop | B (Desktop + HTPC) | C (Jellyfin Media Player; HDR gaps; Jellium Desktop outside project) | B (Emby Theater) | A | – | A | B (web/server UI) | B |
| macOS | B | C | B | A | A | A | B | B |
| Linux desktop | C (HTPC Flatpak) | C | C | A | – | A | C (server only) | B |
| Web browser | A | B (Modern layout default in 12.0) | B | – | – | – | B | B |
| iPhone / iPad | A | C (Swiftfin) / 3P (Streamyfin) | B | D (sideload) | A | A | A | B |
| Android phone | A | B (official) / 3P (Findroid, Streamyfin) | B | A | – | A | A | B |
| Apple TV (tvOS) | B (official; pre-redesign sidebar kept here) | C (Swiftfin) / 3P (Infuse, Stingray, etc.) | B | D (sideload) | A | B | A | C |
| Android TV / Google TV / Shield | B | B (official; new client tied to 12) | B | A | – | B | A | B |
| Fire TV | C (2026 redesign backlash) | B | B | A | – | B | A | B |
| Roku | B (redesigned 2025, criticised) | C (official, limited) | C | – | – | – | – | – |
| LG webOS | B | C (official; DV in MKV on webOS 25+) | B | D (homebrew) | – | – | – | B |
| Samsung Tizen | B | C (official; sideload history) | B | – | – | – | – | B |
| Xbox / PlayStation | C | C (Xbox via UWP, aging) | C | C (Xbox) | – | C (Xbox) | – | – |
| Apple Vision Pro | C | 3P | – | – | A | B | – | – |
| Cars (CarPlay / Android Auto) | B (Plexamp) | 3P (Finamp, etc.) | B | – | – | – | – | – |
| Server OS (Win/Mac/Linux/NAS/Docker) | A | A | A | n/a | n/a | n/a | A | n/a |

Grades are our synthesis from sources cited above (especially [PiunikaWeb](https://piunikaweb.com/2026/05/04/plex-fire-tv-redesign-unusable-users-slam-navigation/), [JellyWatch](https://jellywatch.app/blog/best-jellyfin-clients-apps-2026), [QuickBox](https://v3.quickbox.io/articles/plex-vs-jellyfin-2026-honest-comparison), [Channels](https://getchannels.com/dvr-server/), [Firecore](https://firecore.com/infuse)). They should be checked by hands-on teardowns (see `research/teardown/`).

**What stands out:** no one scores A on every TV platform. Plex comes closest in breadth but has slipped in quality. Infuse and Channels show what A-grade TV apps look like, but they cover few platforms.

---

## 6. Positioning map and white space

### Map

Horizontal axis: **ease and polish** (left = DIY, right = consumer-grade). Vertical axis: **ownership and openness** (bottom = vendor-controlled, top = user-owned, open, private).

```mermaid
quadrantChart
    title Ownership vs polish (late 2026)
    x-axis "DIY / rough" --> "Polished / easy"
    y-axis "Vendor-controlled" --> "User-owned / open"
    quadrant-1 "Target: owned AND polished"
    quadrant-2 "Open but DIY"
    quadrant-3 "Niche / closed"
    quadrant-4 "Polished but controlled"
    Jellyfin: [0.40, 0.92]
    Kodi: [0.30, 0.88]
    VLC: [0.45, 0.85]
    Emby: [0.55, 0.55]
    Infuse: [0.88, 0.60]
    Channels DVR: [0.78, 0.48]
    Plex: [0.80, 0.22]
    Stremio: [0.75, 0.35]
    Netflix-class streamers: [0.95, 0.05]
```

Text version of the same map:

| | DIY / rough | Polished / easy |
|---|---|---|
| **User-owned / open** | Jellyfin, Kodi, VLC | **Empty: the target** (Infuse is close but Apple-only and client-only) |
| **Vendor-controlled** | (none relevant) | Plex, Stremio, commercial streamers; Emby and Channels sit near the middle |

### White-space opportunities

1. **Owned + polished, on every screen.** The top-right quadrant is empty. Infuse proves people pay for polish; Jellyfin proves they want ownership. Nobody does both across Apple, Android, Fire TV, webOS, Tizen, desktop and web.
2. **"Infuse for everyone."** A first-party client with Infuse/Kodi-level playback (Dolby Vision, HDR10+, frame-rate matching, Atmos/DTS:X passthrough where the hardware allows, libass-quality subtitles) on Android TV, Fire TV, webOS, Tizen and Windows. Today Android and TV-OS users have no equal.
3. **Remote access that just works without a toll.** Zero-config, end-to-end encrypted connections (for example WireGuard-based peer-to-peer with automatic certificates), with an optional at-cost relay. This removes Jellyfin's top setup pain without repeating Plex's paywall.
4. **Library-first, remote-first TV navigation.** Plex's 2026 lesson: users want their libraries one press away, pinned and ordered by them. Combine a fast top bar (streaming-app familiarity) with a pinnable library rail.
5. **Transparent playback.** Always show "direct play / direct stream / transcode", and why, with a one-tap "make this direct play" fix (for example, pre-convert or pick a compatible version). No competitor makes this friendly.
6. **Friends sharing without accounts at a vendor.** A Plex-style friend invite flow, but federated or server-to-server, so no central company sees who watches what. Plex's "Week in Review" controversy shows the risk of central social features.
7. **One server for video, music, books and audiobooks, with first-class apps for each.** Plexamp shows the value of a dedicated music app; Jellyfin 12 is pushing into books and comics. A unified product with dedicated, excellent apps per media type is open.
8. **Live TV as a first-class citizen.** Channels shows that great DVR earns $80/yr. Bundling Channels-class live TV (commercial detection, Multiview, HDHomeRun, M3U) into a personal media server is uncommon.
9. **Governance and sustainability as a feature.** Publish a funding model, a "free forever" charter, and a maintainer-support plan. After Plex's price changes and Jellyfin's leadership exits, credibility here is itself a selling point.
10. **Migration as onboarding.** One-click import of libraries, watch history, users and ratings from Plex, Jellyfin and Emby ([example demand](https://jellywatch.app/blog/migrate-plex-to-jellyfin-guide-2026)). Lowering switching cost is how a new entrant captures the current churn.

### Risks for a new entrant

- **Client breadth is expensive.** Each TV platform has its own SDK, player stack and certification. Prioritise by audience (likely Apple TV, Android/Google TV, Fire TV, then webOS and Tizen).
- **Codec licensing.** Dolby Vision, Dolby audio and DTS decoding have licensing rules; passthrough avoids some of it, but not all.
- **Content-policy and app-store risk.** Any add-on or plugin system can be used for piracy (see Stremio and Kodi). Plan a clear policy from day one.
- **Incumbent response.** Plex can lower prices or reverse policies; Jellyfin's 12.x line will keep improving.

---

## Source notes and gaps

- Reddit could not be fetched directly by our tools. Reddit sentiment is reflected through press that quotes it, Lemmy and forum mirrors, and vendor forums.
- Several 2026 comparison articles come from JellyWatch, which promotes a Jellyfin app. We used them for facts that other sources confirm and flagged the bias.
- Items marked **(verify)**: Plex Watch Together status, Emby watch-together, Infuse SharePlay, VLC AI subtitles release status, Stremio Supporters details and Google Play removal, Plexamp update cadence.
- Feature matrix entries without a link reflect long-standing documented behaviour; check them during hands-on teardowns before quoting externally.
