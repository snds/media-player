# Surface research: Google and Amazon

_Status: research for the engineering plan. Nothing is built. Facts checked on 2026-10-29. Anything not confirmed from a primary source is marked **(verify)**._
_Covers: Android phones and tablets (incl. foldables and large screens), ChromeOS, Android TV / Google TV, Google Cast as a target, Android Auto (audio), Fire TV on Fire OS, Fire TV on Vega OS, Amazon Appstore, Fire tablets._
_Reads with: [plans/06-android.md](../../plans/06-android.md), [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md), [backlog/android.md](../../backlog/android.md), [backlog/web.md](../../backlog/web.md), [teardown](../teardown/mobile-tv.md)._

## Short answer

1. **One Kotlin/Media3 app still covers almost all of this group.** That includes phones, tablets, ChromeOS, Android TV, Google TV, and every Fire TV that runs Fire OS. Fire OS now has three live branches: Fire OS 7 (Android 9), Fire OS 8 (Android 11) and Fire OS 14 (Android 14, on 2026 TVs).
2. **Vega OS is bigger than the plan assumes.** Amazon now ships three Vega sticks: 4K Select (2025), Stick HD (2026) and **Stick 4K 3rd gen (2026)**. All have 1 GB of RAM, HDR10+ and **no Dolby Vision**. Amazon says it will ship no new Android-based sticks.
3. **A Vega "web app" is really a React Native app with a WebView inside it.** There is no pure web package. Vega also allows our own C++ native modules ("Turbo Modules"), so a Rust core could in principle sit behind a C ABI. Nobody has published proof of that **(verify)**.
4. **Google's 2026 rules change what we must ship.** TV apps need 64-bit builds and 16 KB page alignment from 1 Aug 2026. Phone apps must target API 36 now (since 31 Aug 2026) and API 37 by Aug 2027. **API 37 makes local-network access a runtime permission** (`ACCESS_LOCAL_NETWORK`). That hits a self-hosted server app directly.
5. **Google TV's "Continue watching" row now runs on the Engage SDK.** The old Watch Next API loses support in the second half of 2027. Engage access is invite-only (allowlist), and each app gets at most 5 cards.
6. **Sideloading gets harder.** Android developer verification started on 30 Sep 2026 in Brazil, Indonesia, Singapore and Thailand, and goes global in 2027. Enforcement covers phones and tablets only, not TV. Our `libre` build will need a registered developer and signing key.
7. **Payments are messy but mostly irrelevant while the app is free.** In the US, external links and other billing systems are allowed. From 1 Oct 2026, developers in those programmes must report sales and pay Google fees. A proposed Epic settlement is in limbo.
8. **Store reviewers need to log in.** Google's TV quality rules (TV-G5) require working credentials. A public demo server with only licensed content is a launch blocker for both Google and Amazon.

## Comparison table

| Surface | OS / versions now | Min we should support | App tech | Rust core? | Best playback | Launcher integration | Store |
|---|---|---|---|---|---|---|---|
| Android phone/tablet | Android 17 (API 37) stable since 16 Jun 2026; 15 and 14 largest share | API 28 (plan) | Kotlin + Compose | Yes, `.so` via JNI/UniFFI | Device-dependent HDR10/HLG/DV; AV1 on newer SoCs | App Links, widgets, PiP | Google Play |
| ChromeOS | ChromeOS runs Android apps (ARCVM); Aluminium OS (Android-based) in trusted-tester stage | Same APK | Same + PWA | Yes (x86_64 + arm64) | Mostly SDR, varies | Windowing, keyboard | Google Play |
| Android TV / Google TV | Android TV 14 common; Android TV 16 rolling out **(verify per device)**; 300M+ monthly active devices | minSdk ≤ 31 required; plan says API 26 | Kotlin + Compose for TV | Yes; **must ship 64-bit + 16 KB aligned** | Shield and Streamer best; cheap sticks vary | Engage SDK (Google TV), Watch Next (legacy), voice | Google Play |
| Google Cast target | Google TV Streamer, older Chromecasts, Cast-enabled TVs | Web Receiver SDK v3 | HTML/JS receiver | WASM only | H.264/HEVC/VP9/AV1 on Streamer; DV P5 MP4 only | n/a | Cast Developer Console ($5) |
| Android Auto | Phone projection | — | `MediaLibraryService` | Via phone app | Audio only (parked video for Android 17+ phones, 2026 rollout) | Car UI | Google Play opt-in + review |
| Fire TV, Fire OS | Fire OS 7 (API 28), 8 (API 30), 14 (API 34) | API 28 | Same Android TV APK | Yes | 4K Max 2nd gen / 4K Plus: DV, HDR10+, Atmos, AV1 | Fire TV recommendations, Alexa | Amazon Appstore |
| Fire TV, Vega OS | Vega OS 1.2 in SDK 0.24 docs; device pages say "OS 2.0" **(verify)** | Current only | React Native for Vega (0.72; 0.83 early access) + WebView | Maybe, via C++ Turbo Module **(verify)** | HEVC/AV1 HDR10/HDR10+/HLG; **no DV**; DTS-HD passthrough only | Vega media controls **(verify launcher rows)** | Amazon Appstore only (no sideloading) |
| Fire tablets | Fire OS 8 | API 30 | Same phone APK | Yes | SDR | — | Amazon Appstore |

---

## 1. Android phones and tablets (incl. foldables and large screens)

### 1.1 Reach
- **Android 17 (API 37)** went stable on 16 Jun 2026, and QPR1 (37.1) shipped in Sep 2026 ([Android Authority](https://www.androidauthority.com/android-17-3561251/)).
- Google's last published share data (as of 1 Dec 2025) put Android 15 at 19.3%, Android 14 at 17.2%, Android 13 at 13.9%, Android 11 at 13.7%, Android 10 at 7.8%, Android 9 at 4.5% and Android 16 at 7.5% ([9to5Google](https://9to5google.com/2026/01/30/android-16-is-on-7-5-of-devices-in-latest-distribution-numbers-update/)). No newer official numbers were found **(verify in Android Studio)**.
- **Min target:** the plan's API 28 (Android 9) still reaches roughly 95% of active devices. Going to API 29 or 30 would lose very little and simplify scoped storage and foreground-service code. Keep API 28 unless Media3 or Compose raise their floor.
- **Hardware tiers that matter:** "low" = 4 GB RAM phones with older MediaTek/Unisoc chips (often no AV1 or HEVC 10-bit in hardware). "Mid" = Pixel 7a-class (HEVC Main10, AV1 on Tensor). "High" = Snapdragon 8-class and Tensor flagships (HDR10+, often Dolby Vision on Samsung/OnePlus/Xiaomi screens).

### 1.2 App tech allowed
- Kotlin + Jetpack Compose, Media3. Native code through the NDK.
- **Rust core:** fully allowed. Build `.so` libraries with `cargo-ndk`, and load them via JNI. UniFFI generates the Kotlin side.
- **16 KB page size:** apps that target API 35+ and contain native code must be 16 KB-aligned on Google Play (enforced since 1 Nov 2025 for new apps and updates; TV from 1 Aug 2026 — see §3). For Rust, link with `-Wl,-z,max-page-size=16384` and use NDK r28+ **(verify exact Play date for phones)**.
- **Large screens:** for apps targeting API 37, Android ignores orientation, resizability and aspect-ratio locks on screens wider than 600 dp. The Android 16 opt-out is gone ([Android 17 change](https://developer.android.com/about/versions/17/changes/ff-restrictions-ignored)). Our tablet layouts must truly adapt. The plan already does this (§5.1 navigation rail, AND-E18).

### 1.3 Playback capability
- Media3 1.10 (Mar 2026) is current. It added Dolby Vision Profile 10 and VVC extraction from MP4, and IAMF binaural output ([Media3 1.10](https://developer.android.com/blog/posts/media3-1-10-is-out)).
- **Codecs:** H.264 everywhere. HEVC Main10 on most phones since ~2017. AV1 hardware on newer flagships; Media3 can add `dav1d` (an open-source AV1 software decoder) for the rest. VP9 widely.
- **HDR on phones:** HDR10/HLG common; HDR10+ on Samsung; Dolby Vision depends on licensed decoders (`MediaCodecList` reports `video/dolby-vision`).
- **Display query:** `Display.getHdrCapabilities()` is deprecated since API 34. Use `Display.getMode().getSupportedHdrTypes()` ([Display.HdrCapabilities](https://developer.android.com/reference/android/view/Display.HdrCapabilities)).
- **Audio:** phones decode AAC, AC-3/E-AC-3 (most), FLAC, Opus. DTS and TrueHD need the Media3 FFmpeg extension (LGPL build). Passthrough is a TV topic.
- **Subtitles:** Media3 renders SRT, WebVTT, TTML, SSA (weak styling) and PGS. The plan's libass renderer for both engines is the right call.

### 1.4 Input and context
- Touch first. Keyboard and mouse on tablets and foldables. Game controllers. Stylus.
- Integration: App Links (AND-101), media notification, lock screen, Glance widget (AND-105), PiP (AND-072).

### 1.5 Accessibility
- TalkBack, font scale to 200% (nonlinear since Android 14), "Remove animations", high-contrast text, `CaptioningManager` for caption style.
- **Legal:** the EU Accessibility Act (EAA) has applied since 28 Jun 2025 to consumer e-services, including audiovisual media services' apps and EPGs. In the US, CVAA covers advanced communications and video-programming apps' caption controls. Plan for full caption-style controls and screen-reader support in v1 (AND-E14).

### 1.6 Networking and background
- **Local network permission (big one).** Apps targeting API 37 are blocked from local-network traffic by default. They must declare and request `ACCESS_LOCAL_NETWORK` at runtime. This covers TCP, UDP, multicast, mDNS, SSDP and `.local` name lookups, in every library (OkHttp, Cronet, and our Rust sockets) ([local network permission](https://developer.android.com/privacy-and-security/local-network-permission)).
  - Apps below API 37 keep an implicit grant for now.
  - The privacy-friendly option is the **`NsdManager` system picker** (`FLAG_SHOW_PICKER`). It lets the user pick one mDNS service without the app holding the permission.
  - WebView traffic inherits the host app's permission.
  - Errors show up as timeouts (TCP) or `EPERM` (UDP). NDK code can call `android_getnetworkblockedreason()`.
- **Background:** foreground services need declared types (`mediaPlayback`, `dataSync`) and a Play Console declaration. Android 14+ limits `dataSync` run time **(verify current cap)**. The WorkManager-first download design (AND-082) fits.
- **PiP:** supported. `setAutoEnterEnabled` on phones.

### 1.7 Store and distribution (Google Play)
- **Account:** $25 one-time. An **organisation account** needs a D-U-N-S number (can take up to ~30 days) and avoids the closed-testing rule.
- **New personal accounts** (created after 13 Nov 2023) must run a closed test with **≥ 12 testers opted in for 14 days in a row** before production access ([Play Help](https://support.google.com/googleplay/android-developer/answer/14151465)). Only closed testing counts, not internal.
- **Testing tracks:** internal (up to 100 testers, minutes to publish), closed, open, production. Pre-launch reports run on Google's device lab.
- **Target API:** API 36 for new apps and updates since 31 Aug 2026 (extension to 1 Nov 2026 on request). Existing apps must target ≥ API 35 to stay visible to users on newer Android ([target API](https://support.google.com/googleplay/android-developer/answer/11926878)). API 37 is expected for Aug 2027.
- **Format:** Android App Bundle required. Play App Signing.
- **Data safety form:** required for every app, even one that collects nothing. Ours should say "no data collected" except opt-in crash reports (AND-121). If crash reports go to the user's own server, declare that honestly.
- **Account deletion:** Play requires in-app and web deletion paths for apps that let users *create* accounts. Accounts live on the user's own server, so we likely only need a clear statement plus a link to server-side deletion **(verify with Play policy)**.
- **Reviewer access:** the "App access" section needs working credentials. **We need a public demo server with licensed or public-domain content.** This also shields us from "facilitates piracy" judgements. There is an Apple ticket for this (APL-121) but **no Android or server equivalent** in the backlog.
- **Self-hosted media apps:** Plex, Jellyfin, Emby and Kodi are all on Play, so the category is allowed. Avoid store copy that mentions torrents, IPTV lists or "free movies".
- **Payments:** see §10 (cross-surface).
- **Developer verification (sideload and other stores):** Starting 30 Sep 2026, on certified devices in Brazil, Indonesia, Singapore and Thailand, apps from "participating stores" must be from registered developers. Global rollout follows in 2027 ([developer verification](https://developer.android.com/developer-verification); [FAQ](https://developer.android.com/developer-verification/guides/faq)).
  - The Android Developer Console (for non-Play distribution) costs $25. A free "limited distribution" account allows up to 20 devices.
  - The registered signing key is tied to the package name. **Losing the key means you cannot register the package.**
  - Users can still install unregistered apps through ADB or the "advanced flow". That flow needs Developer Options, authentication, a restart and a 24-hour wait.
  - Enforcement covers phones and tablets only. TV is "recommended".

### 1.8 Risks
| Risk | Severity |
|---|---|
| `ACCESS_LOCAL_NETWORK` blocks LAN discovery and LAN streaming at target API 37 | **High** (Aug 2027 Play deadline) |
| Closed-testing rule delays launch if we use a personal account | Medium (use an org account) |
| No demo server → review rejection on Play, Amazon and Apple | **High** |
| Developer verification makes the libre/F-Droid build harder to install in 2027 | Medium |
| Large-screen layout locks ignored at API 37 | Low (plan already adaptive) |

### 1.9 What this means for our plan
- Add a ticket: **"Local network permission (API 37)"** under AND-E04, next to AND-033. Use the `NsdManager` picker first. Ask for `ACCESS_LOCAL_NETWORK` only when the user picks "find servers automatically" or types a LAN address. Explain why on screen. CORE-025 (Rust mDNS/SSDP) must route discovery through Android when on Android, or hold the permission.
- Add a ticket for a **public demo server** (SRV + AND + TVW), mirroring APL-121.
- AND-006: choose the **organisation** account to skip the 12-tester rule.
- AND-012: register the signing keys with Android developer verification for the `libre` flavour too (AND-011, AND-124).
- AND-008: keep mobile API 28. Record that API 37 must be targeted by Aug 2027.

---

## 2. ChromeOS (Android apps + web)

### 2.1 Reach
- ChromeOS runs Android apps in a container VM (ARCVM). Google is building **Aluminium OS**, an Android-based PC OS. It reaches "commercial trusted testers" by end of 2026, with broad release expected around 2028. ChromeOS support continues to at least 2034 ([PCWorld](https://www.pcworld.com/article/3052222/is-googles-aluminium-os-releasing-this-year-sort-of.html)).
- Many Chromebooks are x86_64. Many newer ones are arm64.

### 2.2 App tech
- The same phone APK works. Ship `x86_64` and `arm64-v8a` Rust builds (already in plan §6.2).
- The web app (plan 03) also works in Chrome on ChromeOS, so there are two routes. Prefer the Android app for offline downloads and Cast.

### 2.3 Playback
- Hardware decode varies (Intel/MediaTek). HDR output is limited **(verify)**. No audio passthrough. Treat as a "phone with a big screen".

### 2.4 Input
- Keyboard, trackpad, touch on some models. Resizable windows. Keyboard shortcuts should match the desktop app.

### 2.5 Accessibility
- ChromeVox plus Android TalkBack for Android apps. Switch Access and keyboard navigation (AND-109).

### 2.6 Networking
- The Android VM shares the host network, but **mDNS discovery from inside the Android VM is historically unreliable** **(verify on a current Chromebook)**. Offer manual address entry and the cloud server directory.

### 2.7 Store
- Same Play listing. Google Play reviews large-screen quality on its own tiered checklist **(verify current tier names)**.

### 2.8 Risks
- mDNS inside ARCVM (Medium). Aluminium could change windowing or input again (Low for now).

### 2.9 Plan impact
- Keep the Chromebook in the device lab (plan §8). Add a manual-address fallback test to AND-033.

---

## 3. Android TV / Google TV

### 3.1 Reach
- Google TV and Android TV together pass **300 million monthly active devices** (Google I/O, May 2026). Growth has slowed to about 30 million in ~18–20 months ([9to5Google](https://9to5google.com/2026/05/21/google-tv-hits-300-million-active-devices/)).
- **Google's own hardware:** the Chromecast line is discontinued. Stock was sold through after the **Google TV Streamer** (2024) launched. The Streamer has a MediaTek MT8696, 4 GB RAM and 32 GB storage, with Dolby Vision, HDR10, HDR10+, HLG and Atmos ([AFTVnews](https://www.aftvnews.com/?p=43389); [9to5Google](https://9to5google.com/2024/08/06/google-tv-streamer-specs-memory-storage-chip/)). Its Cast spec lists AV1 Main up to 4K60 ([Cast media](https://developers.google.com/cast/docs/media)).
- **OS versions:** Android TV 14 is common (it reached Chromecast with Google TV in 2025). **Android TV 16** (version 15 was skipped) adds picture profiles, spatial audio and official 64-bit kernels. A Streamer update was expected "later this year" **(verify rollout)**.
- **Hardware tiers:**

| Tier | Examples | SoC | Notes |
|---|---|---|---|
| Low | Chromecast with Google TV (HD), cheap TV-OEM sets | Amlogic S805X2 / low-end MediaTek, 1.5–2 GB | Low-RAM memory limits apply (TV-ME). Often 32-bit userland. |
| Mid | Chromecast with Google TV (4K), Sony/TCL/Hisense Google TVs | Amlogic S905D3G / MediaTek MT9xxx / Realtek | DV usually present; TrueHD passthrough often missing |
| High | Nvidia Shield (2019), Google TV Streamer | Tegra X1+ / MT8696 | Shield: DV profile 5 and 8 only, no profile 7 FEL, no AV1 ([NVIDIA forum](https://www.nvidia.com/en-us/geforce/forums/shield-tv/9/480023/dual-layer-dolby-vision-profile-7-/)) |

- **Min target:** the TV quality checklist requires **minSdkVersion 31 or lower** (TV-PS), so a low floor is expected. The plan's API 26 is fine. API 28 would match Fire OS 7 exactly and drop little.

### 3.2 App tech allowed
- Kotlin + Compose for TV (Leanback is in maintenance). Media3.
- **Rust core:** allowed. But from **1 Aug 2026**, TV apps with native code must ship **both 32-bit and 64-bit** builds **and** be 16 KB page-size compliant (criterion TV-G6) ([TV app quality](https://developer.android.com/docs/quality-guidelines/tv-app-quality)). This settles AND-009: we must ship `armeabi-v7a` (for 32-bit userland sticks) **and** `arm64-v8a`.
- WebView is allowed, but the app must never open a browser app (TV-WB).

### 3.3 Playback capability
- **Display capability:** `Display.getMode().getSupportedHdrTypes()` (API 34+). Fall back to `getHdrCapabilities()` below 34. Read `Display.getSupportedModes()` for resolutions and refresh rates. Re-read on `onDisplayChanged` (HDMI hot-plug).
- **Frame-rate matching:** `Surface.setFrameRate(rate, FRAME_RATE_COMPATIBILITY_FIXED_SOURCE, …)` on API 30+ ([frame rate guide](https://developer.android.com/media/optimize/performance/frame-rate)).
  - `CHANGE_FRAME_RATE_ONLY_IF_SEAMLESS` is the default. `CHANGE_FRAME_RATE_ALWAYS` allows a black-screen switch but **also needs the user's "Match content frame rate" setting** (`DisplayManager.getMatchContentFrameRateUserPreference()`).
  - Google says that on **Android TV**, `preferredDisplayModeId` is still needed to force heavy switches and resolution changes. Wait for `onDisplayChanged` plus ~2 s before starting playback.
  - Pass exact rates (23.976, 29.97). Call `setFrameRate(0)` at the end.
  - TV Tier 1 lists this as **TV-FR**.
- **Audio passthrough:** on API 33+, `AudioManager.getDirectProfilesForAttributes(attrs)` lists the encodings the current route accepts *without* framework transcoding. `getDirectPlaybackSupport(format, attrs)` checks one format ([audio capabilities](https://developer.android.com/training/tv/playback/audio-capabilities)). Below 33, use the HDMI audio-plug broadcast and Media3 `AudioCapabilities`. Formats: `ENCODING_AC3`, `E_AC3`, `E_AC3_JOC` (Atmos in DD+), `DTS`, `DTS_HD`, `DOLBY_TRUEHD`.
  - TrueHD and DTS-HD MA need high-bitrate HDMI passthrough. In practice only Shield and some TVs and sticks report it **(verify per lab device)**. Many sets advertise E-AC-3 JOC only.
  - A Tier 1 criterion (TV-AO) asks apps to pick the best channel layout when the output changes. Our re-probe on route change covers it.
- **Tunneled playback:** Media3 `setTunnelingEnabled(true)` works when the decoder reports `FEATURE_TunneledPlayback`. It gives the best A/V sync and cheap-stick performance. Device bugs are common, so keep it per-device in the quirks table (AND-055, AND-064). Subtitle overlay during tunneled HDR is the open question (spike AND-005).
- **Dolby Vision by chipset:**
  - **Amlogic** (S905X4, S922X, S905D3G, S905X2) — DV on licensed builds. Profile 7 FEL works only in CoreELEC-style players, not stock Android ([CoreELEC](https://discourse.coreelec.org/t/ce-ng-dolby-vision-fel-for-dv-licensed-socs-s905x2-s922x-z-s905x4/50953/889)).
  - **MediaTek** (Streamer, Fire TV 4K Max, many TVs) — DV profiles 5 and 8.x on licensed devices. Profile 7 handling unclear **(verify in AND-001)**.
  - **Realtek** (some TVs and Zidoo-class boxes) — vendor players do P7 FEL. Stock Android decoders vary **(verify)**.
  - **Tegra X1+** (Shield) — P5 and P8; P7 base layer only.
  - So the plan's rule stands: convert P7 → P8.1 on the server; play P8.1's HDR10 base where DV is missing.
- **Codecs:** H.264, HEVC Main10 universal on 4K devices. VP9 Profile 2 on Google devices. AV1 on Streamer and newer MediaTek TVs, not Shield or CCwGTV 4K. MPEG-2 and VC-1 rare in hardware (mpv fallback).
- **Picture profiles (TV-PI, Android TV 16):** apps can pick a cinema or low-latency picture mode **(verify API)**.

### 3.4 Input and context
- **D-pad is mandatory** (TV-DP). Rules: Back must return to the TV home screen from the top level (TV-DB); never require a Menu button (TV-DM); centre pauses, left/right seek (TV-PC); play/pause keys toggle (TV-PP).
- Voice: Google Assistant / Gemini voice search (Tier 2, TV-VS/TV-VC via `MediaSession`).
- Pointer remotes and touch on some TVs (Tier 1, TV-TO).
- HDMI-CEC: TV remote keys arrive as normal key events.
- **Launcher:**
  - Must declare `CATEGORY_LEANBACK_LAUNCHER` (TV-ML), touchscreen not required (TV-MT), and a **320×180 banner with the app name** (TV-LB, TV-BN).
  - **Continue watching on Google TV now comes from the Engage SDK**. The legacy Watch Next API loses support in the second half of 2027 ([Google blog, May 2026](https://android-developers.googleblog.com/2026/05/increase-google-tv-app-discovery.html)). Engage is backward compatible with Watch Next on Android TV ([Engage FAQ](https://developer.android.com/guide/playcore/engage/faq)).
  - **Engage access is allowlisted** (Early Access Programme). Contact engage-developers@google.com. Each app can publish **at most 5** continuation entities. It needs `accountId` (and `profileId` for multi-profile apps). Cross-device sync needs user consent. A verification app must pass before APK submission.
  - Whether a self-hosted, personal-library app qualifies is **unknown — (verify with Google)**.
  - TV-PN still requires resume items to follow Google's guidelines.

### 3.5 Accessibility
- TalkBack on TV. Google's Tier 1 lists audio description, subtitle styles, high-contrast UI, simplified navigation and playback speed (TV-AX). These map to AND-E14 and AND-078.

### 3.6 Networking and background
- TV devices follow the same `ACCESS_LOCAL_NETWORK` rule when we target API 37. **The TV picker UX for `NsdManager` is untested (verify on Google TV)**.
- Video must pause when backgrounded (TV-NP). Ambient mode must be blocked only during active video (TV-BU/BY).
- PiP rules on TV are strict: **enter only on explicit user action** (TV-IE: `setAutoEnterEnabled` false). That differs from phones, so AND-072 needs a TV variant.
- Memory: low-RAM foreground limits apply (TV-ME). On 1 GB devices the commonly cited cap is about 280 MB total **(verify current number)**. Our 250 MB browsing budget is tight but fits.

### 3.7 Store and distribution
- Same Play Console. The TV form factor is opted in and reviewed separately for TV quality. The app is **not treated as a TV app** without the TV manifest entries.
- Tiers since May 2026: **Tier 3 "TV Ready"** (minimum), **Tier 2 "TV Optimized"** (Baseline Profiles, 4K assets, Cast Connect if a phone app casts, seamless login, voice), **Tier 1 "TV Differentiated"** (Engage, frame rate, picture profile, spatial audio, accessibility).
- **TV-G5:** provide login credentials in Play Console. → Demo server.
- **TV-G4:** at least one unaltered TV screenshot.
- **TV-CT (Tier 2):** if we have a Cast-enabled phone app, the TV app should integrate a Cast receiver (**Cast Connect**). That answers AND-097: Google *expects* it, and it is allowed.
- **Target API for TV:** API 34 (since 31 Aug 2025). The visibility floor is API 33 ([target API](https://support.google.com/googleplay/android-developer/answer/11926878)). Phone and TV in one listing must meet the phone rule (API 36) anyway.
- Developer verification: TV enforcement is not planned yet, but registration is "recommended".

### 3.8 Risks
| Risk | Severity |
|---|---|
| Engage allowlist refuses a personal-media app → no Google TV home presence after 2027 | **High** |
| 64-bit + 32-bit + 16 KB requirement doubles native build matrix (Rust, FFmpeg, mpv, libass, dav1d) and APK size | Medium |
| DV profile 7 and TrueHD passthrough differ by chipset; same file behaves differently | Medium (already planned) |
| Tunneling + subtitle overlay conflicts | Medium (AND-005) |
| Low-RAM memory caps on HD sticks | Medium |

### 3.9 What this means for our plan
- **AND-100** must change: from "tvprovider Watch Next" to **"Engage SDK continue watching + Watch Next fallback"**. Add a P0 decision ticket: "Apply for Engage access; record outcome."
- **AND-009** is decided by policy: ship both `armeabi-v7a` and `arm64-v8a`, 16 KB aligned. Add 16 KB alignment checks to the APK size CI job (AND-112).
- **AND-097**: Cast Connect is a Tier 2 criterion, so plan it.
- AND-072: TV PiP is user-initiated only.
- AND-120: replace "TV quality guidelines review" with the three named tiers. Target Tier 2 at 1.0 and Tier 1 items TV-FR, TV-AO, TV-AX, which we already build.
- AND-059: implement Google's exact flow (seamless check → user preference → `onDisplayChanged` + 2 s).

---

## 4. Google Cast as a target (Cast sender + custom Web Receiver)

### 4.1 Reach
- Cast receivers: Google TV Streamer, all Google TV / Android TV devices (built-in Cast), Chromecast (3rd gen, Ultra, with Google TV), Nest Hubs, and many Cast-enabled TVs **(verify TV-OEM receiver capabilities)**.

### 4.2 App tech
- A **custom Web Receiver** is an HTML/JS app hosted by us and registered in the Cast Developer Console ($5 one-time, up to 48 h) ([Cast registration](https://support.google.com/cast-developer/answer/4512496)).
- On Android TV, an **Android TV receiver via Cast Connect** can launch our native TV app instead of the web receiver.
- Rust only as WebAssembly in the receiver.

### 4.3 Playback ([Cast media](https://developers.google.com/cast/docs/media))
| Device | Video | HDR |
|---|---|---|
| Chromecast Ultra | H.264, HEVC Main10, VP9 P2 4K60 | DV and HDR10 listed |
| Chromecast with Google TV | H.264 L5.1, HEVC Main10 4K60, VP9 P2 | not listed in Cast table **(verify)** |
| Google TV Streamer | H.264 L5.2, HEVC Main10, VP9 P2, **AV1** 4K60 | not listed in Cast table **(verify)** |
- DV in a Web Receiver: MP4 only, e.g. `dvhe.05.06`. Test with `CastReceiverContext.canDisplayType()`.
- Audio: AC-3 and E-AC-3 passthrough via the Web Receiver SDK. Atmos is flagged by `IS_DOLBY_ATMOS_SUPPORTED`. The Streamer is listed as "Atmos without passthrough".
- Containers: MP4, WebM, MP2T (**no HEVC in TS**), MP3, OGG, WAV. **No MKV** → the server must remux to fMP4/HLS for Cast.
- Subtitles: WebVTT, TTML, CEA-608/708 only, with CORS. **No ASS or PGS** → the server converts to WebVTT or burns in.

### 4.4 Input
- Phone is the remote. TV remote keys work through the receiver's media session.

### 4.5 Accessibility
- Captions styled by the receiver. Sender accessibility comes from the phone app.

### 4.6 Networking
- The receiver fetches media from the URL we send. **For LAN servers with self-signed TLS, the receiver browser will reject the certificate** **(verify)**. That pushes us to our DNS-name + real TLS route (A6) or plain HTTP on LAN.
- Discovery uses Cast's own picker (Output Switcher), which needs no local-network permission on API 37.

### 4.7 Store
- Cast Console registration. The `standard` flavour only (Play Services).

### 4.8 Risks
- No MKV/ASS/PGS → more server remux and subtitle conversion (Medium).
- Self-signed TLS on LAN (Medium).
- **No Web Receiver ticket exists in the backlog.** AND-096 depends on "WEB cast receiver" but nothing in `backlog/web.md` implements it (Medium, planning gap).

### 4.9 Plan impact
- Add `WEB-xxx` "Custom Web Receiver (Cast)": fMP4/HLS remux profile, WebVTT subtitles, `canDisplayType` probe sent to the server.
- Add an Android TV Cast Connect ticket under AND-E12 (resolves AND-097).

---

## 5. Android Auto (audio only)

### 5.1 Reach
- Phone projection on most new cars. Android Automotive OS (built-in) is a non-goal.

### 5.2 App tech
- Media3 `MediaLibraryService` is required. The car draws the UI from our browse tree ([cars guide](https://developer.android.com/media/implement/surfaces/cars)). This is already planned (AND-090, AND-094).

### 5.3 Playback
- Audio only for v1. **Parked video** is rolling out to compatible cars later in 2026, only for phones on Android 17+ ([Android for Cars blog](https://android-developers.googleblog.com/2026/05/android-for-cars-unifying-platforms-premium-experiences.html)). It is opt-in via a Google form. Not v1.

### 5.4–5.6 Input, accessibility, networking
- Voice and the car's controls. The car handles accessibility. Streaming from a remote server over mobile data → use the core's quality rules. Downloads play offline.

### 5.7 Store
- Opt in to the Android Auto form factor in Play Console. Google reviews it against the car app quality guidelines **(verify review time)**. Design-for-driving docs moved to docs.partner.android.com/drivingux in Mar 2026.

### 5.8 Risks
- Review rejections for browse-tree depth or missing voice search (Low).

### 5.9 Plan impact
- Keep AND-094 at Phase 3. Note the parked-video option as a Phase 6+ idea.

---

## 6. Fire TV on Fire OS

### 6.1 Reach
- Fire OS branches ([Fire OS overview](https://developer.amazon.com/docs/fire-tv/fire-os-overview.html)):

| Fire OS | Android base | Devices (examples) |
|---|---|---|
| 7 | Android 9 (API 28) | Stick 3rd gen (2020), Stick Lite (2020), Cube 3rd gen (2022) |
| 8 | Android 10/11 (API 29/30) | **Stick 4K Max 2nd gen (2023)**, **Stick 4K Plus (2025)**, many TVs |
| 14 | Android 12–14 (API 31–34) | 2026 Fire TV sets: Hisense U7, TCL QM64L, Onida 4K ([Fire OS 14](https://developer.amazon.com/docs/fire-tv/fire-os-14.html)) |
| 16 | Android 15/16 (API 35/36) | Listed in docs; no devices yet |

- Amazon will ship **no new Android-based Fire TV sticks** and supports existing ones with security updates through at least 2030 **(verify Amazon source)**.
- Device specs ([Amazon specs](https://developer.amazon.com/docs/device-specs/device-specifications-fire-tv-streaming-media-player.html)):

| Device | OS | SoC | RAM | DV | HDR10+ | AV1 |
|---|---|---|---|---|---|---|
| Stick 4K Max (2nd gen, 2023) | Fire OS 8 | MT8696T | 2 GB | Yes | Yes | Yes |
| Stick 4K Plus (2025) | Fire OS 8 | MT8696D | 2 GB | Yes | Yes | Yes |
| Stick 3rd gen (2020) | Fire OS 7 | MT8695D | 1 GB | No | Yes | No |
| Stick Lite (2020) | Fire OS 7 | MT8695D | 1 GB | No | Yes | No |

- **Min target:** API 28 covers every Fire OS 7+ device. Older Fire OS 6 (API 25) devices are a long tail, not worth it.

### 6.2 App tech
- The same Android TV APK, with an `amazon` variant (plan §6.1). Rust `.so` works the same.
- Fire OS has **no Google Play Services**. That means no Cast SDK, no Engage SDK, no Play Billing. The `libre`-style dependency set is the natural base for the Amazon build.

### 6.3 Playback
- MediaTek decoders, similar to the Streamer. Amazon publishes Dolby integration guidance ([Dolby guidelines](https://developer.amazon.com/docs/fire-tv/dolby-integration-guidelines.html)) and a Fire OS port of ExoPlayer/Media3 (AND-065).
- Fire OS 14 docs push apps to move from ExoPlayer to Media3.
- Frame-rate matching uses the same Android APIs. Fire OS has its own "Match original frame rate" setting **(verify behaviour on Fire OS 8)**.
- TrueHD/DTS-HD passthrough on Fire TV sticks is limited; Atmos usually arrives as E-AC-3 JOC **(verify in AND-001)**.

### 6.4 Input and context
- Alexa Voice Remote: D-pad, Back, Home, Menu, play/pause, FF/RW. No number pad.
- Alexa voice for search and playback **(verify current Alexa+ video skill route for third-party apps)**.
- Launcher: Fire TV recommendations rows and "Recents" (AND-102). **Fire OS does not show Google TV Engage rows.**

### 6.5 Accessibility
- VoiceView (Fire TV's screen reader) reads standard Android accessibility nodes. Text banner, magnifier, captions settings.

### 6.6 Networking
- Normal Android networking. Fire OS 14 at API 34 is below the API 37 local-network rule. The rule triggers by *our* target SDK, so test whether Fire OS honours `ACCESS_LOCAL_NETWORK` when it reaches Fire OS 16 **(verify)**.

### 6.7 Store and distribution
- See §8 (Amazon Appstore).
- **Piracy crackdown:** since Oct 2025 Amazon, working with ACE (a studio anti-piracy group), blocks known piracy apps, now at install time, on all Fire TVs, including sideloaded ones ([9to5Google](https://9to5google.com/2026/01/31/amazon-fire-tv-is-now-blocking-the-installation-of-some-sideloaded-apps/)). Some reports say a few Fire TVs block *all* sideloading ([Cordbusters](https://www.cordbusters.co.uk/some-fire-tvs-blocking-all-sideloading/)). Legit media-server apps are not reported as targets, but our listing must stay clean **(verify Jellyfin/Plex unaffected)**.

### 6.8 Risks
| Risk | Severity |
|---|---|
| Fire OS audience shrinks as new sticks ship Vega only | Medium–High over 3 years |
| No Engage/Cast on Fire OS → separate integrations | Low (already planned) |
| Sideload channel for libre build blocked on some Fire TVs | Medium |

### 6.9 Plan impact
- Lab: keep Stick 4K Max (2nd gen) and Stick 3rd gen; add a **Fire OS 14 TV set** (new branch).
- The `amazon` build variant must exclude Play Services cleanly. Reuse the `libre` dependency check (AND-022).

---

## 7. Fire TV on Vega OS

### 7.1 Reach
- Vega OS is Amazon's Linux-based Fire TV OS, launched Oct 2025 ([Amazon announcement](https://developer.amazon.com/apps-and-games/blogs/2025/09/announcing-vega-os)).
- **Devices** ([Amazon specs](https://developer.amazon.com/docs/device-specs/device-specifications-fire-tv-streaming-media-player.html)):

| Device | SoC | RAM | DV | HDR10+ | AV1 | Wi-Fi |
|---|---|---|---|---|---|---|
| Stick 4K Select (2025) | MT8698 | 1 GB | **No** | Yes | Yes | Wi-Fi 5 |
| Stick HD (2026) | MT8698D | 1 GB | **No** | Yes | Yes | Wi-Fi 6 |
| **Stick 4K 3rd gen (2026)** | MT8698E | 1 GB | **No** | Yes | Yes | Wi-Fi 6 |

- All list Atmos, passthrough and DTS (4K Select: "Basic Profile" DTS). Amazon device pages say "Vega OS 2.0". SDK 0.24 docs still name OS 1.2 as the only target **(verify current SDK/OS pairing)**.
- **The plan's reference "Fire TV Stick 4K Max on Vega OS" does not exist.** The 4K Max runs Fire OS 8. Use the **Stick 4K 3rd gen (2026)** as the Vega reference device.

### 7.2 App tech allowed
- Two routes only, both inside **React Native for Vega**:
  1. A native RN app (RN 0.72 established; **RN 0.83 early access** in SDK 0.24, which needs OS 1.2+) ([release notes](https://developer.amazon.com/docs/vega/0.24/vega-release-notes.html)).
  2. A **"web app" = an RN shell with the `@amazon-devices/webview` component** pointing at hosted HTTPS or local `/pkg/assets` content ([WebView guide](https://www.developer.amazon.com/docs/vega/0.24/develop-your-app-with-webview.html)). Messaging uses `injectJavaScript` and `window.ReactNativeWebView.postMessage`. Plain HTTP is blocked unless the manifest allows specific domains. The Chromium version is not documented.
- **Native modules:** apps can write their own **C++ Turbo Modules** with Vega codegen, autolinked via `kepler/AutoLinkInit.cpp` ([create a Turbo Module](https://developer.amazon.com/docs/vega/0.24/create-turbo-module.html)).
- **Rust core on Vega:** plausible but unproven. Compile Rust as a static library with a C ABI and wrap it in a C++ Turbo Module. Unknowns: the target triple and libc (aarch64 vs armv7, glibc vs musl), whether the SDK toolchain accepts external static libs, and sandbox rules **(verify — all unconfirmed)**. The other option is WASM inside the WebView.
- Sandbox: `/pkg` is read-only, `/data` persists, `/tmp` is cleared on reboot.
- **No sideloading.** Store installs only, plus developer mode for testing.

### 7.3 Playback capability
- Engine: a W3C media stack (HTMLMediaElement + MSE + EME) in C/C++ on **GStreamer**, reached through a Turbo Module ([Vega media player](https://developer.amazon.com/docs/vega/0.22/media-player)). Shaka, hls.js and dash.js are supported players.
- **URL mode containers:** MP4, **MKV**, WebM, MPEG-TS, MOV, AVI, FLV, OGG, FLAC, MP3, 3GPP. **MSE mode:** HLS (fMP4/TS), DASH (fMP4/WebM), Smooth.
- **Video:** AV1 4K60 (HDR10/HDR10+/HLG), HEVC Main10 4K60 L5.1 (HDR10/HDR10+/HLG, 35 Mbps), VP9 P2 (HDR10/HLG), H.264 High L5.2, MPEG-2 1080p60, MPEG-4 1080p30. **No Dolby Vision on any Vega device.**
- **In the WebView route:** HEVC Main10 and VP9 P2 HDR are supported. **AV1 HDR is not yet supported.** `MediaCapabilities.decodingInfo()` is buggy (misreports VP9 P2), so use `canPlayType()` / `MediaSource.isTypeSupported()`.
- **Audio:** AAC family, xHE-AAC, MP3, Opus, FLAC, Vorbis, PCM, AC-3, E-AC-3, AC-4, DTS, DTS-HD (**HDMI passthrough only**). **TrueHD is not listed** → transcode or offer the E-AC-3 track.
- **Subtitles:** the platform renders text tracks over video; supported formats are not documented **(verify)**. Expect WebVTT/TTML. ASS/PGS need our own renderer (libass-wasm in WebView) or server burn-in.
- **Refresh-rate / HDR mode switching API:** not found in docs **(verify)**. Capability checks "factor in the connected TV or AVR".
- Performance guidelines: cold-start TTFF < 1.5 s, warm < 0.5 s, memory < 400 MiB, video first frame < 2.5 s ([KPIs](https://developer.amazon.com/docs/vega/0.24/measure-app-kpis.html)). Amazon calls these guidelines; whether they gate approval is **unconfirmed**.

### 7.4 Input and context
- WebView D-pad spatial navigation is on by default. Use `preventDefault` to run our own focus engine (Norigin, A10). Keys: Back (27, needs `allowSystemKeyEvents`), Enter 13, arrows 37–40, Play/Pause 179, FF 228, RW 227.
- Media controls: `VegaMediaControl` package, or `navigator.mediaSession` with default media control enabled.
- Home-screen rows and Alexa integration on Vega: **(verify — not found in docs read)**.

### 7.5 Accessibility
- Vega has a screen reader (VoiceView) and caption settings **(verify how RN/WebView exposes them)**.

### 7.6 Networking
- Cleartext HTTP is blocked by default; allow-list domains in `manifest.toml`. LAN servers on plain HTTP need a manifest exception, but the domain list is static. **Raw LAN IPs on HTTP may be impossible** **(verify)**. That makes our DNS-name + TLS route (A6) a must on Vega.
- mDNS from the WebView is not possible. A Turbo Module could do it **(verify a Vega discovery API)**.

### 7.7 Store and distribution
- Same Amazon Developer Console and the same listing as the Fire OS app. **The package name must match**; Fire OS version codes and Vega build numbers are independent ([Vega submission](https://developer.amazon.com/docs/vega/0.24/app-submission)).
- Must test on a physical Vega stick before submission. The manifest needs the main launcher category.

### 7.8 Risks
| Risk | Severity |
|---|---|
| No DV on any Vega device → DV content must play the HDR10 base or be tone-mapped | Medium (P8.1 base layer is fine; P5 needs server tone-mapping) |
| 1 GB RAM + WebView + Solid TV app + JS player must fit < 400 MiB | **High** |
| Cleartext/LAN rules block home-network direct play | **High** |
| SDK churn (0.21 → 0.24 in a year; RN 0.72 → 0.83) | Medium |
| Rust in a Turbo Module unproven | Medium |
| Vega share grows as Fire OS sticks age out | High (raises priority) |

### 7.9 What this means for our plan
- Plan 03 calls the web path "Vega's web-app path" and RN-for-Vega "the fallback". **In practice both are RN.** Reframe S-WEB-5 / TVW-002 as "RN shell + WebView (Solid build) vs RN shell + native Vega player under our Solid UI".
- A hybrid is attractive: the WebView owns the UI; a thin RN layer owns the **Vega media player** (URL mode plays MKV directly) and LAN discovery.
- Change the lab device in TVW-002, TVW-006 and plan 03 §budgets from "Fire TV Stick 4K Max on Vega" to **Fire TV Stick 4K (3rd gen, 2026)**.
- Add to TVW-033 the per-model rows "Vega: no DV, no TrueHD, DTS-HD passthrough only, no AV1 HDR in WebView".
- Consider moving Vega earlier than Phase 5. Every new Amazon stick now ships Vega.

---

## 8. Amazon Appstore

### 8.1 Status
- Amazon **closed the Appstore on non-Amazon Android devices on 20 Aug 2025** and ended Amazon Coins. The store continues on Fire TV, Fire tablets and Fire TV built-in products ([Amazon blog](https://developer.amazon.com/apps-and-games/blogs/2025/02/upcoming-changes-to-amazon-appstore-for-android-devices-and-coins-program)).
- So Amazon is now only a Fire-device store. Our listing serves Fire OS and Vega binaries together.

### 8.2 Process
- Developer account: free **(verify)**.
- Review typically takes 3–10 working days by third-party report **(verify)**. Amazon shows estimates in the Review Status tab.
- **Live App Testing** is Amazon's beta channel (AND-119).
- Fire TV test criteria include: D-pad-navigable UI, landscape only, 480p minimum scaling, ≤ 4 GB installed, **no `android.permission.CAMERA`**, and physical-device testing ([test criteria](https://developer.amazon.com/docs/app-submission/presubmission-checklist.html)). Content that "facilitates" prohibited content is rejected.
- **Payments:** Amazon requires Amazon In-App Purchasing for digital goods sold in Appstore apps **(verify current rule and revenue share)**. Not relevant while we are free.
- Privacy: Amazon has its own privacy and data-collection declaration (AND-121).

### 8.3 Plan impact
- Remove the `CAMERA` permission from the `amazon` build (QR scanning is phone-only anyway).
- Provide demo-server credentials in the submission notes.

---

## 9. Fire tablets (short)

- Fire tablets run Fire OS 8 (Android 11) with no Google Play Services and the Amazon Appstore only. Rumours of Android/Play-based Fire tablets in 2026 are **(verify)**.
- The phone/tablet APK works with the `amazon` variant (no Cast, no Play Billing). Low-end MediaTek chips: H.264/HEVC SDR; no HDR panels.
- Priority: low. Ship only if the `amazon` variant is nearly free to build. Budget one Fire HD 10 in the lab at most.

---

## 10. Payments (Google), after Epic v. Google

- **US now:** since 29 Oct 2025, for US users Google may not require Play Billing or ban other payment methods. Developers may link out and tell users about outside prices ([Play Help, US](https://support.google.com/googleplay/android-developer/answer/15582165)).
- Google's alternative-billing and external-links programmes (launched 9 Dec 2025) now require **reporting transactions and paying service fees from 1 Oct 2026**. External-links developers have until 1 Feb 2027 to report downloads.
- **Settlement status:** Google and Epic filed a settlement on 4 Mar 2026. On 15 Jul 2026 they withdrew their motion to modify the injunction after Judge Donato signalled doubts ([MacRumors](https://www.macrumors.com/2026/07/15/google-third-party-app-stores/)). Reports differ on whether the settlement itself survives **(verify docket)**.
- **Fee structure** announced for the US, UK and EEA from 30 Jun 2026: 10% on the first $1M a year, 20%/25% above that, plus 5% if using Play Billing. Link-outs at 20% above $1M. Australia, Japan and South Korea follow at end of 2026; the rest of the world in Sep 2027 ([MacRumors](https://www.macrumors.com/2026/06/24/google-play-store-fee-change/)). These depend on the settlement **(verify what is actually live)**.
- **Rival stores:** third-party US app stores can be distributed through Play and get catalog access (since 22 Jul 2026).
- **For us:** if the apps stay free and a paid tier (if any) is sold on our website for the *server*, we avoid most of this. Selling app features inside the Android app means Play Billing or an enrolled alternative programme, plus fees and reporting. AND-013 stays deferred until the business-model decision.

---

## Cross-surface implications

1. **Fire TV is now mostly a Vega problem.** Every new Amazon stick ships Vega with 1 GB RAM and no Dolby Vision. Fire OS stays alive on existing sticks, on 2026 TVs (Fire OS 14), and through 2030 security updates. Recommend pulling Vega work (TVW-002 spike) into Phase 0 as planned, and reconsidering whether Vega ships before Phase 5.
2. **"Web app on Vega" means "React Native app with a WebView".** We should plan a thin RN-for-Vega shell either way, using the native Vega player for MKV direct play, and decide whether the UI is WebView (Solid) or RN.
3. **Local network is now gated on Android (API 37) as well as iOS.** The core's discovery (CORE-025) needs a platform hook on both. The apps must explain the permission in plain words. On Vega and Cast, plain-HTTP LAN access is blocked or fragile. **Our DNS name + real TLS certificate for every server (A6) becomes the default LAN path, not just the remote one.**
4. **The server must produce "web-safe" variants on demand.** Cast and Vega WebView both need fMP4/HLS, WebVTT subtitles and non-TrueHD audio. Server remux and subtitle conversion are central, not edge cases.
5. **Dolby Vision support splits three ways.** Full DV (Shield, Streamer, Fire OS 4K Max/Plus, many TVs), no DV (all Vega sticks, CCwGTV HD, cheap TVs), and Cast (DV P5 in MP4 only). The server's P7 → P8.1 conversion and HDR10/SDR tone-mapping paths matter for a large share of Fire TV users.
6. **Home-screen presence is at risk.** Google TV moved to an allowlisted Engage SDK (Watch Next sunsets H2 2027). Fire OS uses Amazon's own rows. Vega's row API is unknown. Apply to Engage early.
7. **Native build matrix grows.** Android TV needs 32-bit + 64-bit + 16 KB alignment for Rust, FFmpeg, mpv, libass and dav1d. Vega may need a separate Linux/aarch64 toolchain for any native code.
8. **Reviewers everywhere need a demo server.** Google (App access, TV-G5), Amazon (test criteria) and Apple (APL-121) all need one. Make it one shared server ticket with licensed or public-domain content only.
9. **Use an organisation developer account** on Google Play (skips the 12-tester rule; needs D-U-N-S) and register signing keys for developer verification, including the libre build.

### Proposed backlog changes (for the engineering plan; not applied)

| Change | Where |
|---|---|
| New: Request and handle `ACCESS_LOCAL_NETWORK`; `NsdManager` picker first | AND-E04 (next to AND-033); CORE-025 platform hook |
| New: Public demo server with licensed content for store review | SRV + AND-E16 + TVW (mirror APL-121) |
| Change AND-100 to Engage SDK + Watch Next fallback; new decision "Apply for Engage access" | AND-E13 |
| Decide AND-009 by policy: ship armeabi-v7a + arm64-v8a, 16 KB aligned; add alignment check to AND-112 | AND-E01, AND-E15 |
| New: Cast Connect receiver in the TV app (answers AND-097) | AND-E12 |
| New: Custom Cast Web Receiver (fMP4/HLS, WebVTT, `canDisplayType` probe) | WEB (AND-096 depends on it; none exists) |
| Replace "Fire TV Stick 4K Max on Vega" with "Fire TV Stick 4K (3rd gen, 2026)" | TVW-002, TVW-006, plan 03, plan 06 §1 |
| Reframe S-WEB-5: RN shell + WebView vs RN shell + native Vega player | TVW-002, TVW-091 |
| Add Fire OS 14 TV set to the lab | AND-116 |
| Choose an organisation Play account | AND-006 |
| Register signing keys for Android developer verification (incl. libre) | AND-012, AND-124 |
| TV PiP must be user-initiated only | AND-072 |
| Rename TV quality target to Tier 2 "TV Optimized" at 1.0 | AND-120 |
| Remove `CAMERA` permission from the Amazon build | AND-E16 |

## Could not confirm (verify list)

- Vega OS version naming (device pages say "OS 2.0"; SDK 0.24 says OS 1.2 only).
- Whether a Rust static library can be linked into a Vega C++ Turbo Module (toolchain, target triple, libc).
- Vega subtitle formats, refresh-rate/HDR mode-switch APIs, home-screen row and Alexa integration, mDNS.
- Whether Vega's approval process enforces the KPI thresholds.
- Whether Engage SDK accepts personal-media / self-hosted apps.
- Android TV 16 rollout status on the Streamer and TV-OEM sets.
- Exact low-RAM memory cap numbers for TV-ME.
- DV profile 7 and TrueHD/DTS-HD passthrough behaviour on MediaTek (Streamer, Fire TV 4K Max) and Realtek devices — the AND-001 spike must measure this.
- HDR output for Cast Web Receivers on Chromecast with Google TV and the Streamer.
- Whether Cast receivers accept self-signed LAN certificates (expected: no).
- Epic settlement status after July 2026, and which Google fee schedule is actually live in the US.
- Amazon Appstore review times, IAP rule and revenue share; Fire tablet OS plans.
- mDNS reliability inside ChromeOS ARCVM today.
