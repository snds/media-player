# Legal check list

_Started 2026-11-04 by Claude, under the rule Sean set that day: [DR-54](../product/00-product-plan.md#120-decision-log). Nobody with legal training has read this list._

## Short answer

**Legal answers and Dolby test files count as unavailable, so development doesn't wait for them.** We choose a working assumption, build on it and write it down here. Sean expects nothing from Dolby within a month, and has emails out.

**The legal standard doesn't drop.** When we have what we need, every line below gets checked, and work changes where an assumption was wrong.

**This list is the debt.** Each working assumption we add needs a row, because a row is how it gets found later.

## How the rule works

1. **Blocked on a legal answer or a licensed file?** Pick the most cautious assumption that lets work continue, and add a row.
2. **Blocked on a test file?** Use the alternate method named in the row, and say exactly what it can't prove.
3. **Never report a check as passed** because of this rule. The ticket's gate stays open and the work simply carries on.
4. **Nothing reaches a store or the public until this list has been checked.** Building doesn't need the check, and releasing does.
5. **Rules that still hold:** LGPL-only builds, the [clean-room rule](clean-room-note.md), and no sharing of Sean's own media.

## Dolby test files

| Need | Alternate method now | What it can't prove |
|---|---|---|
| Real profile 7 for [SRV-003](../backlog/server.md#srv-e01--phase-0-spikes-and-decisions) | Sean's remux, privately on this Mac. Synthetic clips from [the generator](../spikes/reference-media/generate.py) and the conversion library's own known-answer samples | Five varied real samples, and playback on a device that only plays profile 8 |
| Shared test library for [PGM-021](../backlog/program.md#pgm-e03--device-lab-and-reference-media) | Synthetic clips only. Sean's remux never enters the repo or CI | Real-world encoder quirks in CI |
| Picture quality for FEL | Not tested. We never claim FEL support | Any FEL picture result |

## Working assumptions to check later

| # | Area | Working assumption we build on | Source | Risk if wrong |
|---|---|---|---|---|
| 1 | Dolby rights | Converting profile 7 to 8.1 with the MIT `dolby_vision` library needs nothing from Dolby. It now runs inside the server, with upstream's MIT samples in the binary, so server packages must carry that licence text | [SRV-005 draft](adr/SRV-005-dv-conversion-tool.md) | Conversion feature changes or goes |
| 2 | Atmos on Apple TV | Decode TrueHD Atmos to 7.1 PCM. No MAT route | [DR-04](../product/00-product-plan.md#121-seans-original-five-plans00-3) | Low, as this is the cautious route |
| 3 | FFmpeg licence on the server | Ship LGPL only, as a separate program | [SRV-004 draft](adr/SRV-004-ffmpeg-build.md) | Packaging changes |
| 4 | FFmpeg LGPL v3 in App Store apps | MPVKit's FFmpeg is v3. Assume usable for now, in a spike only | [APL-005 result](../spikes/mpv-apple/RESULT.md) | Own source build as v2.1, not yet tried |
| 5 | mpv as LGPL | `-Dgpl=false` is enough, though mpv's copyright file says this alone doesn't create an LGPL grant | [AND-002 result](../spikes/mpv-android/RESULT.md) | Fallback engine has to change |
| 6 | Static LGPL parts in libmpv | libplacebo and FriBidi may sit statically inside libmpv, if we provide relinking materials | [AND-002 result](../spikes/mpv-android/RESULT.md) | Build changes |
| 7 | Licence unlocks | Paid features must work fully without a store app. Apps unlock nothing | [PGM-050 draft](adr/PGM-050-licence-unlocks.md) | Paid feature list shrinks |
| 8 | Paid relay in store apps | Build the relay. Sell nothing until checked | [PGM-050 draft](adr/PGM-050-licence-unlocks.md) | No clean Apple exception found, so this is the highest-stakes row |
| 9 | Metadata | Owner's own TMDB key while nothing is sold. Six-month cache limit and "no derivatives" unresolved | [SRV-059 draft](adr/SRV-059-metadata-licences.md) | Storage, artwork resizing and palette features change |
| 10 | Clean room | Fresh coding sessions that never open the teardown are enough | [Clean-room note](clean-room-note.md) | Serious, and hard to fix late |
| 11 | Teardown itself | Sean accepted the terms-of-service risk | [Scope and method](00-scope-and-method.md#how-the-teardown-works-and-its-limits) | Same as row 10 |
| 12 | Name | Neutral code names only, and no brand in code | [PGM-002 draft](adr/PGM-002-name-search.md) | None until a name is chosen |
| 13 | DTCG schemas | Vendored in `tokens/schema/`. They state no licence | [Schema note](../tokens/schema/README.md) | Replace them before any public release |
| 14 | Our own licence | Open core. Our crates carry no licence field yet | [DR-01](../product/00-product-plan.md#121-seans-original-five-plans00-3) | Fill in once chosen |
| 15 | Sean's remux | Private local testing only. Only measurements and a checksum enter the repo | [DR-53](../product/05-decision-recommendations.md#dr-53-real-dolby-vision-samples) | Low, if it stays private |
| 16 | Audio decoding in apps | Decoding TrueHD and DTS to PCM through our FFmpeg is usable in store apps | [core/crates/decision](../core/crates/decision) | Apple and phone audio plans change |
| 17 | Audio encoding on the server | E-AC-3 and AC-3 encoding with LGPL FFmpeg needs nothing further | [SRV-004 draft](adr/SRV-004-ffmpeg-build.md) | Browser and TV audio conversion changes |
| 18 | E-AC-3 JOC on Apple | Apple's own stack sending it as MAT needs nothing from us | [core/02 §7](../engineering/core/02-playback-core.md#7-audio-routes-including-atmos-and-mat-on-apple) | Atmos on Apple TV changes |
| 19 | "Dolby Vision" in code | It's an internal identifier, not text shown to users. Exceptions to check: the rewriter's and session's error messages say "Dolby Vision", and the HLS routes return that text in their response, so a client could show it. Playlists carry `dvh1.08.06/db1p`, which is read by players and not shown | [core/crates/decision](../core/crates/decision) | Renames, tied to row 1 |
| 20 | Copying TrueHD and Dolby Vision into Matroska | Stream-copying with no encode or decode needs nothing beyond row 1 | [DR-56](../product/00-product-plan.md#120-decision-log) | Shield route changes |
| 21 | Subtitle services | Each owner connects with their own account or key, and we don't redistribute results. Terms of each service unread | [DR-58](../product/00-product-plan.md#120-decision-log) | Which services can be listed changes |
| 22 | AI subtitle services | Sending a film's audio to a service only happens after the user connects and chooses it. Copyright and privacy terms unread | [DR-58](../product/00-product-plan.md#120-decision-log) | Feature limited to local tools, or changes |
| 23 | Encoding patents | H.264 and HEVC encoding through hardware or BSD encoders is usable by owners on their own servers. Patent position unread | [SRV-004 draft](adr/SRV-004-ffmpeg-build.md) | Which encoders we ship or enable by default changes |
| 24 | Subtitle library searches | A search may send a film's title or file hash to the library. Not modelled or checked yet | [SRV-269](../backlog/server.md) | Search wording and what's sent changes |
| 25 | OpenH264 from source | BSD covers the code, but Cisco's patent cover applies only to Cisco's binary, so ours has none. Build and test, publish nothing until checked | [Conversion result](../spikes/server-transcode/RESULT.md) | Fallback encoder changes; `SKIP_OPENH264=1` builds without it |
| 26 | Owner-supplied GPL FFmpeg | Creates no duty for us, though our code knows the names `libx264` and `libx265` | [Conversion result](../spikes/server-transcode/RESULT.md) | Option wording changes |
| 27 | Static FFmpeg with OpenH264 and zlib inside | Publishing needs source and relinking materials for FFmpeg and OpenH264, and zlib's notice. zlib's own licence asks little | [Conversion result](../spikes/server-transcode/RESULT.md) | Packaging changes |
| 28 | A TrueHD test clip in the server | A few seconds of our own synthetic tone, encoded to TrueHD with FFmpeg's own encoder and kept in the repo and the server's binary for the self-test, needs nothing further. It's not in any public build yet. Whether a Dolby format's test stream needs anything hasn't been asked | [SRV-264](../backlog/server.md) | The self-test would need a test stream that isn't TrueHD, or would stop proving TrueHD |
| 29 | OpenH264 as the product's software fallback | Sean decided on 2026-11-06 that a software fallback is expected in the product. Same position as rows 23 and 25: the code is BSD, our source build has no patent cover from Cisco, and H.264 patents are unread. It's used only when no hardware encoder passes, and nothing with it inside is published until checked | [SRV-276](../backlog/server.md), [SRV-004 draft](adr/SRV-004-ffmpeg-build.md) | Fallback changes to downloading Cisco's binary at the owner's request, or goes |
| 30 | Building FFmpeg in CI | Building our LGPL FFmpeg with OpenH264 on GitHub's machines and keeping it in this private repo's Actions cache isn't publishing it. It's never an artifact or a release, and no public repo gets it | [SRV-276](../backlog/server.md) | The cache goes, and CI builds every run or on our own machine |
| 31 | Plain remux of owners' files | Copying an owner's H.264 or HEVC picture into HLS on their own server, with no decode or encode, needs nothing beyond what playing the file needs. The sound converted to AAC or E-AC-3 is rows 17 and 23. Dolby Vision is refused on this route, so row 1 doesn't widen | [SRV-074, SRV-079](../backlog/server.md) | Repackaging is offered to fewer files, or labelled differently |
| 33 | Plain streamed Matroska of owners' files | Copying an owner's H.264 or HEVC picture, Dolby Vision profile 8 or any other kind the engine copies included, with its TrueHD, into a live Matroska stream on their own server, with nothing decoded, encoded or converted, needs nothing beyond rows 1 and 20. TrueHD, Atmos and Dolby Vision are only copied, never decoded. The self-test sends our synthetic tone (row 28) and upstream's MIT profile 8 RPU sample (row 1) through it. No Dolby test stream has been used, and nothing has shown this Dolby Vision or played this TrueHD on a real device | [SRV-283](../backlog/server.md) | The route is offered to fewer files, or Dolby Vision is refused on it as it is on the HLS remux |
| 32 | An H.264 test clip in the repo | Six seconds of FFmpeg's own test pattern, encoded on this Mac by Apple's VideoToolbox (`server/crates/transcode/tests/fixtures/h264-bframes.mp4`, 90 KB), kept in this private repo for tests, needs nothing further. It's an encoded H.264 stream, so row 23's unread patent position covers it too. It's in no server binary and no public build | [SRV-074](../backlog/server.md) | Replace it with a clip from an encoder we can name a licence for, or drop the B-frame H.264 test |
| 34 | Browser storage with no consent banner | The browser app keeps a sign-in in an `HttpOnly` cookie set by the owner's server (since 2026-11-07; before that, the tab's sessionStorage) and the libraries it read in IndexedDB, on the owner's own server, for the person signed in. We assume both count as strictly necessary for the service they asked for, so no consent banner is needed (ePrivacy rules, and similar rules elsewhere). Nothing is used for tracking or sent to anyone else. Keeping the refresh token out of script's reach is a security question, tracked as threat model TOK-3 | [WEB-105, WEB-011](../backlog/web.md) | A consent step before saving anything, or no saved sign-in and cache until consent |
| 36 | The server's name on the local network | When an owner turns on `discovery.advertise`, the server tells every device on the same network its ID and the name the owner gave it, with mDNS. A name can be personal, such as "Sam's server". We assume an owner choosing this, on their own network, needs no further notice, because it's off by default and the admin setting says what it sends. Nothing else is sent, and nothing leaves the local network | [SRV-024](../backlog/server.md) | A notice on the setting, or a generic name in the advert with the real name only after pairing |
| 35 | Core packages as CI artifacts | The Apple XCFramework and the Android AAR, built unsigned on GitHub's machines and kept as private Actions artifacts for 14 days, aren't publishing. They carry the Rust standard library and our crate dependencies (MIT or Apache-2.0, checked by `cargo deny`) with no notices file yet. The AAR names JNA and coroutines as dependencies and bundles neither. CI installs Google's NDK through the runner's own SDK manager, under Google's Android SDK terms, and ships no part of it | [CORE-010, CORE-011](../backlog/core.md) | A notices file and a licence review are needed before any package leaves the repo |
| 36 | FFmpeg built on macOS and Windows CI | The same LGPL-only FFmpeg, OpenH264 and zlib as row 30, built from the same pinned source on GitHub's macOS and Windows machines and kept only in this private repo's Actions cache, isn't publishing. On Windows it's built with MSYS2's MinGW-w64 GCC and linked statically, so `ffmpeg.exe` carries GCC's runtime libraries (GPL with the GCC Runtime Library Exception, which we assume lets an LGPL program link them) and MinGW-w64's winpthreads (permissive notices). MSYS2 and its packages are build tools only, and none of them is in the result. Unchecked: whether a published Windows build needs those notices, or the exception read by someone trained | [SRV-285](../backlog/server.md) | A Windows build that's ever published needs a notices review first, or a build with Microsoft's compiler instead |
