# Surface plan: web browsers (`web`)

_Status: engineering plan, documents only. Nothing is built. Written 2026-10-29._
_Contract: [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md). Playback rules: [core/02-playback-core.md](../core/02-playback-core.md). Networking: [core/04-identity-pairing-networking.md](../core/04-identity-pairing-networking.md). Tests: [core/06-conformance-and-quality.md](../core/06-conformance-and-quality.md)._
_Deep-dive plan: [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md). Backlog: [backlog/web.md](../../backlog/web.md) (`WEB`). Research: [research/surfaces/desktop-console-web-server.md §8](../../research/surfaces/desktop-console-web-server.md), [context-of-use.md §1.5](../../research/surfaces/context-of-use.md)._

## 1. Intent

**The browser is the "everywhere" client and the home of the admin console.**
It is the first client we ship (Phase 1), the first thing a guest opens from an invite link, and the place an owner sets up the server.
It must be honest: it plays fewer formats than native apps, so it always says what the server is doing and why.

- **Tier:** Tier 1 for the watch surface (golden path with documented format limits) and the **primary** surface for the manage surface (admin console).
- **Who uses it:** R5 Guests opening a shared link (P3), R1/R2/R3 owners, admins and curators at a desk (P2, P5), people on a work or borrowed computer, and iPhone users who haven't installed the app ([context-of-use.md §1.5](../../research/surfaces/context-of-use.md)).
- **Feel:** same content model and words as TV, at desktop density. Invite links open straight to the content with a guest profile; no account wall before the first play.

## 2. Targets

**Support statement** ([desktop-console-web-server.md §8.1](../../research/surfaces/desktop-console-web-server.md)):

| Browser | Minimum | Notes |
|---|---|---|
| Chrome, Edge | Last two major versions | Windows, macOS, Linux, ChromeOS, Android |
| Firefox | ESR 140+ and current | HEVC since 134 (Win) / 136 (mac) / 137 (Linux) |
| Safari | **17.1+** | Needed for **ManagedMediaSource** on iPhone; drops iOS 16 (acceptable) |

- Share (verify current): Chrome ~65–70%, Safari ~17–20% (mostly iPhone), Edge ~5%, Firefox ~2–3%.
- **Lab:** Windows 11 HDR laptop (Chrome, Edge, Firefox 153+), MacBook with XDR display (Safari, Chrome), iPhone on iOS 26/27 (Safari, home-screen web app), Android phone (Chrome), Ubuntu Wayland laptop (Chrome, Firefox), Chromebook (assumption). Automated: Playwright on Chromium, Firefox and WebKit ([WEB-091](../../backlog/web.md)); real-device playback matrix per release ([WEB-060](../../backlog/web.md)).

## 3. Store & distribution

- **Delivery: the server serves the web app** over HTTPS on its own origin (recommendation; §5 NetworkAccess explains why). Each server ships the web app version that matches its API, so client and server never drift. **Built over plain HTTP (SRV-228 first slice, 2026-11-08):** the build is read from `web.root` at start, with a Content-Security-Policy, `nosniff`, no referrer and no framing on every app answer; HTTPS and the DNS name are still to come.
- **Guest links.** Invite smart links (`go.<domain>/i/<code>`, [CLD-055](../../backlog/cloud.md)) land on a small cloud page that redirects to the server's HTTPS address, or offers the native app ([WEB-040](../../backlog/web.md)). The cloud page holds no media and no library data (A4).
- **PWA install** ([desktop-console-web-server.md §8.7](../../research/surfaces/desktop-console-web-server.md)):
  - Chrome and Edge: installable on Windows, macOS, Linux, ChromeOS, Android.
  - Safari on macOS 14+: "Add to Dock".
  - **iOS/iPadOS 26: every site added to the Home Screen opens as a web app by default.** The EU removal was reversed.
  - Firefox: Android install; Windows "taskbar tabs" (verify).
- **No store review.** Updates ship with each server update ([SRV-196](../../backlog/server.md)). A service worker caches the app shell, keyed to the server version so an old shell never talks to a new API.
- **Signing.** Not applicable; integrity comes from HTTPS. Content Security Policy forbids third-party scripts (proposal).
- **Demo server.** Not needed for review here, but the same public demo server gives prospective users a "try it" link ([server-targets.md §3](server-targets.md)).

## 4. Tech stack & how the core links

- **UI:** SolidJS + TypeScript + Vite, Ark UI behaviour, CSS-variable tokens, `@solidjs/router` ([plans/03 §5.1](../../plans/03-web-and-tv-web.md)). One UI paradigm ([WEB-005](../../backlog/web.md)).
- **Core:** the Rust decision and capability modules as **WebAssembly** (A2), loaded by [WEB-015](../../backlog/web.md), with the TS port ([CORE-048](../../backlog/core.md)) as fallback. Browsers can use the SIMD/threads build where `crossOriginIsolated` is available (proposal); the TV build stays single-thread. Safari limits WASM memory on iPhone (verify ceiling), so modules stay small.
- **Feature logic:** view-state models, navigation intents, feature flags and i18n keys come from the app core contract (core/01). The browser renders them.
- **Manage surface:** separate route tree under `/manage`, code-split by role ([WEB-082](../../backlog/web.md)).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

| Interface | Browser implementation | Notes / limits |
|---|---|---|
| `PlayerEngine` | `<video>` + **hls.js over MSE**; native HLS in Safari; **ManagedMediaSource** path in hls.js 1.5+ on iPhone ([WEB-051](../../backlog/web.md)). Direct file URL only for MP4/WebM the browser plays. | MKV is always remuxed to fMP4 HLS by the server ([SRV-074](../../backlog/server.md)). |
| `DisplayCaps` | `MediaCapabilities.decodingInfo()` with `hdrMetadataType`, `colorGamut`, `transferFunction`; CSS `@media (dynamic-range: high)` and `(video-dynamic-range: high)`; a tiny test-clip decode. Combine all three ([WEB-014](../../backlog/web.md)). | Browsers disagree; the test decode settles HEVC. |
| `AudioOutputCaps` | `MediaSource.isTypeSupported` / `canPlayType` for AC-3, E-AC-3, Opus, FLAC. | **No passthrough anywhere. No TrueHD, no DTS in any browser.** |
| `MediaSession` | Media Session API: metadata, artwork, play/pause/seek/next handlers → OS media controls and lock screens on Android, iOS and desktop ([WEB-058](../../backlog/web.md)). | — |
| `SecureStore` | Passkeys (WebAuthn) for sign-in; session in an **HttpOnly, Secure, SameSite cookie** set by the server (proposal), so JS never holds a long-lived token. "This is a shared computer" option shortens the session. | Avoids the token-in-URL flaw seen in Emby/Jellyfin ([00-summary](../../research/teardown/decompile/00-summary.md)). |
| `FileStore` | IndexedDB for cache-first data ([WEB-011](../../backlog/web.md)); Cache Storage for the app shell and artwork. | Browser may evict; app must work with an empty cache. |
| `NetworkAccess` | `fetch` + WebSocket to the **same origin**. **Mixed content:** an HTTPS page cannot fetch `http://192.168.x.x`. Chrome is rolling out **Local Network Access** prompts for public sites reaching private IPs (verify state). So the server serves the app itself over HTTPS with a **real certificate** for `<server-id>.<domain>` (A6, [SRV-180](../../backlog/server.md), [CLD-020](../../backlog/cloud.md)). `localhost` is a secure context, so a browser on the server machine works with no certificate. Remote: same DNS name via port mapping, or the relay's HTTPS front (verify relay design in core/04). | No mDNS in browsers. Discovery is "open the address the server or invite gave you". |
| `BackgroundWork` | None for downloads (no offline video in browsers). Service worker only for the shell. Android Chrome keeps **audio** playing in the background with Media Session; video pauses unless in PiP. iOS Safari pauses video in the background; home-screen web app background audio is less reliable (verify). | — |
| `LauncherIntegration` | PWA manifest (icons, shortcuts to Continue Watching and Search), deep links are plain URLs. | No launcher rows. |
| `InputModel` | Mouse, touch, keyboard, Gamepad API. Keyboard shortcuts ([WEB-052](../../backlog/web.md)); the TV focus engine also drives arrow-key navigation in rails and grids. | Hover is an enhancement only; nothing is hover-only. |
| `A11yBridge` | Native DOM accessibility; WCAG 2.2 AA ([WEB-095](../../backlog/web.md)); `prefers-reduced-motion`, `prefers-contrast`, `forced-colors`. Caption style settings live in the app (no browser API exposes OS caption styles except Safari's `<track>` styling, verify). | Best accessibility of all our surfaces. |
| `Notifications` | None by default. Web Push is possible (iOS home-screen web apps support it) but out of scope for v1 (proposal); cloud push ([CLD-050](../../backlog/cloud.md)) targets APNs/FCM only. | — |
| `CastHandoff` | **Chrome:** Cast Web Sender to our custom Cast receiver (`cast-receiver` surface). **Safari:** AirPlay via `<video>` remote playback (`x-webkit-airplay`). **All:** "Play on my TV" through the server session API (J13). | Cast sender in browsers is Chromium-only. |
| `Entitlements` | If a paid tier exists, it is bought on the web account page ([CLD-034](../../backlog/cloud.md)); the server verifies signed entitlement tokens offline ([CLD-080](../../backlog/cloud.md)). | The browser is the one surface where buying is allowed without a store cut. |
| `TelemetrySink` | No-op default; opt-in to the server (A12). Lighthouse and RUM only in our CI, not in users' browsers. | — |
| `Lifecycle` | `visibilitychange`, `pagehide`/`pageshow` (bfcache), `online`/`offline`; re-probe on display change (`matchMedia` change on `dynamic-range`) and on audio route change where detectable. Service-worker update prompts "New version ready — reload". | — |

## 6. Playback specifics

**Rule: the browser never gets TrueHD or DTS, and never gets MKV.**
The server **always converts TrueHD and DTS** — to E-AC-3 for Safari and Edge on Windows (where E-AC-3 decodes, verify Edge), and to AAC or Opus elsewhere ([SRV-079](../../backlog/server.md), P0). It always remuxes MKV to fMP4 HLS. Video is transcoded only when the codec is not supported. This is the planned "native owns the video" exception: in the browser the server does more of the work, and the stream panel says so ([WEB-056](../../backlog/web.md)).

**Codec reach** ([desktop-console-web-server.md §8.3](../../research/surfaces/desktop-console-web-server.md)):

| | Chrome | Edge | Safari | Firefox |
|---|---|---|---|---|
| HEVC | **Hardware only** (Win, mac, ChromeOS, Android; Linux via VA-API verify) | Hardware (Windows may need HEVC Video Extensions, verify) | Yes | Win 134+, mac 136+, Linux 137+; some Windows machines don't expose it |
| AV1 | Yes | Yes | **Hardware only** (A17 Pro/M3+, verify) | Yes |
| HDR10/HLG | Win (HDR on), mac, ChromeOS; Linux Wayland newer builds | Yes (Win) | Yes on HDR/EDR displays | mac since 100; **Windows since 153** (full HDR mode, no tone mapping) |
| Dolby Vision | No | Partial (verify) | **P5/P8 via HLS** on Apple hardware | No |
| AC-3/E-AC-3 | No (except some ChromeOS/Android) | Yes on Windows (verify) | Yes | No |
| TrueHD/DTS | **No** | **No** | **No** | **No** |
| Passthrough | **None** | None | None (AirPlay handled by Apple) | None |

- **HEVC is unpredictable** (hardware, OS extension, laptop firmware). The probe's test decode decides; if HEVC fails, the server transcodes to H.264 or AV1 (assumption: AV1 only if the server has an AV1 encoder).
- **HDR.** Direct HDR10/HLG only when both the decode probe and the CSS display query say yes. Otherwise the server tone-maps to SDR ([SRV-077](../../backlog/server.md)). Dolby Vision plays as DV only in Safari (P5/P8 in HLS); elsewhere as the HDR10 base or tone-mapped.
- **ManagedMediaSource (iPhone).** hls.js 1.5+ supports it on iOS 17.1+. It reportedly activates only when the page also offers an AirPlay alternative or sets `disableRemotePlayback` (verify). The browser may evict buffered data at will, so the adapter handles `bufferedchange` and re-fetches. Fallback: native HLS in `<video>`.
- **Frame rate.** Browsers cannot switch display refresh. N/A.
- **Subtitles.** **WebVTT natively** (server converts SRT and text formats). ASS via **JASSUB** (libass WASM, needs `OffscreenCanvas` + workers, Safari 17+). PGS via the canvas renderer ([WEB-055](../../backlog/web.md)).
- **Max resolution.** 4K+ where hardware decodes; remote sessions follow bandwidth caps ([SRV-063](../../backlog/server.md)).

## 7. Parity vs golden path

| GP | Level | Why |
|---|---|---|
| GP-1 Server ready | **Full (primary)** | Setup wizard lives here ([WEB-071](../../backlog/web.md)). The TV golden path *starts* from this. |
| GP-2 Pair/sign in | Adapted | Passkey sign-in; this is where people **approve** TV pairing codes ([WEB-039](../../backlog/web.md)). Guests arrive via invite link. |
| GP-3 Who's watching | Adapted | Shown on shared computers and the guest flow; personal browsers remember the profile. |
| GP-4 Home | Full | Same rails, desktop density. |
| GP-5 Find | Full | Typed search is easy here. |
| GP-6 Detail | Full | — |
| GP-7 Start playback | **Reduced** | Always remux; TrueHD/DTS always converted; DV only in Safari; HDR only where probed. Reasons shown. |
| GP-8 Watching | Adapted | Keyboard shortcuts, PiP, side track panel; ASS via JASSUB. No passthrough. |
| GP-9 Finish | Full | — |
| GP-10 Continue elsewhere | Full | Progress syncs via the server; "Play on my TV" and handoff banner. |

## 8. Surface-specific features

- **Admin console** (manage surface): setup wizard, libraries, users and invites, devices, remote access, dashboards, session timelines with one-tap fixes ([WEB-070](../../backlog/web.md)–[WEB-082](../../backlog/web.md)). Only the browser and desktop windowed mode host it.
- **Guest landing** with "watch now in the browser" first, "get the app" second ([WEB-040](../../backlog/web.md)).
- **Pairing approval page** for TV codes and QR deep links ([WEB-039](../../backlog/web.md)).
- **"Shared computer" sign-in** and "sign out of this browser" (context-of-use §1.5).
- **First-run on the server machine** works at `http://localhost:<port>` before any certificate exists; the wizard then sets up the DNS name and certificate.

## 9. Performance & resource budgets

From [plans/03 §4.7](../../plans/03-web-and-tv-web.md) (mid laptop, cable):

| Metric | Budget |
|---|---|
| Initial JS (gzipped) | ≤ 180 KB (WASM loaded lazily on first play) |
| Time to home warm / cold | ≤ 1.0 s / ≤ 2.0 s |
| Play start direct / transcode | ≤ 1.5 s / ≤ 4 s |
| Rail scroll | 60 fps |
| iPhone Safari memory | No tab reloads during a 2-hour film (proposal) |

Enforced by Lighthouse CI ([WEB-096](../../backlog/web.md)) and bundle budgets ([WEB-007](../../backlog/web.md)).

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| HTTPS / mixed content / Local Network Access break LAN-only setups | **High** | Server serves the app over HTTPS with a real cert from Phase 1 (`SRV-228`) |
| Some routers block public DNS names that resolve to private IPs ("DNS rebinding protection") (assumption; known issue for similar designs, verify) | Medium | Detect in the wizard; offer the relay or expert mode; documented fix |
| Users judge quality from the browser | Medium | Honest stream panel; "get the app for full quality" prompt on enthusiast files |
| HEVC unpredictability | Medium | Test-decode probe; transcode fallback |
| ManagedMediaSource eviction and AirPlay quirk | Medium | `WEB-104` |
| Admin console grows into a second product | Medium | Separate route tree and epics (plans/03 §7) |

Spikes: [WEB-003](../../backlog/web.md) (direct-play reach), `WEB-104` (iPhone MMS).

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/03 §5.2](../../plans/03-web-and-tv-web.md) | Browser row: "transcode audio (TrueHD/DTS → AAC/E-AC-3)" becomes **always**, with Opus allowed; MKV **always** remuxed. | No browser decodes TrueHD/DTS or passes through. |
| [SRV-079](../../backlog/server.md) | Confirm P0 Phase 1, with the browser as its first consumer. | Browser ships first. |
| [WEB-051](../../backlog/web.md) | Add the ManagedMediaSource path and eviction handling. | iPhone has MMS only. |
| [WEB-014](../../backlog/web.md) | Probe = MediaCapabilities + CSS dynamic-range + test decode, re-run on display change. | Browsers disagree. |
| [plans/01 §5.9](../../plans/01-server.md), [SRV-180](../../backlog/server.md) | "Direct HTTPS with a local certificate" on LAN must be a **publicly trusted** certificate for the DNS name; self-signed is not usable by browsers. | Mixed content and certificate warnings. |
| Support statement | Safari 17.1+ (drops iOS 16). | MMS requirement. |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-228 | Server serves the web app over HTTPS on its DNS name, LAN and remote | feature | P0 | 1 | M | SRV-180, CLD-020 | A6, D11 | A browser on the LAN and one off-LAN both load the app with a trusted certificate and no mixed-content errors. |
| WEB-104 | Spike: ManagedMediaSource playback on iPhone (eviction, AirPlay quirk) | spike | P0 | 1 | S | WEB-051 | — | 2-hour HEVC and H.264 HLS plays on iOS 26 Safari and home-screen app without stalls; fallback rules recorded. |
| WEB-105 | Session cookie auth (HttpOnly, SameSite) with shared-computer mode | feature | P0 | 1 | S | CORE-024 | D12 | No long-lived token readable by JS; shared-computer sessions end on browser close. |
| WEB-108 | Service worker app shell keyed to server version | feature | P1 | 2 | S | WEB-001 | SRV-196 | After a server update the client prompts reload; an old shell never calls a newer API. |
| WEB-109 | PWA manifest with shortcuts (Continue Watching, Search) | feature | P2 | 2 | S | WEB-032 | — | Installable on Chrome, Edge, Safari macOS and iOS home screen; shortcuts open the right screen. |
| WEB-106 | Wizard check for DNS-rebinding-blocked routers with fix guidance | feature | P1 | 1 | S | SRV-228, WEB-075 | D11 | Wizard detects that the DNS name does not resolve to the LAN address and offers relay or expert mode. |
| WEB-110 | Cast Web Sender (Chrome) and AirPlay button (Safari) in the player | feature | P1 | 3 | M | WEB-051 | J13 | Cast to the custom receiver and AirPlay to an Apple TV both start at the current position. |

## 13. Phase/milestone placement

| Phase | Web work | Exit check |
|---|---|---|
| 0 | [WEB-001](../../backlog/web.md)–[WEB-007](../../backlog/web.md), [WEB-003](../../backlog/web.md) spike | Pass/fail recorded |
| 1 | **Browser alpha + admin console**, HTTPS from the server (`SRV-228`), MMS spike | A household watches everything in a browser, at home and remotely (program Phase 1 exit) |
| 2–3 | Beta polish, music mode, PWA, Cast/AirPlay sender | WCAG 2.2 AA audit passes ([WEB-095](../../backlog/web.md)) |
| 5 | 1.0 with the rest | Golden-path acceptance tests ([core/06](../core/06-conformance-and-quality.md)) pass in all four browsers |
