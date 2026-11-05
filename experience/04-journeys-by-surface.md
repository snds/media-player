# Experience plan 04 — Viewing journeys, surface by surface

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Reads with: the TV golden path in `experience/00`–`03` (step IDs GP-1 … GP-10), [docs/02-user-journeys.md](../docs/02-user-journeys.md) (J1–J16), [docs/01-user-roles-and-personas.md](../docs/01-user-roles-and-personas.md) (R1–R8, P1–P10), [docs/03-experience-deltas.md](../docs/03-experience-deltas.md) (D1–D18), and `research/surfaces/*.md`._
_Server-side journeys (J1, J2, J6, J16, and the admin half of J12) are in [05-roles-and-server-journeys.md](05-roles-and-server-journeys.md)._

## 1. The answer first

Every viewing journey follows the same ten golden-path steps on every surface.
What changes per surface is **how** a step is done (input, density, timing), not **what** the step is or what it is called.

Three findings drive most of the variance:

1. **Picture and sound are where surfaces really differ.** The same file plays "exactly as made" on Windows and a Shield-class Android TV, but loses lossless audio on Apple TV and every phone, and loses Dolby Vision on Samsung and every Vega stick. J5 is the journey with the most `Reduced` cells. We design the honesty (what we say), not just the playback.
2. **Discovery and pairing break on web-based TVs.** webOS, Tizen and Vega cannot do raw local-network discovery from a web app, and Vega blocks plain HTTP. On those TVs the golden step GP-2 must lean on QR + code and a real certificate name for the server.
3. **The phone is part of the TV experience.** It types for the TV, approves the TV, controls the TV and takes playback away from the TV. Section 4 treats these cross-device moments as journeys in their own right.

**How to read the tables.**
- *Steps* name the golden-path steps the journey uses on that surface.
- *Differs* says what changes from the TV golden path.
- *Parity* uses the shared levels: `Full` (same behaviour), `Adapted` (same outcome, different interaction), `Reduced` (lesser behaviour, reason given), `N/A` (should not exist, reason given).
- *Friction* is the one thing that most often goes wrong there, which design must remove.
- *Measure* is how we know the journey works on that surface.
- Surface tiers are set in the product plan. Until it lands, this file assumes Tier 1 = `tvos`, `android-tv`, `fire-os`, `ios`, `ipados`, `android-mobile`, `web`; Tier 2 = `macos`, `windows`, `linux`, `webos`, `tizen`, `vega-os`, `cast-receiver`, `car-audio` (assumption, aligned to phases in [plans/00-program-plan.md §4](../plans/00-program-plan.md)).

## 2. Golden-path anchors used here

The TV golden path is owned by `experience/00`–`03`. This file only borrows the step IDs.

| ID | Step | Typical surfaces where the step is *done* |
|---|---|---|
| GP-1 | Server ready | Server + admin console (see file 05). TV only *sees* the result. |
| GP-2 | Pair / sign in | TV shows code/QR; phone or web approves. |
| GP-3 | Who's watching | TV, tablet, web on a shared computer. Phones skip it. |
| GP-4 | Home | Every viewing surface. |
| GP-5 | Find (browse, search, voice) | Every viewing surface; car via voice and shallow lists. |
| GP-6 | Detail | Every viewing surface except car and cast receiver. |
| GP-7 | Start playback (right picture and sound) | Every viewing surface. |
| GP-8 | Watching (controls, audio, subtitles, skip intro) | Every viewing surface. |
| GP-9 | Finish (next episode, credits, progress saved) | Every viewing surface. |
| GP-10 | Continue elsewhere | Any surface to any surface (section 4). |

## 3. Surface quick facts that shape the journeys

| Surface | Input and distance | Engine and key playback limits | Discovery and network | Source |
|---|---|---|---|---|
| `tvos` | Siri Remote, ~3 m, shared room | AVPlayer + custom pipeline; DV 5/8.1; no TrueHD/DTS bitstream; Atmos only as MAT via Apple's stack; AFR via `AVDisplayCriteria` | Bonjour with no Local Network prompt; ~500 KB guaranteed storage; no background downloads | `research/surfaces/apple.md §3.2–3.6` |
| `android-tv` | D-pad, voice, ~3 m | Media3; DV and passthrough vary by chipset (Shield best); `Surface.setFrameRate` | NSD; `ACCESS_LOCAL_NETWORK` when we target API 37 | `research/surfaces/google-amazon.md §3.3–3.6` |
| `fire-os` | Alexa remote, ~3 m | Same APK; DV on 4K Max/Plus, not Stick 3rd gen; Atmos usually E-AC-3 JOC | No Play Services (no Cast, no Engage) | `google-amazon.md §6` |
| `vega-os` | Remote, ~3 m, 1 GB RAM | **No DV on any device**; no TrueHD; DTS-HD passthrough only; refresh-switch API unknown | No mDNS from WebView; cleartext HTTP blocked by default | `google-amazon.md §7.3–7.6` |
| `webos` | Magic Remote (pointer + D-pad), ~3 m | DV yes, HDR10+ no; DTS back on 2023+ OLED/QNED85+ (probe); TV decides passthrough | No raw mDNS from web; one foreground app; no background playback | `research/surfaces/smart-tv.md §2` |
| `tizen` | Remote, ~3 m | **No DV, no DTS**, HDR10+ yes; AVPlay for 4K/HDR10+ | Same as webOS | `smart-tv.md §1` |
| `ios` | Touch, one-handed, on the go | No passthrough; panel adapts; AirPlay hands URL to receiver | Local Network prompt + Bonjour list; background `URLSession` | `apple.md` comparison table, §7.1 |
| `ipados` | Touch, keyboard focus groups; "kids' device" | As iOS | As iOS | `apple.md §2`; `research/surfaces/context-of-use.md §1.2` |
| `android-mobile` | Touch; phones, tablets, foldables, ChromeOS | Device-dependent HDR; no passthrough of note | `ACCESS_LOCAL_NETWORK` at API 37 | `google-amazon.md §1–2` |
| `macos` | Mouse, keyboard, ~60 cm | EDR HDR; no public refresh-switch API (verify); no bitstream | Local Network prompt (macOS 15+) | `apple.md` comparison table, §4 |
| `windows` | Mouse, keyboard, media keys; HTPC on TV | mpv; HDR per monitor; refresh switching; WASAPI exclusive passthrough; DV tone-mapped | Normal | `research/surfaces/desktop-console-web-server.md §1`; DSK-025–027 |
| `linux` | As Windows; Steam Deck/Machine as HTPC | mpv; HDR only on KDE 6.4+/GNOME 48+ Wayland; passthrough yes | Normal | `desktop-console-web-server.md §2` |
| `web` | Unknown device and input | No passthrough; no TrueHD/DTS; DV only in Safari; HEVC hardware-only in Chrome | HTTPS + mixed-content + Local Network Access rules; no practical offline video | `desktop-console-web-server.md §8.3–8.6` |
| `cast-receiver` | Phone is the remote | No MKV; WebVTT/TTML only; AC-3/E-AC-3 passthrough; DV P5 in MP4 only | Self-signed LAN TLS likely rejected (verify) | `google-amazon.md §4.3–4.6` |
| `car-audio` | Glance, voice, wheel buttons | Audio only; platform templates; 10 s load limit (Android) | Through the phone | `context-of-use.md §1.6`; `google-amazon.md §5`; `apple.md §6` |

---

## 4. Viewing journeys per surface

### J3 — Pair a TV or new device (Must)

**Golden steps:** GP-1 (seen, not done) → GP-2 → GP-3 → GP-4. Target: paired in under 60 s with no typing on the TV ([J3](../docs/02-user-journeys.md#j3--pair-a-tv-or-new-device--m)).
**Pattern for every TV** (`context-of-use.md §2.2`): local-first approval prompt → QR + short code fallback → profile chosen by the approver → home.

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos` | GP-2 → GP-3 → GP-4 | Bonjour finds the server with no permission prompt. Continuity Keyboard is the typed fallback. | Full | tvOS user-switch signal is unreliable (verify), so the approved profile must not be silently overridden. | ≤ 60 s from launch to home (APL-034) |
| `android-tv` | GP-2 → GP-3 → GP-4 | System asks for local-network permission once we target API 37. | Full | A permission dialog before any value is shown. Explain first: "To find your home server, allow local network access." | ≤ 60 s (AND-034); permission-denied rate |
| `fire-os` | GP-2 → GP-3 → GP-4 | Same APK, Amazon variant without Play Services. | Full | None specific beyond Android TV. | ≤ 60 s |
| `vega-os` | GP-2 (QR/code only) → GP-3 → GP-4 | No mDNS from the WebView, so no "found your server" moment unless a Turbo Module or the cloud directory provides it. Server must be reached by a TLS name. | Adapted | Plain-HTTP LAN address refused by the platform. The QR must carry the server's certificate name, not an IP. | ≤ 90 s (assumption: one extra phone step) |
| `webos` | GP-2 (QR/code) → GP-3 → GP-4 | No raw local discovery from a web app; code is claimed through the server the approver is signed into, or through the cloud directory. | Adapted | Pointer mode makes the "new code" button easy to miss; keep it in the D-pad path too (TVW-018). | ≤ 90 s (TVW-015 says 60 s; see §6 change note) |
| `tizen` | GP-2 (QR/code) → GP-3 → GP-4 | As webOS. Possible on-screen Back/Exit requirement (verify). | Adapted | Same as webOS. | ≤ 90 s |
| `ios`, `ipados` | Sign in (GP-2 equivalent) → GP-4 | Not paired by code. Finds the server on the LAN, signs in with a passkey, or opens an invite link. Is the **approver** for TVs. | Adapted | Local Network prompt and the multicast entitlement (APL-033) — if denied, offer "Type the server address" and QR scan. | Sign-in ≤ 30 s on LAN (assumption) |
| `android-mobile` | Sign in → GP-4 | As iOS; Credential Manager passkeys (AND-036). | Adapted | Same permission risk as Android TV. | Sign-in ≤ 30 s |
| `macos`, `windows`, `linux` | Sign in → GP-3 (optional) → GP-4 | Passkey or OIDC in a window. HTPC "10-foot mode" uses the TV code flow. | Adapted | Desktop users can type, so allow a typed server address without hiding it. | Sign-in ≤ 30 s |
| `web` | Sign in → GP-4 | Served by the server itself, so the origin *is* the server. Hosts the pairing approval page (WEB-039). | Adapted | A guest on a borrowed computer staying signed in: offer "This is a shared computer". | Approval page completes a TV pair ≤ 60 s |
| `cast-receiver` | — | Never signs in. The sender passes short-lived signed URLs. | N/A | — | — |
| `car-audio` | — | Inherits the phone's session. | N/A | — | — |

### J4 — Browse and play, the everyday loop (Must)

**Golden steps:** GP-3 → GP-4 → GP-5 → GP-6 → GP-7 → GP-8 → GP-9. Targets: home < 1.5 s from cache on mid-range TV hardware, play-start < 2 s on LAN direct play ([J4](../docs/02-user-journeys.md#j4--browse-and-play-the-everyday-loop--m)).
**Same everywhere:** Continue Watching is the first rail; resume is automatic with "Start over" as the second action; progress saves on every pause (`context-of-use.md §2.3`). Rail order comes from one core view model (CORE-062).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos` | GP-3…GP-9 | Top Shelf is the home-screen entry (APL-097). Cache can be purged by the OS, so home must rebuild fast from the server (`apple.md §3.2`). | Full | Cold home after a cache purge looks empty. Show colour placeholders from palette data, never a blank grid. | Home ≤ 1.5 s warm; ≤ 3 s after purge (assumption) |
| `android-tv` | GP-3…GP-9 | Continue Watching on the Google TV home needs the allow-listed Engage SDK (`google-amazon.md §3.4`). | Full | Cheap sticks with low RAM: memory cap ~280 MB (verify). | Cached home ≤ 2.0 s cheap TV, ≤ 1.2 s Shield (AND-042) |
| `fire-os` | GP-3…GP-9 | Fire TV rows, not Engage (AND-102). | Full | Same low-RAM risk on Stick 3rd gen. | As Android TV |
| `vega-os` | GP-3…GP-9 | WebView UI on 1 GB RAM; memory guideline < 400 MiB (`google-amazon.md §7.3`). | Full (at risk) | Memory pressure kills artwork; budget image sizes per device. | Cold start TTFF < 1.5 s (Amazon KPI) |
| `webos`, `tizen` | GP-3…GP-9 | Chromium 76/79 floor on 2021 sets; app suspends on Home (`smart-tv.md §1.6`). | Full (at risk) | Slow focus on old chips. Animate only transform and opacity. | Focus move < 100 ms on 2021 lab sets (TVW-006) |
| `ios` | GP-4…GP-9 | No profile picker (device owner). Bottom tabs. Player rotates to landscape without losing position. | Adapted | Rotation restarting the player. | Play-start < 2 s LAN; zero lost positions in rotation tests |
| `ipados` | GP-3 (if shared) → GP-4…GP-9 | Sidebar at medium width; list–detail at expanded width (`context-of-use.md §1.2`). Keeps the picker when the iPad is a shared or kids' device. | Adapted | A stretched phone layout. | Layout review at every size class |
| `android-mobile` | GP-4…GP-9 | As iOS; navigation rail on tablets and foldables. | Adapted | Same. | As iOS |
| `macos`, `windows`, `linux` | GP-3 (optional) → GP-4…GP-9 | Denser cards, side navigation, hover previews, shortcuts sheet on "?" (`context-of-use.md §1.4`). | Adapted | "Feels like a toy" — TV density on a desk. | Home ≤ 1.0 s warm on reference laptop (WEB-096) |
| `web` | GP-3 (shared computer) → GP-4…GP-9 | Browser codecs force more remux and audio conversion (`desktop-console-web-server.md §8.3`). | Adapted | A spinner while the server remuxes. Start the remux at GP-6 (on Detail) when the core predicts it. | Play-start < 3 s when remuxing (assumption) |
| `cast-receiver` | GP-7…GP-9 only | Browsing happens on the sender. Receiver shows an idle screen and the player. | Reduced (by design) | Idle screen that looks broken with no sender. | Receiver idle screen passes Cast checklist |
| `car-audio` | — | No video in the car. | N/A | — | — |

### J5 — Enthusiast playback: "play it exactly as made" (Must)

**Golden steps:** GP-7 → GP-8 (stream panel one press away). Target: zero silent quality changes ([J5](../docs/02-user-journeys.md#j5--enthusiast-playback-play-it-exactly-as-made--m)).
**Same everywhere:** when a surface cannot do something, the stream panel records *what* and *why*, for anyone who opens it, and offers other routes such as converting audio only. Nothing is presented during play unless the stream fails ([DR-55](../product/00-product-plan.md#120-decision-log)). The *wording* of each limitation is written once in the core string table so every surface says it the same way.

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos` | GP-7 → GP-8 | DV 5/8.1 and AFR work. TrueHD/DTS cannot reach the receiver; Atmos only as MAT from E-AC-3 JOC (or the experimental APAC route). P7 FEL impossible (`apple.md §3.3`). | Reduced (audio) | Enthusiast discovers lossy audio only from the receiver display. Say it in the panel: "Apple TV can't send TrueHD. Sending Atmos as Dolby MAT." | Panel matches receiver on 100% of reference files |
| `android-tv` | GP-7 → GP-8 | Best case (Shield): TrueHD/DTS-HD passthrough via `getDirectProfilesForAttributes`; AFR. Chipsets vary (`google-amazon.md §3.3`). | Full (Shield) / Adapted (others) | Same file behaves differently per box. Show the box's real result, not a generic claim. | Matrix pass per lab device (AND-001) |
| `fire-os` | GP-7 → GP-8 | DV on 4K Max/Plus; Atmos usually via E-AC-3 JOC; lossless passthrough limited (verify). | Adapted | Users of Stick 3rd gen expect DV. | Matrix pass |
| `vega-os` | GP-7 → GP-8 | No DV anywhere: plays the HDR10 base of P8.1; P5 needs server tone mapping. No TrueHD. No known refresh-switch API (`google-amazon.md §7.3`). | Reduced | DV P5 files silently looking wrong. Always tone-map on the server and say so. | Zero wrong-colour results in matrix |
| `webos` | GP-7 → GP-8 | DV yes; HDR10+ plays as HDR10; passthrough set by the TV's own sound setting (`smart-tv.md §A.4`). | Adapted | We cannot always know what the soundbar gets. Say "We can't tell" rather than guess. | Panel never states an unverified audio path |
| `tizen` | GP-7 → GP-8 | No DV, no DTS; HDR10+ via AVPlay. | Reduced | DTS tracks needing conversion; pick the E-AC-3 track first if one exists. | Audio conversions logged with reason 100% |
| `ios`, `ipados`, `android-mobile` | GP-7 → GP-8 | Device panel decides HDR; no passthrough. AirPlay/Cast hand-off changes the path. | Reduced (by device) | Panel full of enthusiast detail on a small screen. Collapse to a one-line summary; details on tap. | Stream panel one tap from player |
| `macos` | GP-7 → GP-8 | EDR HDR; no public refresh-switch API (verify); no bitstream. | Adapted | Judder at 24p on 60 Hz panels. State it; offer the TV. | Panel reports display rate |
| `windows` | GP-7 → GP-8 | HDR per monitor, refresh switching, WASAPI exclusive passthrough; DV tone-mapped with a note (DSK-025–027). | Full (DV Adapted) | Windows HDR left on after playback. Restore on stop and on crash. | Display state restored in 100% of tests |
| `linux` | GP-7 → GP-8 | HDR only on KDE 6.4+/GNOME 48+ Wayland; refresh switching on X11/KDE (DSK-028). | Adapted | Users on other compositors think HDR is broken. Show "Your desktop can't show HDR; playing SDR". | Panel states compositor limit |
| `web` | GP-7 → GP-8 | No passthrough or TrueHD/DTS in any browser; DV only in Safari. Server converts audio (SRV-079). | Reduced | Judging the product by the browser. Panel suggests the native app for this file. | Every browser downgrade shows a reason (WEB-056) |
| `cast-receiver` | GP-7 → GP-8 | Needs fMP4/HLS; DV P5 in MP4 only; AC-3/E-AC-3 passthrough. | Reduced | Sender shows nothing about receiver limits. Sender's expanded controller carries the panel. | Panel available on sender while casting |
| `car-audio` | — | Video N/A. | N/A | — | — |

### J7 — Download for offline and sync back (Must, mobile)

**Golden steps:** GP-6 (Download action and rule) → GP-8 (offline) → GP-9 → GP-10 (progress syncs). Target: a download finishes or explains why; offline progress is never lost ([J7](../docs/02-user-journeys.md#j7--download-for-offline-and-sync-back--m-mobile)).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `ios`, `ipados` | GP-6 → GP-8 → GP-9 → GP-10 | Background `URLSession` (APL-079); rules "next 3 unwatched" (APL-080). | Full | Silent failures when iOS suspends transfers. Every failure has a reason (SRV-163). | 100% of failed downloads show a reason; airplane-mode test (APL-082) |
| `android-mobile` | Same | WorkManager + data-sync service (AND-082); SD card option (AND-088). | Full | OEM battery savers killing work. Detect and point to the setting. | As iOS (AND-086) |
| `macos` | Same | Normal background; folder choice (APL-084). | Adapted | Laptop sleeping mid-download; resume cleanly. | Resume rate 100% |
| `windows`, `linux` | Same | Planned later (DSK-058, Phase 6). | Reduced (timing) | — | DSK-058 acceptance |
| `web` | — | Browser storage quotas make offline video impractical (`desktop-console-web-server.md §8.6`). | N/A | Hide the button; never show a broken one. | — |
| `tvos` | — | OS can purge storage; no background downloads (`apple.md §3.6`). | N/A | — | — |
| `android-tv`, `fire-os`, `vega-os`, `webos`, `tizen` | — | TVs are always-home devices; no download feature planned. | N/A | — | — |
| `car-audio` | Plays downloaded music | Reads the phone's downloads (APL-090, AND-094). | Adapted | Tunnel with no signal: downloaded items first in the car list. | Car list loads < 10 s (Android car rule) |

### J8 — Listen to music (Should; Must if music mode ships in v1)

**Golden steps:** GP-4 (music home) → GP-5 → GP-7 → GP-8 (queue, now playing) → GP-10 (car, lock screen). Music is its own mode, not a tab ([plans/00-program-plan.md §2](../plans/00-program-plan.md)).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos` | GP-4…GP-8 | Background audio is allowed; lean-back now-playing screen. | Adapted | Screen burn-in on OLED from a static now-playing view. Slow drift and dim. | Gapless on reference albums |
| `android-tv`, `fire-os` | GP-4…GP-8 | Media session for remote keys and voice. | Adapted | Video-first navigation hiding music. Music is one press from home. | Gapless |
| `vega-os`, `webos`, `tizen` | GP-4…GP-8 | App suspends on Home; no background playback (`smart-tv.md §1.6`). | Reduced | Music stops when someone presses Home. Warn once. | Stop-on-Home warned |
| `ios`, `android-mobile` | GP-4…GP-10 | Lock screen, Control Center/notification, headphones (APL-088, AND-093); offline playlists. | Full | — | Gapless; lock-screen controls in tests |
| `ipados` | Same | As iOS, with sidebar. | Full | — | As iOS |
| `macos` | Same | Menu-bar mini-player (APL-106). Bit-perfect output limited (verify). | Adapted | — | Gapless |
| `windows`, `linux` | Same | Bit-perfect exclusive output (WASAPI exclusive, ALSA direct) (`desktop-console-web-server.md` comparison table). | Full | Exclusive mode blocking other apps' sound. Say so in the output picker (DSK-040). | Bit-perfect test passes |
| `web` | Same | Background audio fine on Android Chrome; less reliable in iOS home-screen web apps (verify). Gapless via MSE (verify). | Reduced | — | Gapless where supported |
| `cast-receiver` | GP-7…GP-8 | Sender holds the queue. | Adapted | Queue edits on sender not reflected on TV. | Sync both ways |
| `car-audio` | GP-5 (voice, shallow lists) → GP-7 → GP-8 | Platform templates; Continue Listening first; two-level browse tree (`context-of-use.md §1.6`). | Adapted | Deep trees and slow loads breach car rules. | Load < 10 s; ≤ 2 levels |

### J9 — Pick audio and subtitles (Must)

**Golden steps:** GP-8 (tracks one press away) → GP-9 (choice remembered for the next episode, SRV-064). Target: subtitles render natively everywhere with no server burn-in ([J9](../docs/02-user-journeys.md#j9--pick-audio-and-subtitles--m)).
**Same everywhere:** track labels from SRV-104 ("English · SDH", "Japanese · Commentary"); caption style settings one step from the player with live preview, remembered per profile (`context-of-use.md §2.7`).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos` | GP-8 → GP-9 | Info-panel tab; our overlay renders ASS/PGS (APL-072); read tvOS 27 caption settings. | Full | — | ASS reference set renders without burn-in |
| `android-tv`, `fire-os` | GP-8 → GP-9 | Tunneled playback may fight subtitle overlays (AND-005). | Full (at risk) | Subtitles vanish in tunnel mode on some boxes. Per-device quirk table. | Zero burn-ins on lab devices except logged quirks |
| `vega-os` | GP-8 → GP-9 | Platform subtitle formats undocumented (verify); ASS via libass-wasm or burn-in. | Reduced | Heavy ASS on 1 GB RAM. | Burn-in only with visible reason |
| `webos`, `tizen` | GP-8 → GP-9 | JASSUB where CPU allows, else explained burn-in (TVW-036). | Adapted | Anime fans seeing a sudden burn-in. Say why once per show. | Burn-in rate per model logged |
| `ios`, `ipados`, `android-mobile` | GP-8 → GP-9 | One tap; system caption style respected (AND-078). | Full | — | — |
| `macos`, `windows`, `linux` | GP-8 → GP-9 | Key **C**; mpv/libass (DSK-030). | Full | — | — |
| `web` | GP-8 → GP-9 | JASSUB and canvas PGS (`desktop-console-web-server.md §8.3`). | Full | Low-end laptops struggling with heavy ASS. | — |
| `cast-receiver` | GP-8 | WebVTT/TTML only; ASS/PGS converted or burned in (`google-amazon.md §4.3`). | Reduced | Styled anime subtitles flattened. Offer "Play on [our TV app]" instead if present. | Reason shown on sender |
| `car-audio` | — | Audio track choice only (audiobooks). | N/A | — | — |

### J10 — Child profile in use (Should)

**Golden steps:** GP-3 (locked child profile) → GP-4 (artwork-led home) → GP-5 (search obeys ceiling) → GP-7. Setup of the profile is a parent job in [file 05 §S7](05-roles-and-server-journeys.md#s7-kids-profiles-and-curation). Target: a child cannot reach content above the ceiling through search, recommendations, artwork or deep links ([J10](../docs/02-user-journeys.md#j10--set-up-and-use-a-child-profile--s)). Enforcement is on the server (SRV-036), so every surface gets it.

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos`, `android-tv`, `fire-os` | GP-3 → GP-4 → GP-5 → GP-7 | Map Google TV kids profiles and tvOS users to our profiles where the system tells us (`context-of-use.md §2.1`). | Full | An adult profile left open with mature artwork. Offer "Hide mature artwork on shared TVs". | Red-team test: zero above-ceiling items reachable |
| `vega-os`, `webos`, `tizen` | Same | No system profile signal. | Full | PIN entry with a remote must not need the keyboard: number grid. | Same test |
| `ipados`, Android tablets | Same | Tablets are the classic kids' device; PIN to exit as on TV. Optional device lock to one child profile (R7). | Full | Child swiping out of the app to the OS. Point parents to Guided Access / app pinning. | Same test |
| `ios`, Android phones | GP-4 → GP-7 | A child's own phone is bound to the child profile (R7 device token). | Adapted | — | Same test |
| `macos`, `windows`, `linux`, `web` | GP-3 → … | Shared family computer keeps the picker. | Adapted | Browser back-button leaking a deep link: server rejects. | Deep-link test |
| `cast-receiver` | — | The sender's profile governs. | Adapted | — | — |
| `car-audio` | — | Phone's profile governs; explicit-content filter for music (assumption). | Adapted | — | — |

### J11 — Watch together (Could, Phase 6)

**Golden steps:** GP-6 (start party) → GP-7 → GP-8 (shared controls). Target: in sync within 0.5 s on mixed devices (SRV-211).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| All TVs | GP-6 → GP-8 | Joining by QR from a phone; reactions instead of typed chat. | Adapted | Typing chat on a remote. Chat lives on phones. | 0.5 s sync for 30 min |
| `ios`, `ipados`, `android-mobile` | GP-6 → GP-8 | Host flow and share sheet; chat. | Full | — | Same |
| Desktops, `web` | GP-6 → GP-8 | Link join with no app; guest profile. | Full | Browser codec limits forcing a remux for one guest. Server serves per-guest renditions. | Same |
| `cast-receiver`, `car-audio` | — | Receiver follows its sender; no video in car. | N/A | — | — |

### J12 — "Why did that buffer?", the viewer's half (Must)

**Golden steps:** GP-8 → "Report a problem" (WEB-059, SRV-154). The admin half is in [file 05 §S11](05-roles-and-server-journeys.md#s11-why-did-that-buffer--the-admins-half-j12).
**Same everywhere:** the viewer never sees jargon. They see one sentence and one action: "Playback paused to catch up. Lower quality for now?" The report sends the session log only with consent (D17).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| All TVs | GP-8 → info panel → Report | No typing: choose from 4 reasons ("Stuttering", "Wrong colours", "No sound", "Other"). | Full | — | Reports linked to sessions 100% |
| `ios`, `ipados`, `android-mobile` | Same | Optional typed note; screenshot never attached automatically. | Full | — | Same |
| Desktops, `web` | Same | Optional note; the stream panel is one key away for P1. | Full | — | Same |
| `cast-receiver` | Report from the sender | Receiver session id travels with the report. | Adapted | — | Same |
| `car-audio` | — | Driving: no reporting. | N/A | — | — |

### J13 — Hand off or cast between devices (Should)

See section 5 (cross-device journeys X1, X3, X4) for full detail. Summary of parity:

| Surface | As a source | As a target | Parity | Friction | Measure |
|---|---|---|---|---|---|
| `tvos`, `android-tv`, `fire-os` | "Continue on phone" from the info panel | Full "Play on Living Room TV" target; AirPlay target (tvOS) | Full | — | Resume ≤ 3 s at the same second (APL-094, AND-098) |
| `vega-os`, `webos`, `tizen` | As above | Target only while our app is running (no background service) | Adapted | TV app not running → target invisible. Fall back to Cast/AirPlay if the TV supports it, else "Open the app on your TV". | Same |
| `ios`, `ipados`, `android-mobile` | Full source; AirPlay and Cast senders (APL-092/093, AND-096) | Target for "continue here" | Full | — | Same |
| `macos`, `windows`, `linux` | Source | Target; Apple Handoff on Mac (APL-096) | Full | — | Same |
| `web` | Source | Target only while the tab is open | Adapted | — | Same |
| `cast-receiver` | — | Target for TVs without our app | Reduced | See J5/J9 limits | Same |
| `car-audio` | — | Phone audio continues in the car by itself (system) | Adapted | — | — |

### J14 — Search everything, including by voice on TV (Should)

**Golden step:** GP-5. Target: first results < 150 ms on LAN from the local index (CORE-064, SRV-046). TV rule: never type if any other route exists (`context-of-use.md §2.5`).

| Surface | Steps | Differs from TV golden path | Parity | Friction to design out | Measure |
|---|---|---|---|---|---|
| `tvos` | GP-5 | Platform keyboard gives Siri dictation and the iPhone keyboard prompt (`apple.md §3.4`). | Full | — | First results < 150 ms |
| `android-tv` | GP-5 | Assistant/Gemini voice via media session (TV-VS) (`google-amazon.md §3.4`). | Full | — | Same |
| `fire-os` | GP-5 | Alexa route for third-party apps unclear (verify). | Adapted | Users pressing the mic and getting Amazon results. | Same |
| `vega-os` | GP-5 | Voice route unknown (verify); our on-screen keyboard. | Reduced | — | Same |
| `webos`, `tizen` | GP-5 | Our on-screen keyboard (DS-083); voice where the platform allows (TVW-014). | Adapted | Typing with arrows. Show recent and popular before any letter. | Same |
| Phones, tablets | GP-5 | Typed, with the phone also acting as the TV's keyboard (section 5 X1). | Full | — | Same |
| Desktops, `web` | GP-5 | "/" focuses search (assumption); typed. | Full | — | Same |
| `car-audio` | GP-5 by voice | "Play my audiobook" style intents. | Adapted | Hard-to-say titles. Voice aliases from metadata. | Voice success rate in car tests |
| `cast-receiver` | — | Sender searches. | N/A | — | — |

### J15 — Live TV and DVR (Could, Phase 7)

Not designed in this phase. Parity expectations so the golden path leaves room:

| Surface group | Expected parity | Reason |
|---|---|---|
| TVs | Full | Guide is a lean-back, D-pad-native screen. |
| Phones, tablets | Adapted | Guide as a scrolling list; recording scheduling is a natural phone job. |
| Desktops, `web` | Adapted | MPEG-2/TS broadcast needs remux or transcode in browsers. |
| `cast-receiver` | Adapted | Live HLS from the server. |
| `car-audio` | N/A | No video; radio tuners out of scope. |

---

## 5. Cross-device journeys

These are the moments where two devices act as one. Each lists who, steps, failure points and the measure.

### X1 — The phone as a remote (APL-095, AND-099)

**Who:** anyone in the room with the app on their phone (P3, P2). **Golden steps touched:** GP-5, GP-8.

| Step | Person does | System does |
|---|---|---|
| 1 | Opens the phone app at home while our TV app is playing or open. | Core sees a TV session for the same household on the LAN. A persistent "Living Room TV" bar appears (`context-of-use.md §2.4`). |
| 2 | Taps the bar. | Remote screen: swipe pad, play/pause, ±10 s, audio and subtitle pickers, volume if the TV allows, and a **keyboard field**. |
| 3 | Taps the keyboard field while the TV's search is focused. | Typing on the phone appears on the TV. |
| 4 | Browses on the phone and taps "Play on Living Room TV". | TV opens the title at GP-7. |

**Rules.** Only profiles allowed on that TV can control it. A child profile's phone cannot control an adult session. The remote never needs internet.
**Failure points.**
- Phone and TV on different networks (guest Wi-Fi). Show "Your phone is on a different network from the TV." (detected: no LAN route to the TV session's address).
- TV app suspended (web-based TVs). Show "Open the app on your TV first."
- Latency. Target tap-to-TV < 100 ms for focus moves, ≤ 300 ms for playback commands (SRV-023).

### X2 — Pair a TV from the phone (J3, cross-device view)

**Who:** P2 admin or any member allowed to approve devices. **Golden step:** GP-2.

1. TV shows "Let's find your library" with a QR and a short code (no look-alike characters, visible countdown, "new code") (`context-of-use.md §2.2`).
2. **Local path:** a signed-in phone on the same network gets a prompt: "Living Room TV wants to join. Allow?" The approver picks the profile the TV lands on (or "Ask who's watching").
3. **QR path:** the phone camera opens our approval page with the code filled in. The person confirms the code matches the TV.
4. TV moves to GP-3 or straight to GP-4.

**Who may approve** (proposal; see file 05 permission model): Owner and Admin always; Members only for TVs landing on their own profile or "Ask who's watching" (assumption). Child and Guest never.
**Failure points and the words we show.**

| Failure | Detection | TV shows | Phone shows |
|---|---|---|---|
| No server found on LAN | Discovery timeout 3 s (CORE-025) | "We couldn't find a server on this network. Scan to set one up, or add one." | — |
| Members can't approve | Approver lacks the right | "Waiting for [admin name] to approve." | "Ask [admin name] to approve this TV." |
| Code expired | Server returns expired | Fresh code appears automatically | "That code expired. Scan the new one." |
| Phone off LAN and server not reachable remotely | Approval page can't reach server | — | "Connect to your home Wi-Fi to approve this TV." |
| Platform blocks plain HTTP (Vega) | Manifest/TLS failure | "This TV needs a secure address for your server. Ask [admin] to turn on secure local access." | Admin gets the fix (file 05 §S5) |

**Measure:** ≤ 60 s from TV launch to home in moderated tests on every Tier 1 TV; ≤ 90 s on web-based TVs.

### X3 — Hand off and resume (J13, CORE-065)

**Who:** P3, P6. **Golden step:** GP-10.

1. Watching on the phone, person taps "Play on…" and picks the TV (or the TV appears in a "Continue here?" banner when the same profile opens the app shortly after) (`context-of-use.md §2.3`).
2. Target device resumes at the same second within 3 s; the source pauses and turns into a remote (X1).
3. Reverse: on the TV, "Continue on phone" from the info panel sends the session to the phone, which shows a banner.

**Failure points.**
- Target can't play the file the same way (phone was getting a 1080p transcode; TV can direct play). The target makes its own playback decision; it never inherits the source's rendition.
- Different profiles on the two devices. Ask once: "Continue as Alex on the TV?"
- Stale banners. Banner valid for a short window (open question, `context-of-use.md` open question 4).

**Measure:** resume ≤ 3 s, position error ≤ 1 s, in 95% of LAN trials.

### X4 — Cast vs take-over: which one happens?

There are three ways to put a phone's video on a TV. The user sees **one** "Play on" list. The core chooses the mechanism.

| TV in the list | Mechanism | Why | What the TV plays with |
|---|---|---|---|
| Our TV app is installed and reachable | **Take-over** (handoff) | Full engine, full picture and sound (`context-of-use.md §1.8`, "our twist") | Our TV app; phone becomes remote |
| Apple TV or AirPlay TV without our app | **AirPlay** | System route; URL handed over (`apple.md §7.1`) | Receiver fetches HLS by signed URL |
| Google TV / Cast TV without our app | **Cast** (custom Web Receiver) | Cast Connect launches our Android TV app if installed (`google-amazon.md §3.7`, §4.2) | Web Receiver with fMP4/HLS and WebVTT |
| Our app on a web-based TV that is not running | Neither | No background service on webOS/Tizen/Vega | Show "Open the app on your TV" |

**Rules.**
- Our app always wins when present, because Cast and AirPlay lose passthrough, styled subtitles and often DV.
- Label the mechanism quietly ("via AirPlay") so P1 knows why quality differs.
- Media URLs for AirPlay and Cast are short-lived signed URLs, not header auth (`apple.md §7.1`).
- The sender keeps a mini controller and expanded controller in sync both ways (Cast design checklist, `context-of-use.md §1.8`).

**Failure points.** Receiver can't reach the server (remote URL needed when the TV is on a guest network); self-signed LAN TLS rejected by Cast (verify) → needs the server's real certificate name (file 05 §S5).
**Measure:** correct mechanism chosen in 100% of lab combinations; cast starts ≤ 4 s (assumption).

### X5 — Download on the phone, then watch on the tablet

**Who:** P6 commuter household. **Golden steps:** GP-6, GP-10.
Downloads are **per device**. A file on the phone does not move to the tablet. What moves is the **progress**.

1. Tonight, on the phone: "Download next 3 episodes" (J7).
2. Tomorrow, on the train, watches episode 1 offline on the phone. Progress is logged locally (CORE-033).
3. Back on Wi-Fi, progress syncs to the server.
4. At home, on the tablet: Continue Watching shows episode 2 at the right point. If the tablet is about to go offline, it offers "Download the rest on this iPad too?" because the same rule exists on the profile.

**Design decisions.**
- Download rules belong to **a device + profile**, not to the profile alone. The tablet offers to copy the phone's rule, never applies it silently (storage is personal).
- Offline progress from two devices merges by the sync rules (CORE-034); the furthest legitimate position wins (assumption, check CORE-034's rule).
- Server transcode-for-download is shared: if both devices ask for the same rendition, the server makes it once (SRV-161, assumption about caching).

**Failure points.** Tablet storage full → say how much is needed. Phone never reconnects → progress stays on the phone; show "Progress from Sam's iPhone hasn't synced yet" on other devices when the server knows a download exists but has no recent events (proposal).
**Measure:** zero lost offline progress in 30-day offline scenarios (CORE-036).

### X6 — Shared-room profile switching

**Who:** households with 3+ profiles, parents (P8). **Golden step:** GP-3.

1. TV launches straight to the last profile's home with a focusable avatar at the top (`context-of-use.md §2.1`).
2. If the platform reports a user (tvOS, Google TV), switch silently to the mapped profile.
3. "Ask who's watching on launch" per device: default on for homes with 3+ profiles, off otherwise (verify by testing).
4. Switching is one press from home and from the player's info panel.
5. Switching *during* playback to another adult: the next progress event goes to the new profile; the current one keeps what was watched so far (proposal).
6. Child profile: leaving needs the PIN. Adult avatars never appear inside a child profile without the PIN gate.
7. From the phone, a parent can switch the TV to a child profile ("Put the TV on Mia's profile") without walking to the TV (proposal; uses X1 channel).

**Failure points.** Wrong profile pollutes Continue Watching → allow "Remove from Continue Watching" and "This wasn't me" on any item. tvOS user-switch signal broken (verify) → never rely on it alone.
**Measure:** profile switch ≤ 2 presses from anywhere; zero child-profile escapes in red-team tests.

---

## 6. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| TVW-015 (pair < 60 s on web TVs) | Keep 60 s as stretch; set 90 s as the pass bar on `webos`, `tizen`, `vega-os`. | No local discovery from web apps (`smart-tv.md §1.6`, `google-amazon.md §7.6`), so the QR path adds a phone step. |
| [plans/01-server.md §5.9](../plans/01-server.md) "LAN: direct HTTPS with a local certificate" | LAN default becomes the server's real certificate name; local self-signed is not a default. Detail in file 05 §S5. | Vega blocks cleartext; Cast likely rejects self-signed (`google-amazon.md` cross-surface 3). |
| Download rules (CORE-070, APL-080, AND-083) | Rules scoped to device + profile, with "copy this rule to this device" offer. | X5: storage is personal; avoid surprise downloads. |
| Handoff (APL-094, AND-098, CORE-065) | Target device always makes its own playback decision. | X3: never inherit a worse rendition. |
| "Play on" list (APL-092/093, AND-096) | One list; core picks take-over → AirPlay → Cast. | X4. |

## 7. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

Types follow `tools/backlog_to_csv.py` (spike, feature, design, infra, test, docs, decision). The brief also named `bug` and `chore`; the tool rejects them, so none are used.

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-141 | "Play on" target resolver: take-over, AirPlay or Cast | feature | P1 | 3 | M | CORE-065, APL-092, AND-096 | J13, X4 | Lab matrix picks the right mechanism in 100% of combinations; label shown. |
| CORE-142 | Shared limitation strings for the stream panel | feature | P0 | 2 | S | WEB-056 | J5, D4 | Every per-surface limitation in §4 J5 has one core string used on all surfaces. |
| CORE-143 | Download rules per device + profile with "copy rule" offer | feature | P0 | 3 | S | CORE-070 | J7, X5 | Tablet offers, never auto-applies, a rule set on the phone. |
| CORE-144 | "Progress not yet synced from [device]" indicator | feature | P2 | 3 | S | CORE-033, SRV-160 | D8, X5 | Indicator appears when a device holds a download but has sent no events for 24 h. |
| CORE-145 | Profile switch from phone to TV ("Put the TV on…") | feature | P2 | 3 | S | SRV-023 | X6, J10 | Parent switches the TV to a child profile from the phone in ≤ 2 s on LAN. |
| DS-161 | Design: phone remote screen with keyboard relay | design | P1 | 2 | M | DS-109 | X1, J14 | Remote screen approved incl. different-network and TV-suspended states. |
| DS-162 | Design: "Play on" list and mechanism labels | design | P1 | 2 | S | DS-109 | X4 | One list design for iOS, Android, web; labels approved. |
| TVW-113 | Pass bar for pairing on web TVs set at 90 s | test | P0 | 5 | S | TVW-015 | J3 | Moderated tests on webOS, Tizen, Vega meet ≤ 90 s. |
| WEB-111 | Predictive remux start from Detail screen | feature | P1 | 2 | S | WEB-056, SRV-074 | J4 | When the core predicts a remux, play-start ≤ 3 s in browser tests. |

## 8. Open questions for Sean

1. Should Members approve a TV pairing, or only Owner/Admin? (Proposed: Members may, for their own profile.)
2. Download rules per device or per profile? (Proposed: per device + profile.)
3. Is a 90 s pairing bar on webOS/Tizen/Vega acceptable, or should we invest in a cloud-directory "claim by QR" path to reach 60 s?
4. Should a phone be allowed to switch a shared TV to a child profile remotely?
