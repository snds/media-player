# APL-005 spike: MPVKit LGPL on iOS and tvOS

_Status: **gate open.** MPEG-2 plays on simulators. VC-1 and Apple's validation were not run. Throwaway code, not product code._
_Run 2026-11-04. MPVKit 1.0.0, mpv 0.41.0, FFmpeg 8.1.2, MoltenVK 1.4.2, Xcode 26.1.1, iOS and tvOS 26.1 simulators on Apple silicon. Raw output: [results/](results/)._

| [APL-005](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions) acceptance item | Status | Evidence, and what it still needs |
|---|---|---|
| MPEG-2 plays | **Pass on simulators only** | 240 of 240 and 250 of 250 frames, on both platforms. Needs a real Apple TV and iPhone |
| VC-1 plays | **Not run** | We have no legal VC-1 clip, and FFmpeg can't make one. The decoder is present, which isn't playback. Needs [PGM-021](../../backlog/program.md#pgm-e03--device-lab-and-reference-media) |
| App Store validation passes | **Not run** | Needs a paid account ([APL-006](../../backlog/apple.md#epic-apl-e01--phase-0-spikes-and-decisions)) |
| ...with dynamic frameworks | **MPVKit's download: fail. Re-linked here: passes offline checks** | MPVKit publishes static libraries only |

## Three findings that change the plan

**1. MPVKit's "frameworks" are static libraries.** All 28 LGPL products, in every iOS and tvOS slice checked, are `ar` archives inside a `.framework` folder. Used as published, LGPL code would link statically into our app, which breaks the plan's dynamic linking rule. So I re-linked MPVKit's unchanged archives into real dynamic frameworks with Apple's linker. No source was compiled. That worked for iOS, tvOS and both simulators, and is what everything below ran on.

**2. The FFmpeg is LGPL version 3, not 2.1.** It's built with `--enable-version3`, and at run time `avcodec_license()` returns "LGPL version 3 or later". Version 3 has an "installation information" clause that may matter on a locked store like Apple's. That's a question for counsel ([PGM-010](../../backlog/program.md#pgm-e02--legal-and-licensing)), and I'm not concluding anything. Re-linking can't change this. If counsel rejects v3, we'd need our own build from source, which I didn't try. I also don't know which parts of this build need v3, so that build could lose features.

**3. "MPVKit Metal" isn't native Metal.** This build draws with mpv's `gpu-next` renderer through Vulkan, and MoltenVK translates that to Metal. That is what ran here.

## Playback

Software decoding (`hwdec=no`) and a null audio output throughout. Test clips are our own synthetic patterns. "Frames" are ones my probe received and checked. A frame counts only if its pixels aren't flat. Almost all of them also differ from the frame before.

**Software render, offscreen, through libmpv's API.** Same counts on iOS and tvOS unless noted:

| Clip | Frames in file | Frames with real pixels | Errors |
|---|---|---|---|
| MPEG-2 720p, 10 s, TS, MP2 audio | 240 | **240** | 0 |
| MPEG-2 576i, 10 s, program stream, AC-3 audio | 250 | **250** | 0 |
| MPEG-2 reference clip, 2 s | 48 | 47 | 0 |
| H.264, AV1, VP9 reference clips, 2 s | 48 | 47 | 0 |
| HEVC 10-bit reference clip, 2 s | 48 | 47 on iOS, 48 on tvOS | 0 |

mpv reported 1 late frame dropped in every run. On the 2 s clips that matches the missing frame. On the 10 s clips all frames still arrived, and I don't know why the two numbers differ. I looked at one saved frame ([sample](results/ios-sim-sw-mpeg2-576i.png)): the picture is right, and the timer burned into the pattern matches the frame number. The interlaced clip was not deinterlaced.

**Metal path: `gpu-next`, Vulkan, MoltenVK, to a `CAMetalLayer` on no screen.** MPEG-2 720p, 10 s:

| | iOS simulator | tvOS simulator |
|---|---|---|
| Drawables acquired | 241 | 241 |
| Sampled drawables copied out and checked | 20, all real, 19 changed | 20, all real, 19 changed |
| mpv errors or warnings | 0 | 0 |
| Frames dropped | 0 | 0 |

The saved frames from both are right ([tvOS sample](results/tvos-sim-metal-mpeg2.png)). HEVC 10-bit also ran on both: 49 drawables, 4 sampled, all real. MoltenVK logged 5 warnings per run about primitive restart. **This proves the renderer draws correct pixels into a Metal drawable on the simulators' GPU.** It doesn't prove a picture on a screen, because the layer is in no window, or anything about a real Apple GPU.

mpv's own GPU screenshot crashed the probe on the iOS simulator, inside Apple's simulator Metal driver ([stack](results/metal-screenshot-crash.txt)). That looks like a simulator limit, but needs checking on a device. I took pixels by another route instead.

**OpenGL ES path: not a pass.** The simulators only offer Apple's software renderer here. 126 or 127 of 240 frames arrived, and mpv dropped about 112. One early iOS run gave only flat dark frames, and one saved frame was [visibly garbled](results/ios-sim-gles-garbled.png). Later saved frames were clean. This says little about devices, so I'd draw no conclusion.

**Inside a real app.** Both simulator apps embed the frameworks in `Frameworks/`, installed and launched with `simctl`. From inside the bundle, software render gave 240 of 240 and Metal acquired 240 drawables, on both platforms ([output](results/app-bundle-run.txt)).

## Licence: what's actually linked

Read from the linked binaries, at run time or by inspection. MPVKit's GPL downloads were never fetched: the pin script refuses them.

| Check | Result |
|---|---|
| `avcodec_license()` on both simulators | LGPL version 3 or later |
| FFmpeg configure string | No `--enable-gpl`, no `--enable-nonfree`; has `--enable-version3` |
| mpv `mpv-configuration` on both simulators | `-Dgpl=false` |
| Device frameworks, GPL text and symbols (x264, x265, smbclient, rubberband and others) | None found ([iOS](results/licence-iOS.txt), [tvOS](results/licence-tvOS.txt)) |
| `Libsmbclient`, GPL-only product | Not downloaded, not linked |

Limits: the symbol scan looks for known names, so a clean result isn't a licence audit. mpv reports `v0.41.0-dirty`, which suggests MPVKit patched it, so our source offer ([APL-122](../../backlog/apple.md#L231)) must include those patches.

Other licences below are from general knowledge, **not read from these packages**. Check them under [PGM-010](../../backlog/program.md#pgm-e02--legal-and-licensing):

- **LGPL:** mpv, FFmpeg, libplacebo, FriBidi, GnuTLS, libbluray.
- **LGPL v3 or GPL v2, our choice:** GMP, Nettle.
- **Permissive:** libass, FreeType, HarfBuzz, libunibreak, dav1d, uavs3d, Little CMS, libdovi, shaderc, MoltenVK. uchardet offers several, including LGPL.

## App Store checks without an account

Apple's validation was **not run**, and nothing was properly signed. The re-linked frameworks went through `xcodebuild archive` as a real iOS app and tvOS app. These checks passed on all 21 frameworks in both ([iOS](results/store-checks-iOS.txt), [tvOS](results/store-checks-tvOS.txt)):

| Check | Result |
|---|---|
| Framework type | All dynamic, with `@rpath` link paths |
| Architectures | `arm64` only. No simulator slices, no x86_64, no bitcode |
| Platform in binary | iOS or tvOS as expected, minimum OS 15.0 (below our 26 floor, so fine) |
| Bundle shape | `Info.plist` and binary only; Xcode removed headers |
| `Info.plist` fields | Executable, package type, platforms, minimum OS and bundle ID all consistent |
| Imported system symbols | All are in Apple's public SDK export lists |
| Private framework links or paths | None |

Limits:

- **The private-API scan is partial.** It can't see calls made through `dlsym`, which 6 libraries import, or all Objective-C messages. Selector names were compared with public headers. The 6 or 7 left over per app look like the libraries' own methods, judging by their names.
- **I wrote these `Info.plist` files.** MPVKit's say `MinimumOSVersion` 100.0 (seen on iOS Libmpv), which would be wrong for a framework we embed.
- **Icons and other app-level store requirements** weren't tested.
- **MPVKit's tvOS device slices also include `arm64e`.** I used `arm64` only.

**Size added, per platform, for `arm64`:**

| | iOS | tvOS |
|---|---|---|
| Frameworks, uncompressed | 41.1 MB | 41.1 MB |
| After `strip -x` | 35.9 MB | 35.9 MB |
| Frameworks, zipped | 14.9 MB | 14.9 MB |

Zipped size is only a rough guide to download size. Apple's real figure wasn't measured. The largest frameworks are Libavfilter at 17.1 MB, which holds shaderc and MoltenVK among others, and Libavcodec at 9.4 MB. Libssl and Libcrypto, 7.3 MB together, are in MPVKit's product but nothing here needs them, so I left them out.

## How the re-link works

[relink-dynamic.py](scripts/relink-dynamic.py) reads each archive's symbols to work out what depends on what. FFmpeg's libraries share hidden symbols that can't cross a dynamic library boundary, so some had to merge: `Libavcodec` holds avformat too, and `Libavfilter` also holds swscale, libplacebo, shaderc and MoltenVK. So 28 archives became 23 frameworks, and 21 with Libssl and Libcrypto left out. Someone replacing FFmpeg must replace a merged framework as a whole. A from-source `--enable-shared` build would be tidier, if that's possible.

## What this doesn't prove

- **Anything on real hardware.** There's no device lab for now ([DR-48](../../product/00-product-plan.md#L465)). The simulators ran on this Mac's fast CPU, so software decode speed on an Apple TV is unknown.
- **VC-1 playback**, including whether real files demux and decode.
- **Picture on a screen**, real audio output, A/V sync, seeking, subtitles, memory use or long playback.
- **HDR.** No PQ clip went through mpv. The HEVC clip is 10-bit SDR-range test video.
- **macOS.** MPVKit's Mac slices, OpenGL and EDR were not tested.
- **Signing and Apple's own checks**, including App Store thinning.
- **MPVKit's SwiftPM product itself.** I took its pinned binaries directly so no GPL files landed on disk.

## Rerun

```
cd /Users/snds/Projects/media-player/spikes/mpv-apple && zsh scripts/run-all.sh
```

I ran each step separately and never this wrapper from start to finish, so it may need a small fix. It downloads about 330 MB, peaks near 3 GB, and needs the [reference clips](../reference-media/generate.py) built. It runs headless and shuts the simulators down. Run it outside the Claude sandbox, because `simctl` and `xcodebuild` need the simulator service. [pins.tsv](pins.tsv) holds the exact URL and SHA-256 of each download, all verified. [results/](results/) has hashes of the re-linked device binaries.
