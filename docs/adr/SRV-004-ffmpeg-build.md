# ADR SRV-004: FFmpeg build for the server

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Counsel pending ([PGM-010](../../backlog/program.md), [PGM-011](../../backlog/program.md)). Written 2026-11-04._
_Ticket: [SRV-004](../../backlog/server.md). Its acceptance lets the ADR merge with counsel's view "noted or explicitly pending", and that view is pending. Evidence: [SRV-001 to SRV-003 spike](../../spikes/server-media/RESULT.md)._

## 1. The answer first

**Recommendation: ship only an LGPL FFmpeg, as a separate program, and let an owner point the server at their own FFmpeg if they want GPL encoders.** We don't distribute a GPL build ourselves.

The spike showed this covers remuxing and audio conversion, with no GPL code. Its real cost is that **an LGPL build has no good software H.264 or HEVC encoder**. A server without a working hardware encoder can't do a normal video transcode, so the plan needs a stated answer for those boxes (§4).

Nothing here is a legal conclusion. LGPL is the Lesser General Public License, which allows use with other code under conditions. GPL is the stricter General Public License.

## 2. Context

- [Plan 01 §5.5](../../plans/01-server.md#55-playback-decision-remux-and-transcode) says LGPL by default, with a GPL build optional on the server only, subject to counsel.
- [Plan 01 §5.17](../../plans/01-server.md#517-distribution) and [SRV-220](../../backlog/server.md) make FFmpeg a separate, swappable file with a version check.
- [DR-01](../../product/00-product-plan.md#120-decision-log) makes the server open source, under a licence counsel picks. First-party apps are closed and free.
- [A8](../../plans/00-program-plan.md) keeps apps LGPL-only. **This ADR covers the server.** Apps stay with PGM-010.

## 3. Evidence

From the [spike](../../spikes/server-media/RESULT.md) and its [build script](../../spikes/server-media/scripts/build-ffmpeg-lgpl.sh), FFmpeg 9.0.2 on macOS:

| Finding | Result |
|---|---|
| GPL flags | None. No x264 or x265 |
| Size | 19 MB per binary, static, 4 linked libraries |
| Video remux, 60 s of 4K | 0.19 s |
| TrueHD to E-AC-3 at 640 kbps, 60 s | 0.48 s, with FFmpeg's own encoder |
| DV 8.1 remux | Picture and metadata came through byte-identical |
| Enabled encoders | Only `aac, ac3, eac3, flac, pcm_s16le, pcm_s24le, mov_text, webvtt` |

**What the spike didn't test:**

- **Any hardware path.** The build used `--disable-hwaccels`. [SRV-072](../../backlog/server.md) needs Intel and NVIDIA, and no one has built them under this configuration.
- **Linux, musl or Windows builds.** [SRV-220](../../backlog/server.md) needs them.
- **Network features.** It used `--disable-network`, which also suits the [threat model](../../engineering/server-threat-model.md#8-nearby-risks-to-hand-to-pgm-030). Confirm that a future build doesn't need them.

From [FFmpeg's legal page](https://ffmpeg.org/legal.html), read 2026-11-04:

- If optional GPL parts are used, the GPL applies to all of FFmpeg.
- FFmpeg isn't offered under any commercial licence.
- Its LGPL checklist includes building without `--enable-gpl` and `--enable-nonfree`, dynamic linking, publishing source for the exact binaries, and crediting FFmpeg.
- It says patents are a separate question that it can't answer.

## 4. The real trade-off: software encoding

| Encoder | Licence | Fits the LGPL build? | Note |
|---|---|---|---|
| x264 (H.264) | GPL, with a [commercial licence](https://mailman.videolan.org/pipermail/x264-devel/2010-July/007508.html) from x264 LLC (2010 notice, not rechecked) | No | That licence reportedly doesn't cover patents |
| x265 (HEVC) | GPL, with commercial terms from its vendor (not checked) | No | |
| [OpenH264](https://github.com/Kurento/openh264/blob/master/BINARY_LICENSE.txt) | BSD | Yes | Lower quality (general knowledge). Cisco's patent cover applies only to its binary under [stated conditions](https://en.wikipedia.org/wiki/OpenH264), including separate download by the user |
| FFmpeg's own | LGPL | Yes | Gives AAC, AC-3, E-AC-3 and MPEG-2, but no H.264 or HEVC |
| VAAPI, Quick Sync, NVENC and others | Depends on driver and headers (not checked) | Expected yes, unverified | Hardware only. The usual path for [SRV-072](../../backlog/server.md) |
| SVT-AV1, libvpx | BSD-style (general knowledge) | Expected yes, unverified | Many TVs and older devices can't decode AV1 |

**Who is affected:** Raspberry Pi and RK3588 boxes, Synology x25 with [no Quick Sync](../../engineering/core/06-conformance-and-quality.md#4-device-lab-replaces-plans00-7-list), any PC with no GPU, and any box with a broken driver. Pi already has a ["direct play tier"](../../backlog/server.md) (SRV-242), and [SRV-234](../../backlog/server.md) reports which files need conversion. So this is partly planned for. The Synology case isn't settled.

## 5. Options

| | A. LGPL only | **B. LGPL shipped, owner may supply their own (recommended)** | C. We also publish a GPL build | D. GPL by default |
|---|---|---|---|---|
| Remux, audio convert | Yes | Yes | Yes | Yes |
| Software H.264 and HEVC | None, or OpenH264 | Only if the owner adds it | Yes | Yes |
| What we distribute | LGPL FFmpeg | LGPL FFmpeg | Both | GPL FFmpeg |
| Source and credit duties | LGPL duties | LGPL duties | Both, and GPL source for each GPL library | GPL duties |
| Risk to closed apps | None | None | Must stay separate in CI | Must stay separate in CI |
| Patent exposure from encoders | Lowest | Falls more on the owner: counsel to confirm | Higher: we ship the encoders | Higher |
| Fits [SRV-220](../../backlog/server.md) | Yes | Yes. The file is already swappable | Yes | Yes |
| Setup for non-technical owners | Simple, with clear limits | Simple by default. The swap is an expert step | One more choice | Simple |
| Support cost | Low | Some: unknown builds. Version check and self-test ([SRV-071](../../backlog/server.md)) help | Medium | Medium |

**Recommendation: B, Draft, awaits Sean.** It keeps what we distribute simple, and it leaves the door open. Our plain-language messages must tell owners what they lose. A Docker tag or download that bundles GPL FFmpeg counts as Option C.

**If owners on no-GPU boxes turn out to matter a lot,** look at OpenH264 next, and only after counsel on its patent conditions.

**Update, 2026-11-06: Sean decided a software fallback is expected in the product, and that encoder is OpenH264.** It was already in the build. Hardware stays first, and OpenH264 is used only when no hardware encoder passes the self-test and it clears the self-test's speed gate. No other encoder was added, because the only LGPL-compatible software HEVC encoder FFmpeg has is Kvazaar, and FFmpeg's wrapper for it takes 8-bit only, so it can't keep HDR. It would add 8-bit HEVC, slower, and with HEVC's patent position on top. The patent question stays open, so counsel still reads this before anything is published: [legal check list](../legal-check-list.md), rows 25 and 29. Decided under [SRV-276](../../backlog/server.md).

## 6. Rules if accepted

1. **Build flags.** Never `--enable-gpl` or `--enable-nonfree` in anything we publish.
2. **Separate program.** The server starts FFmpeg as a child process ([SRV-070](../../backlog/server.md)).
3. **Source.** Publish the source and exact build configuration for each binary, alongside it, per FFmpeg's checklist.
4. **Credit.** Credit FFmpeg and the LGPL in the about screen, docs and download page.
5. **CI check.** Fail the build if `ffmpeg -version` shows a forbidden flag. Extends [SRV-011](../../backlog/server.md).
6. **Tests may use GPL tools.** Homebrew's FFmpeg and `mkvmerge` make test files only, and they never ship ([DR-51](../../product/00-product-plan.md#120-decision-log)).
7. **Self-test.** Run the [encoder self-test](../../backlog/server.md) on any owner-supplied FFmpeg, and refuse versions we can't drive, with a fix message.

## 7. Two other tickets could change this

**[SRV-248](../../backlog/server.md) and [SRV-249](../../backlog/server.md) may link FFmpeg's libraries.** A long-lived probe helper or an in-process Dolby Vision remux might link `libav*`, rather than running `ffmpeg`. Then the "separate program" argument no longer covers that helper. The server being open source should make the LGPL's relinking terms easier, but that's a question for counsel. The [SRV-005 ADR](SRV-005-dv-conversion-tool.md#5-srv-249-how-the-rewrite-runs-in-the-remux) has the options.

**The spike's build is static.** FFmpeg's checklist says to link dynamically. Our own code doesn't link it, but the `ffmpeg` program contains its own libraries statically. Counsel should confirm this fits, because plan 01 wants one portable file.

## 8. Questions for counsel

Counsel pending on all of these, through PGM-010 and PGM-011:

1. Does shipping a static LGPL `ffmpeg` executable beside an open-source server meet the LGPL?
2. Does running it as a child process keep the two programs separate?
3. If an owner replaces it with a GPL build, does that create any duty for us?
4. If we document how to add a GPL build, or ship a script that fetches one, does that count as our distributing it?
5. What changes if a helper links `libav*`?
6. Patents: what's our exposure from shipping the E-AC-3 and AC-3 encoders, and from HEVC software decoding? ([RESULT.md](../../spikes/server-media/RESULT.md) flags this too.)
7. Does using hardware encoders through FFmpeg change that exposure?
8. Does a Docker image bundling FFmpeg raise anything further?

## 9. Consequences

**If accepted:**

- [SRV-217](../../backlog/server.md) needs a "no software video encoder" state.
- [SRV-230](../../backlog/server.md) and [SRV-234](../../backlog/server.md) need copy for boxes that can't transcode video.
- The [admin copy deck](../../backlog/server.md) (SRV-147) must explain this without jargon.
- The goal of "3 concurrent 4K→1080p on N100" still relies on Quick Sync. That hardware path is unbuilt.

**What could change it:**

- Counsel's answers in §8.
- Hardware builds failing on Linux or under musl.
- Evidence on how many households have no usable encoder.

## 10. Owner and sign-off

**Draft, awaits Sean:** owner is Sean for the decision, and Claude for the build and CI work. Revisit once counsel replies.

## 11. Not verified

- Licences of hardware headers and drivers, x265's terms, SVT-AV1 and libvpx. From general knowledge, or not checked.
- x264's and OpenH264's current terms. The sources are old or secondary.
- OpenH264's quality compared with x264.
- Whether Synology x25 has any usable hardware encoder. The lab row only says "no Quick Sync".

## 12. Proposed tickets

Not added to the backlog. IDs get assigned on import.

| Title | Type | Priority, phase | Depends on | Acceptance |
|---|---|---|---|---|
| Build LGPL FFmpeg with Intel and NVIDIA paths on Linux | spike | P0, 1 | SRV-004 | Builds under musl with no GPL flags; encodes on real hardware, or the report says what's missing |
| CI check on FFmpeg's configuration and published source | infra | P0, 1 | SRV-011 | A build with `--enable-gpl` fails CI; source archive is published with each binary |
| "No video encoder on this box" state and copy | feature | P0, 1 | SRV-071, SRV-217 | Decision reports a clear reason; admin sees one named fix |
| Support owner-supplied FFmpeg path, if option B is accepted | feature | P1, 2 | SRV-220 | Self-test passes or the server refuses it with a plain message |
