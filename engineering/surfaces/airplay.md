# Surface plan: AirPlay (as a target) and Mac receiving

_Status: engineering plan. Nothing is built. Written 2026-10-29._
_Surface ID: `airplay` · Tier 2 · Owner: Apple team (sender) + server team (stream URLs) · Backlog prefix `APL`, `SRV`._
_Server tickets `SRV-223` (signed URLs) and `SRV-224` (web-safe variant) are defined in [core/02-playback-core.md](../core/02-playback-core.md); this file only adds `SRV-225`._
_Reads with: [research/surfaces/apple.md §7](../../research/surfaces/apple.md), [ios.md](ios.md), [macos.md](macos.md), [cast-receiver.md](cast-receiver.md) (the Google equivalent), [core/05-surface-adapter-contract.md](../core/05-surface-adapter-contract.md) (`CastHandoff`)._

## 1. Intent

**AirPlay is the fallback for TVs that do not have our app.** It lets an iPhone, iPad or Mac user put a film on an Apple TV without our app, or on an AirPlay-enabled TV from LG, Samsung, Sony or Vizio.
Between our own apps, "Play on Living Room TV" uses **our hand-off**, not AirPlay, because our TV app plays with its full engine ([context-of-use.md §1.8](../../research/surfaces/context-of-use.md), J13). The sender's "Play on…" list shows our own devices first, AirPlay second.
When AirPlay is used, it must still pick the best stream the receiver can play and say honestly what is lost.

**Tier 2.** Ships with the iPhone beta (Phase 3, `APL-092`). Deviations are documented in §7.

## 2. Targets

- **Senders:** our `ios`, `ipados` and `macos` apps.
- **Receivers:** Apple TV (any tvOS version; tvOS 27 makes AirPlay to Apple TV faster), AirPlay 2 TVs (LG, Samsung, Sony, Vizio; capabilities vary), AirPlay 2 speakers (audio only), and Macs on macOS 12+ (system receiver).
- **Lab:** the lab Apple TVs, one LG and one Samsung AirPlay TV, a HomePod or AirPlay speaker, a Mac as receiver.

## 3. Store & distribution

Nothing to ship separately. AirPlay is a system feature of the sender apps. The only distribution-level item is the server's stream URL format (§6). AirPlay traffic is exempt from iOS Local Network privacy ([apple.md §1.6](../../research/surfaces/apple.md)).

## 4. Tech stack & how the core links

- `AVPlayer` with `allowsExternalPlayback = true` hands the **URL** to the receiver. The receiver then fetches media from our server itself ([apple.md §7.1](../../research/surfaces/apple.md)).
- So the receiver must be able to **reach** the server (LAN, or our remote DNS name) and **play** the format (HLS with fMP4/CMAF segments).
- **Content from the custom pipeline cannot be handed off as AirPlay video.** `AVSampleBufferDisplayLayer` output can only be screen-mirrored at lower quality (verify). Therefore every AirPlay video session goes through `AVPlayerEngine` with a server HLS URL, as plan §6.3 already says.
- The core treats an AirPlay receiver as a **separate playback target with its own capability profile**. The sender builds a conservative profile for the receiver (Apple TV: HEVC, DV, HDR10, E-AC-3; generic AirPlay TV: H.264/HEVC SDR/HDR10, AAC/AC-3, verify per brand) and asks the core for a new decision. The core may pick a server remux or transcode for the receiver even when the phone could play the file directly.

## 5. Adapter contract implementation

Generated interfaces to implement (contract v0, CORE-127): Swift [`CoreAdapters.swift`](../../core/bindings/adapters/swift/CoreAdapters.swift), in [`core/bindings/adapters/`](../../core/bindings/adapters/).

AirPlay is driven from the sender's adapters. Only the rows that matter are listed.

| Interface | Behaviour |
|---|---|
| `PlayerEngine` | Sender switches to `AVPlayerEngine` with a server HLS URL when the user picks an AirPlay route. If another engine was playing, the sender hands over at the current position. |
| `DisplayCaps` / `AudioOutputCaps` | Receiver profile as in §4 (no live probe is possible; AirPlay exposes route type, not codecs). |
| `MediaSession` | Sender's Now Playing and remote commands control the receiver; Siri Remote on an Apple TV receiver also controls it. |
| `NetworkAccess` | Receiver fetches directly. **Signed, short-lived URLs** (token in path or query) because custom HTTP headers on `AVURLAsset` are not reliably passed to the receiver (verify) ([apple.md §7.1](../../research/surfaces/apple.md)). Self-signed LAN TLS is likely rejected by receivers; use A6 DNS name + real certificate or plain HTTP on LAN (verify). |
| `CastHandoff` | AirPlay is one of three "Play on…" targets: our apps (hand-off), AirPlay, Google Cast. Audio-only routes use the long-form audio route-sharing policy so music AirPlays correctly from any engine (verify for `AVSampleBufferAudioRenderer`). |
| `Lifecycle` | Phone can lock; playback continues on the receiver; progress is reported by the sender from `AVPlayer` time and saved on disconnect. |
| Other rows | Not applicable (handled by the sender surface). |

## 6. Playback specifics

- **Format:** server fMP4/CMAF HLS (`SRV-074`); DV RPU preserved; P7 converted to P8.1 (`SRV-081`).
- **Subtitles:** our overlay renderer **does not reach the receiver.** Only subtitles inside the HLS stream show: WebVTT (and 608/708). The server converts SRT/ASS text to WebVTT (styling lost) and burns in PGS/VobSub when the user picks them (web-safe variant `SRV-224` in [core/02-playback-core.md](../core/02-playback-core.md); burn-in `SRV-225`). The sender warns: "Styled subtitles are simplified on AirPlay."
- **Audio:** E-AC-3 Atmos plays on Apple TV receivers as MAT; TrueHD/DTS need server transcode to E-AC-3 or AAC (`SRV-079`).
- **HDR:** Apple TV receivers play DV/HDR10 HLS natively (verify DV over AirPlay on lab units). AirPlay TVs vary by brand.
- **Frame rate:** Apple TV receiver applies Match Content as for any `AVPlayer` content (verify).

### Mac receiving
- On macOS 12+ the Mac can be an AirPlay receiver. It is a **system feature with no app API** ([apple.md §4.4, §7.2](../../research/surfaces/apple.md)). Our Mac app cannot receive AirPlay. Users may AirPlay from our iPhone app to a Mac; that is just another receiver in the table above. Nothing to build.

## 7. Parity vs golden path

| GP | Parity | Why |
|---|---|---|
| GP-1 to GP-6 | **N/A** | Happen on the sender ([ios.md](ios.md), [macos.md](macos.md)). |
| GP-7 Start playback | **Adapted** (Apple TV receiver) · **Reduced** (other AirPlay TVs) | Server HLS instead of direct play; receiver-specific profile. |
| GP-8 Watching | **Reduced** | Text subtitles simplified to WebVTT; image subtitles burned in; no stream panel on the TV (shown on the phone). |
| GP-9 Finish | **Adapted** | Progress saved by the sender; up next driven from the sender. |
| GP-10 Continue elsewhere | **Full** | Position carries over in both directions. |

## 8. Surface-specific features

- "Play on…" sheet that lists our devices first, then AirPlay and Cast targets.
- Receiver-aware decision with a plain note on the phone ("Playing a converted stream for this TV").

## 9. Performance & resource budgets

| Metric | Budget |
|---|---|
| Route picked → first frame on Apple TV receiver (LAN) | ≤ 3 s |
| Position drift after hand-over | ≤ 1 s |
| Signed URL lifetime | 4 hours from the start, a working number set in `SRV-223` (`MEDIA_LINK_LIFE_MS`). There's no refresh: a session idle for 10 minutes goes anyway, and the sender starts a new one with new links ([core/02-playback-core.md](../core/02-playback-core.md)) |

## 10. Risks & spikes

| Risk | Severity | Response |
|---|---|---|
| Headers not forwarded → auth fails on receiver | Medium | Signed URLs (`SRV-223`, core/02); test on Apple TV and two TV brands. |
| Receivers reject self-signed LAN certificates | Medium | A6 DNS + real TLS default on LAN (same issue as [cast-receiver.md](cast-receiver.md)). |
| AirPlay TV capabilities unknown per brand | Low–Medium | Conservative profile; lab tests; user can report. |

## 11. Changes to existing plans

| Plan / ticket | Change | Reason |
|---|---|---|
| [plans/01-server.md](../../plans/01-server.md) | Add signed short-lived HLS URLs as a requirement, not an option | [apple.md §7.1](../../research/surfaces/apple.md) |
| plans/05 §6.5 | AirPlay sessions get their own receiver profile and decision; overlay subtitles become server WebVTT/burn-in | Overlay does not reach the receiver |

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| SRV-225 | Burn in image subtitles (PGS, VobSub) for AirPlay and Cast receivers on request | feature | P1 | 3 | M | SRV-224, SRV-100 | D7 | Selecting a PGS track while casting or AirPlaying produces a burned-in variant within the play-start budget; reason logged. |
| APL-153 | Receiver capability profile and re-decision on AirPlay route change | feature | P1 | 3 | S | APL-092, CORE-040 | J13 | Picking an AirPlay route triggers a new core decision for the receiver; stream note shown on the phone. |

## 13. Phase/milestone placement

- Phase 2: signed URLs (`SRV-223`, core/02) land with the TV beta, because Cast and AirPlay both need them.
- Phase 3: AirPlay in the iPhone/iPad beta (`APL-092`, `APL-153`, `SRV-224` from core/02, `SRV-225`).
- Phase 4: AirPlay from the Mac.
