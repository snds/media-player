# Surface plan: Fire TV on Fire OS (7, 8 and 14)

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `fire-os` · Tier 1 (declining reach) · Owner: Android team · Backlog prefix `AND`._
_**Same codebase as [android-tv.md](android-tv.md)**, built as the `amazon` variant of `app-tv`. This file records only the Amazon deltas. Anything not listed follows android-tv.md._
_Fire TV on **Vega OS** is a different surface (`vega-os`) with its own plan; it is not covered here._
_Reads with: [research/surfaces/google-amazon.md §6, §8, §9](../../research/surfaces/google-amazon.md), [plans/06-android.md](../../plans/06-android.md), [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md)._

## 1. Intent

**Fire TV owners get the same golden path as Google TV owners, on the same engine, with Amazon's remote, voice and home rows.**
Fire OS has no Google Play Services, so Cast, Engage and Play Billing are absent. The app must not feel weaker because of that: Continue Watching, voice search and hand-off still work, through Amazon's hooks and our own server.
The cheap Fire sticks (1 GB, no Dolby Vision) are a primary audience, so the "cheap TV" budgets apply here first.

**Who uses it.** Households that bought the cheapest good streaming stick. Many are less technical than Shield owners. Clear plain-language explanations matter more than the stream panel.

**Tier 1, declining.** Amazon will ship **no new Android-based Fire TV sticks**; every new stick runs Vega OS. Fire OS stays alive on existing sticks, on 2026 Fire TV sets (Fire OS 14) and through security updates to at least 2030 (verify Amazon source) ([google-amazon.md §6.1](../../research/surfaces/google-amazon.md)). It ships at 1.0 because it costs little on top of android-tv.

## 2. Targets

| Fire OS | Android base | Devices (examples) | Source |
|---|---|---|---|
| 7 | Android 9 (API 28) | Stick 3rd gen (2020), Stick Lite (2020), Cube 3rd gen (2022) | [google-amazon.md §6.1](../../research/surfaces/google-amazon.md) |
| 8 | Android 10/11 (API 29/30) | **Stick 4K Max 2nd gen (2023)**, **Stick 4K Plus (2025)**, many TVs | same |
| 14 | Android 12–14 (API 31–34) | 2026 Fire TV sets: Hisense U7, TCL QM64L, Onida 4K | same |
| 16 | Android 15/16 (API 35/36) | Listed in Amazon docs; no devices yet | same |

| Device | OS | SoC | RAM | DV | HDR10+ | AV1 |
|---|---|---|---|---|---|---|
| Stick 4K Max (2nd gen) | Fire OS 8 | MT8696T | 2 GB | Yes | Yes | Yes |
| Stick 4K Plus (2025) | Fire OS 8 | MT8696D | 2 GB | Yes | Yes | Yes |
| Stick 3rd gen | Fire OS 7 | MT8695D | 1 GB | No | Yes | No |
| Stick Lite | Fire OS 7 | MT8695D | 1 GB | No | Yes | No |

- **`minSdk` 28** covers every Fire OS 7+ device. Fire OS 6 (API 25) is a long tail we drop.
- **Lab devices:** Stick 4K Max 2nd gen (Fire OS 8, DV), Stick 3rd gen (Fire OS 7, 1 GB, no DV; the cheap reference here), and **a Fire OS 14 TV set** (new branch). Note: the 4K Max runs Fire OS 8; there is no "4K Max on Vega".
- **Fire tablets** (Fire OS 8, no HDR panels) run the *phone* app's `amazon` variant; see [android-mobile.md §8](android-mobile.md). Low priority.

## 3. Store & distribution

- **Amazon Appstore only.** Amazon closed the Appstore on non-Amazon Android devices on 20 Aug 2025 and ended Coins. It is now a Fire-device store ([google-amazon.md §8.1](../../research/surfaces/google-amazon.md)).
- **One listing for Fire OS and Vega.** The Vega binary goes into the same listing, and **the package name must match** across both ([google-amazon.md §7.7](../../research/surfaces/google-amazon.md)). So the application ID chosen in `AND-010` is binding for the `vega-os` surface too.
- **Account:** Amazon developer account, free (verify) (`AND-007`).
- **Review:** 3–10 working days by third-party report (verify). Fire TV test criteria: D-pad-navigable UI, landscape only, scales down to 480p, ≤ 4 GB installed, **no `android.permission.CAMERA`**, tested on a physical device; content that "facilitates" prohibited content is rejected ([google-amazon.md §8.2](../../research/surfaces/google-amazon.md)). Demo-server credentials in the submission notes (`SRV-236`).
- **Beta:** Amazon Live App Testing (`AND-119`).
- **Payments:** Amazon In-App Purchasing required for digital goods in Appstore apps (verify rule and share). Not relevant while free.
- **Privacy:** Amazon's own privacy and data-collection declaration (`AND-121`).
- **Piracy crackdown.** Since Oct 2025 Amazon, working with ACE (a studio anti-piracy group), blocks known piracy apps at install time on all Fire TVs, including sideloaded ones; some Fire TVs reportedly block all sideloading ([google-amazon.md §6.7](../../research/surfaces/google-amazon.md)). Legitimate media-server apps are not reported as targets (verify Jellyfin/Plex unaffected). Consequences: our listing copy and screenshots must stay clean, and **the `libre` sideload channel is not a reliable Fire TV route**. Fire TV users get the store build.

## 4. Tech stack & how the core links

- Same Kotlin/Compose for TV app, same Rust `.so` per ABI, same 32/64-bit + 16 KB alignment, same modules as [android-tv.md §4](android-tv.md).
- **`amazon` variant** of `app-tv`, built on the **`libre` dependency set** (no Play Services), plus Amazon-specific manifest entries and SDKs. The existing "no Play Services" check (`AND-022`) runs on this variant too.
- Use **Amazon's Fire OS port of Media3** where it helps (`AND-065`). Fire OS 14 docs push apps to move from ExoPlayer to Media3. Follow Amazon's Dolby integration guidelines.
- The core is identical. Only adapters differ (§5).

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Kotlin [`CoreAdapters.kt`](../../core/bindings/adapters/kotlin/CoreAdapters.kt), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

Rows not listed are the same as [android-tv.md §5](android-tv.md).

| Interface | Fire OS delta |
|---|---|
| `PlayerEngine` | Same engines; prefer Amazon's Media3 port on devices where the lab shows it fixes DV/passthrough (quirks table). |
| `DisplayCaps` | Same APIs. Fire OS 7/8 are below API 34, so the `getHdrCapabilities()` fallback is the main path here. Fire OS has its own "Match original frame rate" setting (behaviour on Fire OS 8: verify). |
| `AudioOutputCaps` | Fire OS 7/8 are below API 33 → HDMI audio-plug broadcast + Media3 `AudioCapabilities`. TrueHD/DTS-HD passthrough on sticks is limited; Atmos usually arrives as E-AC-3 JOC (verify in `AND-001`). |
| `MediaSession` | Media3 session; Alexa Voice Remote keys: D-pad, Back, Home, Menu, play/pause, FF/RW. |
| `NetworkAccess` | Normal Android networking. Fire OS 14 is API 34, below the API 37 local-network rule, but the rule triggers by **our** target SDK. Test whether Fire OS honours `ACCESS_LOCAL_NETWORK` when we target 37, and again when Fire OS 16 devices appear (verify, `AND-153`). |
| `LauncherIntegration` | **Fire TV recommendation rows and "Recents"** (`AND-102`), not Engage. Deep links into playback. No Engage or Watch Next on Fire OS. |
| `InputModel` | No number pad on the remote → PIN entry uses an on-screen D-pad number pad (already in plans/06 §5.2). Back on Home: first press scrolls to top, second press exits, with a short toast because Fire OS users expect Back to exit (plans/06 §5.4). Alexa voice for search and playback (current Alexa+ video-skill route for third-party apps: verify, `AND-154`). |
| `A11yBridge` | VoiceView (Fire TV's screen reader) reads standard Android accessibility nodes, so TalkBack work carries over. Test text banner, magnifier and caption settings. |
| `CastHandoff` | **No Google Cast** (no Play Services): no Cast Connect, no Cast sender. Our own hand-off via server session commands is the only "Play on…" path to a Fire TV. |
| `Entitlements` | Amazon IAP abstraction later (`AND-013`). |
| `TelemetrySink` | Same; no Google crash SDKs exist in this variant anyway. |

## 6. Playback specifics

- **Decoders:** MediaTek, similar to the Google TV Streamer. Expect the same DV behaviour as the Streamer on the 4K Max and 4K Plus (P5, 8.x; P7 unclear, verify in `AND-001`).
- **No DV on the 1 GB sticks.** The core plays the P8.1 HDR10 base, or asks the server to tone-map P5 (`SRV-077`). HDR10+ works on all listed sticks.
- **AV1** on 4K Max 2nd gen and 4K Plus only.
- **Frame rate:** same output service and flow as android-tv (`AND-059`). Respect Fire OS's own setting.
- **Audio:** same passthrough order (IEC 61937 first, AC-3 as E-AC-3, PCM last). Expect E-AC-3 JOC as the common Atmos path.
- **Memory:** 1 GB sticks share RAM with the system; the browsing budget is the cheap-TV number and image tiers drop a size.

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 Server ready | **Adapted** | As android-tv. |
| GP-2 Pair/sign in | **Full** | Device code + QR. |
| GP-3 Who's watching | **Full** | PIN via on-screen number pad. |
| GP-4 Home | **Full** | Same drawer and rails. |
| GP-5 Find | **Full** | Keyboard, in-app voice, Alexa (verify route). |
| GP-6 Detail | **Full** | |
| GP-7 Start playback | **Full** on 4K Max/Plus · **Adapted** on 1 GB sticks | No DV on 1 GB sticks → HDR10 base or tone-map, explained. |
| GP-8 Watching | **Full** | |
| GP-9 Finish | **Full** | |
| GP-10 Continue elsewhere | **Adapted** | Fire TV recommendation/Recents rows instead of Engage; no Cast into the TV, our hand-off only. |

## 8. Surface-specific features

- Fire TV recommendation rows and Recents (`AND-102`).
- Alexa voice search and playback commands (`AND-103`, route verify).
- Back-to-exit toast matching Fire OS habits.

## 9. Performance & resource budgets

Cheap reference here: **Fire TV Stick 3rd gen (1 GB)**. Good reference: Stick 4K Max 2nd gen.

| Metric | Stick 3rd gen | 4K Max 2nd gen |
|---|---|---|
| Cold start to cached Home | ≤ 2.0 s | ≤ 1.5 s |
| Focus change visible | ≤ 100 ms | ≤ 80 ms |
| Play start, LAN direct play | ≤ 2.0 s | ≤ 1.5 s |
| Memory, browsing | ≤ 220 MB (new; tighter than android-tv cheap tier because of 1 GB, verify cap) | ≤ 300 MB |
| Installed size | ≤ 45 MB per ABI; far below the 4 GB rule | same |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Fire OS audience shrinks as new sticks ship Vega only | Medium–High over 3 years | Keep Fire OS cost marginal (shared code); invest new Fire TV effort in `vega-os`. |
| Sideload channel blocked on some Fire TVs | Medium | Store build only for Fire TV. |
| Piracy-blocking false positive on our app | Low–Medium | Clean listing; reach Amazon developer support early with the demo server. |
| No Cast/Engage → separate integrations | Low | Already planned (`AND-102`). |
| Fire OS 14 TVs behave differently from sticks | Medium | Add a Fire OS 14 TV to the lab (`AND-152`). |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| plans/06 §1 and §8 lab | Fire OS has three live branches (7, 8, 14); add a Fire OS 14 TV set | [google-amazon.md §6.9](../../research/surfaces/google-amazon.md) |
| plans/06 §6.1 flavours | `amazon` variant built on the `libre` dependency base; `AND-022` check applies | No Play Services |
| plans/06 §6.7 | Amazon Appstore is Fire-only now; one listing shared with Vega; package name binding | [google-amazon.md §7.7, §8.1](../../research/surfaces/google-amazon.md) |
| plans/06 §6.7 `libre` distribution | Not a Fire TV route (piracy blocking, sideload limits) | [google-amazon.md §6.7](../../research/surfaces/google-amazon.md) |
| `AND-E16` | Remove `CAMERA` permission from the `amazon` build | Amazon test criteria |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| AND-150 | Remove CAMERA and other phone-only permissions from the amazon build | infra | P0 | 2 | S | AND-014 | — | Merged manifest of the amazon variant has no CAMERA permission; CI fails if it returns. |
| AND-152 | Add a Fire OS 14 TV set to the lab | infra | P1 | 1 | S | AND-116 | — | Device in the nightly playback and focus runs. |
| AND-153 | Test ACCESS_LOCAL_NETWORK behaviour on Fire OS at target API 37 | test | P1 | 3 | S | AND-134 | GP-1 | Written result on Fire OS 7, 8 and 14 devices; discovery works or the fallback path is documented. |
| AND-154 | Spike: Alexa voice search and playback route for third-party video apps | spike | P1 | 2 | S | AND-103 | J14 | Written result naming the supported Alexa/Alexa+ integration and its requirements. |
| AND-151 | Run the libre-dependency check on the amazon variant | test | P0 | 1 | S | AND-022 | — | CI fails if any Play Services or Google-only SDK appears in the amazon build. |

## 13. Phase/milestone placement

| Phase | Fire OS milestone |
|---|---|
| 0 | `AND-001` includes Stick 4K Max 2nd gen; Amazon account (`AND-007`); application ID fixed with Vega in mind (`AND-010`). |
| 1 | `amazon` variant builds in CI with `AND-151`; Fire OS 14 TV in the lab. |
| 2 | **Live App Testing beta** alongside the Google TV beta: same golden path, Fire TV rows, Alexa spike. |
| 5 | **1.0 on the Amazon Appstore** (same listing that will later carry the Vega binary). |
