# Surface research: smart-TV operating systems and their stores

_Status: research for the engineering plan. Nothing is built. Researched 2026-10-29._
_Scope: Samsung Tizen, LG webOS, Roku OS, Hisense/Toshiba VIDAA, Vizio OS (SmartCast), Titan OS (Philips/JVC/Sharp), Comcast/Xumo Entertainment OS (RDK). Google TV-based OEM TVs (Sony, TCL, Hisense Google TV models, Philips Android) are covered by the Android/Google group, not here._
_Related plan: [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md). Backlog: [backlog/web.md](../../backlog/web.md) (`TVW-*`)._
_"(verify)" marks anything I could not confirm from an official source._

## Short answer

1. **Samsung and LG are the only smart-TV OSes worth building for in v1.** They are the two biggest TV-native platforms, both run modern Chromium on recent sets, and both already carry Plex, Emby and Jellyfin, so a personal-media-server client is an accepted app category.
2. **Engine versions are better than the plan assumed for new sets and exactly as the plan assumed for 2021 sets.** Tizen 6.0 (2021) is Chromium 76 and Tizen 10 (2026) is Chromium 130; webOS 6 (2021) is Chromium 79 and webOS 26 is Chromium 132. Our 2021 floor means we must still ship for Chromium 76.
3. **Samsung has a hard business gate.** A new Samsung "Public Seller" can launch only in the United States; selling anywhere else needs a **Partner Seller** status approved by a Samsung Content Manager. This must start months before Phase 5.
4. **Format reach is set by the TV, not by us.** Samsung: HDR10/HDR10+/HLG, **no Dolby Vision**, **no DTS** (confirmed again on the 2025 spec). LG: HDR10/HLG/Dolby Vision, **no HDR10+**, and DTS came **back** on 2023+ OLED and QNED85+ sets (the plan's "no DTS on 2020+ LG" rule is too broad). No TV OS lets a web app force bitstream passthrough; the TV's own sound setting decides.
5. **Roku is a separate, native-only world.** It needs BrightScript/SceneGraph, a 4 MB package, strict speed rules (home screen in 15 s, playback in 8 s) and no web code reuse. It plays MKV with HEVC and passes DTS through, but has no ASS/PGS subtitles. Keep it "Later"; the business case is US reach (Roku is the top US streaming platform).
6. **VIDAA, Titan OS, Vizio OS and Xumo/Entertainment OS are all "hosted HTML5 + business agreement" platforms.** Each needs a partner contract, not just a developer account. Titan OS is the most open and best documented (Chromium 122 on 2025–26 sets, 2–4 week QA). VIDAA is large in Europe (~14% share in 2025) but onboarding takes 2–6 months. Vizio and Xumo are US-only and partner-gated.
7. **Plan changes:** start Samsung partnership and LG seller registration early; refine the LG DTS rule; add Titan OS as an optional cheap extra web shell; treat VIDAA as a Phase 6 business-development item; keep Vizio, Xumo and Roku in "Later".

## Comparison table

| | Samsung Tizen | LG webOS | Roku OS | VIDAA (Hisense/Toshiba) | Titan OS (Philips/JVC/Sharp) | Vizio OS (SmartCast) | Xumo / Entertainment OS |
|---|---|---|---|---|---|---|---|
| App tech | Packaged web app (`.wgt`); Tizen .NET also exists | Packaged web app (`.ipk`) | BrightScript + SceneGraph (native, own language) | Hosted HTML5 (URL) | Hosted HTML5 (URL) | Hosted HTML5 (URL) | Hosted HTML5 / Lightning on WPE WebKit |
| Web engine on 2021 sets | Chromium 76 | Chromium 79 | n/a | unknown (verify) | Chrome 84 | Chromium (version unknown) | WPE WebKit (version unknown) |
| Web engine on 2026 sets | Chromium 130 | Chromium 132 | n/a | unknown (verify) | Chromium 122 | unknown | unknown |
| Dolby Vision | **No** | Yes | Yes (dvhe.05 listed; per model) | Yes on many models (verify) | Some models | Yes on many models (verify) | per device (verify) |
| HDR10+ | Yes | **No** | Yes (per model) | Yes on many models (verify) | Some models | Some models (verify) | verify |
| DTS | **No** (2025 spec) | No on 2020–2022; **back on 2023+ OLED/QNED85+** (in-app verify) | Passthrough only | verify | not listed | verify | verify |
| Native player API for web | **AVPlay** (`webapis.avplay`) | `<video>` + Luna services | `Video` node | `<video>`/MSE | `<video>`/MSE | `<video>`/MSE | `<video>`/MSE + Firebolt |
| Capability query | `webapis.productinfo`, `webapis.avinfo`, `MediaCapabilities` | `webOS.deviceInfo` (hdr10, dolbyVision, dolbyAtmos, uhd, ddrSize) | `CanDecodeVideo/Audio`, display HDR queries | MSE `isTypeSupported` (verify) | MSE + per-model table | verify | Firebolt device APIs |
| Who can publish | Anyone (US only); **Partner** for other countries | Individuals and companies | Anyone with a developer account | **Partners only** | **Partners only** (T&Cs with BD) | **Partners only** | **Partners only** |
| Review time (reported) | ~1–4+ weeks (forum, no SLA) | weeks (no SLA) (verify) | days–weeks (verify) | 2–6 months end to end | 2–4 weeks QA | unknown | unknown |
| Plex / Emby / Jellyfin precedent | All three (Jellyfin since Feb 2026) | All three | All three | Plex (limited regions); no official Jellyfin/Emby | none found (verify) | Plex (verify) | none found |
| Regions | Global (Partner) | Global (per-country stores) | Mostly Americas + some EU | Global, strong EU | Europe mainly | US | US (Comcast/Charter), Sky in UK/EU on EOS |

---

## 1. Samsung Tizen (Smart Hub / Samsung TV Seller Office)

### 1.1 Reach
- Tizen is the largest TV-native OS: about **12.9% of smart TVs worldwide** in 2024 (~120 M sets) and **~17% of North American TV shipments in 2025** ([Omdia/CTVMA summary via search](https://www.businesswire.com/news/home/20251029451188/en/TV); [rbr.com Omdia NA](https://rbr.com/?p=299908)).
- Web engine per model year ([Samsung web engine spec](https://developer.samsung.com/smarttv/develop/specifications/web-engine-specifications.html)):

| Model year | Tizen | Chromium |
|---|---|---|
| 2019 | 5.0 | M63 |
| 2020 | 5.5 | M69 |
| 2021 | 6.0 | M76 |
| 2022 | 6.5 | M85 |
| 2023 | 7.0 | M94 |
| 2024 | 8.0 | M108 |
| 2025 | 9.0 | M120 |
| 2026 | 10.0 | M130 |

- Samsung promises **up to 7 years of One UI Tizen upgrades for 2023+ TVs** ([Samsung One UI Tizen page](https://www.samsung.com/uk/tvs/smart-tv/apps/)); 2023 sets started getting Tizen 9 in late 2025 ([SamMobile](https://www.sammobile.com/?p=16629937)). Whether an OS upgrade also upgrades the web engine on older sets is **not documented** (verify on a lab 2023 set). Assume the engine of the launch year until tested.
- **Min target recommendation:** keep **2021 / Tizen 6.0 / Chromium 76** (matches TVW-004 and Jellyfin's own floor of Tizen 6+ ([Android Authority](https://www.androidauthority.com/jellyfin-samsung-tvs-3637724/))). 2019–2020 sets (M63/M69) would force much older JS and CSS targets for a shrinking audience.
- **Hardware tiers.** Samsung's 2025 video spec splits sets into eight groups: PREMIUM1/2 (8K), PREMIUM3/4, STANDARD1, BASIC1, BASIC3 (UHD) and BASIC2 (FHD) ([2025 video spec](https://developer.samsung.com/smarttv/develop/specifications/media-specifications/2025-tv-video-specifications.html)). Tier matters: for example PREMIUM3/4 list HEVC **Main only** (no Main10) in the 2025 table, which would block 10-bit HDR on those groups (verify; this looks odd and may be a table error).

### 1.2 App tech allowed
- **Web apps** (HTML/CSS/JS packaged as `.wgt`) are the main path. **Tizen .NET** (C#) apps also exist (`.tpk`), but give no playback advantage for us.
- **No Rust native linking** for store web apps. Our Rust core reaches Tizen only as **WebAssembly** (WASM is supported in Chromium 76, though SIMD and threads are not on older engines — verify per year).
- Samsung product APIs (`webapis.*`) are loaded from `$WEBAPIS/webapis/webapis.js`. Some APIs need **partner privilege**; partner-level distributor certificates are restricted ([forum, Samsung DevRel answers](https://forum.developer.samsung.com/t/i-get-an-error-uploading-to-my-tv/19406)).

### 1.3 Playback capability
- **Two players:** HTML5 `<video>`/MSE, and **AVPlay** (`webapis.avplay`), Samsung's native player ([AVPlay API](https://developer.samsung.com/smarttv/develop/api-references/samsung-product-api-references/avplay-api.html)). AVPlay plays progressive URLs (MP4, and MKV per container list), HLS, DASH and Smooth Streaming; lists tracks with `getTotalTrackInfo()`; switches audio/text with `setSelectTrack()` (text switching **not** supported for DASH); loads external subtitles with `setExternalSubtitlePath()` (local path only — download first); and fires `onsubtitlechange` with the cue text so we draw it ourselves.
- 4K: the old `SET_MODE_4K` property is deprecated on Retail TV from 5.0; use `ADAPTIVE_INFO` with `FIXED_MAX_RESOLUTION` (same page).
- **Video** (2025 spec): HEVC only in MKV/MP4/TS; HEVC Main/Main10 up to level 5.1/5.2 (6.1 on 8K); **AV1** across tiers, 4K120 on several, 8K on PREMIUM1/2; VP9 profile 0 and 2; H.264 up to level 5.1 but **"MSE supports resolutions up to FHD"** for H.264 ([2025 video spec](https://developer.samsung.com/smarttv/develop/specifications/media-specifications/2025-tv-video-specifications.html)). That is a strong reason to use AVPlay (or HEVC) for 4K.
- **HDR:** HDR10, HLG, **HDR10+** (Samsung's own format). **No Dolby Vision on any Samsung TV** ([plan 03 table](../../plans/03-web-and-tv-web.md); retailer/spec coverage). The developer media pages do not document HDR per API; whether HDR10+ dynamic metadata is honoured through `<video>` as well as AVPlay is **unknown** — this is exactly spike S-WEB-4 / [TVW-003](../../backlog/web.md).
- **Audio:** AAC, AC-3, E-AC-3 (DD+, incl. Atmos in DD+ — verify), AC-4, FLAC, ALAC, Opus/Vorbis. **"The DTS Audio codec is not supported on 2025 TVs"** (2025 spec). WMV/VC-1/WMA removed on 2025+ models. TrueHD is not listed (treat as unsupported).
- **Passthrough:** there is no app API to force bitstream passthrough. The TV's own "Digital Output Audio Format" setting (PCM/Auto/Passthrough) decides what goes to an eARC soundbar (verify per year). Practical result: send E-AC-3 (with Atmos) and the TV passes it; transcode DTS/TrueHD on the server.
- **Capability queries:** `webapis.productinfo` (model, firmware, `isUdPanelSupported()`, 8K checks) and `webapis.avinfo.isHdrTvSupport()` — but **no API tells you HDR10+ or Atmos support** ([AVInfo API](https://developer.samsung.com/smarttv/develop/api-references/samsung-product-api-references/avinfo-api.html)). `MediaCapabilities.decodingInfo` exists in Chromium 76+ but TV answers are known to be unreliable. A per-model table is required (TVW-034).
- **Frame-rate switching:** the TV panel follows the content automatically when the decoder plays it; there is no app API (verify "Picture Clarity / Auto Motion Plus" interactions).
- **Subtitles:** WebVTT/TTML in `<video>`; SRT/SMI etc. via AVPlay external path; ASS and PGS need our own renderer (JASSUB/canvas) or server burn-in.
- **EME/MSE:** both supported (we don't need DRM).

### 1.4 Input & context
- Remote: D-pad, OK, Back (`10009`), media keys and colour keys must be **registered** with `tizen.tvinputdevice.registerKey()`. Some models have a pointer-less "Smart Remote" with fewer keys.
- **Voice:** Bixby / Alexa built in; a Voice Interaction API exists for search and media commands (verify name, Tizen version and whether it needs partner privilege).
- **Launcher integration:** **Smart Hub Preview** shows deep-link tiles (max 40) when the app icon is focused, configured by a JSON URL in `config.xml`. Samsung says **all 2016–2021 TVs** support it ([Smart Hub Preview](https://developer.samsung.com/smarttv/develop/guides/smart-hub-preview.html)); forums report it failing on Tizen 4–6 ([forum](https://forum.developer.samsung.com/t/smart-hub-public-preview-issues-in-2018-2021-tvs-tizen-4-6/38368)). On 2022+ One UI sets the hover preview is not documented (verify) — "Continue watching" on the Samsung home is likely partner-only. Deep links arrive as app-control launch data.
- CEC (Anynet+) is handled by the TV; the app sees normal key events.

### 1.5 Accessibility
- **Voice Guide** (Samsung's TV screen reader) reads the **focused HTML element** and its children, honours WAI-ARIA roles and labels, and skips `display:none` elements; Samsung also offers a TTS API ([Text to Speech guide](https://developer.samsung.com/tv/develop/guides/fundamentals/text-to-speech)). Our focus engine must move real DOM focus, not just a CSS class, or Voice Guide stays silent.
- System caption style settings are not exposed to web apps in a documented way (verify); we provide our own caption style settings.
- Law: see Cross-surface §C (CVAA, EAA).

### 1.6 Networking & background
- Apps run one at a time; going to Home **suspends** the app (`visibilitychange`). No background playback.
- LAN access to the server is allowed (needs the `internet` privilege). mDNS/SSDP from a web app: no raw sockets; use our cloud directory, QR pairing (TVW-015) or a typed address. Plain HTTP to a LAN IP works, but mixed-content rules apply if the app is served from HTTPS (packaged apps are `file://`-like, so this is fine — verify).
- Local storage: localStorage/IndexedDB with small quotas (verify; budget a few MB). No downloads feature on TV.

### 1.7 Store & distribution
- **Account:** free Samsung account → TV Seller Office membership. New members are **Public Sellers, US launch only**. Launching in any other country or using "certain APIs" needs **Partner Seller** status, requested in Membership > Partnership and approved by a named **Samsung Content Manager**; one Samsung page says an offline contract with Samsung HQ or a subsidiary comes first ([Becoming a partner](https://developer.samsung.com/tv-seller-office/guides/membership/becoming-partner.html); [Brightcove guide](https://beacon.support.brightcove.com/publishing-apps/samsung/samsung-partner.html)). Requests pending for a month are common ([forum](https://forum.developer.samsung.com/t/samsung-partnership-request-pending-for-many-weeks/17128)).
- **Process:** upload `.wgt` (automatic pre-test) → app info, countries, billing and **test info** → choose TV **model groups** → Samsung review + verification test → launch per model group and country. Updates repeat the review. **Beta distribution** to testers is available per model group ([publication process](https://developer.samsung.com/tv-seller-office/application-publication-process.html)). Assets: icons ≤ 300 KB PNG, screenshots 1280×720 or 1920×1080 ≤ 500 KB, and a **PPTX UI description**.
- **Time:** no official SLA; forum reports range from ~4 days (docs) to ~30 days ([forum](https://forum.developer.samsung.com/t/i-have-submitted-my-application-but-its-status-always-shows-submited/28359)).
- **Signing:** Samsung **author certificate** + Samsung **distributor certificate** (not the generic Tizen one). For lab installs the distributor certificate lists each TV's DUID ([forum](https://forum.developer.samsung.com/t/i-get-an-error-uploading-to-my-tv/19406)).
- **Developer mode / sideload:** enable Developer Mode on the TV (Apps → type 12345 → set host PC IP), then install via Tizen Studio / `tizen install` / `sdb`. Works on retail sets; community tools (Jellyfin2Samsung installer) prove it is routine ([GitHub](https://github.com/Jellyfin2Samsung/Samsung-Jellyfin-Installer)).
- **Payments:** Samsung Checkout exists for in-app sales (likely partner-only — verify). We plan no TV purchases, which avoids the question.
- **Media-server precedent:** Plex and Emby have long been in the store. **Jellyfin's official Tizen app reached the store in February 2026**, only on some 2021+ models and regions ([SamMobile](https://www.sammobile.com/news/jellyfin-app-samsung-tv-launched-plex-alternative/); [Android Authority](https://www.androidauthority.com/jellyfin-samsung-tvs-3637724/)). So a media-server client is acceptable. Generic IPTV players have been pulled after copyright complaints ([Samsung community thread](https://eu.community.samsung.com/t5/tv/samsung-removing-smart-iptv-from-apps-after-update/td-p/552406/highlight/true)); avoid any "add any stream URL / M3U" feature in the TV listing and position strictly as "your own server".
- **Reviewer access:** reviewers need a working server. Plan a **public demo server** with legal (public-domain / CC) media and a test account (same need as LG).

### 1.8 Risks
| Risk | Severity |
|---|---|
| Partner Seller approval slow or refused → US-only Samsung launch | **High** |
| HDR10+ path works only in AVPlay or only on some tiers | Medium |
| H.264 4K not available via MSE; must use AVPlay/HEVC | Medium |
| No API for HDR10+/Atmos detection → per-model table upkeep | Medium |
| Smart Hub Preview flaky / unclear on 2022+ | Low |
| IPTV-style takedown if listing looks like a generic stream player | Medium |

### 1.9 What this means for our plan
- Start the **Samsung partnership** request in Phase 1–2, not Phase 5. Add a business task beside [TVW-044](../../backlog/web.md).
- [TVW-003](../../backlog/web.md) (AVPlay vs `<video>`) is confirmed as the right spike. Expect **AVPlay for 4K/HDR10+ and `<video>` only for simple streams**.
- [TVW-034](../../backlog/web.md) table: Samsung = no DV, no DTS, no TrueHD; HDR10+ yes; H.264-MSE ≤ 1080p.
- [TVW-005](../../backlog/web.md) build target = Chromium 76 for Tizen.
- [TVW-019](../../backlog/web.md): Voice Guide needs real DOM focus + ARIA.
- Add a "demo server for store reviewers" ticket (shared with LG and Apple/Google reviews).

---

## 2. LG webOS (LG Content Store / Seller Lounge)

### 2.1 Reach
- ~7.4% of smart TVs worldwide (2024) ([CTVMA via search](https://www.businesswire.com/news/home/20251029451188/en/TV)); VIDAA is forecast to overtake it in Europe ([CSI Magazine](https://csimagazine.com/csi/VIDAA-poised-to-surpass-webOS-in-Europe.php)).
- Engine per version ([LG web engine spec](https://webostv.developer.lge.com/develop/specifications/web-api-and-web-engine)):

| webOS TV | Release year | Chromium |
|---|---|---|
| 4.x | 2018–2019 | 53 |
| 5.x | 2020 | 68 |
| 6.x | 2021 | 79 |
| 22 | 2022 | 87 |
| 23 | 2023 | 94 |
| 24 | 2024 | 108 |
| 25 | 2025 | 120 |
| 26 | 2026 | 132 |

- **webOS Re:New** gives 2022+ sets up to four OS upgrades over five years; upgrades land about a year after new sets ship ([TechRadar](https://www.techradar.com/televisions/own-an-lg-tv-released-from-2021-onwards-heres-when-and-if-you-can-expect-your-smart-tv-platform-to-update-to-webos-25)). So a 2022 set may now run webOS 25 (and its newer engine — verify on lab). 2021 sets stay on webOS 6 / Chromium 79.
- LG also licenses webOS to other brands ("webOS Hub") — those sets may appear in the store (verify reach).
- **Min target:** **webOS 6 (2021)**. webOS 5 (Chromium 68) is possible but costs a lot of polyfill and performance work.
- **Tiers:** `webOS.deviceInfo.ddrSize` reports RAM (e.g. "1.5G", "3G"). Low-end UHD LCD sets have ~1.5 GB with a weak CPU (verify); budget DOM size accordingly.

### 2.2 App tech allowed
- Packaged web apps (`.ipk`, `appinfo.json`), built with the webOS CLI (`ares-package`). Older "Enact" (LG's React framework) is optional; any framework works.
- Native (C/C++) apps exist for partners only (verify). For us: web + WASM only.
- **Luna services** (`luna://...` via `webOS.service.request`) expose system info, connection manager and media settings; some services are partner-only.

### 2.3 Playback capability
- Player: **HTML5 `<video>`** (direct URL or HLS/DASH via MSE). LG's media pipeline handles HDR and DV inside `<video>`.
- **Video:** H.264, HEVC (Main10), VP9, AV1 (2020+; on 2019 only 8K sets), MKV direct play on most sets ([LG codec help](https://www.lg.com/us/support/help-library/lg-tv-supported-video-codecs-for-connected-usb-devices--20153095976198)). These are USB-player lists; web-app reach is close but not guaranteed (verify).
- **HDR:** HDR10, HLG, **Dolby Vision** (profiles 5 and 8 in practice; **profile 7 not**, per plan — verify per year), **no HDR10+** on any LG TV, including 2026 C6/G6 per spec listings ([search summary](https://www.audioadvice.com/blogs/expert-advice/lgs-2026-oled-tvs-are-here)).
- **Audio:** AAC, AC-3, E-AC-3 (+Atmos), AC-4, MPEG-H on some models. **DTS:** dropped on 2020 models ([LG help](https://www.lg.com/us/support/help-library/lg-tv-supported-video-codecs-for-connected-usb-devices--20153095976198)); **restored on all 2023 OLEDs and QNED85+** (DTS, DTS:X decode/passthrough) ([TechRadar](https://www.techradar.com/news/lgs-new-oled-tvs-will-get-an-audio-upgrade-to-please-home-theater-lovers); [ChannelNews](https://www.channelnews.com.au/lg-oled-tvs-will-support-dtsx/)). Whether DTS works **from an app** (not only HDMI input) is not confirmed — test it. TrueHD from apps: generally not available.
- **Capability query:** `webOS.deviceInfo` returns `uhd`, `uhd8K`, `oled`, `hdr10`, `dolbyVision`, `dolbyAtmos` (Atmos also accounts for ARC device and sound settings from webOSTV.js 1.2.6), `ddrSize`, `sdkVersion`, `modelName` ([webOSTV.js reference](https://webostv.developer.lge.com/develop/references/webostvjs-webos)). This is the best capability API of any TV OS here. Plus `MediaSource.isTypeSupported` and `MediaCapabilities`.
- **Frame-rate switching:** automatic in the TV pipeline (verify "Real Cinema" 24p behaviour from apps).
- **Subtitles:** WebVTT in `<video>`; everything else ours (JASSUB, canvas PGS) or burn-in.
- **EME/MSE:** yes.

### 2.4 Input & context
- **Magic Remote** = pointer + D-pad + scroll wheel + voice. Pointer shows/hides with the `cursorStateChange` event; the app must handle hover focus and switch back cleanly to D-pad (TVW-018). Back key `461`; `webOS.platformBack()` shows an exit popup on webOS 6+.
- **Voice:** ThinQ/Alexa voice search; app-level voice intents exist via a Luna service (verify whether public).
- **Launcher:** deep links via launch `params` (`webOSLaunch`/`webOSRelaunch` events). Home "Preview"/recents and content rows are not openly documented for third parties (verify; likely partner-only).
- Virtual keyboard: system keyboard on `input` focus; `webOS.keyboard.isShowing()`.

### 2.5 Accessibility
- **Audio Guidance** (LG's screen reader) reads focused content; on 2023+ it lives under Settings → General → Accessibility ([LG help](https://lg.com/us/support/help-library/lg-tv-how-to-turn-onoff-audio-guidance--20153119188011)). Developer guidance on ARIA support is not public in what I found (verify). Design the same "real focus + ARIA labels" rule as Samsung.
- High contrast and grey-scale modes exist at system level; apps are not told (verify).

### 2.6 Networking & background
- Same model as Tizen: one foreground app, suspend on Home, no background playback, no raw mDNS from web (verify Luna discovery services). LAN HTTP allowed.

### 2.7 Store & distribution
- **Seller account:** free; **individual sellers allowed** (shown by personal name as Seller ID) or corporate ([LG app ecosystem](https://webostv.developer.lge.com/distribute/app-ecosystem)).
- **Process:** submit `.ipk`, images, a **UX scenario** document and a mandatory **self-checklist** (current template, or rejection) in Seller Lounge → pre-check → function test → content test → launch. Every update is re-approved ([App approval process](https://webostv.developer.lge.com/distribute/app-approval-process)). Review time is not published; vendors say weeks (verify).
- **Signing:** LG signs at publication; no developer certificate setup needed (verify).
- **Developer mode:** install LG's "Developer Mode" app, sign in with an LG developer account, connect with the webOS CLI using a 6-character passphrase. Sessions **expire** and must be extended while online; after expiry or ten offline reboots, sideloaded apps are removed ([Developer Mode](https://webostv.developer.lge.com/develop/getting-started/developer-mode-app)). Our nightly lab (TVW-006) needs an auto-extend step.
- **Regions:** per-country Content Stores; Jellyfin users report gaps in some EU stores ([Jellyfin forum](https://forum.jellyfin.org/t-jellyfin-webos-app-not-available-in-eu)).
- **Payments:** not needed. LG's own billing rules for third-party apps not confirmed (verify).
- **Media-server precedent:** Plex, Emby and **Jellyfin** are all in the store; Jellyfin since July 2022 (webOS 6+ first, later wider) ([Jellyfin blog](https://jellyfin.org/posts/webos-july2022)). jellyfin-webos is a thin wrapper that loads the web UI from the user's server — LG accepted that model.

### 2.8 Risks
| Risk | Severity |
|---|---|
| DV profile 7 / dual-layer not playable → server conversion required | Medium (known) |
| DTS rule wrong if we keep "no DTS 2020+" → needless transcodes on 2023+ sets | Low |
| Dev Mode session expiry breaks nightly lab | Low |
| Magic Remote pointer + spatial focus conflicts | Medium |
| Regional store gaps | Low |

### 2.9 What this means for our plan
- [TVW-034](../../backlog/web.md): change the LG row to "**no DTS on 2020–2022 sets; DTS allowed on 2023+ OLED and QNED85+ if the in-app probe passes**"; "no HDR10+ ever on LG" (play HDR10 base layer).
- [TVW-033](../../backlog/web.md): use `webOS.deviceInfo` (`hdr10`, `dolbyVision`, `dolbyAtmos`, `ddrSize`) as the primary probe.
- [TVW-005](../../backlog/web.md): Chromium 79 target for webOS (Tizen's 76 is the lower bound anyway).
- [TVW-006](../../backlog/web.md): add Dev Mode auto-extend.
- [TVW-043](../../backlog/web.md): add UX-scenario doc + self-checklist + demo server to the submission checklist.

---

## 3. Roku OS (currently a "Later" platform)

### 3.1 Reach
- Roku is the **#1 streaming platform in the US** (Roku TVs plus sticks), ~6.4% of smart TVs worldwide (2024) and below 5% in Europe ([CTVMA via search](https://www.businesswire.com/news/home/20251029451188/en/TV); [smartzone.de Omdia EU](https://www.smartzone.de/google-tv-mit-32-marktanteil-in-europa-vidaa-soll-webos-ueberholen/)). Current OS is Roku OS 15.x (15.3 rolling out) ([Roku release notes](https://developer.roku.com/dev/docs/release-notes)).
- **Hardware** ([Roku hardware spec](https://developer.roku.com/dev/docs/hardware)): low end is 512 MB RAM, 720p UI, no HDR (Streaming Stick "Lakeport", 2K Roku TVs); mid is 1 GB with HDR10/10+/HLG and DV on Streaming Stick 4K; high is Roku Ultra (2 GB, DV, HDR10+, Atmos). Every app must work on all current-OS devices.

### 3.2 App tech allowed
- **BrightScript** (Roku's own scripting language) + **SceneGraph** XML UI. No web view, no JavaScript, no WASM, no native code. Our Rust core **cannot run on Roku**; all logic must live on the server or be rewritten in BrightScript.
- Certification bans embedded browsers, nested apps and undisclosed third-party SDKs ([certification criteria](https://developer.roku.com/dev/docs/certification), §2.4–2.5).

### 3.3 Playback capability ([Roku streaming specs](https://developer.roku.com/dev/docs/media))
- **Containers:** MP4/MOV, **MKV/WebM** (AVC/HEVC with AAC, AC-3, E-AC-3, Atmos, ALAC, **DTS**, FLAC, Opus, PCM), HLS, DASH.
- **Video:** H.264 ≤ 1080p; HEVC ≤ 4K (4K devices only); **AV1 DASH only**.
- **HDR:** HDR10, HLG, Dolby Vision `dvhe.05` (profile 5) listed for HEVC; DV/HDR10/HDR10+ for AV1. **DV profile 8 is not listed** (verify; jellyfin-roku probes DOVI at runtime — [teardown §2.6](../teardown/mobile-tv.md)).
- **Audio:** DTS is **passthrough only**; AC-3/E-AC-3 decoded or passed through per device; Atmos only on newer Roku Ultra; TrueHD not listed (unsupported). Roku asks for an AAC stereo fallback track always.
- **Capability query:** `roDeviceInfo` `CanDecodeVideo()`/`CanDecodeAudio()`, display HDR/DV queries.
- **Subtitles:** WebVTT, TTML/SMPTE-TT, side-loaded **SRT**, EIA-608/708 ([closed caption doc](https://developer.roku.com/dev/docs/closed-caption)). **No ASS, no PGS** → server burn-in.
- Frame rates 24/25/30/50/60p; OS handles display matching.

### 3.4 Input & context
- Simple IR/Wi-Fi remote, voice ("Direct to Play" voice commands are a **certification requirement**, §5.2); **deep linking for all media types is required** (§5.1). Mobile-app remote. Continue Watching / Instant Resume are mandatory only for very large US apps (§4.13–4.14).

### 3.5 Accessibility
- Must follow global accessibility settings and laws; caption menu must offer On / Off / On replay / On mute; instant replay 10–25 s (§4.8–4.9). Roku has a system screen reader ("Audio Guide") that reads SceneGraph labels (verify developer hooks).

### 3.6 Networking & background
- LAN HTTP fine; SSDP/ECP exists at OS level. No background playback. Apps may **not act as a proxy or relay** (§4.15) — fine for a client.

### 3.7 Store & distribution
- Free developer account. **Package ≤ 4 MB** (§3.7). Speed rules measured on Streaming Stick+ / Premiere+: home rendered < **15 s**, screen changes < 3 s, key response < 250 ms, playback start < **8 s** (§3.2–3.6). Trick-play thumbnails and 30-day bookmarks for VOD > 15 min (§4.7, §4.10). **On-device sign-in only** — no "go to a website" login (§2.2); passwords via Roku voice keyboard (§4.12). Our device-code pairing must be checked against this rule (it shows a code on the TV, entered on a phone — Roku may treat that as off-device; **verify**, high impact).
- **Roku Pay** only if selling in-app; no steering to other payment methods (§2.1, §2.5).
- Testing: developer mode sideload (one app at a time) ([developer mode](https://developer.roku.com/dev/docs/developer-mode)); **beta channels** expire after 120 days, up to 10 per account and 20 testers each ([ToTheNew guide](https://www.tothenew.com/blog/?p=64949); verify on Roku docs). Non-certified private channels were removed in 2022.
- Certification criteria updated **2026-10-05**; existing apps are not grandfathered ([Roku partner help](https://partnersuccess.roku.com/hc/en-us/articles/360052085114-Will-any-of-the-new-certification-criteria-required-at-a-future-date-affect-channels-that-are-already-certified-or-published)).
- **Precedent:** Plex, Emby and **jellyfin-roku** (3.2.x, Sep 2026) are all in the Roku store ([teardown](../teardown/mobile-tv.md)).

### 3.8 Risks
| Risk | Severity |
|---|---|
| Whole separate codebase (BrightScript); no core or UI reuse | **High** (cost) |
| On-device-auth rule vs our pairing flow | High (verify) |
| 512 MB devices + 4 MB package + speed rules | Medium |
| No ASS/PGS; DV profile 8 unclear | Medium |

### 3.9 Decision input
- Cost: roughly a new app team for 6+ months, plus server burn-in/remux work we need anyway. Benefit: the largest US TV audience.
- Recommendation: keep "Later" (Phase 7). Keep tokens-to-SceneGraph ([DS-153](../../backlog/design-system.md)). If US adoption data later shows Roku demand, revisit with a business case.

---

## 4. Hisense / Toshiba VIDAA

1. **Reach:** VIDAA (now rebranding as "V") is on Hisense, Toshiba (some regions), and others. ~7.8% of smart TVs worldwide (2024) and ~14% of European shipments in 2025, forecast to pass webOS in Europe ([CSI Magazine](https://csimagazine.com/csi/VIDAA-poised-to-surpass-webOS-in-Europe.php); [smartzone.de](https://www.smartzone.de/google-tv-mit-32-marktanteil-in-europa-vidaa-soll-webos-ueberholen/)). Many are budget sets. Version numbers: VIDAA U5–U9 / VIDAA OS 9 (verify).
2. **App tech:** HTML5 web apps; **hosted app (URL) is the recommended model**, packaged native also exists for partners ([VIDAA WebApp Development Guide, 2020](https://www.vidaa.com/wp-content/uploads/2020/12/WebApp_Development_Guide_for_VIDAA.pdf)). Hosted-URL fits us badly: the app would load from our cloud, not the user's server — we'd host the TV build ourselves on a CDN. Rust core only via WASM.
3. **Playback:** HEVC, VP9, AV1 on recent chips; HDR10, HLG, HDR10+, Dolby Vision on many models (verify per model; not in developer docs I could reach). MSE/EME yes (Widevine, PlayReady). Engine version unknown (verify). No published capability API beyond MSE checks.
4. **Input:** basic remote, some with voice (Alexa/VIDAA Voice). Launcher rows for partners (verify).
5. **Accessibility:** system TTS on newer firmware (verify).
6. **Networking:** normal web limits.
7. **Store:** **partner-only**. Apply as a content partner; once approved you get Partner Portal access, then testing and review. VIDAA says **2–6 months from start of development** ([VIDAA partner page](https://www.vidaa.com/?p=4097) — page now 404s after rebrand; summary via search). No public self-serve developer account.
   - **Precedent:** Plex has an official app in limited regions (US and Europe) and needs VIDAA 4+ ([Plex forum](https://forums.plex.tv/t/hisense-u6g-vidaa-5-plex-app/758384)). **No official Jellyfin or Emby app**; Jellyfin users sideload through a hidden debug page, which VIDAA OS 9 appears to block ([Jellyfin forum](https://forum.jellyfin.org/t-install-jellyfin-on-vidaaos-based-tv-hisense-sharp-toshiba-etc)). No public sideload/developer mode.
8. **Risks:** partner gate and long onboarding (High); hosted-URL model (Medium); unknown engine and codec reach (Medium).
9. **Plan:** treat as a **Phase 6 business-development item**. It reuses the TV-web build if the engine is Chromium ≥ 76. Add a "VIDAA partner enquiry" ticket only once brand and company exist (blocks on Decision 2).

---

## 5. Vizio OS (formerly SmartCast)

1. **Reach:** US-only. Walmart bought Vizio (closed Dec 2024) and renamed SmartCast to **Vizio OS**; it is spreading to Walmart's onn TVs, and smart features need a Walmart account on new sets ([The Desk](https://thedesk.net/2025/11/walmart-begins-selling-onn-tv-powered-by-vizio-operating-system/); [Tom's Guide](https://www.tomsguide.com/tvs/vizio-tv-report-card-2026-vizio-is-still-finding-its-footing-post-walmart-acquisition)). Omdia expects retailer-owned OSes to grow fast in North America ([Barchart/Omdia](https://www.barchart.com/story/news/37224654/omdia-retailers-to-control-47-of-north-america-tv-os-share-by-2029-as-advertising-strategies-shift)).
2. **App tech:** hosted **HTML5/JS in Chromium**; register with Vizio, supply pre-production and production URLs, integrate Vizio's JS library for remote keys ([ToTheNew guide](https://www.tothenew.com/blog/vizio-smart-tv-a-comprehensive-guide-to-start-initial-app-development/)). Every Vizio TV also has **Chromecast built-in**, which our Android/iOS casting already reaches.
3. **Playback:** DV and HDR10 on most sets, HDR10+ on some (verify). Engine version unknown.
4–6. Remote keys via Vizio library; accessibility and networking unknown (verify).
7. **Store:** partner-only, through Vizio's content-partner team ([Vizio content partners](https://www.vizio.com/en/content-partners)). Plex had a Vizio app (verify current status; [Plex forum](https://forums.plex.tv/t/plex-for-smart-tvs-tivo/86563/107)).
8. **Risks:** partner gate (High), platform in transition under Walmart (Medium).
9. **Plan:** "Later". **Google Cast covers Vizio users today** — make sure casting to a Chromecast receiver is solid (Android/Apple groups).

---

## 6. Titan OS (Philips, JVC, Sharp, AOC, HKC)

1. **Reach:** European-focused independent OS (TP Vision Philips Smart TVs moved from Saphi to Titan OS), ~5% of European shipments, ahead of Fire TV and Roku there ([smartzone.de](https://www.smartzone.de/google-tv-mit-32-marktanteil-in-europa-vidaa-soll-webos-ueberholen/)). Note: Philips also sells **Google TV/Android** models — those belong to the Google group.
2. **App tech:** **hosted HTML5 app at a URL**; optional Titan SDK on all devices ([Titan publishing](https://docs.titanos.tv/publishing)). Engines ([platform versions](https://docs.titanos.tv/platform-versions.md)): Chrome 84 (2020–2022 Philips), Chrome 112 (2023–2024), **Chromium 122 (2025–2027)**.
3. **Playback** ([Titan media](https://docs.titanos.tv/media.md)): DASH, HLS, MSE; AAC, E-AC-3, Opus on nearly all; Atmos on mid/high models. **HDR10 and HLG everywhere; HDR10+ and Dolby Vision only on some models** (e.g. DV on NT676 and MT9620, not on NT690/MT9676 2025 models). DTS and subtitle formats not listed. Known Widevine-over-DASH issue on 2020–21 NVT671 (DRM only; not our concern).
4. Remote key handling is checked in intake QA. Voice/launcher hooks via Titan SDK (verify).
5. Accessibility not documented (verify).
6. Normal web limits.
7. **Store:** Partner Portal account → submit **test URL** + test credentials → **intake test** (playback and keys) → full QA on production URL; **2–4 weeks**; release needs **terms agreed with Titan OS Business Development** ([submit app](https://docs.titanos.tv/partner-portal/submit-app)). **DevView** app on retail TVs lets partners test their URL before submission ([DevView](https://docs.titanos.tv/devviewinstall)). Payments not covered. No media-server precedent found (verify).
8. **Risks:** business-terms gate (Medium), hosted-URL model (Medium), small market (Low impact either way).
9. **Plan:** the **cheapest extra TV-web shell** we can add — Chromium 84+ engines, good docs, short QA. Suggest a Phase 6 ticket "Titan OS shell (hosted TV build, key map, per-model table)", after webOS/Tizen ship.

---

## 7. Comcast / Xumo / RDK Entertainment OS

1. **Reach:** Xumo TVs (Hisense/Element-made, sold in the US), Xumo Stream Box for Comcast and Charter customers, Xfinity Flex, and **Sky Glass** / Sky Stream in the UK and Europe — all on Comcast's RDK-based **Entertainment OS** ([Comcast dev docs](https://docs.developer.comcast.com/docs/development-stack-tools); [Comcast press](https://corporate.comcast.com/press/releases/xumo-nationwide-rollout-streaming-devices-charter-comcast-households)).
2. **App tech:** web apps (HTML5/JS or **Lightning**, a canvas/WebGL UI framework) running in **WPE WebKit** — **not Chromium**. **Firebolt** APIs connect apps to the device. Older "Scaled" stack still runs on X1/Flex. Our Solid DOM app would need WebKit testing, and Lightning is the recommended path for performance. Rust core via WASM.
3. **Playback:** UHD/HDR per device; recommended players hls.js, dash.js, Shaka. DRM: Widevine L1 only. Codec lists not public (verify).
4–6. Firebolt covers keys, voice, deep links, and discovery (verify which are open).
7. **Store:** register organisation and app in the portal; partner manager assigns the stack; certification and payment rules not public. **Partner-only.** No media-server precedent found.
8. **Risks:** WebKit (not Chromium) engine (Medium), partner gate (High), US/UK only.
9. **Plan:** "Later". Ties to [TVW-090](../../backlog/web.md) (Lightning renderer evaluation): if we ever build a Lightning renderer for low-end TVs, it also unlocks Entertainment OS.

---

## 8. Google TV-based OEM TVs

Sony, TCL, Hisense (Google TV models), Philips (Android models), Panasonic (some), Sharp (some) and Walmart onn ship **Google TV**. These run our **Android TV app** (plan 06), not a web shell. Google TV is ~32% of European smart-TV shipments in 2025 ([smartzone.de](https://www.smartzone.de/google-tv-mit-32-marktanteil-in-europa-vidaa-soll-webos-ueberholen/)). See the Google/Android surface report for details. Note that Fire TV **Vega OS** belongs to the Amazon group.

---

## Cross-surface implications

### A. Shared technical rules for every web-based TV shell
1. **Build target = Chromium 76** (Tizen 2021). Chromium 79 (webOS 6) and Chrome 84 (Titan 2020) are above it. WPE WebKit (Entertainment OS) is a separate target and stays out of v1. Confirms [TVW-001](../../backlog/web.md)/[TVW-005](../../backlog/web.md).
2. **WASM yes, threads/SIMD no** on the 2021 floor (verify per engine). The core's decision module must have a non-SIMD, single-thread WASM build or the TS port (plan 03 §5.1 already allows this).
3. **Capability = probe + per-model table**, with the table winning. Best probe sources: LG `webOS.deviceInfo`; Samsung `productinfo`/`avinfo` + tier group; Titan per-model docs; Roku `CanDecode*`. Updated table rows:

| Platform / year | DV | HDR10+ | DTS | TrueHD | Notes |
|---|---|---|---|---|---|
| Samsung all | No | Yes | **No** | No | H.264 via MSE ≤ 1080p; AVPlay for 4K |
| LG 2020–2022 | Yes (P5/P8) | No | No | No | |
| LG 2023+ OLED, QNED85+ | Yes (P5/P8) | No | **Probe** (DTS/DTS:X returned) | No | Verify in-app DTS |
| LG other 2023+ | Yes | No | No (verify) | No | |
| Titan OS | Per model | Per model | Not listed | No | From Titan docs |
| Roku | P5 (P8 verify) | Per model | Passthrough only | No | Later |

4. **Audio passthrough is never under app control on TVs.** The TV's sound-output setting decides. Our stream-details panel should say "Your TV sends this to your soundbar as …" only when we know; otherwise say we can't tell.
5. **Subtitles:** WebVTT is the only format every TV renders natively. ASS needs JASSUB (CPU-heavy on 1–1.5 GB sets) or burn-in; PGS needs canvas or burn-in. Matches [TVW-036](../../backlog/web.md).
6. **Accessibility:** Samsung Voice Guide and LG Audio Guidance read the focused DOM element. The focus engine (Norigin, A10) must move **real DOM focus** with ARIA labels. Add this as an acceptance rule to [TVW-019](../../backlog/web.md).

### B. Business and store rules
1. **Partner gates are the critical path, not code.** Samsung (non-US), VIDAA, Titan, Vizio and Xumo all need a business relationship; only LG (and Samsung US, and Roku) are self-serve. These need a legal entity and a product name — they depend on Open Decision 2 (name/brand) in [00-program-plan §3](../../plans/00-program-plan.md).
2. **Reviewer demo server.** Every TV store tests real playback. Build one always-on public demo server with legally shareable media and a reviewer account. One ticket serves Samsung, LG, Titan, Roku, Apple and Google reviews.
3. **Positioning.** Plex, Emby and Jellyfin are accepted on Samsung, LG and Roku, so a "personal media server client" is fine. Generic IPTV / "play any URL" players get taken down after copyright complaints. Keep TV listings strictly about the user's own server, and don't ship an M3U/URL-player feature on TV.
4. **Payments.** No TV store forces its billing on a free app. Keep TVs free with no in-app purchase; any paid tier is bought elsewhere. Roku forbids steering to outside payment inside the app (§2.5), so a Roku app must not mention where to pay.
5. **Sign-in.** Device-code pairing (A7, [TVW-015](../../backlog/web.md)) is standard on Samsung/LG. Roku's "on-device authentication" rule may conflict — check before any Roku work.

### C. Legal accessibility (TV apps)
- **CVAA (US):** its user-interface rules (FCC §79.107–109) bind device makers and pre-installed apps; Roku makes CVAA compliance mandatory only for apps pre-installed at activation (§6.5). A downloadable third-party client is not clearly covered (verify with counsel), but we should meet it anyway: accessible menus via TV readers, caption on/off reachable in one step, caption styling.
- **European Accessibility Act (in force 28 June 2025):** covers consumer terminal equipment and "services providing access to audiovisual media services". A client for the user's own files is probably not an AVMS-access service, and microenterprises are exempt from service duties (verify with counsel). Plan 00 principle 7 already targets the same bar.

### D. Concrete changes to propose (no files edited)
| Change | Where |
|---|---|
| Start Samsung Partner Seller request in Phase 1–2 | New business ticket next to [TVW-044](../../backlog/web.md) |
| Refine LG DTS rule (2023+ OLED/QNED85+ probe) and "no HDR10+ on LG" | [TVW-034](../../backlog/web.md) |
| Samsung: AVPlay for 4K/HDR10+; H.264-MSE ≤ 1080p | [TVW-003](../../backlog/web.md), [TVW-031](../../backlog/web.md) |
| Probe with `webOS.deviceInfo` first | [TVW-033](../../backlog/web.md) |
| Dev Mode session auto-extend in lab | [TVW-006](../../backlog/web.md) |
| LG UX-scenario doc + self-checklist; Samsung PPTX UI description | [TVW-043](../../backlog/web.md), [TVW-044](../../backlog/web.md), [TVW-046](../../backlog/web.md) |
| Reviewer demo server (all stores) | New ticket (server/cloud) |
| Voice Guide / Audio Guidance need real DOM focus + ARIA | [TVW-019](../../backlog/web.md), [TVW-011](../../backlog/web.md) |
| Titan OS shell as optional Phase 6 | New ticket |
| VIDAA partner enquiry after brand decision | New ticket, Phase 6 |
| Roku stays Later; check on-device-auth rule before any business case | Later epic; [DS-153](../../backlog/design-system.md) |
| Lightning evaluation also unlocks Entertainment OS | [TVW-090](../../backlog/web.md) |

### E. Not confirmed (verify list)
- Whether Tizen/webOS OS upgrades on older sets also upgrade the web engine.
- HDR10+ through Samsung `<video>` vs AVPlay; Samsung PREMIUM3/4 HEVC Main10 listing.
- In-app DTS on LG 2023+; DV profile 8 on Roku; Atmos-in-DD+ from apps on both TV OSes.
- LG review time, LG signing, LG payment rules, LG launcher "preview" access.
- Samsung Checkout and voice API privilege levels; Smart Hub Preview on 2022+.
- VIDAA engine version and codec list; Vizio OS engine and current Plex status; Entertainment OS codecs and certification.
- Media-server precedent on Titan, Vizio and Xumo.
- CVAA/EAA applicability to a self-hosted client (needs counsel).
