# Server transcode spike: can the server convert video?

_Status: **spike, and no gate closed.** Conversion works on this Mac, and the tickets that need an N100 and real devices stay open. Product code is in [server/crates/transcode](../../server/crates/transcode/)._
_Run 2026-11-04 on an Apple M3 Max (10 performance and 4 efficiency cores), macOS 26.5.2, Xcode 26.1.1. FFmpeg 9.0.2, OpenH264 2.6.0, Kvazaar 2.3.2, libvpx 1.16.0 and SVT-AV1 4.1.0, all built from source: checksums in [results/sources.sha256](results/sources.sha256). Homebrew's GPL FFmpeg made the test clips, measured VMAF and gave the x264 and x265 comparison. Those are test tools under [DR-51](../../product/00-product-plan.md#125-experience-and-server-journey-questions), and they never ship. All video is synthetic. No window opened. Raw output: [results/](results/)._

## The short answer

- **Yes, the server can convert now, on this Mac.** HDR10 goes in, and correct SDR comes out as fMP4 HLS that macOS plays. The same route handled HDR10+, and the Dolby Vision 8.1 and profile 7 base layers. Keeping HDR at a lower bitrate works too.
- **Colours are right on the numbers.** Across 70 test patches, the error is ΔE ITP 0.8 to 1.2 on average, and 6.8 at the single worst patch. ΔE ITP is a colour-difference score where about 1 is just noticeable. Three known-wrong controls scored 27 to 65, and they failed as they should. No real screen was involved.
- **It stays LGPL.** The libraries report LGPL 2.1 or later, and there's no `--enable-gpl` and no `--enable-nonfree`.
- **Speed on this Mac is good, and it says nothing about an N100.** 4K to 1080p ran at 60 to 90 frames a second on VideoToolbox. Three to four ran at once above real time, on a Mac that other work was also loading.
- **The likely problem is the tone-map, not the encoder.** Our tone-map runs on the CPU and uses about 1.6 to 1.8 of this Mac's cores per 4K stream. An N100 has 4 slow cores. So **"3 at once on an N100" probably needs a GPU tone-map**, which is unbuilt. This is inference, not a measurement.
- **Boxes with no hardware encoder now have a fallback: OpenH264.** It's BSD, it's close to VideoToolbox's H.264 on VMAF here (about 4 points higher on the noisy clip, and up to 1.3 lower on the clean one), and it's real time on this Mac's full CPU. On the 4 efficiency cores it isn't: 7.6 to 20.7 frames a second. So weak boxes should rely on the client first. See [the recommendation](#what-about-a-box-with-no-working-hardware-encoder).

**Words used.**

- **Tone-map:** squeezing HDR into SDR's range.
- **PQ:** the HDR10 brightness code.
- **fMP4 HLS:** video in short fragmented MP4 files, listed in a playlist.
- **VideoToolbox:** Apple's hardware video encoder and decoder.
- **VMAF:** a picture-quality score out of 100.
- **PSNR:** a simpler quality score in decibels.
- **Real time:** 24 frames a second, for this test.

## 1. The build is LGPL

[results/licences.txt](results/licences.txt) comes from a small program asking each library, and [results/ffmpeg-buildconf.txt](results/ffmpeg-buildconf.txt) from `ffmpeg -buildconf`.

| Check | Result |
|---|---|
| All 7 libraries' reported licence | `LGPL version 2.1 or later` |
| `--enable-gpl`, `--enable-nonfree`, `--enable-version3` | None present |
| `ffmpeg -L` | GNU Lesser General Public License |
| Linked to `libx264` or `libx265` | No |
| Encoder licences read from their source | OpenH264 BSD 2-clause, Kvazaar BSD 3-clause, libvpx BSD with a patent grant file, SVT-AV1 BSD 3-clause Clear with a patent file |

**Kvazaar does have an FFmpeg wrapper,** `libkvazaar`, so no raw-frame piping was needed. Kvazaar has no CPU speed-ups on this Arm chip: it printed "no SIMD optimizations". Its x86 speed is unmeasured. Its default build is 8-bit, so it can't keep HDR.

**The product build differs from this spike's build.** [server/scripts/build-ffmpeg-lgpl.sh](../../server/scripts/build-ffmpeg-lgpl.sh) includes only OpenH264, the hardware encoders and the audio encoders. It stops if a forbidden flag appears, and it checks each download against a pinned checksum.

## 2. End to end, with colour measured

Every row is a real encode, packaged to fMP4 HLS, then read back two ways: by the LGPL decoder, and by macOS `AVPlayerItemVideoOutput` with no window. Patches are the colour test's own. Score is mean / worst ΔE ITP, on an ideal screen.

**Tolerance: mean 2 or less, worst 8 or less.** That's the limit [the colour test](../colour-scenarios/run_filters.py) already holds this curve to. It's looser than that test's "pass" band of mean 1 and worst 3, and by that stricter band every row here is "fail: subtle" because of one patch. That patch is P3 red at 203 nits, where the 65-point cube interpolates across the edge of the BT.709 range. A bigger cube wasn't tried.

| Row | Source to output | Encoder | LGPL decoder | macOS | Result |
|---|---|---|---|---|---|
| sdr-h264-vt | HDR10 4K to SDR 1080p | VideoToolbox H.264 | 0.81 / 6.8 | 1.14 / 6.8 | Within |
| sdr-hevc-vt | HDR10 4K to SDR 1080p | VideoToolbox HEVC | 0.90 / 6.8 | 0.90 / 6.8 | Within |
| sdr-h264-oh264 | HDR10 4K to SDR 1080p | OpenH264 | 0.93 / 6.8 | 1.01 / 6.8 | Within |
| sdr-hevc-kvz | HDR10 1080p to SDR | Kvazaar | 0.90 / 6.8 | 0.98 / 6.8 | Within |
| hdr10plus | HDR10+ to SDR | VideoToolbox H.264 | 0.80 / 6.8 | 1.14 / 6.8 | Within |
| dv81 | DV 8.1 base layer to SDR | VideoToolbox H.264 | 0.80 / 6.8 | 1.14 / 6.8 | Within |
| dv7-mel | DV 7 MEL base layer to SDR | VideoToolbox H.264 | 0.80 / 6.8 | 1.14 / 6.8 | Within |
| dv7-fel | DV 7 FEL base layer to SDR | VideoToolbox H.264 | 0.80 / 6.8 | 1.14 / 6.8 | Within. FEL is dropped |
| hdr-hevc-vt | HDR kept: 4K to 1080p, 10-bit | VideoToolbox HEVC | 0.52 / 2.6 | 0.52 / 2.6 | Within |
| hdr-dv81 | HDR kept from DV 8.1 base layer | VideoToolbox HEVC | 0.52 / 2.6 | 0.52 / 2.6 | Within. Dolby Vision gone |
| **ctl-relabel** | **Known wrong:** PQ relabelled BT.709 | VideoToolbox H.264 | 59.0 / 189 | 59.1 / 189 | Fails, as it should |
| **ctl-scale** | **Known wrong:** `scale` default, clips | VideoToolbox H.264 | 27.1 / 166 | 27.2 / 166 | Fails, as it should |
| **ctl-p5** | **Known wrong:** profile 5 with no reshaping | VideoToolbox H.264 | 64.6 / 205 | 64.6 / 205 | Fails, as it should |
| **ctl-hdr** | **Known wrong:** SDR picture labelled PQ | VideoToolbox HEVC | 166 / 318 | 166 / 318 | Fails, as it should |

**Tags, on all the SDR rows above.** ffprobe reads BT.709 primaries, transfer and matrix, limited range. macOS's frames carry `ITU_R_709_2` and report no HDR on the track. No mastering, HDR10+ or Dolby Vision data remained.

**Tags with HDR kept.** ffprobe reads BT.2020, PQ, BT.2020 matrix, 10-bit, `hvc1`. macOS reports HDR on the track, with `SMPTE_ST_2084_PQ` on frames and ST 2086 and MaxCLL present. Values survived exactly: 4,000-nit master peak, MaxCLL 4,000, MaxFALL 400.

**What these runs can't show.** The patches are flat colours that barely move, so bitrate hardly matters to them. They test the colour route, not how an encoder treats colour on hard pictures. The 8.1, 7 and HDR10+ clips carry stock metadata on a true HDR10 picture, so real titles could differ.

### The picture's brightness is a choice to check

Through this curve, greys show as: 26 nits as 12.8, 100 as 42, 203 as 63, 1,000 as 96, 2,000 and 4,000 both as 100. Two things follow, both for [SRV-266](../../backlog/server.md):

- **It's on the dim side.** macOS's own tone-map shows 203 nits as about 79, against 63 here. The colour test already called this a look decision needing a real screen and real footage.
- **The top two greys merge at 8 bits.** The colour test's suggested acceptance, "greys stay distinct up to the source peak", isn't met above about 2,000 nits.

### New traps found

Each of these was hit for real and is handled in the product code.

| Trap | What happened | Fix |
|---|---|---|
| HDR metadata on an SDR stream | Mastering and light-level data stayed on the SDR output (ctl-relabel), telling a player the wrong thing | Delete it with the `sidedata` filter |
| `FRAME-RATE` in the master playlist | macOS refused a PQ variant without it (-1002) and played the same one with it. This answers the question [SRV-002](../server-media/RESULT.md) left open, on this one case | Always write it |
| A seek's timestamps | After `-ss` with `-output_ts_offset`, segments still restart at 0, and the offset lands in an edit list. Segment 12 read as 0 s, not 24 s | `movflags=+frag_discont`, and turn edit lists in the kept init segment into free space |
| Container length vs video length | The sound runs a little past the last frame, so the playlist listed a segment that never came | A tail under 0.5 s joins the last segment |
| `-color_trc` on a raw source | The tag didn't reach the file, so it read as SDR and the plan changed | Tag with `setparams` |
| Our own test build | No `rawvideo` or `wrapped_avframe` encoder, so the self-test couldn't read pixels. The self-test caught this | Added both. Neither does real encoding |

## 3. Speed and quality

**This is an Apple-silicon Mac, not an N100.** Other agents were using this Mac, with load averages of 11 to 24, so repeat runs moved by up to about a factor of two. Read these as rough. Clips are 5 seconds. [Raw results](results/speed.json), [second pass](results/speed-extra.json), [quality](results/quality.json).

### 4K to 1080p, tone-mapped, by encoder

Source: synthetic 4K 10-bit HEVC, moving detail with film-like noise, 40 Mbit/s.

| Encoder | Licence | Frames a second, 8 Mbit/s | CPU cores used | Notes |
|---|---|---|---|---|
| `h264_videotoolbox` | Apple framework | 79 | 5.9 | |
| `hevc_videotoolbox` | Apple framework | 66 | 4.9 | |
| `libopenh264` | BSD | 25 to 51 | 3.6 to 6.2 | Moved a lot between runs |
| `libkvazaar` ultrafast | BSD | 13, and 31 at 4 Mbit/s | 3.4 to 6.9 | No CPU speed-ups on Arm |
| `libvpx-vp9` realtime | BSD | 29 | 5.3 | Many TVs and older devices can't decode it in real time, from general knowledge |
| `libsvtav1` preset 12, 8 | BSD Clear | 36, 38 | 6.6, 7.8 | Many TVs and older devices can't decode AV1 (ADR SRV-004) |
| `hevc_videotoolbox` main 10, HDR kept, no tone-map | Apple framework | 92 | 2.2 | |

**Where the time goes, with no encoder:**

| Stage | Frames a second | CPU cores |
|---|---|---|
| Decode only, software | 123 | 7.0 |
| Decode only, VideoToolbox | 159 | 0.3 |
| Decode, scale and `lut3d`, software decode | 63 | 8.1 |
| Decode, scale and `lut3d`, VideoToolbox decode | 82 | 6.1 |

So the scale and `lut3d` steps cost nearly all the CPU, even with hardware decode. At 24 frames a second, that's about 1.6 to 1.8 of these cores per 4K stream.

Cheaper scaling helped little: bilinear gave 84 frames a second against 77, with the same colours. Scaling in VideoToolbox (`scale_vt`) dropped the CPU to 4.2 cores, at 70 frames a second.

### How many at once stay above real time

| Encoder | Most at once above 24 frames a second | Slowest stream at that count | Next step up |
|---|---|---|---|
| `h264_videotoolbox` | 3 | 34.5 | 4 at once: 20.1 |
| `hevc_videotoolbox` | 4 | 27.9 | 6 at once: 19.8 |
| `libopenh264` | 2 | 29.7 | 3 at once: 22.6 |

The same source, the same tone-map, 8 Mbit/s. The load from other work limits these, so an idle Mac may do more.

### Quality against a lossless reference

All through the same filter chain. Both clips are synthetic, so these say nothing firm about real films. VMAF wasn't trained on this kind of picture. **Use it only to compare encoders with each other.**

| Encoder | Noisy, 8 Mbit/s: VMAF, PSNR | Noisy, 4 Mbit/s | Clean, 8 Mbit/s | Clean, 4 Mbit/s |
|---|---|---|---|---|
| `h264_videotoolbox` | 78.9, 34.3 dB | 72.2, 33.2 | 95.6, 43.9 | 92.7, 41.2 |
| `hevc_videotoolbox` | 82.3, 35.0 | 76.6, 34.0 | 96.0, 44.4 | 93.5, 41.4 |
| `libopenh264` | **82.6, 34.8** | **76.0, 33.6** | **95.5, 44.0** | **91.4, 40.8** |
| x264 veryfast, test tool only | 77.3, 35.2, at 10.9 Mbit/s | 69.3, 33.5, at 4.7 Mbit/s | 96.4, 45.5 | 93.5, 42.1 |
| x265 veryfast, test tool only | 85.7, 36.0 | 81.3, 34.7 | 96.4, 45.4 | 93.4, 42.1 |
| `libkvazaar` ultrafast, first pass | 84.5, 36.0 | 77.7, 34.4 | – | – |
| `libvpx-vp9` realtime, first pass | 85.4, 35.4 | 80.9, 34.2 | – | – |
| `libsvtav1` preset 12, first pass | 88.1, 35.9 | 83.7, 34.8 | – | – |

x264 overshot its target on the noisy clip because no rate cap was set, so those two cells aren't a fair comparison.

## What about a box with no working hardware encoder?

This covers a Pi, some NAS boxes, and a PC with no GPU or a broken driver.

**The stand-in I used.** The 4 efficiency cores of this Mac at background priority. **I can't calibrate that against an N100 or a Pi.** It shows the order of magnitude only. Picture: synthetic, noisy, 8-bit SDR out, through the CPU tone-map.

| Case, OpenH264 | All 14 cores, frames a second | 4 efficiency cores |
|---|---|---|
| 4K to 1080p, 8 Mbit/s | 25 to 51 | 9.7 |
| 1080p to 1080p, 8 Mbit/s | 76 | 17.5 |
| 4K to 720p, 4 Mbit/s | 74 | 7.6 |
| 1080p to 720p, 4 Mbit/s | 117 | 20.7 |
| x264 veryfast, 4K to 1080p, 8 Mbit/s, test tool | 47 | 6.7 |

### Recommendation, ranked

1. **Don't convert on the box: let the client tone-map, or play directly.** This costs the server nothing and keeps the file's quality. The engine already prefers it. It only helps where a client can do it, and that isn't shown yet for most clients ([list below](#which-clients-can-tone-map-on-the-device)).
2. **OpenH264 from our own LGPL build, as the software fallback.**
   - **Measured:** VMAF 82.6 and PSNR 34.8 dB on the noisy clip at 8 Mbit/s, and 95.5 and 44.0 dB on the clean clip. Against VideoToolbox's H.264 it's about 4 VMAF points higher on the noisy clip and up to 1.3 lower on the clean one. On the clean clip it's 1 to 2 points below x264 veryfast.
   - **Speed:** 25 to 51 frames a second on this Mac, against 7.6 to 20.7 on the efficiency cores.
   - **Limits:** 8-bit H.264 only, so HDR can't be kept. A weak box won't reach real time from these numbers, even at 720p. So it fits a capable PC with no GPU, not a Pi or a low-power NAS.
   - **The self-test offers it only if it's fast enough on a 720p test picture.** That test is easy, so it can pass on a box that then can't keep up with a real film. That needs fixing: see [proposed edits](#proposed-edits-for-others).
3. **Owner-supplied FFmpeg with x264 or x265, as an expert option.** [ADR SRV-004](../../docs/adr/SRV-004-ffmpeg-build.md) option B. Our self-test checks it like any other build, and the code already knows `libx264` and `libx265`. It isn't faster at this: x264 veryfast gave 47 frames a second on all cores and 6.7 on efficiency cores. So it adds some quality, and it doesn't rescue a weak box. x265 could keep HDR in software, which wasn't run. On SDR it managed about 32 frames a second on all cores.
4. **Otherwise say plainly that this box can't convert this film.** The plan then fails with a reason, and [SRV-234](../../backlog/server.md) tells the owner which files are affected. [SRV-242](../../backlog/server.md)'s "direct play tier" remains right for a Pi.

Kvazaar, VP9 and AV1 aren't recommended. Kvazaar has no speed-ups on Arm and can't keep HDR by default. Many devices can't decode the other two, and they're slower than OpenH264 in the middle of the range.

### Which clients can tone-map on the device

**From [research/surfaces/](../../research/surfaces/) only. All unverified: no device was tested.** The research barely covers this.

| Client | What the research says | Source |
|---|---|---|
| Windows desktop app (libmpv) | "Windows: HDR10 yes, DV tone-mapped", about Dolby Vision on PCs | [desktop-console-web-server.md, line 425](../../research/surfaces/desktop-console-web-server.md) |
| Linux desktop app | mpv 0.41 makes `gpu-next` the default. It doesn't say what that does on an SDR screen | [Same file, line 129](../../research/surfaces/desktop-console-web-server.md) |
| Firefox on Windows | HDR video since version 153 with "no tone mapping yet", so **no** | [Same file, line 302](../../research/surfaces/desktop-console-web-server.md) |
| Vega sticks | DV must play the HDR10 base or be tone-mapped, and it doesn't say where | [google-amazon.md, line 415](../../research/surfaces/google-amazon.md) |
| Apple, Android TV, Fire TV, smart TVs, Xbox | Nothing on tone-mapping to an SDR screen on the device | – |

**So plan on the server tone-map being needed.** A research pass on this is worth doing. macOS's own conversion was measured in [the colour test](../colour-scenarios/RESULT.md#scenario-9-what-macos-really-does), for frames handed to an app, on no real screen.

## 4. Product code status

Everything below is in [server/crates/transcode](../../server/crates/transcode/). It has run on this Mac only.

| Ticket | Acceptance text | Status |
|---|---|---|
| [SRV-070](../../backlog/server.md) Supervisor | "Crashed FFmpeg restarts and the session resumes within 3 s" | **Met on this Mac.** A killed FFmpeg resumed in 0.64 s, on an easy picture. Hung and repeatedly crashing processes are handled. Gap: if the server itself is killed, a running FFmpeg isn't stopped |
| [SRV-071](../../backlog/server.md) Self-test | "Overview shows working encoders; broken driver flagged with fix" | **Half.** Real encode, decoded and compared, per encoder, with a fix message. It really flagged VideoToolbox as broken inside a sandbox. A stand-in also proved the VAAPI case. Not on the Overview screen yet. Not re-run on driver change |
| [SRV-077](../../backlog/server.md) Tone-map | "SDR output matches the reference named in SRV-266 within a stated tolerance" | **Route built, CPU only, ticket open.** The ticket says GPU, and SRV-266 hasn't named a reference. Uses this spike's reference, flagged in the code |
| [SRV-074](../../backlog/server.md) HLS | "Apple, Android, browsers play output; seek < 1 s on LAN" | **Part.** Transcode sessions only: no remux or audio-only sessions. macOS plays them, with no other client tried. Seek: 0.55 to 0.69 s on patches, **1.15 s on moving 4K, over the limit**. Routes are in `mp-api` with sign-in and OpenAPI since [SRV-273](../../backlog/server.md) |
| [SRV-217](../../backlog/server.md) Typed pipelines | "Pipelines are typed data; each back-end generator has golden tests; no hand-built FFmpeg command strings (lint)" | **Part.** Typed job and golden tests. No lint. Filter text is built in one module |
| [SRV-072](../../backlog/server.md) Intel, NVIDIA | "3 concurrent 4K→1080p transcodes on N100 without buffering" | **Not met, not run.** Arguments are written from public docs and pinned by tests. No Linux build, no hardware |
| [SRV-073](../../backlog/server.md) VideoToolbox | "Each path passes the transcode test suite on reference hardware" | **Passes on this one Mac** |
| [SRV-220](../../backlog/server.md) Version check | "server refuses unsupported FFmpeg with a fix message" | **Part.** Refuses below major version 9 with a fix. Not wired to startup |
| [SRV-267](../../backlog/server.md) Tags | "Every delivery path keeps tags and metadata in a test on synthetic clips" | **Part.** Tested on the transcode paths only |
| [SRV-078](../../backlog/server.md) Cache cap | "Cache never exceeds configured size" | **Not built.** Encoding stops 30 segments ahead, and stop deletes the folder |

**Played through macOS by product code,** [results/product-play.json](results/product-play.json). Each run also seeks to 30 s, then plays on for 8 s:

| Run | First frame | Seek | Played in 8 s | Stalls | Colour mean / worst |
|---|---|---|---|---|---|
| Patches, SDR H.264 VideoToolbox | 0.37 s | 0.66 s | 8.0 s | 0 | 1.16 / 6.8 |
| Patches, SDR HEVC VideoToolbox | 0.71 s | 0.69 s | 8.0 s | 0 | 0.91 / 6.8 |
| Patches, SDR OpenH264 | 0.60 s | 0.55 s | 7.7 s | 0 | 0.97 / 6.8 |
| Patches, HDR kept, HEVC VideoToolbox | 0.54 s | 0.55 s | 7.8 s | 0 | 0.52 / 2.6 |
| Moving 4K, SDR H.264 VideoToolbox, 2 s segments | 0.99 s | **1.15 s** | 8.0 s | 0 | – |
| Moving 4K, SDR H.264 VideoToolbox, 4 s segments | 1.38 s | **1.54 s** | 8.0 s | 0 | – |
| Moving 4K, SDR OpenH264, 2 s segments | 1.39 s | **1.59 s** | 8.1 s | 0 | – |

Segments default to 2 s because 4 s made seeks slower. Stopping a session removed its folder in every run.

**What the server reports here**, from the self-test and not a list: `video_encoders: [Hevc, H264]`, `audio_encoders: [Eac3, Aac, Ac3]`, `remux: true`, and `dv_rewrite`, `matroska_stream`, `p5_reshape` and `hlg_to_pq` all false. Inside the command sandbox, VideoToolbox correctly reports broken, and the list becomes `[H264]`, from OpenH264.

**Profile 5 is refused.** Whatever the plan says, a P5 or profile 10 source gets `NeedsReshaper`, because with no reshaping step the colours are wrong.

## Not tested

- **An N100, Quick Sync, VAAPI, NVENC, AMF, Rockchip, or any Linux or Windows build.** No line of those paths has run. The build script's Linux branch hasn't run either.
- **Any real screen or TV, or any real film.** Picture look is unjudged.
- **Any client but macOS.** No Apple TV, Android, browser or TV.
- **Real Dolby Vision or HDR10+ grades.** Stock metadata on synthetic pictures.
- **`hevc_videotoolbox` encodes with B-frames.** They're off everywhere, for exact segment times, at some quality cost.
- **Long runs, sound sync over a long film, or real files with odd timing.** Sound was checked only as a stream with the right codec in the output. Nobody listened.
- **Variable frame rate sources, interlaced sources, or files with a rotated picture.**
- **GPU tone-mapping and `libplacebo`.**

## Proposed edits for others

These aren't made. They're outside this spike's folders.

**`core/`:**

1. **`ServerAbilities::today()` should stop claiming none.** Its comment says "no video encoder at all", which is no longer true of the build. A real server now reports from `mp_transcode::SelfTest::abilities()`. Keep `today()` only as a test floor, renamed or with the comment corrected.
2. **Per-encoder bit depth.** `video_encoders: Vec<VideoCodec>` can't say that OpenH264 is 8-bit only. If a client vouches for 10-bit H.264, the engine can plan one, the job refuses, and reporting `FailedRoute::VideoEncode` then rules out H.264 entirely. Proposal: `{codec, max_bit_depth}`.
3. **A separate `tone_map: bool`.** Today, `video_encoders` means both. So a failed tone-map test takes away plain SDR re-encoding too. That's safe, but it's more than necessary.
4. **A speed or size limit.** The engine can't know a box only keeps up at 720p. Proposal: a measured maximum height for real-time work per encoder, from a harder self-test using the real tone-map.
5. **HLG on an SDR screen, when re-encoding.** The engine plans `Transcode` at 8 bits with `Picture::HlgAsSdr`. The job does a real conversion there, as it costs nothing extra once re-encoding: end-to-end ΔE ITP 0.8 to 0.9 mean, 5.1 worst. The engine should plan `ToneMap { to: Sdr }`, and `expected` should say `Sdr`.
6. **`core_mediainfo` should carry the claimed peak:** ST 2086 maximum and MaxCLL. The server reads them itself for now, because the curve depends on the peak. With no claim it assumes 4,000 nits.
7. **Commit order.** `server/` now depends on `core-decision`, and it uses fields that are uncommitted in `core/` today, such as `p5_reshape`. **Commit `core/` first, or the server won't build from a clean checkout.** A later breaking change in `core-decision` now also breaks `server/`.

**`docs/adr/SRV-004-ffmpeg-build.md`:** §3's "didn't test any hardware path" and §4's "OpenH264 lower quality (general knowledge)" can both be updated from this report. Rule 5's CI check now exists as a build-script check, and isn't in CI yet. Add §8 question on OpenH264 from source.

**`backlog/server.md`, new or changed tickets, IDs to be assigned on import:**

| Title | Priority | Acceptance |
|---|---|---|
| GPU tone-map, or a proven CPU alternative, on N100 | P0 | 3 streams at once above real time on an N100, within the same colour tolerance. Name the route |
| Run this suite on an N100 with Quick Sync | P0 | Self-test passes, colours within tolerance, speed recorded |
| Mount HLS routes in `mp-api` with sign-in and OpenAPI ([SRV-273](../../backlog/server.md), since built) | P0 | Spec test passes. No route reachable without auth |
| Harder self-test using the real tone-map and a real size | P1 | Reports the largest size that stays above real time |
| Stop FFmpeg if the server is killed outright | P1 | No FFmpeg left running after `kill -9` of the server |
| Build and CI job for the LGPL FFmpeg on Linux | P0 | The integration test runs in CI with `MP_REQUIRE_TRANSCODE=1` instead of skipping |
| Research pass: which clients tone-map on the device | P1 | Each surface has a sourced answer, then a device check |

**[SRV-266](../../backlog/server.md):** decide on the brightness point above (203 nits as 63 or as about 79) and whether merging 2,000 and 4,000 nits is acceptable. Both need a real screen.

**`docs/legal-check-list.md`, new rows under [DR-54](../../product/00-product-plan.md#120-decision-log):**

| Area | Working assumption we build on | Risk if wrong |
|---|---|---|
| H.264 and HEVC encoding patents | Using a hardware encoder through FFmpeg and encoding with a source-built encoder are both fine to build and test. Nothing here is published until checked | Encoders removed from what we ship, or licences needed |
| OpenH264 from source | BSD covers the code. Cisco's patent cover applies only to Cisco's own binary under its conditions, so ours has none. Cautious route: build and test, and don't publish. `SKIP_OPENH264=1` builds without it | Fallback changes to downloading Cisco's binary at the owner's request, or goes |
| Owner-supplied GPL FFmpeg | As ADR SRV-004 §8: an owner's own file creates no duty for us. Code knows the names `libx264` and `libx265`, and we don't supply them | Those names may need to go, or need a statement |
| Static LGPL `ffmpeg` with OpenH264 inside | Same as row 3 and ADR SRV-004 §7. Publishing needs source and relinking materials for both | Packaging changes |
| AV1 and VP9 encoders' patent terms | Not shipped. Spike only | None today |

## To rerun

The spike, in order. These need Homebrew's FFmpeg for clips and `../server-media/scripts/get-dv-tools.sh` to have run. The Python and Swift steps need to run outside Claude Code's command sandbox, or VideoToolbox won't open.

```bash
cd /Users/snds/Projects/media-player/spikes/server-transcode && scripts/get-sources.sh && scripts/build-all.sh && python3 -I scripts/make_clips.py && DEVELOPER_DIR=/Applications/Xcode_26.1.1.app/Contents/Developer xcrun swiftc -O -parse-as-library -framework AVFoundation apple/TranscodeProbe.swift -o build/TranscodeProbe && python3 -I scripts/e2e.py && python3 -I scripts/speed.py && python3 -I scripts/speed_extra.py && python3 -I scripts/speed_720.py && python3 -I scripts/quality_check.py
```

The product's FFmpeg and tests:

```bash
cd /Users/snds/Projects/media-player/server && scripts/build-ffmpeg-lgpl.sh && MP_REQUIRE_TRANSCODE=1 cargo test --locked -p mp-transcode -- --nocapture
```

Product code played through macOS, once the spike's clips and probe exist:

```bash
cd /Users/snds/Projects/media-player/server && cargo build -p mp-transcode --example serve_hls && cd ../spikes/server-transcode && python3 -I scripts/product_play.py
```

`build/` holds the intermediates and is safe to delete.
