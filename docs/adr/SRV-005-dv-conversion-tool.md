# ADR SRV-005: Dolby Vision conversion tool (draft)

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** It can't close while the [SRV-003](../../backlog/server.md) real-sample gate is open. Whether shipping conversion needs anything from Dolby: counsel pending ([PGM-012](../../backlog/program.md)). Written 2026-11-04._
_Ticket: [SRV-005](../../backlog/server.md). Evidence: [spike result](../../spikes/server-media/RESULT.md#srv-003-profile-7--81), [FEL modes check](../../spikes/reference-media/results/fel-modes-2026-11-04.txt)._

## 1. The answer first

**Recommendation: use the MIT-licensed `dolby_vision` Rust library (also called libdovi) inside our own code, and don't write our own parser.** Don't ship the `dovi_tool` command-line program.

The library already does the conversion, and it gave the expected bytes on upstream's known-answer samples. Writing our own costs about 10,000 lines (the library is 9,618) and removes no legal risk that I can see, because the open question is about Dolby's rights, not the code's licence.

Three things stop this being final:

1. **No real P7 sample has run through it,** and we [have no legal source](../../research/reference-media/00-sources.md#2-dolby-vision-profile-7-what-we-found).
2. **The in-remux design hasn't been built** ([SRV-249](../../backlog/server.md)).
3. **Counsel hasn't looked at conversion** (PGM-012).

Terms used here:

- **RPU:** the per-frame Dolby Vision metadata.
- **Profile 7:** two video layers, as on UHD Blu-ray. Base layer plus enhancement layer.
- **FEL and MEL:** full and minimal enhancement layer.
- **Profile 8.1:** one layer, compatible with HDR10.

## 2. Context

[DR-16](../../product/00-product-plan.md#123-engineering-decisions-e1e16) (E7) proposes converting P7 to 8.1 on the server and never claiming FEL. [Plan 01 §5.6](../../plans/01-server.md#56-dolby-vision-profile-7--81) needs this during remux, so most TV devices can play these files in DV. [DR-51](../../product/00-product-plan.md#120-decision-log) allowed `dovi_tool` as a test-only tool, and **shipping it, or its library, is this decision**.

## 3. Evidence

| Check | Result | Limit |
|---|---|---|
| MEL mode 2 vs upstream's expected output | Byte-identical | One upstream frame |
| FEL mode 1 then mode 2 vs upstream | Byte-identical | One upstream frame |
| Convert a synthetic 176 MB stream | About 1,800 MB/s on this Mac | Not on an N100; not real P7 |
| Base layer after conversion | Picture data identical | Synthetic |
| Output into the HLS remux | `dvvC` written, plays on macOS and simulators | Doesn't show DV rendering |
| `ffmpeg \| dovi_tool \| ffmpeg` shell pipe | **Fails for live use.** Raw HEVC has no timestamps or DV label. One segment, no duration, no `dvvC` | This is why SRV-249 exists |
| FFmpeg alone | **Not enough.** `dovi_split` drops the enhancement layer with timestamps kept, but stays profile 7. `dovi_rpu` only offers strip and compression options | Read from `ffmpeg -h bsf=...` on the LGPL build |

New for this ADR, from the [check script](../../spikes/reference-media/check-fel-modes.sh):

| Path, on upstream's FEL sample | Output | Mapping curves |
|---|---|---|
| Source | Profile 7 FEL | Polynomial with 9 pivots, MMR, MMR |
| `convert -m 2` | Profile 8 | **Flattened:** polynomial with 2 pivots, three times |
| `convert -m 5` | Profile 8 | **Kept:** same shape as the source |
| Editor mode 1, then mode 2 | Profile 8 | Kept. It equals upstream's `fel_to_81.bin` |
| `convert -m 5`, all 48 frames | — | **Byte-identical to that chain** |
| Editor with `"mode": 5` | **Unchanged, still profile 7 FEL** | Not investigated. It's a trap to check for |

So modes 2 and 5 really differ, as upstream's docs say. The "mode 1 then 2" chain and mode 5 give the same bytes on this sample.

The library, read from its [local source](https://github.com/quietvoid/dovi_tool/tree/main/dolby_vision) at `dolby_vision` 3.4.0:

| Fact | Value |
|---|---|
| Licence | MIT |
| Direct and indirect dependencies read | `anyhow`, `bitstream-io`, `bitvec`, `bitvec_helpers`, `crc`, `crc-catalog`, `funty`, `radium`, `tap`, `tinyvec`, `wyz` |
| Their licences | MIT, Apache-2.0 or Zlib options, as declared in each crate's manifest |
| Per-frame functions | `parse_unspec62_nalu`, `convert_with_mode`, `write_hevc_unspec62_nalu` |
| Modes | To MEL, to 8.1 with mapping removed, to 8.1 with mapping kept, to 8.4, P5 to 8.1 |
| Other use | Also comes as a C library, through `cargo-c` |
| Size | 9,618 lines of Rust |
| Author | Listed as one person, `quietvoid`. The repo [shows](https://github.com/quietvoid/dovi_tool) 440 commits |

## 4. Options

| | **A. Use the library (recommended)** | B. Ship `dovi_tool` | C. Write our own | D. FFmpeg only |
|---|---|---|---|---|
| Works today | Library yes; our integration isn't built | On files, not live | No | **No** |
| Live remux | Possible, untested | **No**: pipe fails | Possible | No |
| Licence | MIT | MIT | Ours | LGPL |
| Licence notice | Must carry MIT text | Same | None | LGPL duties |
| Effort | Integration and tests | Low, but doesn't meet the need | About 10k lines plus test data we don't have | Patching FFmpeg |
| Legal question with Dolby | Same | Same | **Same**, as far as I can see | Same |
| Maintenance risk | One main author, so pin and be ready to fork | Same | All ours | Upstream, plus our patch |
| New Dolby profiles | Upstream may add them | Same | All ours | Depends |
| Clean-room rule ([DR-50](../../product/00-product-plan.md#125-experience-and-server-journey-questions)) | Fine: MIT, not GPL or decompiled | Fine | We've already read this code, so a "clean" rewrite isn't possible with this team | FFmpeg's source includes GPL parts, so keep sessions out of it |

**Writing our own wouldn't remove patent risk.** MIT covers the author's copyright. It gives no rights from Dolby. FFmpeg's own parser [cites a Dolby patent](https://lists.ffmpeg.org/pipermail/ffmpeg-devel/2021-December/289158.html) and the public [ETSI GS CCM 001](https://www.etsi.org/deliver/etsi_gs/CCM/001_099/001/01.01.01_60/gs_CCM001v010101p.pdf) specification, as read through a search summary. Counsel pending.

**Recommendation: A, Draft, awaits Sean.** To reduce single-author risk:

- Pin an exact version, and keep a copy of the source we can fork.
- Run upstream's known-answer samples in our own CI ([SRV-011](../../backlog/server.md)).
- Keep it behind a small `dovi` crate interface ([plan 01 §5.1](../../plans/01-server.md#51-module-map-rust-workspace)), so that it can be replaced.

## 5. SRV-249: how the rewrite runs in the remux

The spike showed what fails, and it didn't build what works. **None of these is built or tested.**

The steps needed for every option: drop the enhancement layer, rewrite each RPU, keep timestamps, and change the DV configuration from 7 to 8.1 so that `dvvC` comes out right. FFmpeg's `dovi_split` already handles the first step, with timestamps.

| Path | How it works | For | Against |
|---|---|---|---|
| a. Two FFmpeg processes with our rewriter between them, passing a **timestamped** container such as MKV or NUT | Replaces the raw HEVC that failed | Keeps FFmpeg as a separate program ([SRV-004](SRV-004-ffmpeg-build.md)), and it's cheap to try | Our rewriter must parse the container, and must rewrite its DV configuration, or `dvvC` will still say 7 |
| b. Helper process linking FFmpeg's libraries plus the library | Reads packets with timestamps, then rewrites and muxes | Direct. Could share a process with the [probe helper](../../backlog/server.md) | Linking brings LGPL duties ([SRV-004 §7](SRV-004-ffmpeg-build.md#7-two-other-tickets-could-change-this)). A crash takes the helper with it |
| c. Our own Rust remux for this path | MKV demux and fMP4 mux in the `packager` crate | No FFmpeg link. Full control over timing | Biggest job. Audio conversion still needs FFmpeg |
| d. A patched FFmpeg filter that calls libdovi | Adds a conversion option to the bit stream filter | Simplest pipeline | A fork-like patch, against [plan 01's](../../plans/01-server.md#55-playback-decision-remux-and-transcode) "minimal patch set". Needs someone to read FFmpeg's source, which includes GPL parts, under DR-50 |

**Recommendation, Draft, awaits Sean:** try (a) first, because it's cheapest and keeps the process boundary. Go to (b) if (a) fails, or if it's too slow on an N100. Treat (c) and (d) as last resorts.

**Also unproven:** seeking. Live HLS generates segments on demand ([SRV-074](../../backlog/server.md)), so any path must start at any keyframe with correct metadata.

## 6. SRV-250: which mode for FEL

**The question.** A FEL's mapping curves were designed to work together with its enhancement layer. We remove that layer, so should the curves stay?

| Mode | What it does | The argument for it | The risk |
|---|---|---|---|
| 2 | Flattens the mapping | Shows the base layer as is, close to what HDR10 viewers would see, with DV trims | Might lose intended tone or colour shaping |
| 5 | Keeps the mapping | Keeps the curves the colourist's tools produced, and this is upstream's expected `fel_to_81` output | The curves might expect a residual that's gone, so the picture may shift |

**I can't answer this, and neither can the bytes.** Only real FEL samples on a real display can ([SRV-250](../../backlog/server.md)), and we have neither. Reasoning alone would be a guess, and upstream's tool offering both suggests no one answer fits.

**Draft, awaits Sean: the interim default until SRV-250 runs.** My recommendation is mode 2, because it changes the least about the picture a viewer already gets from the base layer. That's reasoning, not evidence. Make the mode a single setting, so the answer can change without rework.

**MEL has no such question** on the sample we have: mode 2 matched upstream. Check it on real MEL too.

**Timing conflict.** SRV-005 is Phase 0, and SRV-250 is Phase 2. It also needs [PGM-021](../../backlog/program.md) samples that we can't get. So a final SRV-005 can't include the FEL answer. **Draft, awaits Sean:** I recommend splitting the decision. Tool choice can close once real samples or counsel allow it, with the FEL mode decided later in this same ADR.

**Copy check.** [`DV.FEL_DROPPED`](../../engineering/core/02-playback-core.md#33-reason-codes) says FEL detail "can't be shown on any Apple device". But we'd drop it for every P8-only device. It needs a look when this closes.

## 7. Gates before this ADR can close

| Gate | State | Needs |
|---|---|---|
| Five real P7 samples, FEL and MEL | **Open** | No legal source found. [Routes](../../research/reference-media/00-sources.md#routes-to-real-p7), Sean's call |
| A profile-8-only device | **Open** | [DR-48](../../product/00-product-plan.md#120-decision-log): no purchase now |
| Counsel on shipping conversion and on the Dolby name | **Open** | PGM-012 |
| In-remux design works | **Open** | SRV-249 |
| Speed on N100 | **Open** | Needs an N100 |

**The fallback, if real samples never arrive:** play the HDR10 base layer, [which plan 01 already names](../../plans/01-server.md#6-risks). P7 files would play in HDR10, not DV, on P8-only devices.

## 8. Questions for counsel

Counsel pending, through PGM-012:

1. Does converting P7 to 8.1, and shipping code that does it, need a licence from Dolby?
2. Does it matter that a server converts, not a device that displays?
3. May we say "Dolby Vision" in the UI and docs, given messages such as "Converted to a Dolby Vision format your device supports"?
4. Does open-sourcing the `dovi` crate change any of this?
5. What notice does MIT need in server packages?

## 9. Owner

**Draft, awaits Sean:** the ticket requires a named tool, licence and owner. Proposed: `dolby_vision` crate, MIT. Decision owner is Sean, and upkeep of the `dovi` crate and its tests is Claude's.

## 10. Not verified

- ~~The library hasn't run in-process in our code.~~ It has since 2026-11-05: [SRV-249](../../backlog/server.md) is built as path (a) in section 5, with Matroska as the pipe's container, and it passed on one real MEL film.
- Section 6 leans to mode 2 for FEL. The built code uses `To81MappingPreserved` (dovi_tool's mode 5), which matches upstream's `fel_to_81.bin`. No real FEL has run, so [SRV-250](../../backlog/server.md) still decides.
- All speed figures come from this Mac.
- Jumps into segments with RASL frames, with `EXT-X-INDEPENDENT-SEGMENTS` off, have run only in macOS AVPlayer ([SRV-081](../../backlog/server.md)).
- Licence facts come from crate manifests, not a full scan or SBOM.
- The patent and ETSI links come from search summaries. Neither was read in full, and I'm no judge of what they cover.
- Why the editor ignored `"mode": 5`.

## 11. Proposed tickets

Not added to the backlog. IDs get assigned on import.

| Title | Type | Priority, phase | Depends on | Acceptance |
|---|---|---|---|---|
| Spike SRV-249 path (a): timestamped pipe with an in-process rewriter | spike | P0, 0 | SRV-005 draft | HLS has real durations and a `dvvC` profile 8 box; RPUs match the known answer; seek tested |
| Known-answer DV tests in CI, using upstream's samples | test | P0, 1 | SRV-011 | Library upgrade fails CI if any expected output changes |
| Split SRV-005 into tool choice and FEL mode | docs | P0, 0 | — | Backlog matches Sean's decision |
| Review `DV.FEL_DROPPED` wording | design | P1, 2 | SRV-250 | Text correct on all P8-only devices |

## 12. The same conversion as a live Matroska stream (SRV-264, 2026-11-06)

HLS with fragmented MP4 can't carry TrueHD to the players that matter, so that route converts it and Atmos is lost. This route keeps both ([DR-56](../../product/00-product-plan.md#120-decision-log)). It's the first half of path (a) with nothing after it: FFmpeg reads the source's packets, the rewriter converts as they pass, and the bytes go out over HTTP. `server/crates/transcode/src/dv_matroska.rs` holds the code and its full reasoning. These are the choices a later reader might want to change.

| Question | Choice | Why |
|---|---|---|
| Reader | FFmpeg, as on the HLS route | It's the existing tested path, and every packet's bytes and time came through unchanged across one whole film. It does lose Matroska's discardable flag, and adds a keyframe flag to random access frames the source doesn't flag. An in-process reader could drop FFmpeg, and needs its own handling of tracks and unusual files |
| `HEAD` | Answers with headers and starts nothing | A process for no bytes helps nobody |
| `Range: bytes=0-` | Plain 200, the whole stream | FFmpeg-based players send it first, and it means what a plain `GET` means |
| Any other `Range` | 416, `Accept-Ranges: none` | The stream's made as it's sent, so there are no stable byte offsets. Ignoring the range would hand a resuming player the film's start |
| Seek | `?start_ms=`, a new request that replaces the old one | One viewer is at one place, so one session never runs two readers |
| Reader's start on a seek | A keyframe at least 500 ms before the target, and everything before the target is thrown away | FFmpeg lands a keyframe early, gives the first frames times of its own (41 ms out on the film), skips sound to its next major sync, and gives that packet the picture's time (84 ms out). All of that stays in the part thrown away |
| RASL frames after a seek | Left out, as at a film's start ([DR-60](../../product/00-product-plan.md#120-decision-log)). RADL frames stay | They show before the keyframe and need pictures this stream doesn't have. On HLS they stay, because a player coming from the segment before has those pictures. Here nothing comes before |
| Sound after a seek | Packets from the first picture on | So the two begin together. TrueHD can only be decoded from a major sync, so what's heard can start later: up to 102 ms on the film. Those packets are still sent, and aren't cut on a decoder's account |
| Times | The film's own, on every frame | As on every Dolby Vision route. Whether a real player accepts a first frame timed at 90 minutes is open, in [AND-156](../../backlog/android.md) |
| Header | Segment of unknown length, no Duration, no Cues, no SeekHead | None of them can be known when the header goes out. The enhancement layer's `hvcE` configuration goes too, because that layer has gone. The first picture's time goes in `X-Stream-Start-Ms` |
| HTTP/1.0 | Refused with 505 | It has no chunks, so a failed stream would look like one that ended |
| Failure | The body is cut off with no final chunk. Before the first frame it's a 500. `FailedRoute` is in `GET {id}/stream/status` | A truncated film mustn't look like a finished one. `DvRewrite` for the conversion, `Repackage { Matroska }` for the source or the reader. No restart: a player has the bytes and can ask again |

Not verified here: any real device, Dolby Vision on a screen, a player other than FFmpeg, a slow disk, or a real network. A plain copy with TrueHD isn't built ([SRV-283](../../backlog/server.md)). `ServerAbilities::today()` still says false, because it describes the LGPL build's own reach. The server binary has used this crate since SRV-273, and nothing plans with its abilities until SRV-060.
