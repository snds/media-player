# Server threat model (SRV-006)

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Written 2026-11-04, before any product code exists. Every rating is judgement, not measurement. Nothing here has been tested, because there's nothing to test yet._
_Ticket: [SRV-006](../backlog/server.md). Inputs: [plan 01](../plans/01-server.md), [core/04](core/04-identity-pairing-networking.md), [plan 08](../plans/08-cloud-services.md), [experience/05](../experience/05-roles-and-server-journeys.md). Whole-system version: [PGM-030](../backlog/program.md)._

## 1. The answer first

The plan is sound on the main points: passkeys, short-lived tokens, scoped plugin tokens and TLS. The biggest risks are in the gaps between tickets, and these six need a design change before Phase 1 code:

1. **Whoever reaches a new server first can become its owner.** The wizard can be opened from any device on the LAN, and no ticket proves that person is the owner (SET-1).
2. **A shared TV code can be turned against the owner.** An attacker can send someone a QR code for the attacker's own TV, and one tap grants access (TOK-5).
3. **Backups hold the server's keys, and no ticket encrypts them** (TOK-9).
4. **Failed sign-ins can lock the owner out.** Ten bad passwords lock for 15 minutes, and anyone on the internet can repeat that forever (TOK-10).
5. **Our cloud DNS helper could obtain a valid certificate for any user's server** if it's compromised (RA-4).
6. **A WebAssembly plugin inside the server process still shares that process.** The plan says plugins never load into it, and SRV-130 hasn't settled how that holds for the sandbox (PLG-1).

## 2. Scope

**In scope:** remote access, invites, plugins and tokens, as SRV-006 asks. First-run setup is included, because it decides who holds the first token.

**Out of scope here:** the wider system, including apps and cloud internals, belongs to [PGM-030](../backlog/program.md). §8 lists nearby risks to hand over.

### What we protect

| Asset | Why it matters |
|---|---|
| Owner and admin control | Full control of users, folders and remote access |
| Server identity keys | Whoever holds them can impersonate the server |
| Tokens and passkey records | They grant access without a password |
| Household data: who watched what, names, library contents | Private, and it's the promise behind A12 and D17 |
| Media files | Not ours, but we mustn't leak or damage them |
| The host machine and LAN | The server sits inside a home network, next to other devices |
| Child safety limits | A failure here is a real harm to the family |
| Our domain and relay | If they're abused, every household suffers |

### Who might attack

| Attacker | What they can do |
|---|---|
| Internet scanner | Finds exposed servers and tries common attacks at scale |
| Someone on the LAN | A visitor, a compromised smart device, or a shared-housing neighbour |
| Curious guest or child | Has a valid account and wants more than it allows |
| Person with a forwarded invite | Has a real link that wasn't meant for them |
| Phisher | Sends convincing links and QR codes |
| Malicious or compromised plugin author | Runs code on the server, with the owner's consent |
| Attacker inside our cloud | Controls DNS, relay or smart links for every user |
| Thief | Holds a stolen TV, phone, backup disk or printed recovery kit |

### Trust boundaries

```mermaid
flowchart LR
  I[Internet] -->|port map + TLS| S[Server process]
  R[Relay: sees encrypted packets] -->|iroh QUIC| S
  L[LAN devices] -->|HTTPS or HTTP| S
  C[Our cloud: DNS, smart links] -.->|DNS-01, optional| S
  S -->|child process| F[FFmpeg and probes]
  S -->|sandbox| P[Plugins]
  S --> D[(DB, keys, backups)]
  F --> M[Media files: untrusted input]
  P -->|allow-listed hosts| I
```

**Rating key.** Risk combines how likely and how bad, in my judgement: High, Medium or Low. **Have** means a ticket covers it. **Gap** means no ticket covers it today, and §11 proposes tickets for the main gaps.

## 3. First-run setup

| ID | Threat | Risk | Have | Gap and proposed fix |
|---|---|---|---|---|
| SET-1 | **Owner takeover.** An unclaimed server accepts the first person who finishes step 2. [Plan 01 §4.2](../plans/01-server.md#42-key-screens-and-states) allows opening from another LAN PC or phone | High | — | Require a one-time setup code, shown only on the server's console, log or tray app. Refuse every API except setup until an owner exists |
| SET-2 | **Exposed before claimed.** A port mapping or relay opens before an owner exists | High | Step 5 comes after step 2 | Make the order a rule in code: no port map, relay or DNS request until an owner exists. Test it |
| SET-3 | **Password sent in clear.** [experience/05](../experience/05-roles-and-server-journeys.md) has the wizard fall back to a password over HTTP before the certificate exists | Medium | SRV-180 covers off-LAN only | Use the setup code to protect this step, or show a self-signed certificate's fingerprint. Prompt for a new password or passkey once HTTPS works |

## 4. Remote access

| ID | Threat | Risk | Have | Gap and proposed fix |
|---|---|---|---|---|
| RA-1 | **Internet attacks on an exposed server:** password guessing, parser bugs, API flaws | High | SRV-026 (rate limits per device, per address and per account, met 2026-11-08; an IPv6 address counts as its /64, SRV-262), SRV-032, SRV-180, SRV-183 | Ship without anonymous endpoints, other than sign-in, discovery and invite redemption. Keep a written list and test it |
| RA-2 | **Public list of servers.** Certificate Transparency, the public log of all issued certificates, will list every `<server-id>.<domain>` name. Scanners can read that list | Medium | — | Treat the name as public. Use a random server ID with no link to the owner. Rely on RA-1, not on hiding |
| RA-3 | **Certificate limits and shared-domain risks.** Let's Encrypt [allows 50 certificates per registered domain per 7 days](https://letsencrypt.org/docs/rate-limits/), so servers on one domain share that limit. Browsers also treat them as one site family for some cookie rules | Medium | CLD-020 | List our domain on the Public Suffix List, or request an override. This also helps keep one server's cookies away from another |
| RA-4 | **Cloud helper compromise.** Whoever controls our DNS can obtain a valid certificate for any user's name and point it elsewhere | High | Scoped TXT records ([plan 08](../plans/08-cloud-services.md)) | Native apps should also pin the server's key at pairing, so a valid certificate alone isn't enough. Scope each server's helper credential to its own name. Watch transparency logs. The web app can't pin, so that limit should be written down. **Draft decision T-1** |
| RA-5 | **Private address leak.** Public DNS answers reveal a home's LAN address for each server | Low | Accepted in core/04 option A | Say so in the setup consent text. A LAN address alone gives little, but it's still disclosure under D17 |
| RA-6 | **DNS rebinding.** A web page tricks a browser into calling the LAN server, as if from the same site | Medium | — | Check the `Host` header against known names. Use strict CORS (SRV-227) and no ambient cookies without CSRF defence |
| RA-7 | **"LAN means trusted" mistakes.** A proxy or a compromised device spoofs local status. `X-Forwarded-For` can be faked in reverse-proxy mode (SRV-124) | High | SRV-026: `X-Forwarded-For` is read only from a proxy listed in `server.trusted_proxies` (empty by default, set only in the file or environment), walking back past listed proxies only. Tests show a forged header changes no limit without a trusted proxy, and that a client can't prepend its own address through one. SRV-039 uses the address only to refuse: pairing requests from outside the local network are turned away. A LAN reverse proxy left out of `server.trusted_proxies` would make internet callers look local, so they could reach the queue (still limited, and still needing an admin) | Never grant access because of source address. Nothing does yet, so the rest holds until SRV-124 adds reverse-proxy mode |
| RA-8 | **Relay metadata.** [iroh's FAQ](https://www.iroh.computer/docs/faq) says relays can't read traffic, but they could infer who talks to whom and how many bytes until a direct path forms | Low | Plan 08 retention limits | Publish what the relay sees. Self-hosted relay (SRV-125). I took these claims from iroh's docs and haven't tested them |
| RA-9 | **Server impersonation over iroh.** A client connects to the wrong key, or a stolen key is used | Medium | [iroh identifies by Ed25519 key](https://docs.iroh.computer/concepts/endpoints) | Bind the key to the server record at pairing. Warn loudly if it changes. Define how a restore (SRV-171) and key rotation work |
| RA-10 | **Unwanted router changes.** UPnP opens a port the owner forgot about, or one stays open after uninstall | Low | SRV-120, DR-42 for QNAP | Use leases, remove on uninstall, and show the state in Overview |
| RA-11 | **Remote admin exposure.** The admin API has the same reach as the viewing API | Medium | Role checks | **Draft decision T-2:** require a fresh passkey or password check for sensitive admin actions when remote |
| RA-12 | **Relay abuse** to serve pirated files to the public | Medium | Caps and authenticated pairs ([plan 08](../plans/08-cloud-services.md)) | Counsel pending on takedown duties, because we run the relay. Goes with [PGM-015](../backlog/program.md) |

## 5. Invites and device pairing

| ID | Threat | Risk | Have | Gap and proposed fix |
|---|---|---|---|---|
| INV-1 | **Guessing codes.** Plan 01 offers a link, a QR code and a short code | High | SRV-026: device codes are limited per address (starting and polling, 60 a minute) and per account (looking up, approving, denying, 30 a minute), on top of the lockout after wrong codes | Links carry at least 128 random bits. The short code needs strict limits: minutes-long life, rate limits per address and per server. [RFC 8628 §5.1](https://www.rfc-editor.org/rfc/rfc8628.html) gives the arithmetic |
| INV-2 | **Forwarded links.** The share sheet puts links in group chats | High | Expiry and revoke (SRV-243) | **Draft decision T-3:** one use by default, 7-day expiry, the owner gets a notice on use, and an optional "approve each join" |
| INV-3 | **Link previews use the invite.** Chat apps fetch links automatically | Medium | — | Opening with GET changes nothing. Redeeming takes a POST after a person acts. Test with a fake preview bot |
| INV-4 | **Our cloud and logs see the secret.** `go.<domain>/i/<code>` puts the secret in our logs, in referrers and in deferred deep links (CLD-057) | Medium | Plan 08 stores code → server mapping | Split it: a public lookup ID in the path and the secret in the URL fragment, which browsers don't send to servers. Check this works with CLD-055 and CLD-057 |
| INV-5 | **Rights escalation.** A guest changes limits at redeem, or an invited guest invites others | High | SRV-036 policy module | Limits live server-side on the invite, and the client sends only the secret. Tests prove a guest can't invite, pair beyond scope or reach another library |
| INV-6 | **Phishing on our domain.** An attacker runs a server and sends a `go.` link. Our page then shows their chosen server name and asks for a password on their server | Medium | — | Treat server names as untrusted text. Show clearly that the person is joining someone else's server. Prefer passkeys, because they're tied to the site |
| INV-7 | **Revoke doesn't remove access.** A revoked invite leaves its account and tokens alive | Medium | SRV-243 "revoke" is unclear | Define it. Revoking an unused invite kills the invite. Removing a guest kills tokens within SRV-035's 60 seconds |
| INV-8 | **Probing by state.** Messages for expired, used and revoked reveal that a code once existed, and show the owner's name | Low | experience/05 copy | Fine for long link secrets. For short codes, return one generic message |
| INV-9 | **Rogue "TV" in the approval queue.** [Local approval](core/04-identity-pairing-networking.md#31-flows) has no code, so a LAN device can name itself "Living Room TV" | High | SRV-039, DR-36. Since 2026-11-08 the server side is built: the device shows its short code and the queue shows the same code beside `same_name_count` (other devices and waiting requests with that name). Only loopback, private and link-local addresses may ask, and only while `discovery.advertise` is on. Limits: `limits.pairing_requests_per_address` a window, 3 waiting per address, 20 in all. Only owners and admins see or answer it. Tests: `crates/api/tests/lan_pairing.rs`. The browser app's admin screen (WEB-039) shows the code, says to approve only a device you can see showing it, and warns when `same_name_count` is above 0. Not done: notifications, a real network | Show a short code on both screens, or show device details and warn on duplicate names. Rate-limit the queue. Never allow from the internet. Silent notification storms must not train people to tap Allow |
| INV-10 | **Fake server on the LAN.** A device answers mDNS as our server and collects first-time sign-ins | Medium | — | Show the server name and key fingerprint at first pairing. Native clients keep that key afterwards (see RA-4) |

## 6. Plugins

| ID | Threat | Risk | Have | Gap and proposed fix |
|---|---|---|---|---|
| PLG-1 | **Sandbox escape.** A bug in the runtime gives plugin code the server's powers. Extism's host normally runs inside the app that embeds it | High | SRV-130 | **Draft decision T-4:** run all plugins in a separate low-privilege host process. It matches the acceptance wording, "never load into the server process". Keep Wasmtime current under SRV-222 |
| PLG-2 | **Data leak through an allowed host.** A plugin sends anything it can read to a host it's allowed to reach | High | Manifest, "Cannot see users" copy | Scopes must limit what the plugin can read in the first place. A host allow-list can't stop this |
| PLG-3 | **Reaching the LAN.** A plugin aimed at a router or the cloud metadata address. [Extism checks the URL against an allow-list](https://docs.rs/crate/extism/latest/source/src/pdk.rs), and a host name can later resolve to a private address | High | Allow-list | Deny private address ranges after DNS resolution, in a host function or proxy we own. I didn't test what Extism does by default, so test it |
| PLG-4 | **Malicious update.** A trusted plugin turns bad, or an author's key is stolen | High | SRV-132 | Revocation list, version pinning, rollback. Any new permission needs the owner's consent again. Define who signs, and how we rotate our key |
| PLG-5 | **Talked into unsigned code.** A guide tells owners to install a "free movies" plugin | Medium | Typed confirmation (SRV-132) | Keep the typed step, and add permission limits for unsigned plugins. Policy from PGM-015 |
| PLG-6 | **Auth plugins.** SRV-131 lists "auth" as a plugin type. A sandbox doesn't help when the plugin's job is to say who someone is | High | SRV-131 | **Draft decision T-5:** leave auth out of plugin types for 1.0. OIDC (SRV-034) already serves this need |
| PLG-7 | **Poisoned output.** A metadata plugin returns script in a title, a path in a subtitle name, or a huge response | Medium | — | Validate against a schema, cap sizes, escape text in every client, and let the server pick all file paths (SRV-103) |
| PLG-8 | **Resource abuse.** Busy loops, memory, disk | Medium | [Extism limits memory, time and response size](https://ocaml.org/p/extism-manifest/latest/doc/Extism_manifest/index.html), and SRV-130 tests them | Add a storage quota and a host-call budget. Pause on repeated failure, as experience/05 S10 says |
| PLG-9 | **Plugin tokens spread.** A scoped token leaks through plugin logs or an out-of-process plugin's disk | Medium | SRV-221 | Redact logs, set expiry and rotate tokens. A child's policy limits still apply. **Built in SRV-221:** a test checks no log line holds any part of a scoped token's secret; tokens expire; a token on a child's profile gets the child's libraries, ceiling and hours. Rotating means making a new token and revoking the old one; nothing rotates by itself yet |
| PLG-10 | **Secrets visible to plugins.** Provider keys such as a TMDB key sit in settings | Medium | — | Give each plugin only its own secrets, and have the host attach them to requests where possible |

## 7. Tokens and sign-in

| ID | Threat | Risk | Have | Gap and proposed fix |
|---|---|---|---|---|
| TOK-1 | **Tokens in URLs and logs.** Browsers can't set headers on a WebSocket, which creates pressure to put tokens in the URL (SRV-022) | High | Core/04 rule, SRV-014 | Use a short one-time ticket to open a WebSocket. Add a log test for it |
| TOK-2 | **Signed media URL leaks.** A URL works for anyone holding it, in history, proxy logs or a chat. SRV-223 says "bound to session and device", but a Cast or AirPlay receiver is another device fetching it | Medium | SRV-223 (built 2026-11-07), SRV-227 | Define the binding as session, issuing device, item and path prefix, and don't bind to the fetcher's address. Keep life short, but long enough for a paused film: renew per playlist or by sliding window. Ending a session kills its URLs. **Built in SRV-223:** an HMAC link names one session (all its routes, direct play's file included since SRV-290), and the device that started it, and works for 4 hours. It isn't bound to the fetcher's address. Each request looks the device up again, so signing it out or disabling its account ends the link at once, and a stopped or idle session's links answer 404. There's no renewal, because a session idle for 10 minutes goes anyway. Since SRV-291 a request with a link is also held to the device's profile's rating ceiling, checked again on every request, so a ceiling lowered mid-film ends what the link can fetch. Keys live in memory and a restart ends every link |
| TOK-3 | **Stolen refresh token.** Theft from a device, or from a browser | High | SRV-035, CORE-024 SecureStore | Rotate on each use, and revoke the whole family if an old one comes back, as [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html) advises. **SecureStore has no web version:** the web app needs `HttpOnly`, `Secure`, `SameSite` cookies plus CSRF defence (WEB-105). **Server half built 2026-11-07:** a browser that sends `X-Token-Transport` gets its refresh token only as `mp_refresh`, `HttpOnly; Secure; SameSite=Strict`, sent only to the refresh and sign-out paths. Those read it only with the same header, from this origin (`Sec-Fetch-Site: same-origin` or `Origin` matching `Host`). Rotation and reuse detection are the same as for a body token. A shared-computer choice gives a cookie that ends with the browser. The access token is never a cookie, so other routes need no CSRF defence. **The web app uses it (WEB-105, 2026-11-07):** the browser app asks for the cookie on sign-in, refresh and sign-out, keeps the access token in memory only, and refuses any answer that carries a refresh token. Nothing about the sign-in is in sessionStorage, localStorage or IndexedDB, and the earlier stopgap's sessionStorage copy is deleted on load. All tabs share the cookie, so every swap holds one site-wide Web Lock: two tabs never send the same refresh token, which reuse detection would treat as theft. The end-to-end test in headless Chromium sees the cookie `HttpOnly` and out of reach of `document.cookie`, and no refresh or access token in any storage. Left open: a cross-site scripting bug can still use the access token for up to 15 minutes, or ask for a swap while the page is open, but can't carry the refresh token away |
| TOK-4 | **Slow revocation.** SRV-035 requires failure within 60 seconds | Medium | SRV-035 | **Draft decision T-6:** opaque tokens looked up in the database, stored as hashes. It's one server, so we don't need self-contained tokens such as JWTs, and revocation becomes immediate. The one exception is a running `stream.mkv`, which is a single request: it rechecks every 30 seconds and is cut then (SRV-273) |
| TOK-5 | **Device-code phishing.** [RFC 8628 §5.4](https://www.rfc-editor.org/rfc/rfc8628.html) describes it: an attacker starts pairing and sends the QR to someone, who approves it. A QR with the code filled in makes this easier. [Core/04](core/04-identity-pairing-networking.md#31-flows) relies on the user comparing codes, which only helps if the TV is in front of them | High | SRV-033 | The approval screen names the device and says "only approve a device you can see in front of you". Warn or block when the requester isn't on the same network. Notify the owner, limit scope to one profile, and allow easy undo |
| TOK-6 | **Stolen unattended device.** R7 tokens never need a person | Medium | SRV-035, core/04 §3.1 | Bind to one profile with no admin rights, show last-seen, and make revocation one tap |
| TOK-7 | **Automation token leaks.** R8 tokens end up in scripts and repos | Medium | SRV-221 | Use a recognisable prefix so scanners catch it, store only hashes, set default expiry, and log each use. **Built in SRV-221 (2026-11-08):** the secret starts `mps_` and is shown once; only its SHA-256 is stored; a token lasts 90 days unless asked, a year at most. Making and revoking one go in the audit log, and anything it changes is logged with its ID as the device. **Not yet:** each use isn't logged, only when it was last used |
| TOK-8 | **Receiver token misuse.** SRV-226 tokens sit in a device we don't fully control | Low | SRV-226 | Already narrow. Test that it can't read anything other than its session |
| TOK-9 | **Backup theft.** SRV-170 backs up the database, config and **keys** to a local path or network share. Anyone who copies it can impersonate the server | High | — | **Draft decision T-7:** encrypt backups by default, with a key derived from the recovery kit. Restore must not work without it |
| TOK-10 | **Lockout as attack.** SRV-032 locks after 10 failures for 15 minutes, per account, and tells the owner each time | High | SRV-032 | Throttle by address and by account together. Passkey sign-in stays open during a password lock. Group notices so they don't become spam. Amend SRV-032 |
| TOK-11 | **Recovery kit theft.** SRV-172 says the kit alone regains access | Medium | SRV-172 | Show the printing warning, allow replacing the kit, notify on use, and throttle attempts |
| TOK-12 | **PINs treated as passwords.** A profile PIN is short, and core/04 §5 also enforces it on the client | Medium | SRV-037, SRV-036 | The server must enforce all limits, because client checks are for speed only. A child token has no right to mint an adult token without the PIN. Throttle PIN attempts |
| TOK-13 | **OIDC mistakes.** Wrong issuer, missing PKCE or linking accounts by email | Medium | SRV-034 | Link on issuer plus subject only, and never by email. Use PKCE, state and nonce |
| TOK-14 | **Discovery reveals too much.** SRV-024 is unauthenticated, and [core/04 §6](core/04-identity-pairing-networking.md#6-server-feature-negotiation) adds modules and an "owner policy summary" | Medium | SRV-024 | Unauthenticated: identity, API versions, auth methods. Move policy and modules behind sign-in. Weigh exposing the exact version |
| TOK-15 | **Remote control abuse.** A device on a shared network drives a TV | Low | Core/04 §7.1 | Test that guests can't target household devices unless allowed. Since SRV-023: only devices of the same account can be controlled, so a guest's account can't; a child's profile controls only its own profile's devices. Tested in `server/crates/api/tests/remote_control.rs`. No owner setting lets a guest in yet |
| TOK-16 | **Forged supporter licence** ([plan 08](../plans/08-cloud-services.md), conditional) | Low | Ed25519 signed tokens | It must never affect free features. Only matters once DR-49 is settled |

## 8. Nearby risks to hand to PGM-030

- **Hostile media files.** Every file in a library is untrusted input to FFmpeg. Separate processes (spike finding, [SRV-248](../backlog/server.md)) limit a crash. Also consider running them without network access, as the spike's LGPL build did (`--disable-network`), with low privileges and a file allow-list. If we link FFmpeg into a helper, as SRV-249's options may need, keep that helper isolated.
- **Script in metadata.** Titles, filenames and subtitles reach the admin console. Script there could act as an admin. Use a strict Content Security Policy.
- **Path traversal.** The admin folder browser and file-serving routes must stay inside allowed paths, including through symlinks. Playback does this: the path is built on the server from the folder and the stored relative path, every symlink is resolved, and it has to stay inside the folder (`server/crates/api/src/media_files.rs`, SRV-060 and SRV-076, tested with `..` and with a symlink out). Someone with write access to the library could still swap a file for a symlink between that check and the open. Not handled, because they already hold the library. **The folder browser (SRV-040, 2026-11-08):** `GET /api/v1/admin/folders` is admin-only and lists folder names only, never files, and never hidden folders. It stays inside the browse roots: the `library.browse_roots` setting, which only the config file or the environment can set (not the admin API, so a stolen admin token can't widen it), or else the system's usual media places (`/mnt`, `/media`, `/srv` on Linux, `/Volumes` on macOS, every drive but the system's on Windows, and the media folders in the server account's home, never the home itself). A path with `..` is refused. A path outside the roots as written is refused before the disk is touched, so it can't be used to learn whether something exists. Then every link is resolved and the result must still be inside a root, so a link inside a root that leads out is refused, and such links are left out of listings (`crates/library/src/browse.rs`, tested with `..`, an outside path that exists and one that doesn't, a sibling with the same prefix, and a link out). Left open: an admin can still type any path into a library's folders, as before; the browser limits what can be listed, not what an admin may add. A link swapped in between the check and the listing is the same race as above.
- **Stored share passwords.** Network-share credentials need care in the database and in backups.
- **Our supply chain.** Installers, image signing and auto-update ([SRV-241](../backlog/server.md), [SRV-196](../backlog/server.md)).
- **Public demo server** ([SRV-236](../backlog/server.md)). Keep its accounts and data away from anything else of ours.
- **Migration importers.** Competitor databases and tokens are read during import ([SRV-173](../backlog/server.md)). Don't keep their tokens.

## 9. Decisions

Each is **Draft, awaits Sean**. The recommendation is mine.

| ID | Question | Recommendation |
|---|---|---|
| T-1 | Do native apps pin the server's key, on top of normal certificates? | Yes. It limits what a cloud compromise can do. The web app can't, so say so plainly |
| T-2 | Does remote admin need a fresh check? | Yes, for users, remote access, plugins, backup and ownership |
| T-3 | Invite defaults | One use, 7 days, owner notified, optional per-join approval |
| T-4 | Where do plugins run? | A separate low-privilege host process, for both WASM and native helpers |
| T-5 | Auth as a plugin type at 1.0? | No |
| T-6 | Token format | Opaque, hashed, looked up in the database |
| T-7 | Encrypted backups by default? | Yes |
| T-8 | Who reviews this model? | See below |

**T-8: review.** [SRV-006](../backlog/server.md) requires review by two engineers, and the team is Sean and Claude ([DR-47](../product/00-product-plan.md#120-decision-log)). So that acceptance can't be met as written. My recommendation is that Sean reviews it, a separate Claude session with only the code and plans reviews it independently, and the [outside audit](../backlog/program.md) covers it before 1.0. An outside reviewer sooner would be better if funds allow.

## 10. Conflicts with existing plans

| Where | Conflict |
|---|---|
| SRV-006 acceptance | "Two engineers" doesn't fit DR-47 (T-8) |
| SRV-130 vs [plan 01 §5.11](../plans/01-server.md#511-plugins) | "Never load into the server process" conflicts with an embedded WASM host, unless that host is its own process (T-4) |
| SRV-223 vs Cast and AirPlay | "Bound to session and device" needs a definition, because the receiver is a different device (TOK-2). SRV-223 took it as the device that started the session, not the one fetching |
| Core/04 §3.2 vs web | SecureStore doesn't exist on the web (TOK-3) |
| SRV-024 vs core/04 §6 | Unauthenticated endpoint vs "owner policy summary" (TOK-14) |
| SRV-032 | The lockout rule creates a denial-of-service route (TOK-10) |
| [Plan 01 §5.4](../plans/01-server.md#54-scanning-and-metadata) vs SRV-130 | "Providers are plugins", but TMDB ships in Phase 1 and the plugin host in Phase 5. Providers must be built-in until then |
| [SRV-131](../backlog/server.md) | Lists auth plugins (PLG-6, T-5) |

## 11. Proposed tickets

Not added to the backlog. IDs get assigned on import. Priorities are proposals.

| Title | Priority, phase | Threats | Acceptance |
|---|---|---|---|
| One-time setup code; API closed until an owner exists | P0, 1 | SET-1, SET-2, SET-3 | Without the code, no LAN device can create an owner; no port map or relay before an owner exists (tests) |
| Web session cookies with CSRF defence | P0, 1 | TOK-3 | No token is readable from script in the web app; CSRF test passes |
| Refresh token rotation with reuse detection | P0, 1 | TOK-3 | Replaying an old token revokes the family (test) |
| WebSocket sign-in by one-time ticket | P0, 1 | TOK-1 | No token appears in a WebSocket URL or log (test) |
| Host-header and proxy-trust rules | P0, 1 | RA-6, RA-7 | Rebinding test fails to reach the API; forged `X-Forwarded-For` has no effect without a configured proxy |
| Pairing safeguards: device-code warnings, approval-queue limits | P0, 1 | TOK-5, INV-9, INV-10 | Off-network approval shows a warning; queue is rate-limited; no internet approval |
| Invite secret handling: fragment secret, POST to redeem | P0, 1 | INV-1, INV-3, INV-4 | Preview bot test leaves invite unused; server and cloud logs contain no secret |
| Native pinning of the server key | P1, 2 | RA-4, RA-9 | App refuses a valid certificate from a changed key, with a clear message (if T-1 is accepted) |
| Public Suffix List entry for our domain | P0, 1 | RA-3 | Listed, or Let's Encrypt override granted, before the household alpha |
| Encrypted backups | P0, 4 | TOK-9 | A backup can't be restored or read without the recovery key (if T-7 is accepted) |
| Plugin egress proxy denying private addresses | P1, 5 | PLG-3 | A plugin can't reach RFC 1918, loopback or link-local addresses, including through DNS rebinding |
| Security regression test suite from this model | P0, 1 | All | Every "Have" and accepted fix above has a named test; CI runs them |
| Amend SRV-032 lockout, SRV-024 discovery fields, SRV-223 binding, SRV-131 types, SRV-006 reviewers | P0, 0 | TOK-2, TOK-10, TOK-14, PLG-6, T-8 | Backlog text matches Sean's decisions |

## 12. Not verified

- **iroh's behaviour.** Taken from its docs and FAQ. [SRV-008](../backlog/server.md) should test relay visibility.
- **Extism and Wasmtime.** I read manifest fields and one source file, as surfaced by search, and ran nothing. Default handling of private addresses is unknown.
- **Browser cookie behaviour under a shared domain, and the Public Suffix List's effect.** Let's Encrypt's page covers its rate limit. The cookie point comes from general knowledge, so check it before relying on it.
- **Whether RFC 9700's refresh token advice maps exactly to our clients.** I know it from general knowledge and didn't reread it for this draft.
- **Who is liable for relay abuse.** Counsel pending.
