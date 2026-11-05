# Surface variances

_Status: experience plan, part A. Documents only. Date: 2026-10-29._
_Golden path step IDs (GP-1 … GP-10) are defined in [01-golden-path-tv.md](01-golden-path-tv.md). Per-surface journeys (part B) use the same IDs._

## The answer first

Every surface gets the same library, the same words and the same playback decisions.
What changes is how you reach them.
This page lists every change on purpose, per surface, with its reason. If a difference is not on this page, it is a bug.

**Parity levels** ([00 §How to read the set](00-experience-plan.md#how-to-read-the-set)):
- **F — Full:** same behaviour as the TV golden path.
- **A — Adapted:** same outcome, different interaction (for example touch instead of D-pad).
- **R — Reduced:** a documented lesser behaviour, with a reason (usually a platform limit).
- **N/A:** cannot or should not exist on that surface, with a reason.

The reference for "Full" is the golden path in [01](01-golden-path-tv.md). For picture and sound (row F-6), "Full" means the device outputs the file as made: Dolby Vision, HDR10+, lossless audio bitstream and frame-rate matching where the content has them.

**Feature rows** used below:
F-1 Navigation model · F-2 Text entry · F-3 Player controls · F-4 Scrubbing · F-5 Audio and subtitle picker · F-6 Picture and sound fidelity · F-7 Downloads · F-8 Notifications · F-9 Home-screen / launcher integration · F-10 Settings depth · F-11 Admin access · F-12 Kids · F-13 Background play and picture-in-picture.

---

## Variance matrix

### TV surfaces

| Row | tvos | android-tv | fire-os | vega-os | webos | tizen |
|---|---|---|---|---|---|---|
| **GP-1** Server ready | F · Bonjour, no prompt | A · system picker / local-network permission (API 37) | F · mDNS (Fire OS ≤ API 34) | R · no mDNS from web view; QR via phone or cloud directory | R · no mDNS; QR via phone or cloud directory | R · same as webOS |
| **GP-2** Pair / sign in | F · local approval + QR/code; Apple-device sign-in (verify) | F · local approval + QR/code | F · same | A · QR/code first; local approval only via directory | A · QR/code first | A · QR/code first |
| **GP-3** Who's watching | F · + tvOS user → profile mapping | F · + Google TV profile mapping (verify) | F | F | F | F |
| **GP-4** Home | F | F | F | R · fewer rows/items held in memory (1 GB) | F | F |
| **GP-5** Find | F · system keyboard, iPhone keyboard, Siri dictation | F · system keyboard, Assistant voice | F · keyboard, Alexa voice (verify) | A · our keyboard; voice (verify) | A · system keyboard; voice (verify) | A · our keyboard; Bixby voice (verify) |
| **GP-6** Detail | F | F | F | F | F | F |
| **GP-7** Start playback | F | F | F | F | F | F · AVPlay for 4K |
| **GP-8** Watching | A · swipe-down info panel | F | F | F | F · + pointer | F |
| **GP-9** Finish | F | F | F | F | F | F |
| **GP-10** Continue elsewhere | A · target only; AirPlay via system | A · target; Cast Connect (proposed) | A · target only | A · target only | A · target only | A · target only |
| **F-1** Navigation | A · top tab bar | A · left drawer, collapses to icons | A · left drawer | A · left rail | A · left rail + hover | A · left rail + on-screen Return/Exit (verify) |
| **F-2** Text entry | A · avoid; system + phone keyboard | A · avoid; system keyboard | A · avoid | R · own keyboard only | A · system keyboard | R · own keyboard |
| **F-3** Player controls | A · clickpad press vs tap | F · two-row OSD | F | F | F · + pointer | F · registered media keys |
| **F-4** Scrubbing | A · clickpad swipe + thumbnails | F · hold to accelerate | F | F | F · + drag | F |
| **F-5** Audio / subtitles | A · info panel tabs | F | F | R · subtitle formats unclear (verify) | R · ASS heavy on 2021 sets | R · ASS heavy on 2021 sets |
| **F-6** Fidelity | R · no lossless bitstream; DV P7 FEL impossible | F/R · device-dependent | R · HD-audio passthrough limited | R · no DV, no TrueHD | R · no HDR10+; DTS only 2023+ OLED/QNED85+ | R · no DV, no DTS |
| **F-7** Downloads | N/A | N/A | N/A | N/A | N/A | N/A |
| **F-8** Notifications | N/A · in-app notices only | R · in-app notices | R · in-app notices | R · in-app notices | R · in-app notices | R · in-app notices |
| **F-9** Launcher | R · Top Shelf only; no Up Next | R · Engage (allowlisted, ≤ 5 cards); Watch Next to H2 2027 | A · Fire TV rows / Recents | R · unknown (verify) | R · deep links; rows partner-only (verify) | R · Smart Hub Preview 2016–21 only |
| **F-10** Settings depth | R · viewer settings only | R | R | R | R | R |
| **F-11** Admin access | R · approve this device; health notice | R | R | R | R | R |
| **F-12** Kids | F · + tvOS user mapping | F · + Google TV kids profile (verify) | F | F | F | F |
| **F-13** Background / PiP | A · PiP while browsing | R · PiP by explicit action only; pause when backgrounded | R · same as android-tv | R · (verify) | N/A · app suspends | N/A · app suspends |

### Handheld surfaces

| Row | ios | ipados | android-mobile |
|---|---|---|---|
| **GP-1** Server ready | A · Local Network prompt, explained first | A · same | A · `ACCESS_LOCAL_NETWORK` or system picker |
| **GP-2** Pair / sign in | A · signs in with passkey/password; **approves TVs**; scans TV QR | A · same | A · same |
| **GP-3** Who's watching | A · no picker; owner's profile; switch behind avatar | A · picker only if "Shared iPad / kids" is on | A · as iOS; tablets as iPad |
| **GP-4** Home | A · vertical rails, bottom tabs | A · sidebar, more per row | A · bottom nav (compact) / rail (medium+) |
| **GP-5** Find | A · typed + dictation | A · typed + keyboard shortcuts | A · typed + voice |
| **GP-6** Detail | A · scrolling page, sticky Play | A · two-column at regular width | A · as iOS / iPadOS |
| **GP-7** Start playback | F | F | F |
| **GP-8** Watching | A · touch OSD, bottom sheets | A · touch + keyboard shortcuts | A · touch OSD |
| **GP-9** Finish | F | F | F |
| **GP-10** Continue elsewhere | F · source: Play on TV, AirPlay, Cast, downloads | F · same | F · source: Play on TV, Cast, downloads |
| **F-1** Navigation | A · bottom tabs | A · sidebar → tabs when compact | A · bottom nav / rail |
| **F-2** Text entry | F · typing is fine; types *for* the TV | F | F |
| **F-3** Player controls | A · tap, double-tap ±10 s | A · + Space, arrows | A · tap, double-tap ±10 s |
| **F-4** Scrubbing | A · drag with thumbnails | A · drag + trackpad | A · drag with thumbnails |
| **F-5** Audio / subtitles | A · bottom sheet | A · popover | A · bottom sheet |
| **F-6** Fidelity | R · panel limits; no passthrough | R · same; external display mirror | R · device-dependent; no passthrough |
| **F-7** Downloads | F · background `URLSession` | F | F · WorkManager |
| **F-8** Notifications | F · push (approvals, downloads, opt-in new episodes) | F | F |
| **F-9** Launcher | A · widgets, Spotlight, Siri, Live Activities | A · same | A · widgets, App Links, shortcuts |
| **F-10** Settings depth | F · viewer + quick admin | F | F |
| **F-11** Admin access | A · approve, health, "why did it buffer", users | A · + single metadata fixes | A · as iOS |
| **F-12** Kids | A · child device bound to a profile | F · kids' tablet = TV rules | A · as iOS; tablets as iPad |
| **F-13** Background / PiP | F · background audio, auto-PiP | F | F · auto-PiP, media notification |

### Desktop, web and other surfaces

| Row | macos | windows | linux | web | cast-receiver | car-audio |
|---|---|---|---|---|---|---|
| **GP-1** Server ready | A · Local Network prompt (macOS 15+) | F · mDNS | F · Avahi | A · served by the server; the URL or invite is discovery | N/A · uses the sender's server | N/A · uses the phone app |
| **GP-2** Pair / sign in | A · typed sign-in or passkey; can approve TVs | A · same | A · same | A · approval page for TV codes; invite → guest profile | N/A · short-lived token from sender | N/A · phone |
| **GP-3** Who's watching | A · picker only if > 1 profile and "shared computer" | A · same | A · same | A · picker after sign-in on shared accounts; guests go straight in | A · sender's profile, shown on screen | N/A |
| **GP-4** Home | A · sidebar, denser | A · side nav, denser | A · side nav, denser | A · responsive | N/A · idle screen | A · "Continue listening" list template |
| **GP-5** Find | A · typed, ⌘F | A · typed, Ctrl+F, "/" | A · same | A · typed, "/" | N/A | R · voice + short lists |
| **GP-6** Detail | A · two-column | A · two-column | A · two-column | A · responsive | N/A · sender shows it | R · album/playlist lists only |
| **GP-7** Start playback | F | F | F | A · more remux/transcode; ≤ 4 s budget when converting | A · sender starts it; receiver fetches | A · audio only |
| **GP-8** Watching | A · keyboard, mouse, menu bar | A · keyboard, mouse | A · keyboard, mouse | A · keyboard, mouse, touch | A · controls on sender; minimal overlay | R · Now Playing template |
| **GP-9** Finish | F | F | F | F | A · next item queued from sender | A · next track/chapter |
| **GP-10** Continue elsewhere | A · source + target; Handoff in Dock | A · source + target | A · source + target | R · handoff yes; no downloads | A · target only | A · continue listening from phone |
| **F-1** Navigation | A · sidebar + toolbar | A · side nav; 10-foot mode = TV | A · same as Windows | A · side nav (wide) / bottom tabs (narrow) | N/A | A · template tabs (≤ 4, verify) |
| **F-2** Text entry | F | F | F | F | N/A | R · voice only while driving |
| **F-3** Player controls | A · shortcuts, hover chrome | A · same; SMTC | A · same; MPRIS | A · shortcuts, hover chrome | A · on sender | R · play/pause/skip only |
| **F-4** Scrubbing | A · hover preview, drag, arrows | A · same | A · same | A · same | A · on sender, no thumbnails (assumption) | R · ±15/30 s for spoken word, no thumbnails |
| **F-5** Audio / subtitles | A · popover + menu bar | A · side panel + key C | A · same | A · side panel + key C | R · WebVTT only; styled ASS/PGS converted or burned in | N/A |
| **F-6** Fidelity | R · no refresh switching API; DV not to HDMI TVs | F · HDR10, refresh, passthrough (DV tone-mapped → R for DV) | R · HDR only KDE 6.4+/GNOME 48+ Wayland | R · no passthrough, no TrueHD/DTS; DV Safari only | R · no MKV; DV P5 in MP4 only | N/A |
| **F-7** Downloads | A · Phase 6 (verify) | A · Phase 6 | A · Phase 6 | N/A | N/A | A · plays phone downloads |
| **F-8** Notifications | F · system notifications | F · toasts | A · freedesktop notifications | R · Web Push, opt-in | N/A | N/A |
| **F-9** Launcher | A · widgets, Spotlight, Dock | A · jump lists, SMTC | A · `.desktop`, MPRIS | R · PWA install, Media Session | N/A | A · car templates |
| **F-10** Settings depth | F | F | F | F · incl. full admin | N/A | N/A |
| **F-11** Admin access | A · curation; admin in window only | A · same | A · same | F · full console | N/A | N/A |
| **F-12** Kids | F | F | F | F | A · server enforces sender's profile ceiling | N/A |
| **F-13** Background / PiP | F | A · mini player | A · mini player | A · PiP API; background audio varies | A · receiver keeps playing if sender sleeps | F · background audio |

---

## Per-surface notes

Each section explains the A, R and N/A cells above: what the user sees (UI), how the experience differs (UX), and why.
"Tier" refers to the proposed tiers in [00 §Surface tiers](00-experience-plan.md#surface-tiers).

### tvos

**Tier 1.** The cleanest TV surface and our reference for focus behaviour.

- **Navigation (F-1, A).** UI: a top tab bar with Home, Search, pinned libraries, then profile and Settings at the far right ([plans/05](../plans/05-apple.md)). UX: same destinations and order as other TVs; only the container differs. Reason: it is the tvOS convention people know from the Apple TV app.
- **Siri Remote (F-3, F-4, A).** The clickpad tells a *press* from a *tap*. During playback we act only on presses; taps are ignored because people tap when they pick up or pass the remote ([context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)). Scrubbing is press-then-swipe with thumbnails; the touch ring can step ±10 s. Older touch-surface remotes behave the same, minus the ring.
- **Player panels (GP-8, F-5, A).** UI: swipe down (or Down on the D-pad) opens an info panel with tabs Info, Audio, Subtitles, Stream ([plans/05 §5.3](../plans/05-apple.md)). UX: same content as the golden path's side panel, in Apple's place.
- **Fidelity (F-6, R).** Dolby Vision profiles 5 and 8.1, HDR10+, HLG work; AV1 only on the 4th-gen Apple TV. Apple TV never bitstreams TrueHD or DTS; it outputs multichannel PCM or Dolby MAT (Atmos) only from Apple's own playback path ([apple §3.3](../research/surfaces/apple.md#33-playback-capability)). DV profile 7 FEL cannot play as full DV on any Apple device; the server converts to 8.1. Each of these shows as a level-1 badge. Frame-rate matching only happens if the user has turned on Match Content; we offer a one-time tip ([01 GP-7](01-golden-path-tv.md#gp-7--start-playback)).
- **Launcher (F-9, R).** Top Shelf is the only home-screen surface. The Apple TV app's Up Next row needs Apple's Video Partner Program, which a personal library can't join ([apple §1.4](../research/surfaces/apple.md#14-input-and-context); [APL-097](../backlog/apple.md)). UX: Continue Watching lives on Top Shelf and inside our app, not in Apple's TV app.
- **Downloads (F-7, N/A).** tvOS guarantees only about 500 KB of persistent storage and may purge caches ([apple §3.2](../research/surfaces/apple.md#32-app-tech)). Our cache must be rebuildable; a cold start after a purge may miss the 1.2 s budget once. Downloads are not offered.
- **Profiles (GP-3, F-12).** tvOS user profiles can map to ours (user-management entitlement; verify name). User-switch signals were reported broken in tvOS 26.4–27 (verify), so our avatar switch always works on its own ([CORE-125](01-golden-path-tv.md#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)).
- **Notifications (F-8, N/A).** No user notifications for this purpose on tvOS (verify); in-app notices only.
- **No local-network prompt** on tvOS, so GP-1 is the smoothest here ([apple §3.6](../research/surfaces/apple.md#36-networking-and-background)).

### android-tv

**Tier 1.** Google TV and Android TV devices, from Shield Pro to cheap sticks.

- **Navigation (F-1, A).** UI: a left navigation drawer that collapses to icons; Left from a row's first card opens it ([plans/06](../plans/06-android.md)). Reason: Google TV convention; keeps libraries one press away (D6).
- **Discovery (GP-1, A).** When we target API 37, local-network access becomes a runtime permission. We prefer the system `NsdManager` picker so the app holds no permission; the TV picker's look is untested (verify) ([google-amazon §3.6](../research/surfaces/google-amazon.md#36-networking-and-background)).
- **Fidelity (F-6, F/R).** The best Android TV devices (Shield) pass TrueHD and DTS-HD; many report only E-AC-3 JOC. Dolby Vision depends on the chipset; profile 7 is base-layer only on stock Android. Frame-rate switching with a black screen needs the user's "Match content frame rate" setting ([google-amazon §3.3](../research/surfaces/google-amazon.md#33-playback-capability)). Cells resolve per device from the capability probe; badges explain.
- **Launcher (F-9, R).** Google TV's Continue Watching row now comes from the Engage SDK, which is allowlisted and allows at most 5 cards per app; the old Watch Next API loses support in H2 2027 ([google-amazon §3.4](../research/surfaces/google-amazon.md#34-input-and-context); [AND-100](../backlog/android.md)). Whether a self-hosted app qualifies is unknown. UX: if not accepted, Continue Watching lives only inside our app.
- **PiP (F-13, R).** Google's TV rules allow PiP only on explicit user action, and video must pause when backgrounded. So no auto-PiP when pressing Home ([AND-072](../backlog/android.md)).
- **Kids (F-12).** Google TV kids profiles need a parent to opt our app in, and leaving needs the adult's PIN ([context-of-use §2.1](../research/surfaces/context-of-use.md#21-who-is-watching-profiles-on-shared-devices)). Our child profile still applies inside the app.
- **Back.** From the top level, Back must return to the TV home (Google's TV-DB rule). Never require a Menu key (TV-DM).
- **Cast target (GP-10, A).** Whether our TV app should also be a Cast receiver (Cast Connect) is open ([AND-097](../backlog/android.md)).

### fire-os

**Tier 1.** Same app as android-tv.

- **Navigation (F-1, A).** Same left drawer as android-tv.
- **Remote.** The Alexa Voice Remote has D-pad, Back, Home, Menu, play/pause, FF/RW and no number pad ([google-amazon §6.4](../research/surfaces/google-amazon.md#64-input-and-context)). FF/RW map to ±10 s and hold-to-scrub. PIN entry uses our on-screen number pad.
- **Launcher (F-9, A).** Fire TV recommendation rows and Recents ([AND-102](../backlog/android.md)). Google's Engage rows do not appear on Fire OS.
- **Fidelity (F-6, R).** The 4K Max and 4K Plus do Dolby Vision, HDR10+ and Atmos (as E-AC-3 JOC). TrueHD and DTS-HD passthrough on sticks is limited (verify in AND-001).
- **Voice (GP-5).** Alexa routes for third-party video apps are unconfirmed (verify the Alexa+ route).
- **Screen reader.** VoiceView reads standard Android accessibility nodes, so the android-tv work carries over.

### vega-os

**Tier 2** (proposal: consider Tier 1 because every new Amazon stick runs Vega; see [00 §Changes](00-experience-plan.md#changes-to-existing-plans-and-docs)).

- **What it is.** A React Native shell, optionally with a web view inside. 1 GB RAM on all three sticks ([google-amazon §7](../research/surfaces/google-amazon.md#7-fire-tv-on-vega-os)).
- **Home (GP-4, R).** UI: same layout. UX: fewer rows and cards kept in memory at once; rows load as you approach them. Reason: Amazon's guideline is under 400 MiB of memory with a web view, a UI and a player inside.
- **Discovery and pairing (GP-1, GP-2, R/A).** A web view cannot do mDNS, and plain HTTP to LAN addresses is blocked unless a domain is allow-listed. So pairing starts with QR + code, and the server must be reachable by a DNS name with a real certificate (decision A6) ([google-amazon §7.6](../research/surfaces/google-amazon.md#76-networking)). A native Turbo Module could add discovery later (verify).
- **Fidelity (F-6, R).** No Dolby Vision on any Vega device: DV plays as HDR10 (profile 8.1) or is tone-mapped by the server (profile 5). No TrueHD; DTS-HD passthrough only. AV1 HDR does not work in the web view route ([google-amazon §7.3](../research/surfaces/google-amazon.md#73-playback-capability)).
- **Subtitles (F-5, R).** Supported platform formats are not documented (verify); ASS/PGS need our renderer or server burn-in.
- **Text entry (F-2, R).** Our own on-screen keyboard ([DS-083](../backlog/design-system.md)); system voice routes unknown.
- **Launcher (F-9, R).** Home-screen rows and Alexa integration not found in the docs (verify).
- **Back.** The Back key (27) needs `allowSystemKeyEvents`; otherwise the system handles it.

### webos

**Tier 1.** LG 2021+ (Chromium 79 and later).

- **Pointer (GP-8, F-1, F-3, F-4).** The Magic Remote pointer is LG's main mode. Hover = focus; pressing an arrow switches to 5-way and continues from the hovered item; the scroll wheel scrolls rows ([smart-tv §2.4](../research/surfaces/smart-tv.md#24-input--context); [TVW-018](../backlog/web.md)). Pointer users can drag the scrub bar. See [02 §2](02-context-of-use-and-design-considerations.md#2-tv-with-pointer-remote).
- **Navigation (F-1, A).** Left rail, as in [TVW-010](../backlog/web.md).
- **Discovery (GP-1, R).** No raw sockets for mDNS. The TV shows QR + code; the phone (or the optional cloud directory) tells it where the server is.
- **Back.** Back is key 461. At the top level, `webOS.platformBack()` shows LG's own exit popup on webOS 6+. That popup is allowed (it is the platform's, not ours).
- **Fidelity (F-6, R).** Dolby Vision yes (profiles 5 and 8); **no HDR10+ on any LG TV**. DTS returned on 2023+ OLEDs and QNED85+ but must be probed in-app. No TV lets an app force bitstream passthrough; the TV's sound setting decides ([smart-tv §2.3](../research/surfaces/smart-tv.md#23-playback-capability)). `webOS.deviceInfo` is the best capability API of any TV.
- **Subtitles (F-5, R).** WebVTT renders natively; ASS (JASSUB) is CPU-heavy on 1–1.5 GB sets, so the server burns in complex ASS on 2021 sets (level 2 notice).
- **Launcher (F-9, R).** Deep links via launch parameters; home rows for third parties look partner-only (verify).
- **Background (F-13, N/A).** Apps suspend when you go Home; no background playback.
- **Screen reader.** Audio Guidance reads the focused DOM element; our focus engine must move real DOM focus with ARIA labels ([TVW-019](../backlog/web.md)).

### tizen

**Tier 1.** Samsung 2021+ (Chromium 76 is the floor).

- **Return and Exit.** Remotes have Return (key 10009) and often Exit. Media and colour keys must be registered with `tizen.tvinputdevice.registerKey()`. Samsung reportedly asks for on-screen Return/Exit controls for apps used without a remote; this conflicts with Google's "no on-screen Back" rule, so it is a Tizen-only variance (verify against the Samsung UX checklist) ([context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface); [TVW-104](#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)). UI: a small Return/Exit pair at the top-right of the navigation rail, focusable but never default focus.
- **Player engine (GP-7).** Use AVPlay for 4K and HDR10+; H.264 through MSE is limited to 1080p ([smart-tv §1.3](../research/surfaces/smart-tv.md#13-playback-capability)). UX: no difference if done right.
- **Fidelity (F-6, R).** **No Dolby Vision on any Samsung TV** and **no DTS** (2025 spec). HDR10+ is Samsung's strength. DV titles play as HDR10 (badge); DTS is converted by the server (badge "Audio converted").
- **Text entry (F-2, R).** Our own keyboard ([DS-083](../backlog/design-system.md)); Bixby/voice API needs checking (verify).
- **Launcher (F-9, R).** Smart Hub Preview tiles (up to 40) are documented for 2016–2021 sets and reported unreliable; 2022+ behaviour is undocumented (verify).
- **Background (F-13, N/A).** App suspends on Home.
- **Screen reader.** Voice Guide reads the focused DOM element and honours ARIA ([smart-tv §1.5](../research/surfaces/smart-tv.md#15-accessibility)).
- **Store gate.** Outside the US, a Samsung Partner Seller agreement is needed. Not an experience variance, but it may delay the surface ([smart-tv short answer](../research/surfaces/smart-tv.md#short-answer)).

### ios

**Tier 1.** iPhone.

- **No profile picker (GP-3, A).** UI: the app opens on the owner's profile; the avatar in the top bar switches. UX: a phone is personal; asking "who's watching" every time is friction. Reason: [context-of-use §4.2](../research/surfaces/context-of-use.md#42-tensions-when-porting-tv-first-design-to-other-surfaces).
- **The approver and the keyboard (GP-2, F-2).** The phone is where TVs get approved, where QR codes are scanned with the camera, and where typing happens *for* the TV ([APL-095](../backlog/apple.md)).
- **Discovery (GP-1, A).** iOS shows a Local Network prompt; we explain it first in one sentence. We need `NSBonjourServices` and possibly the multicast entitlement ([apple short answer](../research/surfaces/apple.md#short-answer); [APL-033](../backlog/apple.md)).
- **Player (GP-8, F-3, F-4, F-5, A).** Tap to show controls (hide after 3 s), double-tap sides for ±10 s, drag the scrubber with thumbnails, tracks in a bottom sheet. Captions follow the system caption style ([APL-075](../backlog/apple.md)).
- **Fidelity (F-6, R).** The phone panel is the output; no passthrough or display-mode switching applies. AV1 hardware on A17 Pro and later only.
- **Continue elsewhere (GP-10, F).** The phone is the main *source*: Play on TV (handoff), AirPlay (signed URLs, [APL-092](../backlog/apple.md)), Cast ([APL-093](../backlog/apple.md)), downloads.
- **Launcher (F-9, A).** Widgets, Spotlight, Siri/App Intents, Now Playing, Live Activities for downloads (optional). No Apple TV app Up Next (same reason as tvOS).

### ipados

**Tier 1.** iPad, including iPadOS 26 windows and Stage Manager.

- **Layout (GP-4, GP-6, F-1, A).** Sidebar that collapses to tabs when narrow; two-column title pages at regular width ([plans/05](../plans/05-apple.md)).
- **Shared and kids' iPads (GP-3, F-12).** A device setting "This iPad is shared" turns on the TV-style picker and child locks. Kids' iPads keep TV rules: PIN to leave, locked relaunch.
- **Keyboard (F-3).** Focus groups and shortcuts mirror desktop (Space, arrows, C).
- **External display (F-6, R).** Treat as mirroring at best quality; HDR and refresh switching on external displays are not app-controlled (verify) ([apple §2.3](../research/surfaces/apple.md#23-playback)).
- **Admin (F-11, A).** Single metadata fixes ("Fix match") are comfortable here; bulk work stays on web/desktop.

### android-mobile

**Tier 1.** Phones, tablets, foldables and ChromeOS.

- **Layout (F-1, A).** Bottom navigation at compact width, navigation rail at medium and up, list–detail at expanded ([plans/06](../plans/06-android.md)). Foldables switch live without losing playback.
- **Local network (GP-1, A).** From API 37, `ACCESS_LOCAL_NETWORK` is a runtime permission covering mDNS, SSDP and plain LAN TCP in every library, including our Rust sockets. Use the `NsdManager` picker first, explain before asking, and detect "blocked" errors (timeouts or `EPERM`) so we can say "Allow local network access in Settings" instead of failing silently ([google-amazon §1.6](../research/surfaces/google-amazon.md#16-networking-and-background)).
- **Downloads (F-7, F).** WorkManager-first, with the `dataSync` foreground-service type when needed (verify the run-time cap).
- **Car (GP-10).** Android Auto media browsing comes from this app ([AND-094](../backlog/android.md)).
- **Cast (GP-10).** The Cast sender needs a custom Web Receiver, which has no ticket yet ([google-amazon §4.8](../research/surfaces/google-amazon.md#48-risks)).
- **No profile picker (GP-3, A).** As iOS.

### macos

**Tier 2.** SwiftUI app, Apple silicon.

- **Layout (F-1, A).** Window with sidebar and toolbar search; separate player window or full screen ([plans/05](../plans/05-apple.md)).
- **Fidelity (F-6, R).** HDR through EDR; Dolby Vision through AVPlayer on HDR-capable displays, but not signalled to external HDMI TVs. No public per-app refresh-rate switch. HDMI sends LPCM; AC-3/E-AC-3 passthrough may work via Core Audio (verify) ([apple §4.3](../research/surfaces/apple.md#43-playback)). UX: Mac is great for watching at a desk, but not our recommended home-theatre box; the stream panel says why.
- **Discovery (GP-1, A).** Local Network prompt on macOS 15+.
- **10-foot mode.** Available when connected to a TV ([APL-108](../backlog/apple.md)), Phase 4.
- **Continue elsewhere (GP-10, A).** Apple Handoff shows "Continue on Mac" in the Dock ([APL-096](../backlog/apple.md)).

### windows

**Tier 2.** Tauri + mpv.

- **Fidelity (F-6, F, except DV).** HDR10 output per monitor, refresh-rate switching (some TVs blank 2–5 s), and lossless bitstream through WASAPI exclusive mode — the best home-theatre surface outside Shield ([desktop-console-web-server §1.3](../research/surfaces/desktop-console-web-server.md#13-playback-capability); [DSK-027](../backlog/desktop.md)). No general PC path outputs Dolby Vision to a TV, so DV is tone-mapped (level 1 badge).
- **Windows HDR off.** If the monitor supports HDR but Windows HDR is off, record it in the stream panel and put a tip with the setting's name in Settings. Nothing is shown during play.
- **Input (F-3, A).** Shortcuts, media keys and System Media Transport Controls. No HDMI-CEC on PCs; HTPC remotes that act as keyboards work.
- **Downloads (F-7, A).** Planned for Phase 6 ([plans/04](../plans/04-desktop-windows-linux.md)).
- **Admin (F-11, A).** The admin console is available in windowed mode only.

### linux

**Tier 2.** Same app as Windows; Flatpak first. Steam Deck and Steam Machine run it as an HTPC target.

- **Fidelity (F-6, R).** HDR works only on Wayland with KDE Plasma 6.4+ or GNOME 48+ and mpv 0.40+; X11 has none. Refresh switching is realistic on KDE and X11 only. Passthrough works through ALSA or PipeWire ([desktop-console-web-server §2.3](../research/surfaces/desktop-console-web-server.md#23-playback-capability)). UX: the stream panel names the desktop and session ("HDR needs a Wayland session on KDE 6.4 or later").
- **Screen reader (a11y).** Orca through WebKitGTK is weaker than Chromium-based paths (verify); test every release.
- **Notifications and launcher (F-8, F-9, A).** freedesktop notifications, `.desktop` entries, MPRIS controls.
- **Steam Deck game mode.** Added as a non-Steam game; controller mapped by Steam Input; HDR through gamescope needs a lab test (verify).

### web

**Tier 1** for reach (guests, admins), never the fidelity reference.

- **Discovery (GP-1, A).** The server serves the web app itself, over HTTPS; the address or an invite link *is* the discovery.
- **Guests (GP-2, GP-3, A).** An invite link opens a guest profile and the content, with no account wall before the first play ([J6](../docs/02-user-journeys.md#j6--invite-a-remote-friend-or-family-member--m)).
- **Start and fidelity (GP-7, F-6, A/R).** No passthrough in any browser; no TrueHD or DTS; Dolby Vision only in Safari on Apple hardware; HEVC only with hardware support. The server remuxes and converts audio far more often (TrueHD/DTS → E-AC-3 or AAC/Opus) ([desktop-console-web-server §8.3](../research/surfaces/desktop-console-web-server.md#83-playback-capability)). UX: transcode start budget ≤ 4 s; a level-2 notice says "Your browser can't play this format, so Home Server is converting it."
- **iPhone Safari.** MSE only as ManagedMediaSource (iOS 17.1+); the player must handle buffer eviction.
- **Downloads (F-7, N/A).** Offline video in a browser is not practical.
- **Admin (F-10, F-11, F).** The full manage surface: setup, libraries, users, invites, health, remote access, session timeline.
- **Notifications (F-8, R).** Web Push only if the admin opts in.

### cast-receiver

**Tier 2.** Our custom Cast Web Receiver (and, by extension, AirPlay targets, which we don't build).

- **No local UI journey (GP-1 to GP-6, N/A).** The sender does discovery, sign-in, browsing and detail. The receiver has an idle screen with our brand and "Ready to cast".
- **Profile (GP-3, F-12, A).** The receiver plays under the sender's profile; the server enforces that profile's ceiling. The receiver shows "Sam is casting" for 4 s.
- **Playback (GP-7, F-5, F-6, R).** No MKV, no HEVC in TS, no ASS or PGS; DV profile 5 in MP4 only. The server remuxes to fMP4/HLS and converts subtitles to WebVTT or burns them in ([google-amazon §4.3](../research/surfaces/google-amazon.md)). UX: the sender warns before casting when the receiver will get less (level 1 or 2).
- **Certificates.** The receiver rejects self-signed LAN certificates (verify), so cast URLs use the server's DNS name and real certificate.

### car-audio

**Tier 2.** CarPlay and Android Auto, audio only (music mode, audiobooks, podcasts).

- **Most of the golden path (N/A).** No pairing, no profile picker, no detail pages, no video. The phone app supplies the server, profile and downloads.
- **Home and find (GP-4, GP-5, A/R).** A "Continue listening" list first, then Recently played, Playlists, Albums, Artists, Downloads. Voice search is the main way to find things. Trees stay two levels deep ([APL-090](../backlog/apple.md), [AND-094](../backlog/android.md)).
- **Controls (GP-8, F-3, F-4, R).** The car's Now Playing template: play/pause, skip, like, and ±15/30 s for spoken word.
- **Limits.** Glances under 2 s; content loads within 10 s (Android for Cars); CarPlay needs Apple's audio entitlement, requested early ([apple §6](../research/surfaces/apple.md#6-carplay-audio-only)).

### Later surfaces (not in the matrix)

| Surface | Main variance to plan for | Source |
|---|---|---|
| `roku` | Own language and app; strict speed rules (home in 15 s, playback in 8 s); no ASS/PGS; deep linking and voice "direct to play" are certification rules; must not mention outside payment | [smart-tv §3](../research/surfaces/smart-tv.md#3-roku-os-currently-a-later-platform) |
| `xbox` | Separate UWP app, 1 GB memory; **Y opens search** and a visible search entry must also exist; controller A/B = OK/Back | [desktop-console-web-server §4](../research/surfaces/desktop-console-web-server.md#4-xbox-series-xs-and-one); [context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface) |
| `visionos` | Eyes + pinch, 60 pt targets, TV components with visionOS materials | [02 §9](02-context-of-use-and-design-considerations.md#9-head-mounted-visionos-later) |
| `vidaa`, Titan OS | Hosted HTML5 TV shells behind partner agreements; same as webOS/Tizen rules | [smart-tv §4, §6](../research/surfaces/smart-tv.md#4-hisense--toshiba-vidaa) |

---

## Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| TVW-104 | Tizen on-screen Return/Exit controls (Tizen build only) | feature | P1 | 5 | S | TVW-013 | D5 | Controls appear only on Tizen, are focusable, never default focus, and pass Samsung's UX checklist review. |
| TVW-112 | Phone-assisted server discovery for TVs without mDNS (webOS, Tizen, Vega) | feature | P0 | 5 | M | TVW-015, WEB-039 | J3, D10 | Scanning the TV's QR with a signed-in phone tells the TV the server address; paired in ≤ 60 s. |
| AND-134 | Explain and handle the local-network permission on phone and TV | feature | P0 | 2 | M | CORE-025 | J3, D10 | Picker used first; blocked access is detected and explained with the Settings path. |
| CORE-138 | Device "shared" flag that turns on the profile picker on phones, tablets and computers | feature | P1 | 3 | S | CORE-137 | J4, J10 | Picker and child locks behave as on TV when the flag is on; off by default on phones. |
| DS-164 | Parity audit of the variance matrix per release | test | P1 | 2 | S | DS-156 | D5, D6 | Every A/R/N/A cell is checked on device; undocumented differences are filed as bugs. |
| DS-160 | Pointer-mode spec for LG Magic Remote (hover = focus, hand-back to arrows) | design | P1 | 2 | S | DS-090 | D5 | Spec covers hover, wheel, drag-to-scrub and the hand-back rule; reviewed on a 2021 LG set. |
