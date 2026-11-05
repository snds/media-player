# Core 02 — Playback core

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Extends [plans/02 §5.3](../../plans/02-shared-core.md) and [plans/01 §5.5–5.6](../../plans/01-server.md). Backlog: CORE-E05, CORE-E06, CORE-E07; SRV playback and transcode epics. Parent: [00-engineering-plan.md](../00-engineering-plan.md)._

## 1. The answer first

The playback core answers one question for every file on every device: **what is the best this device can show and play, and how do we get there with the least conversion?**

It does that in four steps:
1. **Know the device.** A capability model that covers not just the decoder, but also what the **screen** accepts (HDR modes, refresh rates) and what the **receiver or soundbar** accepts (passthrough formats, channels). Each fact says where it came from.
2. **Decide.** The same decision crate runs on the device and on the server. It walks a fixed ladder: direct play → remux → audio-only transcode → video transcode last. Every branch records a reason code.
3. **Play.** It chooses the engine for this file, asks the surface to switch the display, and runs an engine-agnostic player state machine that drives the on-screen controls.
4. **Explain.** It records a session timeline so the stream panel, the admin's "why did that buffer?" screen (J12) and the support bundle all tell the same story.

The decompile is the reason for steps 1 and 4. No Jellyfin client checks whether the TV can show HDR or the receiver accepts Atmos; Findroid and Fladder simply claim to play everything ([decompile summary, findings 1–2](../../research/teardown/decompile/00-summary.md)).

## 2. Client capability model

### 2.1 Shape

```rust
pub struct DeviceCaps {
    pub surface: SurfaceId,                 // tvos, android-tv, webos, …
    pub device_class: DeviceClass,          // App | CastReceiver | AirPlayReceiver (§2.4)
    pub model: DeviceModel,                 // make, model, OS version, SoC, RAM class
    pub engines: Vec<EngineCaps>,           // one per registered PlayerEngine (§5)
    pub display: DisplayCapsReport,         // from DisplayCaps adapter
    pub audio_out: AudioOutputReport,       // from AudioOutputCaps adapter
    pub network: NetworkReport,             // type, measured throughput, metered
    pub user_overrides: Vec<Override>,      // "my receiver supports DTS-HD" (plans/06 §6.3)
    pub quirks_applied: Vec<QuirkId>,       // from the model table (AND-064, DSK-044, TVW-034)
    pub probed_at: Timestamp, pub caps_version: u32,
}
pub struct EngineCaps {
    pub engine: EngineId,                   // avplayer, native-pipeline, inproc-remux, mpv, media3, mse, avplay, vega, cast
    pub containers: Vec<Fact<Container>>,   // mkv, mp4, fmp4-hls, ts, webm …
    pub video: Vec<VideoDecodeFact>,        // codec, profile, level, max WxH@fps, bit depth, hw/sw, tunneled
    pub hdr_decode: Vec<Fact<HdrFormat>>,   // what the decoder can *read*
    pub audio_decode: Vec<Fact<AudioCodec>>,
    pub subtitle_render: Vec<Fact<SubFormat>>, // ass, pgs, vobsub, dvb, srt, webvtt, ttml, cea608
    pub can_signal_dv: Fact<bool>,          // compressed DV samples reach HDMI (Apple: enqueue, not decode)
    pub max_bitrate: Option<Fact<u32>>,
}
pub struct DisplayCapsReport {
    pub hdr_accepted: Vec<Fact<HdrFormat>>, // HDR10, HLG, DV, HDR10+ — what the SCREEN accepts now
    pub current: DisplayMode,               // WxH, refresh (rational), dynamic range
    pub modes: Vec<DisplayMode>,            // all modes (exact rationals: 24000/1001)
    pub switching: SwitchPolicy,            // None | SeamlessOnly | Allowed | UserPrefOff
    pub match_content: MatchContent,        // user setting: frame rate on/off, dynamic range on/off
    pub peak_nits: Option<Fact<u16>>,       // for tone-map targets where known
    pub source: DisplaySource,              // HDMI EDID | built-in panel | OS-reported | unknown
}
pub struct AudioOutputReport {
    pub route: AudioRoute,                  // HdmiDirect | HdmiArc | HdmiEarc | Spdif | Bluetooth | AirPlay | Speaker | Headphones | CastReceiver
    pub passthrough: Vec<Fact<Bitstream>>,  // AC3, EAC3, EAC3_JOC, DTS, DTS_HD_MA, TRUEHD, MAT
    pub pcm_max_channels: Fact<u8>,
    pub spatial: Fact<bool>,                // head-tracked / virtual Atmos (phones, AirPods, Mac speakers)
    pub mat_available: Fact<bool>,          // Apple: Atmos via MAT 2.0 from AVFoundation
    pub latency_ms: Option<u16>,            // per-route A/V delay (MPC-HC idea: saved per display mode)
}
pub struct Fact<T> { pub value: T, pub state: Tri, pub source: Provenance }
pub enum Tri { Yes, No, Unknown }
pub enum Provenance { Probe, ModelTable, UserOverride, Default }
```

### 2.2 Rules

1. **Three answers, not two.** Every fact is Yes, No or Unknown. Unknown is not Yes. The decision engine treats Unknown as No for passthrough (sending a bitstream the receiver rejects gives silence) and as "try, with a fallback ready" for decode. For an Unknown screen, HDR10 family sources tone-map to SDR unless the new fact `display.converts_hdr_for_sdr` says the chain handles it; HLG is still sent ([DR-57](../../product/00-product-plan.md#120-decision-log)).
2. **Provenance is recorded.** The stream panel can say "Your TV reported Dolby Vision" or "We assume no DTS on this model". The support bundle carries the whole report (the official Android TV app's capability-dump idea, [decompile summary, ideas to borrow](../../research/teardown/decompile/00-summary.md)).
3. **Precedence:** user override > model table > probe > default — **except** the model table wins over the probe on TV-web platforms, where probes are known to lie ([smart-tv.md §A.3](../../research/surfaces/smart-tv.md)). A user override that contradicts the table shows a warning once.
4. **Display and audio facts describe the chain, not the chip.** On Apple TV, `AVPlayer.availableHDRModes` reports what the TV accepts given the user's tvOS settings ([apple.md §3.3](../../research/surfaces/apple.md)). On Android TV, `Display.getMode().getSupportedHdrTypes()` (API 34+) and `AudioManager.getDirectProfilesForAttributes` (API 33+) describe the HDMI sink ([google-amazon.md §3.3](../../research/surfaces/google-amazon.md)). On TV web, the TV's own sound setting decides passthrough and no API tells us, so `passthrough` is mostly `Unknown` with source `ModelTable` ([smart-tv.md §A.4](../../research/surfaces/smart-tv.md)).
5. **Re-probe triggers:** app start, foreground, HDMI hot-plug / `onDisplayChanged`, audio route change, user changes a system video or sound setting, network type change. A change bumps `caps_version` and is sent to the server with the next session.
6. **Small and typed on the wire.** No device-profile zoo on the server (SRV-218). Plex mixes 79 server-side XML profiles with a client header mini-language; Channels uses simple client flags; we use this typed schema ([plex.md §"Lessons" 1](../../research/teardown/decompile/plex.md), [stremio-channels.md §"Lessons" 15](../../research/teardown/decompile/stremio-channels.md)).

### 2.3 Where each surface gets its facts

| Fact group | tvOS / iOS / macOS | Android TV / Fire OS / phones | Browser | webOS / Tizen | Vega | Windows / Linux |
|---|---|---|---|---|---|---|
| Decode | `VTIsHardwareDecodeSupported`; AV1 only A17 Pro / M3 / A19 | `MediaCodecList` per profile/level, DV profiles, tunneling | `MediaCapabilities.decodingInfo` + `isTypeSupported` + tiny test decode | `MediaSource.isTypeSupported`; per-model table | `canPlayType` / `isTypeSupported` (decodingInfo misreports VP9 P2) | mpv/FFmpeg + D3D11VA / VA-API / NVDEC probe |
| Display HDR | `availableHDRModes`, `eligibleForHDRPlayback` | `getSupportedHdrTypes` / `getHdrCapabilities` | CSS `dynamic-range`, `video-dynamic-range` | `webOS.deviceInfo` (`hdr10`, `dolbyVision`); Samsung `avinfo.isHdrTvSupport` + table | Not documented (verify) | DXGI `GetDesc1`; Wayland colour-management |
| Refresh modes | `AVDisplayManager`, `isDisplayCriteriaMatchingEnabled` | `Display.getSupportedModes`, match-content user pref | none | automatic in TV (no API) | not found (verify) | `QueryDisplayConfig`; xrandr / KDE output mgmt |
| Audio out | `AVAudioSession` route, channels; MAT via AVFoundation | `getDirectProfilesForAttributes` (33+), HDMI plug broadcast, Media3 `AudioCapabilities` | none (no passthrough anywhere) | `webOS.deviceInfo.dolbyAtmos`; else table | "DTS-HD passthrough only" (table) | WASAPI exclusive formats; EDID (where readable); ALSA/PipeWire IEC958 |
| Sources | [apple.md §1.3, §3.3, §4.3](../../research/surfaces/apple.md) | [google-amazon.md §1.3, §3.3, §6.3](../../research/surfaces/google-amazon.md) | [desktop-console-web-server.md §8.3](../../research/surfaces/desktop-console-web-server.md) | [smart-tv.md §1.3, §2.3](../../research/surfaces/smart-tv.md) | [google-amazon.md §7.3](../../research/surfaces/google-amazon.md) | [desktop-console-web-server.md §1.3, §2.3](../../research/surfaces/desktop-console-web-server.md) |

### 2.4 Receiver device classes (Cast, AirPlay)

A receiver is not an app we control, so its caps are partly fixed by the platform. The schema keeps them as separate device classes so the decision engine applies hard limits before any probe:

| Class | Fixed limits (table, always applied) | Probe on top | Source |
|---|---|---|---|
| `CastReceiver` | Containers MP4, WebM, MP2T only (no MKV; no HEVC in TS); subtitles WebVTT, TTML, CEA-608/708 only (no ASS/PGS); Dolby Vision **profile 5 in MP4 only**; AC-3/E-AC-3 passthrough via the SDK; **rejects self-signed TLS** (verify) | `CastReceiverContext.canDisplayType()` in our Web Receiver (WEB-100) | [google-amazon.md §4.3, §4.6](../../research/surfaces/google-amazon.md) |
| `AirPlayReceiver` | URL hand-off only (HLS/fMP4 from the server); no custom headers (signed URLs, SRV-223); our subtitle overlay cannot travel, so text is WebVTT or burned in; format support depends on the receiver (Apple TV ≈ tvOS caps; AirPlay TVs vary) | What the sender's `AVPlayer` route reports (limited) | [apple.md §7.1](../../research/surfaces/apple.md) |

Receivers **report progress straight to the server** with a session-scoped token minted for that cast/AirPlay session, so Continue Watching stays right even if the phone sleeps or leaves (SRV-226 in [surfaces/cast-receiver.md](../surfaces/cast-receiver.md) and [surfaces/airplay.md](../surfaces/airplay.md); for AirPlay, where the receiver runs no code of ours, the server infers progress from segment requests plus the sender's reports — verify feasibility there).

## 3. Server decision engine

### 3.1 Inputs and output

**Inputs:** `DeviceCaps`; media facts from `mediainfo` (container, every stream's codec/profile/level, HDR type, DV profile and RPU presence, audio objects, subtitle kinds, bitrate); policy (owner caps per role and per remote session, the transcoding setting (allowed or off), guest limits — CORE-045, SRV-063); network (route type from `connect`, measured throughput); user choice (selected version, audio and subtitle tracks, and routes that already failed: `excluded_engines`, `excluded_routes`).

**Output:**

```rust
pub struct PlaybackPlan {
    pub engine: EngineId,                          // §5
    pub delivery: Delivery,                        // DirectPlay{url} | DirectStream{container, url} | Transcode{url}
    pub video: VideoAction,                        // Copy | DvRewrite{to: P8_1} | ToneMap{to} | Transcode{codec, res, bitrate}
    pub audio: AudioAction,                        // Copy | Passthrough{bitstream} | ClientDecodeToPcm{ch} | Transcode{codec, ch}
    pub subtitles: SubAction,                      // ClientRender{format} | ConvertToWebVtt | BurnIn | Off
    pub display_request: Option<DisplayRequest>,   // refresh (rational) + dynamic range
    pub audio_request: Option<AudioRequest>,       // route preference, exclusive mode, passthrough list
    pub expected: ExpectedOutput,                  // what the user will actually see/hear ("Dolby Vision · Atmos via MAT")
    pub reasons: Vec<Reason>,                      // every branch taken
    pub alternatives: Vec<Alternative>,            // "Play the 1080p version", "Convert audio only"
    pub decision_rules_version: u32,
}
pub struct Reason { pub code: ReasonCode, pub severity: Severity, pub params: Params }
```

### 3.2 The ladder (remux before transcode)

The engine walks this ladder per stream and stops at the first step that works. It never transcodes video if only the container or the audio is the problem (CORE-042).

| Step | What happens | Example |
|---|---|---|
| 1 Direct play | Device engine reads the original file over HTTP range (SRV-076). | MKV HEVC DV 8.1 + E-AC-3 on Shield |
| 2 Direct play, client audio decode | Engine plays the video untouched and decodes audio on the device to PCM. | Apple TV: TrueHD → 7.1 LPCM via FFmpeg ([plans/05 §6.3](../../plans/05-apple.md)) |
| 3 Direct stream (remux) | Server repackages into fMP4/HLS without re-encoding (SRV-074); keeps DV RPU. | MKV to Cast or Safari (no MKV support) ([google-amazon.md §4.3](../../research/surfaces/google-amazon.md)) |
| 4 Remux + metadata rewrite | DV P7 → P8.1 during remux (SRV-081). With TrueHD passthrough, this and step 3 use streamed Matroska, because fMP4 can't reliably carry TrueHD ([SRV-264](../../backlog/server.md)). | UHD Blu-ray rip to Apple TV; P7 + TrueHD Atmos on Shield |
| 5 Remux + audio-only transcode | Video copied; audio to E-AC-3 / AAC / Opus (SRV-079). | Browser with TrueHD; Samsung with DTS |
| 6 Remux + subtitle conversion | Text to WebVTT; ASS styling lost (stated). | Cast receiver with SRT/ASS |
| 7 Video transcode | Re-encode (SRV-070–073), with tone mapping if needed (SRV-077). | VC-1 on a phone; remote bandwidth cap |
| 8 Burn-in | Only when the client cannot render a required subtitle (forced PGS on Cast). | Never on our native apps (D7) |

The Channels server confirms the remux-first shape (`ShouldRemuxForProbeData`, sessions report `IsRemux`), and Plex's engine tries direct play, then remux per stream, then transcode ([stremio-channels.md §Channels 4](../../research/teardown/decompile/stremio-channels.md), [plex.md §1](../../research/teardown/decompile/plex.md)).

### 3.3 Reason codes

Codes are stable identifiers. Copy for each (user and admin text) is owned by design (CORE-047). A representative set:

| Code | When | Example user text (draft) |
|---|---|---|
| `DIRECT.PLAY` | Step 1 | "Playing the original file." |
| `CONTAINER.UNSUPPORTED` | Step 3 | "Repackaging this file for your device. Picture and sound are unchanged." |
| `AUDIO.CODEC_UNSUPPORTED` | Step 5 | "Your TV can't play this soundtrack, so we're converting it to Dolby Digital Plus." |
| `AUDIO.LOSSLESS_BITSTREAM_UNAVAILABLE` | Step 2 on Apple | "Apple TV can't send TrueHD to receivers. Playing it as 7.1 sound instead." |
| `AUDIO.PASSTHROUGH_UNKNOWN` | Unknown receiver | "We can't tell what your soundbar supports, so we're sending standard surround." |
| `AUDIO.ATMOS_VIA_MAT` | Apple E-AC-3 JOC | "Dolby Atmos is going to your receiver." |
| `AUDIO.ATMOS_LOST` | TrueHD Atmos → PCM | "The Atmos height channels can't be sent from this device." |
| `VIDEO.CODEC_UNSUPPORTED` | Step 7 | "This video format isn't supported here, so the server is converting it." |
| `DISPLAY.HDR_NOT_ACCEPTED` | Screen is SDR or HDR off | "Your screen isn't in HDR mode. Showing an SDR version." |
| `DV.PROFILE7_CONVERTED` | Step 4 | "Converted to a Dolby Vision format your device supports." |
| `DV.FEL_DROPPED` | P7 FEL source | "This disc's extra Dolby Vision detail layer can't be shown on any Apple device." |
| `DV.NOT_SUPPORTED_BASE_LAYER` | P8.x on a non-DV device | "Your device doesn't support Dolby Vision. Playing the HDR10 version." |
| `DV.P5_NO_CONVERTER` | P5, no Dolby Vision device and no reshaper. Never sends the raw base layer. **Presented** | "This Dolby Vision file can't be converted to play here." |
| `DISPLAY.HDR_UNKNOWN_TONEMAPPED` | Screen unknown, tone-mapped | Diagnostics only |
| `HLG.CONVERTED_PQ` | Screen takes HDR10, not HLG | Diagnostics only |
| `MEDIA.PQ_INFERRED` | HDR metadata with no transfer tag | Diagnostics only |
| `DV.P5_TONEMAPPED` | P5 on non-DV device | "This Dolby Vision file has no HDR10 version, so the server is adapting the colours." |
| `HDR10PLUS.STATIC_FALLBACK` | HDR10+ on LG / PC | "Playing as HDR10. Your TV doesn't use HDR10+ scene data." |
| `SUBS.CONVERTED_WEBVTT` | Step 6 | "Subtitles are shown in a simpler style on this device." |
| `SUBS.BURN_IN_REQUIRED` | Step 8 | "These subtitles are being drawn into the picture by the server." |
| `NETWORK.REMOTE_CAP` | Owner's remote cap | "Your server limits remote streams to 8 Mbps." |
| `NETWORK.THROUGHPUT_LOW` | Measured bandwidth | "Your connection is slower than this file needs." |
| `POLICY.GUEST_LIMIT` | Role policy | "Guests on this server are limited to 1080p." |
| `POLICY.TRANSCODE_OFF` | Transcoding setting is off and only a transcode would work | "This needs converting to play here, and converting is turned off in settings." |
| `TRANSCODE.FAILED` | Every way to play it failed | "This couldn't be converted to play here." |
| `ROUTE.FALLBACK` | A retry worked after a route failed | Diagnostics only |
| `SUBS.NOT_SHOWN` | A wanted subtitle track can't be shown | Subtitle error state, naming the track and why ([DR-58](../../product/00-product-plan.md#120-decision-log)). The film keeps playing. Retry order first: draw, convert, try an Unknown format, burn in. `next_steps` always includes `TurnSubtitlesOff`, whatever else is on offer, so the error is never a dead end. Its `choice` asks for `SubtitleChoice::Off`: that plan has no subtitle error, and the picture and sound stay as they were. The core only states the option. Words and layout belong to each app |

Only `POLICY.TRANSCODE_OFF`, `TRANSCODE.FAILED`, `SERVER.UNAVAILABLE` and `PLAN.NO_PLAYABLE_PATH` are presented during play ([DR-55](../../product/00-product-plan.md#120-decision-log)). All other text above appears only in the stream details panel. After a failure the order is: next encoder or engine, then the same file's base layer, then the item's other files.

| `ENGINE.FALLBACK` | §5.3 | "Switched to our backup player for this file." |
| `CAPS.ASSUMED` | Fact was Unknown | (admin only) "Assumed no DTS: model table, no probe." |
| `RATE.MISMATCH_DISPLAY_FIXED` | Can't switch refresh | "Your display can't switch to 24 Hz, so motion may judder slightly." |

### 3.4 Where the decision runs

- **On the device**, instantly, to drive the UI before the network answers: honest badges on cards (core/01 §4.2), the detail page hint "will convert audio on this TV", and offline playback of downloads.
- **On the server**, authoritatively, to prepare the stream and apply owner policy (SRV-060). The server refuses to produce segments without a decision on record (Plex lesson, [plex.md §1](../../research/teardown/decompile/plex.md)).
- **Same crate, same golden tests** (CORE-046, SRV-203), so they agree.

### 3.5 Rules-version handshake

Client and server both send `decision_rules_version`. If they differ (an old TV app against a new server), the server's plan wins, the client renders the server's reasons, and the mismatch is logged with `CAPS.RULES_MISMATCH` (admin only). The client never overrides a server plan except to fall back to another engine (§5.3) or stop.

## 4. Display modes and refresh-rate matching

- The plan carries a `DisplayRequest { refresh: Rational, dynamic_range: Sdr|Hdr10|Hlg|Dv }`. The `DisplayCaps` adapter performs the switch.
- **Exact rates.** 23.976 is 24000/1001, never 24. Fallback order: exact → integer multiple (47.952, 119.88) → nearest that does not judder → leave as is with `RATE.MISMATCH_DISPLAY_FIXED`. VLC Android's frame-rate rules are the model ([decompile summary, ideas to borrow](../../research/teardown/decompile/00-summary.md)).
- **Honour user settings first.** tvOS Match Content and Android's match-content preference gate switching ([apple.md §3.3](../../research/surfaces/apple.md), [google-amazon.md §3.3](../../research/surfaces/google-amazon.md)). Our own setting is Off / Seamless only / Always, defaulting to the OS choice.
- **Wait, then play.** Android TV: wait for `onDisplayChanged` plus ~2 s before the first frame ([google-amazon.md §3.3](../../research/surfaces/google-amazon.md)). tvOS: wait for `isDisplayModeSwitchInProgress` to clear. Windows: some TVs blank for 2–5 s ([desktop-console-web-server.md §1.3](../../research/surfaces/desktop-console-web-server.md)). The player state machine has a `SwitchingDisplay` state with a timeout so the UI can show "Matching your TV…".
- **Always restore.** On stop, error, early exit, backgrounding or crash recovery, the core asks `DisplayCaps` to restore the menu mode. Plex's old tvOS bug (display not restored after an early stop) is why this is a state-machine invariant, not a best effort (APL-058).
- **One owner per surface.** Wholphin's single `RefreshRateService` and our Apple `Playback/Output` module are the model: one component does all switching ([android-jellyfin-clients.md §"Lessons" 6](../../research/teardown/decompile/android-jellyfin-clients.md)).
- Per-display-mode **audio delay** is stored and re-applied (MPC-HC idea).

## 5. Per-file engine choice

### 5.1 The idea

Each surface registers one or more `PlayerEngine`s with their `EngineCaps`. The decision engine picks the engine **per file**, by rule. Wholphin does this on Android TV ("prefer Media3 for HDR/4K, mpv otherwise") and it is the right shape: two engines at most, picked automatically, one player interface ([android-jellyfin-clients.md §"Lessons" 4](../../research/teardown/decompile/android-jellyfin-clients.md)). Stremio makes the user choose and never falls back, which is the wrong shape ([stremio-channels.md §"Lessons" 5](../../research/teardown/decompile/stremio-channels.md)).

### 5.2 Default rules per family

| Family | Engines (in preference order) | Rule summary |
|---|---|---|
| Apple | `avplayer` · `inproc-remux` (MKV → fMP4 in-process → `AVPlayer`) · `native-pipeline` (FFmpeg demux → `AVSampleBufferDisplayLayer`) · `mpv` (MPVKit) | AirPlay and server HLS → `avplayer`. MKV with E-AC-3 Atmos or DV → whichever of `inproc-remux` / `native-pipeline` passes APL-001 with MAT. Codecs Apple can't decode in hardware (VC-1, MPEG-2) → `mpv`, SDR only (D-3). ([apple.md §3.9](../../research/surfaces/apple.md)) |
| Android | `media3` · `mpv` (LGPL, shared FFmpeg) | Hardware-decodable (H.264, HEVC incl. DV, AV1, VP9) → `media3`, tunneled when the quirks table allows. VC-1, odd MPEG-2, broken streams → `mpv`. Tunneling and passthrough are separate switches (Stremio couples them) ([stremio-channels.md §"Lessons" 6](../../research/teardown/decompile/stremio-channels.md)). |
| Desktop | `mpv` | One engine; decision mostly direct play ([plans/04 §5.2](../../plans/04-desktop-windows-linux.md)). |
| Browser | `mse` (hls.js / ManagedMediaSource) · `native-hls` (Safari) | iPhone Safari → ManagedMediaSource (iOS 17.1+) or native HLS ([desktop-console-web-server.md §8.3](../../research/surfaces/desktop-console-web-server.md)). |
| Tizen | `avplay` · `html5` | 4K, HDR10+, H.264 above 1080p → `avplay` (MSE H.264 is FHD-only) ([smart-tv.md §1.3](../../research/surfaces/smart-tv.md)). |
| webOS | `html5` | One engine; LG pipeline handles HDR and DV inside `<video>`. |
| Vega | `vega-url` (URL mode, plays MKV) · `vega-mse` | Direct MKV → URL mode via the RN host; HLS → MSE ([google-amazon.md §7.3](../../research/surfaces/google-amazon.md)). |
| Cast receiver | `cast` | fMP4/HLS only (no MKV). |

The rules are **data in the core** (a table keyed by surface, engine and file traits), so changing "prefer mpv for VC-1 on Fire OS 7" needs no app release when shipped with a core update, and is covered by golden tests.

### 5.3 Fallback on failure

If the chosen engine fails before first frame or mid-play (decoder error, stall with no network cause), the state machine:
1. Records `ENGINE.FALLBACK` with the engine's error.
2. Re-runs the decision excluding that engine, keeping the position.
3. Resumes with the next engine, or asks the server for the next ladder step.
4. Marks the file+device pair so the next play starts on the working engine (stored per device, synced only as a diagnostic).

This is AND-062 generalised to every surface.

## 6. Dolby Vision policy

| Source | Device supports DV (P5 + P8.x) | Device has HDR10 but no DV | SDR-only device | Notes |
|---|---|---|---|---|
| **P5** (no HDR10 base) | Direct play DV | Server tone-maps to HDR10 (`DV.P5_TONEMAPPED`) | Server tone-maps to SDR | Vega, Samsung and many cheap sticks hit this path ([google-amazon.md §7.8](../../research/surfaces/google-amazon.md)) |
| **P7 MEL** | Server rewrites to P8.1 during remux (`DV.PROFILE7_CONVERTED`) | Play HDR10 base | Tone-map | Visually lossless conversion ([apple.md §3.3](../../research/surfaces/apple.md)) |
| **P7 FEL** | Rewrite to P8.1, drop the enhancement layer (`DV.FEL_DROPPED`) | Play HDR10 base | Tone-map | FEL impossible on every Apple device and on stock Android; we never claim it ([apple.md §3.3](../../research/surfaces/apple.md), [google-amazon.md §3.3](../../research/surfaces/google-amazon.md)) |
| **P8.1** | Direct play DV | Play HDR10 base (`DV.NOT_SUPPORTED_BASE_LAYER`) | Tone-map | |
| **P8.4** (HLG base) | Direct play DV | Play HLG base | Watchable on SDR but visibly less saturated ([colour test](../../spikes/colour-scenarios/RESULT.md)) | |
| **P10** (AV1 DV) | Direct play where decoder supports AV1 DV (verify per device) | Play base layer | Tone-map | |

Rules:
- The **server** does every conversion (SRV-081, plans/01 §5.6). Kodi's use of libdovi (MIT) is the reference concept ([decompile summary, ideas to borrow](../../research/teardown/decompile/00-summary.md)).
- On Apple, DV signalling needs **compressed samples** enqueued with a DV format description; decoding to pixel buffers loses it ([apple.md §3.3](../../research/surfaces/apple.md)). That is captured as `EngineCaps.can_signal_dv`.
- **Per-surface DV facts the tables must carry:** Samsung none; LG P5/P8, no P7; Vega none; Cast P5 in MP4 only; Shield P5/P8, P7 base only; Apple TV P5/8.1 (+8.4); Windows no general DV output (tone-map) ([smart-tv.md §A.3](../../research/surfaces/smart-tv.md), [google-amazon.md §3.3, §4.3, §7.3](../../research/surfaces/google-amazon.md), [desktop-console-web-server.md §1.3](../../research/surfaces/desktop-console-web-server.md)).

## 7. Audio routes, including Atmos and MAT on Apple

### 7.1 General order

Kodi's passthrough order is the default: **IEC 61937 bitstream first, AC-3 can be sent as E-AC-3, PCM last** ([decompile summary, ideas to borrow](../../research/teardown/decompile/00-summary.md)). Per stream:

**Atmos comes first ([DR-56](../../product/00-product-plan.md#120-decision-log)):** keep the track the file would play if Atmos gets through whole, then another same-language non-commentary Atmos track, then any track that avoids a conversion. Only then keep Dolby Vision, convert the audio, and offer the base layer as an alternative. Dolby Vision and Atmos are never traded off while a route keeps both.

1. Passthrough the original if `audio_out.passthrough` says Yes.
2. Else decode on the device to multichannel PCM, if the route takes that many channels.
3. Else ask the server for E-AC-3 (keeps 5.1, works almost everywhere) or AAC/Opus (browsers).
4. Prefer a second audio track already in the file (e.g. an E-AC-3 track next to TrueHD) over transcoding.

### 7.2 Apple routes (E8)

Apple TV **never** bitstreams TrueHD or DTS. Its HDMI output is LPCM up to 7.1, or Dolby MAT 2.0 carrying Atmos, which only Apple's own playback stack produces from E-AC-3 JOC ([apple.md §3.3](../../research/surfaces/apple.md)).

| Source track | Route | Engine constraint | Reason code |
|---|---|---|---|
| E-AC-3 JOC (Atmos) | MAT 2.0 to the receiver | Must reach an AVFoundation audio path: `avplayer` or `inproc-remux`; `native-pipeline` only if APL-001 proves `AVSampleBufferAudioRenderer` emits MAT (unconfirmed) | `AUDIO.ATMOS_VIA_MAT` |
| TrueHD Atmos — **option A (default)** | Decode to 7.1 LPCM on device | Any engine | `AUDIO.LOSSLESS_BITSTREAM_UNAVAILABLE`, `AUDIO.ATMOS_LOST` |
| TrueHD Atmos with profile 7 — through `avplayer` | Plain E-AC-3, because the rewrite needs the HLS route; option A's PCM applies to P5 and 8.1 | Any engine that keeps Dolby Vision | `AUDIO.ATMOS_LOST` |
| TrueHD Atmos — option B | Re-wrap as Dolby MAT | Needs a Dolby licence (APL-060, PGM-012) | `AUDIO.ATMOS_VIA_MAT` |
| TrueHD Atmos — option C | Decode objects → render 7.1.4 → encode APAC → Apple stack sends MAT | Experimental; lossy; tvOS 26+, 48 kHz per one report; licence unclear (PGM-038) | `AUDIO.ATMOS_VIA_APAC` (proposed) |
| DTS / DTS-HD MA | Decode to LPCM (DTS:X objects lost); optional server E-AC-3 | Any | `AUDIO.LOSSLESS_BITSTREAM_UNAVAILABLE` |
| AC-3 / E-AC-3 (no JOC) | Native | Any | `DIRECT.PLAY` |

This constraint feeds engine choice (§5.2): for an MKV with an E-AC-3 Atmos track, the Apple rule prefers the engine that keeps the AVFoundation audio path.

### 7.3 Other surfaces in one line each

- **Android TV / Fire OS:** passthrough per `getDirectProfilesForAttributes`; TrueHD/DTS-HD mostly Shield and some TVs; many sets only E-AC-3 JOC ([google-amazon.md §3.3, §6.3](../../research/surfaces/google-amazon.md)).
- **Windows / Linux:** WASAPI exclusive or ALSA/PipeWire IEC958 carry everything including TrueHD Atmos ([desktop-console-web-server.md §1.3, §2.3](../../research/surfaces/desktop-console-web-server.md)).
- **TV web:** no app control; send E-AC-3 and let the TV pass it; server converts DTS (Samsung) and TrueHD (all) ([smart-tv.md §A.4](../../research/surfaces/smart-tv.md)).
- **Vega:** DTS-HD passthrough only; TrueHD not listed ([google-amazon.md §7.3](../../research/surfaces/google-amazon.md)).
- **Browsers:** no passthrough; TrueHD/DTS always converted (SRV-079 is P0 for browsers) ([desktop-console-web-server.md §8.9](../../research/surfaces/desktop-console-web-server.md)).

## 8. Player state machine, tracks and markers

### 8.1 States

```
Idle ─Play→ Resolving ─plan→ Preparing ─(display switch?)→ SwitchingDisplay ─done/timeout→ Loading
Loading ─first frame→ Playing ⇄ Paused
Playing ─stall→ Buffering{cause?} ─resumed→ Playing
Playing|Paused ─Seek→ Seeking ─→ Playing|Paused
Playing ─end→ Ending (up-next countdown) ─next→ Resolving | ─back/stop→ Stopping
any ─error→ Recovering (§5.3) ─→ Loading | Failed{CoreError}
any ─Stop/Back/background→ Stopping (restore display, final progress report) → Idle
```

**Invariants (tested in `sim/` with a fake display):**
- `Stopping` always restores the display mode and reports final progress.
- Progress is reported at least every 10 s and on pause/stop (CORE-060).
- A track change that the current plan can't serve (e.g. picking the TrueHD track on a device with no passthrough) re-enters `Resolving` at the current position, with a reason. The user sees "Switching soundtrack…", not a silent failure.
- Only one session per device is active. A take-over from another device (core/04 §7) moves the session cleanly.

### 8.2 OSD model (what the controls show)

The core produces `PlayerViewState`: title, position/duration, buffered ranges, chapter marks, trickplay sprite refs (SRV-110), visible buttons, skip-intro/credits availability and countdown (SRV-111), up-next card, audio and subtitle lists with plain labels (CORE-052), the stream-details panel content (`expected`, `reasons`, live stats), and whether a "Matching your TV…" note shows.
The surface decides layout and input: "Skip intro takes focus for a few seconds" on TV is a surface rule driven by a core flag (`skip_intro.focus_hint = true`) ([context-of-use.md §2.7](../../research/surfaces/context-of-use.md)).

### 8.3 Track selection

- Rules: profile language order, forced subtitles, SDH preference, commentary excluded by default, original-language preference (CORE-050).
- Memory per show and per profile, synced (CORE-051, SRV-064).
- Subtitle rendering is chosen by the plan: `ClientRender{ass|pgs|…}` on native apps (libass overlay on Apple, `playback-subtitles` on Android, mpv on desktop, JASSUB/canvas on web). TV web may downgrade to WebVTT or burn-in when CPU is short (`SUBS.*` reasons) ([smart-tv.md §A.5](../../research/surfaces/smart-tv.md)).
- Timing offsets per item, synced (CORE-054).

## 9. Diagnostics: "why did that buffer?" (J12, E15)

### 9.1 One timeline

Every session writes a timeline of typed events with monotonic timestamps and the session's `correlation_id`:

- `decision` (full plan + caps version), `route` (direct LAN / public / iroh / relay, from `connect`),
- `display_switch{from, to, took_ms}`, `engine_loaded{engine, took_ms}`, `first_frame{ttff_ms}`,
- samples every 2 s: buffer ahead (s), download throughput, bitrate, dropped frames, decoder hw/sw,
- `stall{start, end, buffer_ahead_at_start}`, `track_change`, `seek`, `engine_fallback`, `error`.

The **server** writes the same schema for its side: transcode speed (× realtime), segment wait times, disk read latency, CPU/GPU load, per-guest bandwidth (SRV-150). The admin's session view merges both by `correlation_id`.

### 9.2 The classifier

When a stall ends, the core labels the most likely cause from the timeline, using simple ordered rules (detectors on the server cover the same list, SRV-151):

| Cause | Evidence | Fix action offered |
|---|---|---|
| Network slower than bitrate | Throughput < 1.1 × bitrate for the 10 s before the stall | "Lower quality for remote play" / owner cap |
| Server transcoding too slowly | Server reports < 1.0× realtime | "Enable hardware transcoding" (links SRV-071 self-test) |
| Relay route | `route = relay` and throughput near relay cap | "Set up direct remote access" |
| Disk or NAS slow / asleep | Server segment wait with low CPU; disk latency spike | "Let disks stay awake during playback" |
| Decoder overloaded | Dropped frames rising, software decode | "Try the other player" / "Convert on the server" |
| Display mode switch | Stall overlaps `display_switch` | Informational |
| Unknown | None of the above | "Send a report" |

The result feeds the stream panel ("Paused to buffer: your connection is slower than this file needs"), the admin timeline, and "Report a problem" (SRV-154). Nothing leaves the device unless the user sends it (A12, CORE-083).

## 10. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| Probes lie (TVs) or say Unknown (passthrough) | Silence or needless transcodes | Tri-state facts, model tables winning on TVs, user override, quick fallback |
| Apple custom pipeline can't emit MAT | Atmos lost on MKV direct play | `inproc-remux` engine option; E-AC-3 Atmos routed to AVFoundation (APL-001 week 1) |
| Decision drift between client and server | Wrong badges, confusing reasons | One crate, golden tests on both, rules-version handshake |
| Engine rules table grows into a profile zoo | Unmaintainable | Rules keyed by traits, not by model; quirks only for proven bugs, each with a lab test |
| Classifier blames the wrong cause | Bad advice to admins | Show evidence next to the cause; "unknown" is allowed |

## 11. Changes to existing plans

- [plans/02 §5.3](../../plans/02-shared-core.md): input list adds display and audio-output facts with provenance; output adds `engine`, `display_request`, `audio_request`, `expected`. CORE-040 acceptance widens accordingly.
- [plans/05 §6.3](../../plans/05-apple.md): engine table gains `inproc-remux`; audio list gains option C (APAC); engine choice is core-driven by §5.2 rules.
- [plans/06 §6.3](../../plans/06-android.md): engine selection moves from Kotlin (AND-053) into the core's rules table; Kotlin keeps the engine implementations.
- [plans/03 §5.2](../../plans/03-web-and-tv-web.md): per-model rows updated (LG DTS 2023+ probe; no HDR10+ on LG; Samsung AVPlay for 4K; Vega no DV/TrueHD).
- [plans/04 §5.1](../../plans/04-desktop-windows-linux.md): Linux renderer per D-1; Windows adds composition swapchain path (D-2).
- [plans/01 §5.5](../../plans/01-server.md): server refuses segments without a recorded decision; writes the shared timeline schema.

## 12. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-107 | Extend capability schema with display, audio output, engines and provenance | feature | P0 | 1 | M | CORE-040 | D1, D2, D3 | Schema carries tri-state facts with source and the `CastReceiver` / `AirPlayReceiver` device classes with their fixed limits; Apple, Android, browser, TV-web and receiver probes fill it in the golden fixtures. |
| CORE-108 | Model tables and precedence rules (user > table > probe; table wins on TV web) | feature | P0 | 2 | M | CORE-107, TVW-034, AND-064 | D1 | Table rows for every lab device; precedence unit-tested; conflicting override warns once. |
| CORE-109 | Engine rules table and per-file engine choice | feature | P0 | 2 | M | CORE-042, CORE-107 | D1, J5 | Golden tests pick the expected engine for each reference file on each surface family. |
| CORE-111 | Engine fallback in the player state machine | feature | P0 | 2 | S | CORE-109, CORE-110 | D4 | Forced engine failure resumes on the next engine within 3 s at the same position with `ENGINE.FALLBACK`. |
| CORE-110 | `player` crate: engine-agnostic state machine and OSD view-state | feature | P0 | 2 | L | CORE-060, CORE-098 | J4, J9 | All invariants in core/02 §8.1 pass in `sim/` with fake engine and display. |
| CORE-112 | Display request and restore invariant with fake `DisplayCaps` | test | P0 | 2 | S | CORE-110 | D3 | Every exit path (stop, error, background, crash recovery) restores the menu mode in tests. |
| CORE-113 | Apple audio route rules (MAT via AVFoundation; TrueHD options A/B/C) | feature | P0 | 2 | S | APL-001, APL-011 | D3 | Decision picks the AVFoundation-capable engine for E-AC-3 Atmos; option B/C hidden unless enabled by flag. |
| CORE-114 | Shared session timeline schema (client + server) | feature | P0 | 1 | M | CORE-061, SRV-150 | J12, E15 | Client and server events merge by correlation ID in the admin view for a scripted session. |
| CORE-115 | Stall cause classifier with evidence | feature | P1 | 2 | M | CORE-114, SRV-151 | J12, D4 | Scripted stalls in `sim/` (network, transcode, relay, disk, decoder) are labelled correctly ≥ 90% of runs. |
| CORE-116 | Reason-code catalogue v1 with draft copy keys | docs | P0 | 1 | S | CORE-043 | D4 | Every code in core/02 §3.3 has a key, severity and owner; CORE-047 picks up copy. |
| SRV-223 | Signed short-lived media URLs for HLS, direct play and receivers | feature | P0 | 1 | M | SRV-035, SRV-074 | J13, A7 | AirPlay and Cast receivers play from URLs with no headers; URLs expire and are bound to session and device. |
| SRV-224 | Web-safe variant profile (fMP4/HLS, WebVTT, non-TrueHD audio) as a first-class output | feature | P0 | 1 | M | SRV-074, SRV-079, SRV-100 | D1, D7 | Cast, Vega WebView and Safari receive a variant chosen by the decision with reasons; golden tests cover each. |
| DSK-092 | Spike: mpv-owned window on Linux for HDR (D-1b) | spike | P1 | 4 | M | DSK-003 | D2, A8 | HDR10 output on KDE 6.4+ Wayland with our controls usable, or blocker recorded. |
| APL-132 | Spike: in-process MKV → fMP4 remux into AVPlayer on tvOS | spike | P0 | 0 | M | APL-001 | D2, D3 | DV 8.1 and E-AC-3 Atmos (as MAT) play with Match Content and PiP from an MKV, or the failure is recorded. |
