# SRV-001, SRV-002 and SRV-003 spikes: server media pipeline

_Status: **no gate closed.** The designs hold up, and each gate needs something this Mac doesn't have. Throwaway code, not product code._
_Run 2026-11-03 and 04. Rust 1.99.0, static LGPL FFmpeg 9.0.2 built from source, Xcode 26.1.1, Media3 1.11.1. Test-only tools, allowed by [DR-51](../../product/00-product-plan.md#125-experience-and-server-journey-questions): dovi_tool 2.3.4 (MIT), MKVToolNix 103.0 (GPL-2.0). Raw output: [results/](results/)._

| Gate | Status | What it still needs |
|---|---|---|
| [SRV-001](../../backlog/server.md) scan and home query | **Query passes. Scan time not proven** | An Intel N100, real files and a real disk |
| [SRV-002](../../backlog/server.md) remux HEVC, DV 8.1, TrueHD | **Remux keeps DV data intact and plays on macOS. Gate open** | Real Apple TV and Android TV, and real DV files |
| [SRV-003](../../backlog/server.md) DV profile 7 → 8.1 | **Conversion works on one real MEL film and on synthetic streams. Gate open** | Four more P7 samples, including FEL ([PGM-021](../../backlog/program.md)), and a profile-8-only device |

## SRV-001: scanning 50,000 files

Limit: under 30 minutes on an N100, home query p95 under 120 ms.

| Measure | Result |
|---|---|
| First scan, 50,025 files, 4 workers | **32.4 min**, average 26 files a second |
| Steady rate after a slow start | About 33 files a second, which is about 25 min for the set |
| First 8 minutes | Far slower, about 5 files a second. **Cause unknown** |
| Home query p95, 50,025 items, 3 users, 46,716 history rows | **30 ms**; p99 32 ms |
| Rescan, nothing changed | 3 s |
| 25 deliberately broken files | All recorded as errors. None stalled the scan |
| Database size | 20 MB |

**Why this doesn't close the gate.** It ran on Apple efficiency cores at background priority as a rough stand-in for an N100, and that's a comparison I can't calibrate. The files were clones of four small templates on an SSD. A NAS with spinning disks reading real files could be much slower. Home query time during the scan was also measured before history rows existed, so that figure is not meaningful and isn't quoted.

**Main finding: starting ffprobe is most of the cost.** At normal priority, a probe took 27 ms and starting the program took 24 ms of that. So a long-lived probe helper should remove most of the scan's time ([SRV-248](../../backlog/server.md)). It also keeps crash isolation, which linking FFmpeg into the server would lose. This is calculated from those timings, not yet built.

## SRV-002: remux to fMP4 HLS

The HDR10 source is synthetic: 60 s of 4K HEVC 10-bit PQ with TrueHD 5.1. Homebrew's GPL FFmpeg only made the source. The remux used the LGPL build. The Dolby Vision results have [their own section](#srv-002-dolby-vision-81).

| Measure | Result |
|---|---|
| Video remux, 60 s of 4K | 0.19 s |
| TrueHD to E-AC-3 640k, 60 s | 0.48 s, with FFmpeg's LGPL encoder |
| LGPL build | 0 GPL flags, no x264 or x265, 4 linked libraries, 19 MB per binary |

Players, reading the flag from decoded frames where a frame appeared:

| Stream | macOS AVPlayer | iOS and tvOS simulators | Android TV emulator, ExoPlayer |
|---|---|---|---|
| 4K HDR10 video alone | not run alone | **Plays, PQ + BT.2020** | Parsed, PQ seen; **decoder failed** |
| 720p HDR10 video | not run | **Plays, PQ + BT.2020** | Parsed, PQ seen; **decoder failed** |
| E-AC-3 audio alone | Plays | Plays | Parsed; no decoder, did not play |
| TrueHD in fMP4 alone | not run | not run | Parsed; no decoder, did not play |
| Full playlist: 4K HDR10 + E-AC-3 | **Plays, PQ + BT.2020** | **Fails** (-11868) | Parsed; decoder failed |
| Full playlist: 4K HDR10 + TrueHD | **Refused** (-11848) | **Refused** (-11848) | Parsed; decoder failed |

What this tells us:

1. **Remuxing needs no GPL code.** The stream copy and E-AC-3 conversion both ran on the LGPL build, which supports A8.
2. **Apple needs a converted audio track.** It refuses TrueHD in HLS, as the research predicted.
3. **Playlist attributes matter.** A playlist without `RESOLUTION`, `FRAME-RATE` and `VIDEO-RANGE` failed on macOS (-12927), while the full one played. I didn't test which attribute is the one that matters. The generator must write all of them ([SRV-247](../../backlog/server.md)).

Still open:

- **The full playlist fails on simulators but plays on macOS.** Video alone and audio alone both play on the simulators. I don't know if this is a simulator limit. It might be a real problem, so it has to be tested on an Apple TV.
- **ExoPlayer reports TrueHD in fMP4 as 2 channels.** The source has 6. This could be the remux or how ExoPlayer reads it. Check on hardware before relying on TrueHD passthrough.
- **Android playback is unproven.** The emulator's decoder failed on all 10-bit HEVC, even 720p, so nothing here shows Android can play this.
- **Correct HDR on a real screen.** Nothing here tests what a TV displays.
- **Licensing.** Counsel still needs to look at E-AC-3 encoding and HEVC patents (PGM-010, PGM-011).

## SRV-002: Dolby Vision 8.1

**Short answer: the LGPL remux keeps Dolby Vision intact.** Every picture and metadata record came back identical, and the file is labelled as DV. What it can't show is a TV actually displaying DV.

The source adds generated 8.1 metadata to the same synthetic video, and `mkvmerge` wraps it in MKV the way real files are made. Metadata here means the RPU, the per-frame Dolby Vision data.

| Check | Result |
|---|---|
| Remux, 60 s of 4K | 0.11 s, LGPL build |
| 1,439 frames out of the HLS, compared with the source | Picture data **identical**; RPU file **byte-identical** |
| DV label | `dvvC` box written, profile 8, level 6, compatibility 1 |

| Stream | macOS AVPlayer | iOS and tvOS simulators | Android TV emulator, ExoPlayer |
|---|---|---|---|
| `hvc1` + `dvvC`, direct media playlist | **Plays, PQ, `dvvC` seen** | **Plays, PQ, `dvvC` seen** | Read as Dolby Vision; **decoder failed** |
| `dvh1` + `dvvC`, direct media playlist | **Plays, PQ, `dvvC` seen** | **Fails** (-11833) | not run alone |
| `hvc1` multivariant, with `SUPPLEMENTAL-CODECS` | **Plays**, with or without E-AC-3 | **Fails** (-11868) | Read as Dolby Vision; **decoder failed** |
| `dvh1` multivariant | **Plays**, with or without E-AC-3 | **Fails** (-11848) | Read as Dolby Vision; **decoder failed** |
| HDR10 multivariant, no DV, no audio (control) | **Plays** | **Fails** (-11868) | not run |

What this tells us:

1. **`hvc1` is the safer label.** It played on every Apple target, and `dvh1` failed on the simulators. The expected fallback is that a device without DV plays the same stream as HDR10, which needs real devices to confirm ([SRV-251](../../backlog/server.md)).
2. **The simulators' multivariant failure isn't about DV or audio.** The control has neither and fails the same way. So the earlier open question is narrower now, and I still don't know the cause.
3. **ExoPlayer maps both labels to `video/dolby-vision`.** It reported `dvh1.08.06` from the playlist and `dvhe.08.06` from the file. With the `dvh1` multivariant it reported "Full range", though the source is limited range. I don't know why.

What this doesn't show:

- **That DV rendering happened.** Decoded frames report PQ on macOS, which is also what the HDR10-compatible base layer would report. Seeing `dvvC` only shows AVFoundation read the label.
- **Anything on Android.** The emulator has no DV decoder and fails on 10-bit HEVC anyway.

## SRV-003: profile 7 → 8.1

**Short answer: the conversion path works, and the gate stays open.** The gate needs five real P7 samples played on a profile-8-only device. We have one real sample, and no such device.

### One real film (2026-11-05)

Sean's own file, tested under [DR-53](../../product/05-decision-recommendations.md#dr-53-real-dolby-vision-samples): read only, kept outside the repo, temporary output deleted. [Measurements](results/srv-003-private-real-file.txt).

- **Every frame converts.** All 328,232 frames went from profile 7 MEL to 8.1 at 67 x real time, with no errors. In three 60 s samples the base layer was unchanged, byte for byte.
- **Dolby Vision and TrueHD Atmos fit in one Matroska file** in all three samples ([DR-56](../../product/00-product-plan.md#120-decision-log)).
- **macOS's player accepts the HLS version**, with the `dvvC` box intact. That doesn't show Dolby Vision was rendered.
- **The product's conversion ran on real film** at 6.5 to 8.6 x real time, 4K to 1080p. Video only, and no one judged the picture. Jumping to mid-film took 1.61 s, over the 1 s limit.
- **[SRV-249](../../backlog/server.md) keeps timestamps, in product code.** The tests above used mkvmerge, because a shell pipe loses them. The product's rewriter then ran on the whole film: 328,230 frames in 3,124 segments at 110 x real time, every picture byte and show time matching the source, no faults. It leaves out the film's first 2 frames, which HEVC says a decoder must not show: see the [measurements](results/srv-003-private-real-file.txt). Video only.
- **The film now runs as a whole HLS session ([SRV-081](../../backlog/server.md)), on macOS.** All 328,230 frames came over HTTP and matched the source, and a one-bit fault placed mid-film was caught at its own frame. In macOS AVPlayer, jumps landed on the target frame in 207 to 281 ms and matched continuous playback, on segments with and without RASL frames, with `EXT-X-INDEPENDENT-SEGMENTS` off because it isn't true of this film. Nothing has run on a real TV device, and no other player has been tried. TrueHD is converted to E-AC-3 on this route, so Atmos is lost on it. [SRV-264](../../backlog/server.md) is the route that keeps it.
- **Dolby Vision and TrueHD now stay together in a live Matroska stream ([SRV-264](../../backlog/server.md)), over loopback on this Mac.** Across the whole film, 328,230 frames and 16,427,713 TrueHD packets came over HTTP and matched the source byte for byte, with 2 RASL frames left out by rule and no TrueHD packet left out. One-bit faults placed mid-film in the picture and in the sound were each caught at the packet worked out beforehand. 24 seeks reached the first whole frame in a median of 33 ms, worst 37 ms. FFmpeg's demuxer and decoders read it with no errors. Nothing has run on a real device, so Dolby Vision on a screen and Atmos through a receiver are still unshown ([AND-156](../../backlog/android.md)).
- **New problem: PGS subtitles.** All 19 image subtitle tracks use zlib compression, and our LGPL FFmpeg builds have no zlib, so they couldn't read them. [SRV-278](../../backlog/server.md) fixed the server's build, and all 19 tracks now decode on this film. This spike's own build still has no zlib. Before the fix, those tracks looked healthy and simply showed nothing: [SRV-280](../../backlog/server.md).

**What this can't prove:** FEL, other encoders, a profile-8-only device, or how the picture looks. It's one film, so it counts as one sample of five.

### Synthetic streams

**Known-answer check.** dovi_tool ships sample FEL and MEL metadata (one frame each) with expected output. FEL and MEL are the two kinds of P7: full and minimal enhancement layer.

| Sample | Conversion | Against upstream's expected file |
|---|---|---|
| MEL | Mode 2 | **Byte-identical** |
| FEL | Mode 1, then mode 2 | **Byte-identical**. Upstream's expected file comes from this chain |
| FEL | Mode 2 directly | Different by design. Upstream's docs say it removes the luma and chroma mapping |

**Stream check.** I built dual-layer P7 streams from the 4K base layer, a 1080p test-pattern enhancement layer and those samples repeated for 1,439 frames. These are **not real P7**: a P7 player wouldn't show a sensible picture. They only test the plumbing.

| Check | Result |
|---|---|
| P7 in MKV, read back with the LGPL build | Profile 7, enhancement flag set, nothing lost |
| Convert 176 MB, FEL and MEL, enhancement layer dropped | About 0.10 s, about 1,800 MB/s, on this Mac at normal priority |
| Output | Profile 8, no enhancement data, every RPU matches the known-answer output |
| Base layer picture data | **Identical** to the source |
| Into the same HLS remux | `dvvC` written, and it plays on macOS and both simulators |

Three things came out of this:

1. **A shell pipe can't do live conversion.** Piping MKV to dovi_tool to FFmpeg kept the picture and metadata, but raw HEVC carries no timestamps or DV label. The output had one segment, no real duration and no `dvvC`. So [SRV-081](../../backlog/server.md) needs the metadata rewritten per frame inside the remux, keeping the timestamps ([SRV-249](../../backlog/server.md)). That design is now built and tested: see the results above.
2. **FFmpeg alone isn't enough.** Its `dovi_split` filter drops the enhancement layer and keeps timestamps, in the LGPL build. But the stream stays profile 7, with the metadata unchanged. It's a useful part, and the metadata still needs converting.
3. **FEL needs a picture decision.** Mode 2 flattens the mapping curves, and mode 5 is documented as keeping them. FEL also loses its enhancement layer either way. Only real samples on a real display can show which looks right ([SRV-250](../../backlog/server.md)). That result belongs in [SRV-005](../../backlog/server.md).

Still open: whether shipping conversion needs anything from Dolby, which goes to counsel with [PGM-012](../../backlog/program.md).

## To rerun

```bash
cd /Users/snds/Projects/media-player/spikes/server-media && ./scripts/build-ffmpeg-lgpl.sh
```

```bash
cd /Users/snds/Projects/media-player/spikes/server-media && ./scripts/get-dv-tools.sh
```

Then, in `scripts/`: `make-templates.sh`, `run-scan.sh 50000`, `srv-002-remux.sh`, `srv-002-play.sh`, `srv-002-controls.sh`, `srv-002-isolate.sh`, `srv-002-audio.sh`, `srv-002-android.sh tv`, `srv-002-dv.sh`, `srv-003-convert.sh`, and `srv-002-dv-play.sh`. The Android script reuses the SDK in `../core-bindings/build/tools/`.
