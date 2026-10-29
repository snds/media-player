# Core 04 — Identity, pairing and networking

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Extends [plans/02 §5.6](../../plans/02-shared-core.md), [plans/01 §5.8–5.9](../../plans/01-server.md) and [plans/08](../../plans/08-cloud-services.md). Backlog: CORE-E03; SRV-024, SRV-030–039, SRV-120–126, SRV-180; CLD._

## 1. The answer first

A TV should find the server and join it **without anyone typing on the TV** ([context-of-use.md §2.2](../../research/surfaces/context-of-use.md)).
The order is: **found on the home network → approved from a phone or the admin console**; if that fails, **QR code + short code**; platform shortcuts where they exist.
A cloud account is never required (D10, A4).

The networking change in this set is **TLS by default on the LAN** (E9).
Three platforms now punish plain HTTP to a home IP: Vega blocks cleartext by default, Cast receivers reject self-signed certificates, and browsers block mixed content and are adding Local Network Access prompts ([google-amazon.md §7.6, §4.6](../../research/surfaces/google-amazon.md), [desktop-console-web-server.md §8.6](../../research/surfaces/desktop-console-web-server.md)).
So every server should, by default, get our DNS name and a real certificate (SRV-121) for LAN and remote use alike.

## 2. Discovery (GP-1)

### 2.1 Methods, in order

1. **Last known server** (instant, from settings).
2. **LAN discovery:** mDNS (`_<app>._tcp`) and SSDP, answered by the server (SRV-039). Target: found in ≤ 3 s with no internet (CORE-025).
3. **Cloud directory** for signed-in users (CORE-026), never blocking LAN use.
4. **QR from another device** ("Set up a server on a computer" / "I have one, add it").
5. **Typed address** — phones, desktops and web only; on TVs only as a last resort.

### 2.2 Per-surface constraints

| Surface | mDNS available? | Permission | Our approach | Source |
|---|---|---|---|---|
| `ios`, `ipados` | Yes | Local Network prompt; `NSBonjourServices` list; multicast entitlement may be needed (Account Holder only) | Explain before the prompt; Bonjour browse through `NetworkAccess` | [apple.md short answer 7, §1.6](../../research/surfaces/apple.md) |
| `tvos` | Yes | **None** | Browse at launch | [apple.md §3.6](../../research/surfaces/apple.md) |
| `macos` | Yes | Local Network prompt (macOS 15+) | Same as iOS | [apple.md §4.6](../../research/surfaces/apple.md) |
| `android-*`, `fire-os` | Yes (`NsdManager`) | **`ACCESS_LOCAL_NETWORK` runtime permission when targeting API 37**; TV picker UX untested | Request with a plain-words rationale; `NsdManager` first | [google-amazon.md short answer 4, §3.6](../../research/surfaces/google-amazon.md) |
| `webos`, `tizen` | No raw sockets from web apps | — | Cloud directory, QR pairing, typed address | [smart-tv.md §1.6, §2.6](../../research/surfaces/smart-tv.md) |
| `vega-os` | Not from the WebView; maybe via a Turbo Module (verify) | — | RN host discovery if possible; else directory/QR | [google-amazon.md §7.6](../../research/surfaces/google-amazon.md) |
| `web` | No | — | The web app is **served by the server itself**, so the URL *is* the server | [desktop-console-web-server.md §8.9](../../research/surfaces/desktop-console-web-server.md) |
| `windows`, `linux` | Yes | Firewall prompt only if we listen | OS mDNS / Avahi | [desktop-console-web-server.md §1.6, §2.6](../../research/surfaces/desktop-console-web-server.md) |
| Server in Docker | Needs host networking | — | Default compose file uses `network_mode: host` | [desktop-console-web-server.md §9.6](../../research/surfaces/desktop-console-web-server.md) |

The `discovery` crate holds the logic and the timeouts. Sockets and permission prompts go through the `NetworkAccess` adapter ([core/05](05-surface-adapter-contract.md)).

## 3. Pairing and sign-in (GP-2)

### 3.1 Flows

| Flow | Who uses it | How |
|---|---|---|
| **Local approval** (default on LAN) | TVs, new phones | Device announces itself to the server; admins and signed-in members of the household get "Living Room TV wants to join. Allow?" on their phone or in the admin console (SRV-039). No code. |
| **Device code + QR** (universal fallback) | Any TV, remote setups | OAuth Device Authorization Grant (RFC 8628) (SRV-033, CORE-023). Short code without look-alike characters, visible countdown, "new code". QR encodes the verification URL with the code filled in; the user confirms the code matches ([context-of-use.md §2.2](../../research/surfaces/context-of-use.md)). |
| **Platform shortcuts** | Apple TV, Android TV | "Sign in with Apple Device" style prompts and Continuity Keyboard on tvOS; Android TV phone prompts (verify current Google API). Used to speed up, never required. |
| **Passkeys / OIDC / password** | Phones, desktops, web | WebAuthn (SRV-031), OIDC with the owner's identity provider (SRV-034), password fallback with lockout (SRV-032). |
| **Unattended device (R7)** | Kiosks, kids' room TVs | Device bound to one profile with a revocable device token; no person signs in. |
| **Invite link** | Remote friends (R5) | Link opens the app or the web; guest account scoped by policy (plans/08 invites). |

**Rule:** never ask for passwords, server addresses or email on a TV keyboard if any other route exists ([context-of-use.md §2.5](../../research/surfaces/context-of-use.md)).

### 3.2 Tokens

- Short-lived access token + refresh token, per device, revocable from the admin console (SRV-035).
- Stored only through `SecureStore` (Keychain, Android Keystore-backed storage, OS credential store) (CORE-024).
- **Never** accepted in URLs for API calls. Emby and Jellyfin tokens never expire and are accepted in URLs, a flaw we avoid ([decompile summary, flaws](../../research/teardown/decompile/00-summary.md)).
- **Media URLs are the one exception, done safely:** signed, short-lived, bound to the session and device, and limited to the media path (SRV-223). AirPlay receivers don't reliably get custom headers, and Cast receivers fetch URLs on their own ([apple.md §7.1](../../research/surfaces/apple.md), [google-amazon.md §4.6](../../research/surfaces/google-amazon.md)).

## 4. Connections and TLS (E9)

### 4.1 The ladder (A6, unchanged order)

`connect` tries: last-known good route → LAN direct → public direct (port mapping + our DNS name + TLS) → iroh QUIC hole punching → relay. It records which route worked and why the others failed, for J12 diagnostics (CORE-027/028).

### 4.2 TLS on the LAN, by default

| Option | What it is | Works on | Breaks on |
|---|---|---|---|
| **A. Our DNS name + Let's Encrypt via DNS-01 helper** (default) | `<server-id>.<our-domain>` resolves to the LAN IP for local clients and the public route for remote; real certificate | Everything, including Cast, Vega, browsers on HTTPS pages | Needs the optional cloud helper once and on renewal (plans/08); DNS rebinding protection on some routers can block private-IP answers (verify) |
| B. Plain HTTP on LAN | `http://192.168.x.x` | Native apps; packaged TV web apps (verify per OS) | Vega (cleartext blocked unless allow-listed; raw IPs may be impossible), browsers on HTTPS, Cast, Android API 37 cleartext defaults (verify) |
| C. Self-signed with pinning | Server makes its own certificate; apps pin it at pairing | Native apps | Cast receivers, browsers, Vega WebView |
| D. Owner's reverse proxy / custom domain | Expert mode (SRV-124) | Everything | Setup effort |

**Recommendation:** A by default, offered during setup with a one-line explanation; B and C remain for owners who decline the cloud helper. The core and the admin console then say exactly what will not work ("Casting and the Fire TV app need secure connections. Turn on secure home connections?"). This keeps A4 ("cloud optional") true while being honest about the cost (open question 2 in [00 §10](../00-engineering-plan.md)).

### 4.3 What each surface needs

- **Native apps:** accept A, B, C. Prefer A when available.
- **Web:** served from the server over HTTPS (A or D) so the page and API share an origin; avoids mixed content and Local Network Access prompts.
- **TV web:** A or B (packaged apps are file-origin, so B may work; verify per OS).
- **Vega:** A, or a domain allow-listed in `manifest.toml` (static list, so only our domain works) ([google-amazon.md §7.6](../../research/surfaces/google-amazon.md)).
- **Cast receiver:** A only (verify self-signed rejection) ([google-amazon.md §4.6](../../research/surfaces/google-amazon.md)).

## 5. Profiles and who's watching (GP-3)

- Profiles, PINs and child policy are server data (SRV-030, SRV-037); the `profiles` crate enforces the same rules on the client for instant UI.
- Rules from the research ([context-of-use.md §2.1, §2.6](../../research/surfaces/context-of-use.md)):
  1. TV opens straight to the **last profile's home**, with a focusable avatar; "ask who's watching on launch" is a per-device setting (default on for 3+ profiles, to be tested).
  2. Map the **OS user** to our profile when the platform reports one (tvOS users, Google TV profiles) through `Lifecycle`, but never rely only on it — tvOS 26.4+ reportedly broke the user-switch signal (verify).
  3. Leaving a child profile always needs the PIN; child profiles never show adult avatars without the PIN gate.
  4. Phones skip the picker (personal device); switching lives in settings.
- Search, artwork and rails obey the child ceiling in the core, so no surface can leak mature artwork into a child's home.

## 6. Server-feature negotiation

On connect, the core reads `/.well-known/server` (SRV-024): server ID, API versions supported (current and previous, SRV-025), enabled modules, owner policy summary, decision rules version, TLS name. This feeds `flags` (core/01 §7.1) and the ABI rules (core/01 §8.2).

## 7. Phone-as-remote, take-over and casting (GP-10)

### 7.1 Between our own apps (preferred)

"Play on Living Room TV" does **not** use Cast. It hands the session to our TV app, which plays with its full engine; the phone becomes a remote ([context-of-use.md §1.8](../../research/surfaces/context-of-use.md), J13).

- **Transport:** the server's WebSocket session channel (SRV-022, SRV-023). On the LAN, an optional direct WebSocket to the TV app is a later optimisation (assumption).
- **Messages:** `Play{item, position, tracks}`, `Pause`, `Seek`, `SetTrack`, `Key{up|down|left|right|ok|back}`, `Text{string}` (types into the focused TV field), `TakeOver{session}`, `StateUpdate{player_view_state_summary}`.
- **Latency target:** < 100 ms from tap to focus move on the home network ([context-of-use.md §2.4](../../research/surfaces/context-of-use.md)); handoff resumes on the target in ≤ 3 s (CORE-065).
- **Take-over:** the TV's player state machine accepts a `TakeOver`, the sender's session stops cleanly with final progress, and Continue Watching never shows two positions.
- **Security:** only devices signed into the same household, and only profiles with access, can target a device. Guests cannot drive household TVs unless the owner allows it.

### 7.2 Cast and AirPlay (fallbacks for TVs without our app)

- **Cast:** the sender sends a signed media URL (SRV-223) chosen by a decision made with the receiver's capabilities (`canDisplayType` probe in our Web Receiver, WEB-100). Android TV devices can launch our native TV app through **Cast Connect** instead (a TV quality Tier 2 criterion) ([google-amazon.md §3.7, §4.2](../../research/surfaces/google-amazon.md)).
- **AirPlay:** `AVPlayerEngine` hands the URL to the receiver; custom-pipeline content cannot AirPlay as video, so the core routes AirPlay sessions through `avplayer` and server HLS ([apple.md §7.1](../../research/surfaces/apple.md)).
- **Progress from receivers:** the server mints a **session-scoped token** (one item, one session, short expiry, progress-write only) when a cast or AirPlay session starts. The Cast receiver reports progress directly to the server with it; for AirPlay the server combines segment requests with the sender's reports. See SRV-226 in [surfaces/cast-receiver.md](../surfaces/cast-receiver.md). Receiver device classes are in [core/02 §2.4](02-playback-core.md).
- Both go through the `CastHandoff` adapter ([core/05](05-surface-adapter-contract.md)).

## 8. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Owners decline the DNS helper | Vega, Cast and HTTPS web degrade | Clear in-product explanation; option D for experts; B/C for native apps |
| Router DNS-rebind protection blocks private-IP answers (verify) | Option A fails at home | Detect in setup; fall back to the LAN IP with pinned certificate for native apps |
| Android API 37 local-network permission denied | No discovery on Android | QR / directory / typed address paths; explain the permission again from settings |
| tvOS user-switch signal unreliable | Wrong profile on shared Apple TV | Avatar always visible; "ask on launch" option |
| Remote protocol abuse on shared networks | Unwanted control of a TV | Household-scoped authorisation; per-device approval |

## 9. Changes to existing plans

- [plans/01 §5.9](../../plans/01-server.md) and [plans/08](../../plans/08-cloud-services.md): DNS-01 helper offered at setup as the default LAN TLS path; still optional.
- [plans/01 §5.8](../../plans/01-server.md): signed short-lived media URLs (SRV-223).
- [plans/06 §6.5](../../plans/06-android.md): Cast Connect planned for Android TV (resolves AND-097 in favour).
- CORE-025: platform hooks for iOS Local Network, multicast entitlement and Android `ACCESS_LOCAL_NETWORK` via `NetworkAccess`.

## 10. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-122 | Local-network permission hooks in `NetworkAccess` (iOS, macOS, Android API 37) | feature | P0 | 2 | S | CORE-025 | J3, D10 | Discovery explains and requests permission on each platform; denial falls back to QR/directory with a plain message. |
| CORE-123 | TLS mode detection and "what won't work" messages | feature | P0 | 1 | S | SRV-121 | E9, D11 | Core reports TLS mode per server; admin and member copy lists affected surfaces when option A is off. |
| CORE-124 | Remote-control and take-over protocol in `remote` crate | feature | P0 | 3 | M | SRV-023, CORE-110 | J13 | Phone drives TV focus in < 100 ms on LAN; take-over resumes in ≤ 3 s with one Continue Watching position. |
| CORE-125 | OS-user → profile mapping via `Lifecycle` (tvOS, Google TV) | feature | P1 | 2 | S | SRV-030 | J4, J10 | Switching the OS user switches profile silently; when the signal is missing, the avatar flow still works. |
| SRV-228 | Setup step: offer secure home connections (DNS helper) with plain explanation | feature | P0 | 1 | S | SRV-121, SRV-141 | E9, J1 | Setup wizard offers option A, explains B/C trade-offs, and records the choice. |
