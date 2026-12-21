# Surface plan: Google Cast (sender in our apps + our custom Web Receiver)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `cast-receiver` · Tier 2 · Owners: web team (receiver), Android and Apple teams (senders), server team (cast-safe streams) · Backlog prefixes `WEB`, `AND`, `APL`, `SRV`._
_Server tickets `SRV-223` (signed URLs) and `SRV-224` (web-safe variant) are defined in [core/02-playback-core.md](../core/02-playback-core.md); `SRV-225` (burn-in) in [airplay.md](airplay.md)._
_Reads with: [research/surfaces/google-amazon.md §4](../../research/surfaces/google-amazon.md), [research/surfaces/context-of-use.md §1.8](../../research/surfaces/context-of-use.md), [android-tv.md](android-tv.md) (Cast Connect), [android-mobile.md](android-mobile.md), [ios.md](ios.md), [airplay.md](airplay.md) (the Apple equivalent), [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md) (`CastHandoff`)._

## 1. Intent

**Casting puts a film from a phone onto a TV that does not run our TV app.** Chromecasts, Cast-enabled TVs, Nest Hubs, and Google TV devices without our app installed.
The phone holds the controls; the TV shows the video. They must stay in sync, even when someone changes playback from another device ([context-of-use.md §1.8](../../research/surfaces/context-of-use.md), Google Cast design checklist).
Three rules:
1. **Our own apps first.** "Play on Living Room TV" hands the session to our TV app with its full engine (J13). Cast is the fallback.
2. **On Google TV with our app installed, Cast lands in our native app** through Cast Connect ([android-tv.md](android-tv.md), `AND-137`). The Web Receiver serves everything else.
3. **The receiver is thin.** It plays what the server prepared for it and reports progress. All decisions stay in the core and the server.

**Tier 2.** Ships with the phone betas in Phase 3 (`AND-096`, `APL-093`). Documented deviations in §7.

## 2. Targets

| Receiver | Video | HDR (Cast table) | Source |
|---|---|---|---|
| Chromecast Ultra | H.264, HEVC Main10, VP9 P2 4K60 | DV and HDR10 listed | [google-amazon.md §4.3](../../research/surfaces/google-amazon.md) |
| Chromecast with Google TV | H.264 L5.1, HEVC Main10 4K60, VP9 P2 | not listed (verify) | same |
| Google TV Streamer | H.264 L5.2, HEVC Main10, VP9 P2, **AV1** 4K60 | not listed (verify) | same |
| Chromecast 3rd gen, Nest Hubs | 1080p class | SDR | same §4.1 |
| Cast-enabled TVs (Sony, Vizio and others) | Varies | Varies (verify) | same §4.1 |

**Senders:** `android-mobile` (`standard` flavour only; Cast needs Play Services), `ios` and `ipados` (Cast iOS SDK). Optional later: the browser `web` app in Chrome (`WEB-110` in [web.md](web.md)). Not on Fire OS, the `libre` flavour or macOS (no Cast SDK there, verify for macOS).
**Lab:** Streamer, Chromecast with Google TV HD and 4K, a Chromecast 3rd gen, one Cast-enabled TV, a Nest Hub.

## 3. Store & distribution

- **Cast Developer Console:** $5 one-time registration, up to 48 h; we register an application ID and the receiver URL ([google-amazon.md §4.2](../../research/surfaces/google-amazon.md)). Testing uses registered serial numbers of lab devices.
- **Hosting:** the receiver is a static HTML/JS page at a fixed HTTPS URL that we host. It holds **no user data** and talks only to the user's server. This is a small dependency on our infrastructure. It fits A4 because casting is optional and the core product works without it. Self-hosters who want independence could register their own app ID (assumption; document, do not build).
- **Updates:** deploying a new receiver version updates every user at once. Version it, and keep the sender ↔ receiver message contract versioned and backward-compatible.
- **Senders** ship inside the store apps; no separate review beyond Google Play and App Store review of those apps.

## 4. Tech stack & how the core links

- **Receiver:** Cast Web Receiver SDK v3 (the Cast Application Framework, CAF), plain TypeScript, built in the web repo as its own small package. It does not include the Solid app; it needs only an idle screen, a loading screen and a light overlay for "now playing" and errors, using design-system CSS tokens.
- **Core:** Rust appears only as WebAssembly, and probably not at all. The receiver does no decision logic. It **reports capabilities** and **plays URLs**. If a decision is ever needed in the receiver, use the core's WASM decision package (`CORE-012`).
- **Flow:**
  1. The sender's `CastHandoff` adapter opens a Cast session and asks the receiver for a capability report (`canDisplayType()` per codec, resolution and transfer function; `IS_DOLBY_ATMOS_SUPPORTED`; audio passthrough flags).
  2. The sender passes the report to the core, which asks the server for a **cast-safe** playback decision for that receiver.
  3. The server returns a signed, short-lived HLS (fMP4) or MP4 URL, WebVTT subtitle URLs and a scoped session token.
  4. The sender sends `LOAD` with that URL and `customData` (session ID, scoped token, resume position).
  5. The receiver plays, and reports progress and errors **directly to the server session** with the scoped token, so progress is saved even if the phone sleeps.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): TypeScript [`adapters.ts`](../../core/bindings/adapters/ts/adapters.ts), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

The receiver is a tiny surface. It implements only the interfaces that make sense for it. Sender-side behaviour is in each sender's surface file under `CastHandoff`.

| Interface | Cast Web Receiver implementation |
|---|---|
| `PlayerEngine` | CAF `PlayerManager` (Shaka-based) playing HLS fMP4 or progressive MP4. No other engine. |
| `DisplayCaps` | `CastReceiverContext.canDisplayType(mime, codecs, width, height, framerate)` probes, including DV (`dvhe.05.06`), HEVC Main10 with PQ/HLG, AV1. Sent to the sender, then to the core (`CORE-040` schema with a `castReceiver` device class). |
| `AudioOutputCaps` | `canDisplayType` for AC-3 / E-AC-3; `IS_DOLBY_ATMOS_SUPPORTED`; AC-3/E-AC-3 passthrough via the receiver SDK. The Streamer reports "Atmos without passthrough". |
| `MediaSession` | CAF media session: sender mini and expanded controllers, Android media notification and lock screen on the sender, TV remote keys on Google TV receivers. |
| `SecureStore` | **None.** The receiver never holds refresh tokens. It gets only a short-lived token scoped to one playback session. |
| `FileStore` | None. |
| `NetworkAccess` | Fetches media from the URL in `LOAD`. **No self-signed LAN certificates** (receiver browser rejects them; verify). Plain HTTP media from an HTTPS receiver page may be blocked as mixed content (verify). So the default LAN path is **A6: our DNS name + a real TLS certificate** (`SRV-121`, `CLD-020`). The server must send **CORS** headers for manifests, segments and subtitles. Discovery happens on the sender via the Output Switcher (Android, no local-network permission needed) or the Cast iOS SDK (needs Local Network permission and `NSBonjourServices` entries, verify). |
| `BackgroundWork` | N/A. |
| `LauncherIntegration` | N/A (receiver idle screen only). |
| `InputModel` | The phone is the remote. TV remote keys through the media session on Google TV receivers. |
| `A11yBridge` | Captions styled on the receiver from the sender's caption style (`TextTrackStyle` built from iOS `MediaAccessibility` or Android `CaptioningManager`). Sender accessibility comes from the phone app. |
| `Notifications` | N/A. |
| `CastHandoff` | This surface *is* the target. Sender side: Cast button in the same place on every screen, mini controller, expanded controller ([context-of-use.md §1.8](../../research/surfaces/context-of-use.md)). |
| `Entitlements` | N/A. |
| `TelemetrySink` | Errors and the receiver capability report go into the server's session log with reason codes (`SRV-061`). No third-party analytics. |
| `Lifecycle` | Idle screen with no sender attached; idle timeout per Cast rules (verify); on sender disconnect keep playing and keep reporting progress; on stop, report final position. |

## 6. Playback specifics

The receiver forces the server to produce **"web-safe" variants**, a central server job, not an edge case ([google-amazon.md, cross-surface implication 4](../../research/surfaces/google-amazon.md)).

| Topic | Receiver rule | Server action |
|---|---|---|
| Containers | MP4, WebM, MP2T (**no HEVC in TS**), MP3, OGG, WAV. **No MKV.** | Remux MKV → fMP4 HLS (`SRV-074`) or MP4. |
| Video | Per §2 table and `canDisplayType`. | Direct stream when codecs match; transcode only when not. |
| Dolby Vision | **Profile 5 in MP4 only** (e.g. `dvhe.05.06`), tested with `canDisplayType`. | P8.1 and P7: send the HDR10 base (P7 → 8.1 first, `SRV-081`); P5 only to receivers that report it. |
| HDR10/HLG | Per receiver; HDR output on CCwGTV and Streamer is unconfirmed (verify). | Tone-map to SDR when not reported (`SRV-077`). |
| Audio | AC-3/E-AC-3 passthrough; Atmos flagged by `IS_DOLBY_ATMOS_SUPPORTED`. No TrueHD/DTS. | Pick the E-AC-3 track or transcode to E-AC-3/AAC (`SRV-079`). |
| Subtitles | **WebVTT, TTML, CEA-608/708 only**, with CORS. **No ASS or PGS.** | Convert text to WebVTT; burn in image subtitles on request (`SRV-224` web-safe variant, `SRV-225` burn-in). |
| Auth | URL in `LOAD`; custom headers possible via CAF request handlers, but keep one model with AirPlay. | Signed short-lived URLs (`SRV-223`). |

**Sender behaviour:** when a session starts mid-play, the sender hands over at the current position; when it ends, the sender offers to resume locally at the receiver's last position.

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 to GP-6 | **N/A** on the receiver | Happen on the sender. |
| GP-7 Start playback | **Reduced** | Remux or transcode is common; DV only P5 MP4; no lossless audio. The sender says why ("Playing a converted stream for Chromecast"). |
| GP-8 Watching | **Adapted** (controls on the phone) · **Reduced** (styled/image subtitles) | ASS simplified to WebVTT; PGS burned in; stream panel shown on the sender, not the TV. |
| GP-9 Finish | **Adapted** | Up next via the Cast queue; progress saved by the receiver directly. |
| GP-10 Continue elsewhere | **Full** | Position carries over both ways. |

When Cast Connect launches our Android TV app, parity is that of [android-tv.md §7](android-tv.md), not this table.

## 8. Surface-specific features

- Capability report from the receiver to the core, so the server prepares the lightest stream that plays.
- Direct progress reporting from receiver to server with a scoped token.
- Idle and loading screens in our visual language.
- Versioned sender ↔ receiver message contract.

## 9. Performance & resource budgets

| Metric | Budget |
|---|---|
| Receiver bundle (HTML + JS + CSS, gzipped, excluding the CAF SDK) | ≤ 150 KB (new) |
| Cast button → receiver loaded and first frame (LAN, direct stream) | ≤ 5 s on CCwGTV HD (new) |
| Seek on receiver | ≤ 1.5 s (new) |
| Memory on Chromecast 3rd gen | Stay within CAF guidance (verify number) |
| Position drift between sender UI and receiver | ≤ 1 s |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| **No receiver ticket exists**; `AND-096` and `APL-093` depend on "WEB cast receiver" that nobody owns | Medium (planning gap) | `WEB-100`–`WEB-102` below. |
| Self-signed LAN TLS rejected; HTTP may be mixed content | Medium | A6 DNS + TLS default; spike `WEB-099`. |
| No MKV/ASS/PGS → more server remux and subtitle work | Medium | `SRV-224`, `SRV-225`; server capacity planning. |
| Receiver URL depends on our hosting | Low | Static hosting, no user data; status page; document self-registration option. |
| Cast-enabled TVs vary widely | Low–Medium | `canDisplayType` probes; lab TV; user reports via diagnostics. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/03-web-and-tv-web.md](../../plans/03-web-and-tv-web.md), [backlog/web.md](../../backlog/web.md) | Add the custom Web Receiver as a web-team deliverable; none exists today | [google-amazon.md §4.8](../../research/surfaces/google-amazon.md) |
| `AND-096`, `APL-093` | Depend on `WEB-100` instead of the placeholder "WEB cast receiver" | Same |
| `AND-097` | Answered: Cast Connect in the TV app (`AND-137`) | TV-CT Tier 2 ([google-amazon.md §3.7](../../research/surfaces/google-amazon.md)) |
| [plans/01-server.md](../../plans/01-server.md) | Cast-safe output profile (fMP4/MP4, WebVTT, no TrueHD/DTS), CORS on media endpoints, scoped session tokens | Receiver limits |
| plans/06 §6.8, plans/05 §6.8 trust-on-first-use | Keep for API calls from our apps; not usable for Cast media | Receivers reject self-signed certs |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| WEB-100 | Build the custom Cast Web Receiver (CAF v3) | feature | P1 | 3 | M | WEB-098, SRV-223 | J13, D1 | HLS fMP4 and MP4 from our server play on Streamer, CCwGTV and Chromecast 3rd gen with WebVTT subtitles; idle screen shown with no sender. |
| WEB-101 | Receiver capability report via canDisplayType sent to the core | feature | P1 | 3 | S | WEB-100, CORE-040 | D1, D2 | Report lists video codecs/HDR, DV P5, AC-3/E-AC-3 and Atmos flags; server decision uses it; report appears in diagnostics. |
| WEB-098 | Register Cast application ID and host the receiver | infra | P1 | 2 | S | — | — | App ID registered; receiver served over HTTPS from a versioned static URL; lab devices registered for testing. |
| WEB-102 | Receiver reports progress to the server with a scoped session token | feature | P1 | 3 | S | SRV-226, WEB-100 | A5, GP-9 | With the sender asleep, progress is saved every 10 s and on stop; token cannot be used outside that session. |
| WEB-099 | Spike: Cast media over A6 TLS, self-signed TLS and plain HTTP on LAN | spike | P1 | 2 | S | SRV-121 | A6 | Written result per receiver model; default LAN route chosen. |
| SRV-226 | Scoped short-lived playback-session token for receivers | feature | P1 | 3 | S | SRV-035, SRV-221 | A7 | Token allows progress and segment access for one session only and expires with it. |
| SRV-227 | CORS headers on manifests, segments and subtitles | feature | P1 | 3 | S | SRV-074 | — | Cast receiver loads media and WebVTT cross-origin; only the registered receiver origin is allowed. |
| WEB-103 | Design: receiver idle, loading and error screens | design | P2 | 3 | S | WEB-100 | D4 | Screens use design-system tokens and pass the Cast design checklist items for receivers. |

## 13. Phase/milestone placement

| Phase | Cast milestone |
|---|---|
| 2 | App ID and hosting (`WEB-098`); TLS spike (`WEB-099`); signed URLs (`SRV-223`) land with the TV beta. |
| 3 | **Receiver and senders in the phone betas** (`WEB-100`, `WEB-101`, `WEB-102`, `AND-096`, `APL-093`); Cast Connect in the TV app (`AND-137`). |
| 5 | Cast design checklist review; 1.0. |
| 6 | Optional Chrome web sender (`WEB-110`, web.md). |
