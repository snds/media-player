# Parity matrix

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Parent: [00-engineering-plan.md](00-engineering-plan.md). Surface IDs and tiers: [00 §5](00-engineering-plan.md). Tested by [core/06](core/06-conformance-and-quality.md)._

## 1. The answer first

This page says, for every golden-path step and key feature, **how close each surface gets to the TV reference** (Apple TV and Android TV).
Most cells are `Full`. Most non-`Full` cells are `Adapted`: the same outcome reached by touch, pointer or a sender phone instead of a remote.
`Reduced` cells come almost entirely from **hardware or OS limits on picture and sound formats** — Samsung has no Dolby Vision, Apple TV can't bitstream TrueHD, browsers have no passthrough.
No Tier 1 surface has a `Reduced` golden-path step.

## 2. How to read it

| Level | Meaning |
|---|---|
| **F** — Full | Same behaviour as the TV reference. |
| **A** — Adapted | Same outcome, different interaction or OS hook. |
| **R** — Reduced | Documented lesser behaviour. The app says so with a reason code ([core/02 §3.3](core/02-playback-core.md)). |
| **N/A** | Cannot or should not exist on this surface. |

- Every non-Full cell carries a reason, for example `R·r33`. Reasons are listed in §5 with their research source.
- **Format rows** (HDR, audio, subtitles, refresh) rate the surface on its **best lab device**. On weaker devices the capability probe and model tables downgrade per device, and the decision engine explains it. That per-device variation is not repeated in every cell.
- **Phase-later rows** (watch together, Phase 6; live TV/DVR, Phase 7) show the *target* level, so the design keeps room for them.
- The golden-path IDs come from the shared brief: GP-1 Server ready · GP-2 Pair/sign in · GP-3 Who's watching · GP-4 Home · GP-5 Find · GP-6 Detail · GP-7 Start playback · GP-8 Watching · GP-9 Finish · GP-10 Continue elsewhere. The experience version is [experience/01-golden-path-tv.md](../experience/01-golden-path-tv.md); the deliberate per-surface differences are in [experience/03-surface-variances.md](../experience/03-surface-variances.md).

## 3. TV and handheld surfaces

| Row | `tvos` | `android-tv` | `fire-os` | `vega-os` | `webos` | `tizen` | `ios` | `ipados` | `android-mobile` |
|---|---|---|---|---|---|---|---|---|---|
| GP-1 Server ready | F | F | F | A·r07 | A·r06 | A·r06 | A·r03 | A·r03 | A·r03 |
| GP-2 Pair / sign in | F | F | F | F | F | F | A·r04 | A·r04 | A·r04 |
| GP-3 Who's watching | F | F | F | F | F | F | A·r02 | A·r02 | A·r02 |
| GP-4 Home | F | F | F | F | F | F | A·r01 | A·r01 | A·r01 |
| GP-5 Find | F | F | F | F | F | F | A·r01 | A·r01 | A·r01 |
| GP-6 Detail | F | F | F | F | F | F | A·r01 | A·r01 | A·r01 |
| GP-7 Start playback | F | F | F | F | F | F | F | F | F |
| GP-8 Watching | F | F | F | F | F | F | A·r01 | A·r01 | A·r01 |
| GP-9 Finish | F | F | F | F | F | F | F | F | F |
| GP-10 Continue elsewhere | F | F | F | F | F | F | F | F | F |
| Downloads / offline | N/A·r11 | N/A·r12 | N/A·r12 | N/A·r12 | N/A·r12 | N/A·r12 | F | F | F |
| Music mode | F | F | F | R·r14 | R·r14 | R·r14 | F | F | F |
| Live TV / DVR (Phase 7) | F | F | F | F | F | F | F | F | F |
| Watch together (Phase 6) | F | F | F | F | F | F | F | F | F |
| Kids profiles | F | F | F | F | F | F | F | F | F |
| Phone-as-remote (TV = controlled, phone = controller) | F | F | F | F | F | F | F | F | F |
| Cast / take-over | F | F | F | F | F | F | F | F | F |
| Voice search | F | F | R·r19 | R·r20 | R·r21 | R·r21 | A·r22 | A·r22 | A·r22 |
| Launcher rows | A·r23 | R·r24 | A·r25 | R·r20 | R·r26 | R·r26 | A·r23 | A·r23 | A·r27 |
| Picture in Picture | F | A·r29 | R·r30 | N/A·r31 | N/A·r31 | N/A·r31 | F | F | F |
| HDR10 | F | F | F | F | F | F | F | F | F |
| HDR10+ | F | F | F | F | R·r34 | F | F | F | F |
| Dolby Vision | F | F | F | R·r35 | F | R·r33 | F | F | F |
| HLG | F | F | F | F | F | F | F | F | F |
| Atmos (E-AC-3 JOC) | F | F | F | F | A·r44 | A·r44 | A·r46 | A·r46 | A·r46 |
| TrueHD (incl. Atmos) passthrough | R·r40 | F | R·r42 | R·r43 | R·r44 | R·r44 | N/A·r45 | N/A·r45 | N/A·r45 |
| DTS / DTS-HD MA passthrough | R·r41 | F | R·r42 | F | R·r44 | R·r44 | N/A·r45 | N/A·r45 | N/A·r45 |
| ASS subtitles (styled) | F | F | F | R·r51 | R·r51 | R·r51 | F | F | F |
| PGS subtitles | F | F | F | A·r52 | A·r52 | A·r52 | F | F | F |
| Refresh-rate match | F | F | F | R·r55 | A·r54 | A·r54 | N/A·r56 | N/A·r56 | N/A·r56 |
| Trickplay (scrub thumbnails) | F | F | F | F | F | F | F | F | F |

Notes on Full cells that still need lab proof: `android-tv` TrueHD/DTS-HD passthrough is Full on Shield-class devices only (most sets report E-AC-3 JOC only) ([google-amazon.md §3.3](../research/surfaces/google-amazon.md)); `android-tv` ASS during tunneled HDR depends on spike AND-005; `tvos` Atmos depends on APL-001 keeping an AVFoundation audio path ([core/02 §7.2](core/02-playback-core.md)); `vega-os` GP-4 and GP-7 depend on the reframed TVW-002 spike meeting the < 400 MiB guideline (verify); `tizen` HDR10+ depends on AVPlay (TVW-003).

## 4. Desktop, web and target surfaces

| Row | `macos` | `windows` | `linux` | `web` | `cast-receiver` | `airplay` | `car-audio` |
|---|---|---|---|---|---|---|---|
| GP-1 Server ready | A·r03 | F | F | A·r05 | N/A·r09 | N/A·r09 | N/A·r09 |
| GP-2 Pair / sign in | A·r04 | A·r04 | A·r04 | A·r04 | N/A·r09 | N/A·r09 | N/A·r09 |
| GP-3 Who's watching | A·r02 | A·r02 | A·r02 | A·r02 | N/A·r09 | N/A·r09 | N/A·r09 |
| GP-4 Home | A·r01 | A·r01 | A·r01 | A·r01 | N/A·r09 | N/A·r09 | A·r16 |
| GP-5 Find | A·r01 | A·r01 | A·r01 | A·r01 | N/A·r09 | N/A·r09 | A·r16 |
| GP-6 Detail | A·r01 | A·r01 | A·r01 | A·r01 | N/A·r09 | N/A·r09 | N/A·r16 |
| GP-7 Start playback | F | F | F | R·r08 | A·r10 | A·r10 | A·r16 |
| GP-8 Watching | A·r01 | A·r01 | A·r01 | A·r01 | A·r10 | A·r10 | A·r16 |
| GP-9 Finish | F | F | F | F | A·r10 | A·r10 | A·r16 |
| GP-10 Continue elsewhere | F | F | F | F | A·r10 | A·r10 | F |
| Downloads / offline | F | F | F | N/A·r13 | N/A·r18 | N/A·r18 | A·r65 |
| Music mode | F | F | F | R·r15 | A·r67 | A·r67 | A·r16 |
| Live TV / DVR (Phase 7) | F | F | F | F | A·r61 | A·r61 | N/A·r17 |
| Watch together (Phase 6) | F | F | F | F | A·r64 | A·r64 | N/A·r17 |
| Kids profiles | F | F | F | F | A·r62 | A·r62 | A·r62 |
| Phone-as-remote | A·r63 | A·r63 | A·r63 | A·r63 | A·r10 | A·r10 | N/A·r16 |
| Cast / take-over | F | F | F | F | F | F | N/A·r16 |
| Voice search | A·r22 | A·r22 | A·r22 | A·r22 | N/A·r18 | N/A·r18 | A·r22 |
| Launcher rows | A·r27 | A·r27 | A·r27 | N/A·r28 | N/A·r18 | N/A·r18 | A·r16 |
| Picture in Picture | F | A·r32 | A·r32 | F | N/A·r18 | N/A·r18 | N/A·r17 |
| HDR10 | F | F | R·r37 | F | F | F | N/A·r17 |
| HDR10+ | F | R·r36 | R·r37 | R·r38 | R·r39 | F | N/A·r17 |
| Dolby Vision | F | R·r36 | R·r37 | R·r38 | R·r39 | F | N/A·r17 |
| HLG | F | F | R·r37 | F | F | F | N/A·r17 |
| Atmos (E-AC-3 JOC) | A·r46 | F | F | R·r48 | A·r49 | F | N/A·r16 |
| TrueHD (incl. Atmos) passthrough | R·r47 | F | F | R·r48 | R·r49 | R·r50 | N/A·r16 |
| DTS / DTS-HD MA passthrough | R·r47 | F | F | R·r48 | R·r49 | R·r50 | N/A·r16 |
| ASS subtitles (styled) | F | F | F | F | R·r53 | R·r53 | N/A·r17 |
| PGS subtitles | F | F | F | F | R·r53 | R·r53 | N/A·r17 |
| Refresh-rate match | R·r47 | F | R·r58 | N/A·r57 | R·r59 | F | N/A·r17 |
| Trickplay | F | F | F | F | A·r60 | A·r60 | N/A·r17 |

Notes: `linux` passthrough is Full through ALSA/PipeWire IEC958, but the Flatpak may need a broad device permission that Flathub reviewers question (verify) ([desktop-console-web-server.md §2.2](../research/surfaces/desktop-console-web-server.md)). `macos` HDR10+ is listed "Yes (verify)" in the Apple research. `airplay` cells assume an Apple TV receiver; AirPlay TVs from LG, Samsung, Sony and Vizio vary ([apple.md §7.1](../research/surfaces/apple.md)). Receiver device classes and their fixed limits are in [core/02 §2.4](core/02-playback-core.md).

## 5. Reasons

| Code | Reason | Source |
|---|---|---|
| r01 | Touch or pointer input. Same content model, rail order and words; density and interaction change. | [context-of-use.md §4.2, §4.3](../research/surfaces/context-of-use.md) |
| r02 | Personal device: the profile picker is skipped; switching lives in settings. Child-locked tablets keep the TV behaviour. | [context-of-use.md §2.1, §4.2](../research/surfaces/context-of-use.md) |
| r03 | A local-network permission prompt comes before discovery (iOS/iPadOS, macOS 15+, Android API 37). | [apple.md short answer 7](../research/surfaces/apple.md); [google-amazon.md short answer 4](../research/surfaces/google-amazon.md) |
| r04 | Sign-in uses passkeys/OIDC/password, and this device approves TVs, instead of entering a device code. | [core/04 §3.1](core/04-identity-pairing-networking.md) |
| r05 | The web app is served by the server itself, so the URL is the server; no LAN discovery from a browser. | [desktop-console-web-server.md §8.6, §8.9](../research/surfaces/desktop-console-web-server.md) |
| r06 | Web apps on TVs can't do mDNS. Cloud directory, QR pairing or a typed address instead. | [smart-tv.md §1.6, §2.6](../research/surfaces/smart-tv.md) |
| r07 | No mDNS from the Vega WebView (a Turbo Module may do it, verify); cleartext HTTP blocked by default, so the server's TLS name is needed. | [google-amazon.md §7.6](../research/surfaces/google-amazon.md) |
| r08 | The browser is the engine: files are always remuxed, lossless audio is converted, no passthrough or display switching. | [desktop-console-web-server.md §8.3, cross-surface 4](../research/surfaces/desktop-console-web-server.md) |
| r09 | Receivers have no browsing UI. Server choice, sign-in, profile and browsing happen on the sender. | [context-of-use.md §1.8](../research/surfaces/context-of-use.md) |
| r10 | Controls live on the sender (mini and expanded controller); the receiver plays and shows an idle screen. | [context-of-use.md §1.8](../research/surfaces/context-of-use.md) |
| r11 | tvOS storage is purgeable and there are no background transfers, so no downloads. | [apple.md §3.2, §3.6](../research/surfaces/apple.md) |
| r12 | TVs stay in the home on the LAN; downloads would only cost storage. Should not exist. | [core/03 §5.1](core/03-data-sync-offline.md); [smart-tv.md §1.6](../research/surfaces/smart-tv.md) |
| r13 | Browser storage quotas make offline video impractical. | [desktop-console-web-server.md §8.6](../research/surfaces/desktop-console-web-server.md) |
| r14 | One foreground app; going Home suspends it, so music stops when you leave the app (Vega behaviour verify). | [smart-tv.md §1.6, §2.6](../research/surfaces/smart-tv.md); [google-amazon.md §7.2](../research/surfaces/google-amazon.md) |
| r15 | Mobile browsers handle background audio inconsistently; iOS home-screen web apps less reliably. | [desktop-console-web-server.md §8.6](../research/surfaces/desktop-console-web-server.md) |
| r16 | Car: platform templates only, audio only, shallow lists, voice first. | [context-of-use.md §1.6](../research/surfaces/context-of-use.md) |
| r17 | No video in the car. | [context-of-use.md §1.6](../research/surfaces/context-of-use.md) |
| r18 | The feature runs on the sender; the receiver only plays. | [context-of-use.md §1.8](../research/surfaces/context-of-use.md) |
| r19 | Alexa voice route for third-party video apps on Fire OS is unverified. | [google-amazon.md §6.4](../research/surfaces/google-amazon.md) |
| r20 | Vega voice, Alexa and home-screen row APIs were not found in the docs (verify). | [google-amazon.md §7.4, verify list](../research/surfaces/google-amazon.md) |
| r21 | Samsung and LG voice APIs are partner-gated or unconfirmed. | [smart-tv.md §1.4, §2.4](../research/surfaces/smart-tv.md) |
| r22 | Voice through OS dictation or Siri/Assistant intents rather than a remote's voice key. | [context-of-use.md §1.7](../research/surfaces/context-of-use.md) |
| r23 | Apple's TV app "Up Next" needs the Video Partner Program; we use Top Shelf (tvOS) and widgets/Spotlight (iOS). | [apple.md short answer 8, §3.4](../research/surfaces/apple.md) |
| r24 | Google TV Continue Watching now needs the allow-listed Engage SDK (max 5 items); Watch Next support ends H2 2027. | [google-amazon.md §3.4, §3.8](../research/surfaces/google-amazon.md) |
| r25 | Fire OS uses Amazon's own recommendation rows; no Engage. | [google-amazon.md §6.4](../research/surfaces/google-amazon.md) |
| r26 | Samsung Smart Hub Preview is flaky and undocumented on 2022+; LG home rows look partner-only (verify). | [smart-tv.md §1.4, §2.4](../research/surfaces/smart-tv.md) |
| r27 | Widgets, jump lists, `.desktop` actions or Spotlight replace home-screen rows. | [desktop-console-web-server.md §1.4, §2.4](../research/surfaces/desktop-console-web-server.md); [google-amazon.md §1](../research/surfaces/google-amazon.md) |
| r28 | Browsers have no launcher; PWA install only. | [desktop-console-web-server.md §8.4, §8.7](../research/surfaces/desktop-console-web-server.md) |
| r29 | Android TV PiP must start only on explicit user action. | [google-amazon.md §3.6](../research/surfaces/google-amazon.md) |
| r30 | Fire OS PiP behaviour not confirmed (verify in AND-001). | (assumption) [google-amazon.md §6](../research/surfaces/google-amazon.md) |
| r31 | TV web runtimes run one app with no PiP API (Vega verify). | [smart-tv.md §1.6](../research/surfaces/smart-tv.md) |
| r32 | Desktop uses an always-on-top mini-player window instead of an OS PiP API (assumption). | [plans/04 §4.2](../plans/04-desktop-windows-linux.md) |
| r33 | Samsung TVs have no Dolby Vision; HDR10 base layer or server tone-map. | [smart-tv.md §1.3](../research/surfaces/smart-tv.md) |
| r34 | LG TVs have no HDR10+; plays as HDR10. | [smart-tv.md §2.3](../research/surfaces/smart-tv.md) |
| r35 | No Vega device supports Dolby Vision. | [google-amazon.md §7.3](../research/surfaces/google-amazon.md) |
| r36 | No general PC path outputs Dolby Vision; DV is tone-mapped, HDR10+ goes out as static HDR10. | [desktop-console-web-server.md §1.3](../research/surfaces/desktop-console-web-server.md); [plans/04 §5.2](../plans/04-desktop-windows-linux.md) |
| r37 | Linux v1 uses mpv's OpenGL render API (SDR) per D-1; HDR waits on the D-1b spike (KDE 6.4+/GNOME 48+ Wayland). | [decompile summary, finding 6](../research/teardown/decompile/00-summary.md); [desktop-console-web-server.md §2.3](../research/surfaces/desktop-console-web-server.md) |
| r38 | Browsers: Dolby Vision only in Safari on Apple hardware; HDR10+ dynamic metadata not exposed (verify). | [desktop-console-web-server.md §8.3](../research/surfaces/desktop-console-web-server.md) |
| r39 | Cast: Dolby Vision profile 5 in MP4 only; HDR not listed for some receivers (verify). | [google-amazon.md §4.3](../research/surfaces/google-amazon.md) |
| r40 | Apple TV never bitstreams TrueHD; default 7.1 PCM (Atmos lost), MAT only with a Dolby licence or the APAC route. | [apple.md §3.3](../research/surfaces/apple.md) |
| r41 | Apple TV decodes DTS/DTS-HD to PCM; DTS:X objects lost. | [apple.md §3.3](../research/surfaces/apple.md) |
| r42 | Fire TV sticks have limited TrueHD/DTS-HD passthrough (verify in AND-001). | [google-amazon.md §6.3](../research/surfaces/google-amazon.md) |
| r43 | Vega lists no TrueHD; play the file's E-AC-3 track or transcode. | [google-amazon.md §7.3](../research/surfaces/google-amazon.md) |
| r44 | TV apps can't control passthrough; the TV's sound setting decides. Samsung has no DTS; LG has DTS only on 2023+ OLED/QNED85+ (probe); no TrueHD. | [smart-tv.md §A.3, §A.4](../research/surfaces/smart-tv.md) |
| r45 | Phones and tablets have no receiver path; speakers, headphones or AirPlay. | [apple.md comparison table](../research/surfaces/apple.md) |
| r46 | Atmos arrives as spatial (virtualised) audio on headphones and built-in speakers, not as a bitstream. | [apple.md comparison table](../research/surfaces/apple.md) |
| r47 | macOS: no lossless bitstream; HDMI MAT and refresh switching APIs unverified. | [apple.md comparison table, §4.3](../research/surfaces/apple.md) |
| r48 | No browser supports passthrough, TrueHD or DTS; the server converts. | [desktop-console-web-server.md §8.3](../research/surfaces/desktop-console-web-server.md) |
| r49 | Cast receivers take AC-3/E-AC-3 only; the Streamer decodes Atmos without passthrough. | [google-amazon.md §4.3](../research/surfaces/google-amazon.md) |
| r50 | AirPlay plays through Apple's stack, so TrueHD/DTS are converted. | [apple.md §7.1, §3.3](../research/surfaces/apple.md) |
| r51 | ASS needs JASSUB, which is CPU-heavy on 1–1.5 GB TVs; otherwise WebVTT styling or burn-in. | [smart-tv.md §A.5](../research/surfaces/smart-tv.md) |
| r52 | PGS drawn by our canvas renderer; server burn-in on low-RAM sets. | [smart-tv.md §A.5](../research/surfaces/smart-tv.md) |
| r53 | Receivers render WebVTT/TTML only; ASS styling is lost or the server burns subtitles in. | [google-amazon.md §4.3](../research/surfaces/google-amazon.md); [apple.md §7.1](../research/surfaces/apple.md) |
| r54 | The TV pipeline follows the content frame rate itself; no app control. | [smart-tv.md §1.3, §2.3](../research/surfaces/smart-tv.md) |
| r55 | No refresh/HDR mode-switch API found for Vega (verify). | [google-amazon.md §7.3](../research/surfaces/google-amazon.md) |
| r56 | The panel adapts on its own; there is no display mode to switch. | [apple.md comparison table](../research/surfaces/apple.md) |
| r57 | Browsers cannot switch display modes. | [desktop-console-web-server.md comparison table](../research/surfaces/desktop-console-web-server.md) |
| r58 | Linux refresh switching works on X11 and KDE only; none for apps on GNOME Wayland. | [desktop-console-web-server.md §2.3](../research/surfaces/desktop-console-web-server.md) |
| r59 | Cast receiver display matching is not documented (verify). | [google-amazon.md §4](../research/surfaces/google-amazon.md) |
| r60 | Scrub thumbnails show on the sender, not the receiver. | [context-of-use.md §1.8](../research/surfaces/context-of-use.md) |
| r61 | Live channels play on the receiver; the guide lives on the sender. | (assumption) [context-of-use.md §1.8](../research/surfaces/context-of-use.md) |
| r62 | The receiver or car uses the sender's profile and its child rules. | [core/04 §5](core/04-identity-pairing-networking.md) |
| r63 | Desktop and web can be controlled and can act as a remote, with a pointer-first remote screen. | [context-of-use.md §2.4](../research/surfaces/context-of-use.md) |
| r64 | The sender joins the watch-together session; the receiver only plays. | (assumption) |
| r65 | The car plays the phone's downloaded music and audiobooks. | [context-of-use.md §1.6](../research/surfaces/context-of-use.md) |
| r67 | The receiver plays music; queue and controls stay on the sender. | [context-of-use.md §1.8](../research/surfaces/context-of-use.md) |

## 6. Tier 3 summary (provisional)

Grouped rows; each needs a business case before work starts ([00 §5](00-engineering-plan.md)).

| Row group | `roku` | `xbox` | `vidaa` / `titan-os` | `visionos` | `meta-quest` | `steamos` game mode |
|---|---|---|---|---|---|---|
| GP-1…GP-3 | A·t01 | A·t02 | A·r06 | A·t04 | A·r01 | A·t06 |
| GP-4…GP-6 | F | F | F | A·t04 | A·r01 | F |
| GP-7…GP-10 | F | F | F | F | F | F |
| Downloads | N/A·r12 | N/A·r12 | N/A·r12 | R·t04 | A·t05 | F |
| Launcher rows | R·t01 | R·t02 | R·r26 | N/A·t04 | N/A·t05 | N/A·t06 |
| HDR10 / HLG | F | F | F | F | N/A·t05 | R·t06 |
| Dolby Vision | R·t01 | R·t02 | R·t03 | F | N/A·t05 | R·t06 |
| Atmos | F | R·t02 | A·r44 | A·r46 | N/A·t05 | R·t06 |
| TrueHD / DTS passthrough | R·t01 | R·t02 | R·r44 | N/A·t04 | N/A·t05 | R·t06 |
| ASS / PGS | R·t01 | R·t02 | R·r51 | F | F | F |
| Refresh-rate match | R·t01 | F | A·r54 | N/A·t04 | N/A·t05 | R·t06 |

| Code | Reason | Source |
|---|---|---|
| t01 | Roku is a separate BrightScript/SceneGraph app with no core reuse (4 MB package); no ASS/PGS; DTS passthrough only, no TrueHD; DV profile 5 (P8 verify); on-device-auth rule may conflict with device-code pairing. | [smart-tv.md §3, §B.5](../research/surfaces/smart-tv.md) |
| t02 | Xbox needs a separate x64 UWP app with a 1 GB foreground limit; DV and lossless passthrough for third-party apps unverified. | [desktop-console-web-server.md §4](../research/surfaces/desktop-console-web-server.md) |
| t03 | VIDAA and Titan reuse the TV-web shell; DV and HDR10+ vary per model; partner contracts required. | [smart-tv.md §4, §6](../research/surfaces/smart-tv.md) |
| t04 | visionOS reuses SwiftUI TV components with eye + pinch input; display handling is system-managed; no lossless bitstream; limited background work. | [apple.md §5, comparison table](../research/surfaces/apple.md) |
| t05 | Meta Quest runs our Android app as a 2D panel; LCD panels, no HDR or passthrough. | [desktop-console-web-server.md §7](../research/surfaces/desktop-console-web-server.md) |
| t06 | SteamOS game mode runs the Linux Flatpak inside gamescope; HDR and HDMI behaviour need lab tests; no launcher integration. | [desktop-console-web-server.md §2.1, §2.3, §2.4](../research/surfaces/desktop-console-web-server.md) |

## 7. Keeping the matrix true

- The matrix is the expected-results table for the golden-path acceptance tests ([core/06 §2.3](core/06-conformance-and-quality.md)): a `Reduced` cell must degrade exactly as written, with the stated reason code.
- Each surface plan's §7 ("Parity vs golden path") must match its column here. If a surface writer finds a better route (for example Vega mDNS via a Turbo Module), they upgrade the cell and the reason is removed.
- Sign-off per Tier 1 surface before its beta (PGM-041).
