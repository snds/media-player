# Reference media: legal sources (PGM-021, first version)

_Status: first version, written 2026-11-04. Nothing large was downloaded. This is not legal advice, and every licence reading needs counsel's check before we rely on it. Counsel pending._
_Ticket: [PGM-021](../../backlog/program.md). Case list: [manifest.csv](manifest.csv). Scripts: [spikes/reference-media/](../../spikes/reference-media/). Required cases come from [core/06 §3](../../engineering/core/06-conformance-and-quality.md#3-reference-media)._

## 1. The answer first

**We found no legal source of real Dolby Vision profile 7, in either the FEL or the MEL form.** FEL and MEL are the full and minimal enhancement layer kinds of profile 7. This blocks the [SRV-003](../../backlog/server.md) gate as it's written.

The search wasn't exhaustive, so this means "none found", not "none exists". Dolby's developer site didn't load from here, so Sean should read it in a browser (§4).

Everything else is in better shape. The manifest has 77 rows:

| Rows | What they are | State |
|---|---|---|
| 57 | Synthetic files from our own scripts | All made, and all match their stated facts in ffprobe ([results](../../spikes/reference-media/results/verify-2026-11-04.txt)) |
| 11 | Real content from named sources | Licence read where marked. Not downloaded |
| 9 | **No legal source yet** | See below |

The nine gaps are:

- Real DV profile 7 FEL
- Real DV profile 7 MEL
- DV profile 10 (Dolby Vision on AV1)
- VC-1
- E-AC-3 JOC (Atmos)
- TrueHD Atmos
- DTS-HD MA
- DTS:X
- CEA-608 captions embedded in video

So [PGM-021](../../backlog/program.md) isn't met yet. Its acceptance asks for every case, and these nine are missing.

**Synthetic files test plumbing, not pictures.** They prove parsing, labelling, remuxing and failure handling. They can't prove that a TV shows Dolby Vision correctly.

## 2. Dolby Vision profile 7: what we found

### What exists, and why it doesn't count

| Candidate | What it is | Why it doesn't count |
|---|---|---|
| [Kodi wiki samples](https://kodi.wiki/view/Samples) | Lists community FEL clips, including an "All Layers" test and a "Power Rangers" credits test | The page shows no licence, as read through search results (the page itself refused our fetch). The second name points to a commercial film. **Don't download these** |
| [Forum-shared P7 clips](https://forum.kodi.tv/showthread.php?pid=3244422) | Files passed around on Mega and Google Drive | No licence, and unknown origin |
| [A community-built black P7 FEL file](https://forum.makemkv.com/forum/viewtopic.php?p=95144) | Reported on the MakeMKV forum, made with open tools | No licence found, and I didn't verify the file. Like ours, it wouldn't be a real picture |
| [iammarxg/FEL](https://github.com/iammarxg/FEL) | A list of retail films that have FEL | A list of titles, not files. It only leads back to retail discs |
| [Netflix Open Content](https://opencontent.netflix.com/) | Dolby Vision masters under CC BY 4.0 | These are mastering files, and the page names no profile. No P7 stream is listed |
| [Apple HLS examples](https://developer.apple.com/streaming/examples/) | Lists profile 5 and profile 20 | No P7 |
| [dovi_tool test assets](https://github.com/quietvoid/dovi_tool) | One frame each of FEL and MEL metadata, in an MIT-licensed repo | Metadata only, with no picture. The spike already used these. **Where those bytes came from is unknown**, so counsel should say whether the MIT notice covers them |

### Routes to real P7

**Draft, awaits Sean: which routes to open.** My recommendation is to start with route 1, because it costs only an email, and to run route 3 alongside it.

| # | Route | Legal position | Cost and risk |
|---|---|---|---|
| 1 | **Ask Dolby for test vectors** under [PGM-012](../../backlog/program.md). Dolby's [browser test kit help](https://ott.dolby.com/browser_test_kit/help_files/topics/r_resources.html) reportedly says licensees can get further profile documents, read through a search summary | Cleanest, if they agree. Terms may bar sharing | One email from Sean. May need a company or an agreement first. Answer unknown |
| 2 | **Pay for a licensed encode of an open master.** Take a CC BY 4.0 Dolby Vision master such as Sparks, and have it encoded to P7 by a licensed tool or authoring house | Source licence is clear. Whether [Dolby Encoding Engine](https://professional.dolby.com/product/media-processing-and-delivery/dee--dolby-encoding-engine) or a [UHD Blu-ray authoring workflow](https://professional.dolby.com/siteassets/pdfs/dolby_vision_uhd_bluray_authoring_workflow.pdf) can be licensed for this is **unverified** | Cost unknown, and [DR-48](../../product/00-product-plan.md#120-decision-log) says no funds now. It would give FEL and MEL we could keep |
| 3 | **Beta households test their own files.** A local checker reports profile, layer type and playback result, and no media leaves the home | Counsel pending. Our act is shipping a checker, but counsel should confirm how we handle reports about files we can't vouch for | Free, late (needs a beta), and opt-in under A12. It can't supply fixtures for our CI |
| 4 | **Retail discs Sean buys.** **Counsel question, not a settled route.** See §6 | Reading these discs on a computer generally means bypassing their copy protection. No general US exemption was found | Don't start this without counsel's written view |
| 5 | **Better synthetic MEL.** A blank enhancement layer that matches MEL's structure, so a P7 player might show a sensible picture | Clean, because it's our own content. Whether the Dolby format has any further terms goes to counsel with PGM-012 | Could improve plumbing tests. It still can't close the gate, and it's not built |

### What this means for SRV-003

- The plumbing rows ([DV-P7-FEL-PLUMB, DV-P7-MEL-PLUMB](manifest.csv)) now regenerate from one script. They're **not real P7**, and they can't close the gate.
- SRV-003 also needs a profile-8-only device, and DR-48 means we have none. That's a second block, separate from the samples.
- [SRV-081](../../backlog/server.md), [SRV-249](../../backlog/server.md) and [SRV-250](../../backlog/server.md) all sit behind this through [SRV-005](../../backlog/server.md).

**Draft, awaits Sean:** should SRV-003's acceptance change? My recommendation is to split it in two. One part covers plumbing and is ready to report now. The other stays open for real samples on a real device. Plan 01's fallback, playing the HDR10 base layer, [already exists](../../plans/01-server.md#6-risks) if the real part never closes.

## 3. Sources we can use

I read these pages on 2026-11-04, unless a row says otherwise. Licences can change, so save a dated copy of each page when you download.

| Source | What it gives | Licence as stated | Credit and limits |
|---|---|---|---|
| [Big Buck Bunny](https://peach.blender.org/about/) | Real animated picture | CC BY 3.0 | Whole film needs the credits roll. Parts need the Blender Foundation 2008 line. Logos are excluded |
| [Tears of Steel](https://mango.blender.org/sharing/) | Real live-action picture | CC BY 3.0 | Credit "(CC) Blender Foundation \| mango.blender.org". 4K files not confirmed |
| [Sintel](https://durian.blender.org/sharing/) | Real animated picture | CC BY 3.0 | Redistributing the film needs the full credits scroll. The page doesn't say whether a clip counts, so ask or choose another film |
| [Netflix Open Content](https://opencontent.netflix.com/) | HDR masters, Dolby Vision masters, Atmos masters, raw 4K: Sol Levante, Nocturne, Sparks, Meridian, Cosmos Laundromat, Chimera, El Fuente | CC BY 4.0 as stated on the page | See the warning below |
| [DVB 8K HEVC test content](https://dvb.org/?p=24755) | HEVC HLG10 and PQ10 transport streams, 50 fps | CC BY 4.0, EBU footage | Download form asks for a name and email, so Sean should submit it |
| [DVB HDR dynamic mapping streams](https://dvb.org/?p=18189) | PQ10 HEVC with SMPTE ST 2094-40 (the HDR10+ family), ST 2094-10 and SL-HDR2 | CC BY 4.0, EBU footage | Same form. Meant for interoperability testing. Not proven to trigger HDR10+ on a TV |

**Warning on Netflix's licence.** In 2020, [ExoPlayer's maintainers](https://github.com/google/ExoPlayer/pull/7667) ruled this content out because its licence, as they read it then, barred sharing altered versions. Today's page says CC BY 4.0, which allows that. I can't tell whether the licence changed or they misread it. Keep a dated copy of the page and ask counsel.

**Cost of the real masters.** Many of these files are very large, and Netflix's are raw or near-raw. Check sizes first. Don't fetch them for this ticket.

## 4. Vendor content that needs a human read

| Source | What it may give | Status |
|---|---|---|
| [Dolby Developer sample streams](https://developer.dolby.com/tools-media/sample-media/video-streams/dolby-vision-streams/) | DV clips, reportedly including "Glass Blowing" | **Unverified.** The site didn't resolve from this sandbox. [ExoPlayer's thread](https://github.com/google/ExoPlayer/pull/7667) and a [MakeMKV post](https://forum.makemkv.com/forum/viewtopic.php?p=95201) both report terms that restrict modifying them. Sean should read the terms, then record which profiles exist |
| [Apple HLS examples](https://developer.apple.com/streaming/examples/) | HLS stream labelled DolbyVision5, plus HEVC and AV1 | Readable. No terms specific to the streams, only Apple's general site terms. Use it to play against, and don't copy or trim it |
| [FFmpeg FATE samples](https://ffmpeg.org/pipermail/ffmpeg-user/2019-February/043452.html) | Test files such as `atmos.thd` and TrueHD clips | A user asked about their licence, and I found no answer. Treat as unlicensed until `samples-request` replies |
| LG demos on 4kmedia.org | HDR and DV demo clips | **Rejected for now.** The [site isn't LG's](https://github.com/google/ExoPlayer/pull/7667), and ExoPlayer's maintainers wouldn't accept them without a clear licence |

## 5. Synthetic cases

[`generate.py`](../../spikes/reference-media/generate.py) makes each row of the manifest that has a `recipe`. The content is test patterns and sine tones, plus subtitle cues we wrote. [`verify.py`](../../spikes/reference-media/verify.py) then checks each file against the `expected` column, as [core/06 §3](../../engineering/core/06-conformance-and-quality.md#3-reference-media) asks.

```bash
cd /Users/snds/Projects/media-player/spikes/reference-media && ./generate.py && ./verify.py
```

Output goes to `build/`, which git ignores. It came to about 60 MB. The Dolby Vision rows need the test tools from [get-dv-tools.sh](../../spikes/server-media/scripts/get-dv-tools.sh), allowed as test-only by DR-51. Source files came from Homebrew's GPL FFmpeg, the same way the spike made its source. None of this ships.

What I also checked by hand, beyond the `expected` column:

| Check | Result |
|---|---|
| HDR10+ row | Decoded frames carry ST 2094-40 metadata, plus mastering and light-level data |
| P7 MEL plumbing row | Reads as profile 7, MEL, with enhancement data present |
| PGS file (hand-written) | FFmpeg reads two events and converted it into VobSub and DVB |
| VFR row | Frame spacing really changes, from about 42 ms to about 83 ms |
| High-bitrate row | Measured 176 Mbps over 1 second |
| Damaged MP4 | ffprobe reports a clean error and exits |
| CEA-608 sidecar | FFmpeg reads it as `eia_608`. I didn't check the caption text |

Known limits of the synthetic files:

- **P5 has wrong colours.** Real P5 carries a different colour signal (IPT-PQ-C2), and ours has a plain PQ picture. It tests parsing and labels only.
- **8.1 and 8.4 are generated metadata.** They test parsing and remuxing, and they don't show DV rendering.
- **FFmpeg marks its TrueHD and DTS encoders experimental.** A file from them may not match what real discs contain.
- **VobSub came out as one event.** The source had a show and a hide, so seeking and clearing need another check when the parser is built.

One finding for [SRV-041](../../backlog/server.md): ffprobe read 59.94 fps in MKV as `19001/317`, because MKV stores timestamps in milliseconds. Probe code has to expect that, so the frame-rate rows use MP4 to keep exact facts.

## 6. Questions for counsel

Counsel pending on all of these.

1. **Retail discs.** May we, or Sean personally, read purchased UHD Blu-ray discs to make private test samples? [US law](https://guides.lib.umich.edu/videocopyright/anticircumvention) generally bars bypassing disc protection. The [2024 US exemptions](https://copyright.gov/1201/2024/) are use-specific, and I found none that covers this. A [petition in the current US rulemaking](https://www.copyright.gov/1201/2027/petitions/proposed/Milne-Class-2-Pet.pdf) argues that existing exemptions don't reach AACS2, the protection on UHD discs. That's a petitioner's claim, it asks only about short excerpts for criticism, and it hasn't been decided. It says nothing on testing software. UK law returned nothing in this pass, and Sean's country matters.
2. **Files Sean already owns.** Does the answer change for existing files, if any, when they stay on his own machine and never enter the repo?
3. **Beta reports.** Is route 3 clean if the checker reports only facts about a file and sends no media?
4. **dovi_tool's sample metadata.** Does the MIT licence cover those bytes, given that their origin is unknown?
5. **CC BY on derived test clips.** Is a credits file in the library's manifest enough attribution when CI uses a trimmed clip of a CC BY film? Blender's pages ask for specific credit lines.
6. **Attribution for EBU footage,** when the DVB page gives the licence but no exact credit line.
7. **Open-master encodes and Dolby.** Does encoding a Dolby Vision file ourselves with `dovi_tool generate` need anything from Dolby? This goes with PGM-012.

## 7. Not verified

- **Dolby Developer's page and terms.** The site wouldn't load here.
- **Kodi's wiki pages.** They returned 403, so that part comes from search summaries.
- **Which Blender files exist at 4K.**
- **Whether Sparks' metadata works with `dovi_tool generate --xml`.** Listed as a route in the manifest and not tried.
- **Commercial conformance suites.** The searches turned up [Allegro DVT and Sarnoff](https://www.sri.com/product/sarnoff-hevc-format-bitstreams/) for HEVC and HDR, but nothing on P7, VC-1 or their terms.
- **Music sources.** Left as a placeholder until [DR-06](../../product/00-product-plan.md#121-seans-original-five-plans00-3) is decided.

## 8. Proposed tickets

Not added to the backlog. IDs get assigned on import.

| Title | Type | Depends on | Acceptance |
|---|---|---|---|
| Ask Dolby for profile 7 test vectors, and record its answer | decision | PGM-012 | Reply recorded in this file; if samples arrive, their terms are in the manifest |
| Ask counsel the reference-media questions in §6 | decision | PGM-010 | Written answer for each question |
| Sean reads Dolby Developer's sample terms and lists the profiles | docs | — | Manifest row DV-VENDOR updated from "unverified" |
| Build embedded CEA-608 fixture | test | PGM-021 | File with captions in the video stream reads as `eia_608` in ffprobe |
| Build the better synthetic MEL (route 5) | test | SRV-003 | Plays with a sensible picture on a P7 player, or the attempt is recorded as failed |
| Local P7 checker for beta households (route 3), if counsel agrees | feature | SRV-080, counsel | Reports facts only; a network test proves no media leaves the home |
