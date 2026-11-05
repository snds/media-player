# AND-002 spike: libmpv LGPL fallback sharing FFmpeg with Media3

_Status: **passes on an Android emulator for MPEG-2, styled ASS and the shared FFmpeg set. Gate not closed.** VC-1 is not run, because no legal clip exists. Nothing has run on a real device or on 32-bit ARM. Throwaway code, not product code._
_Run 2026-11-04. FFmpeg 9.0.2, mpv 0.41.0, libplacebo 7.351.0, libass 0.17.5, HarfBuzz 15.1.0, FriBidi 1.0.18, FreeType 2.14.3, Media3 1.11.1, NDK r30 (30.0.16248370), API 28 minimum. Emulator: Android 17 (API 37) default image, arm64-v8a, on an Apple Silicon Mac, no window, no audio. Raw output: [results/](results/)._

| [AND-002](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) acceptance | Result | Evidence |
|---|---|---|
| VC-1 plays | **Not run** | No legal clip ([manifest](../../research/reference-media/manifest.csv), row `V-VC1`). FFmpeg reports a VC-1 decoder on Android, but that isn't playback |
| MPEG-2 plays | **Pass, emulator only** | 237 frames rendered from 236 packets, 0 errors, MPEG-2 decoder, 3 of 3 runs |
| Styled ASS plays | **Pass, emulator only** | 12,155 pixels changed by the subtitle: 2,765 red fill, 7,624 green outline, in one tilted block, 3 of 3 runs |
| One shared set of FFmpeg `.so` files, no copy in Media3's JNI library | **Pass, emulator only** | One process, each library mapped once, both engines resolve to the same addresses. The wrapper defines no FFmpeg names and is 12,936 bytes |

Also asked for by the spike brief:

| Item | Result | Evidence |
|---|---|---|
| 16 KB ELF alignment, all libraries, both ABIs | **Pass** | Every `LOAD` segment aligned to `0x4000` |
| 16 KB alignment inside the APK | **Pass** | `zipalign -c -P 16` succeeds, libraries stored uncompressed |
| Running on a 16 KB page system | **Not run** | This emulator's page size is 4096. See "Not tested" |
| APK size per ABI | Measured | See "Size" |
| LGPL only | **Pass for the flags** | See "LGPL proof" |

## Playback on the emulator

The same probe as the Mac dry run: libmpv's software renderer, `hwdec=no`, through its public API, inside a test app. Source: [harness/mpvprobe.c](harness/mpvprobe.c), wrapped by [harness/android/probe_jni.c](harness/android/probe_jni.c).

Three runs from wiped data, after the fix described below ([three-runs.txt](results/arm64-v8a/three-runs.txt)):

| Clip | Decoder | Frames rendered, 3 runs | Packets | Distinct frame hashes | Errors, warnings |
|---|---|---|---|---|---|
| MPEG-2 TS | MPEG-2 video | 237, 237, 237 | 236 | 59 | 0, 0 |
| H.264, reference ASS, attached font | H.264 | 241, 241, 241 | 240 | 87 | 0, 0 |
| H.264, my styled ASS, attached font | H.264 | 241, **231**, 241 | 240 | 74 | 0, 0 |
| MPEG-2 TS, with Media3 decoding at the same time | MPEG-2 video | 237, 237, 237 | 236 | 59 | 0, 0 |

Be careful with the frame counts:

- **They run in real time, so they aren't an exact measure.** One styled run rendered 231 frames, 9 short, with no error logged. The cause wasn't investigated. A busy emulator on a shared Mac is my guess. A count alone doesn't prove no frames drop on real hardware.
- **Counts of one above the packet count** look like a repeated render, not an extra frame. Runs vary between 240 and 241 on the same file, which fits that. It's still not proven.
- The distinct-hash counts match the Mac build exactly in every run.

**ASS styling.** The same frame at 1.0 s, with and without the subtitle track. The with and without hashes, and the pixel counts below, are identical to the Mac build in every run, which fits bit-exact software decoding. See [the frame](results/arm64-v8a/styled-with.png).

```
changed_pixels=12155 pure_red=2765 pure_green=7624
bbox=x509-775,y298-434
red_rows=305-427 rightmost_red_x_top=757 rightmost_red_x_bottom=530
```

Fonts came only from the file, with system fonts switched off. The rightmost red pixel moves as rows go down, which is the `\frz20` rotation.

## Sharing FFmpeg with Media3

**The Media3 change.** Its `CMakeLists.txt` links `libavcodec.a`, `libavutil.a` and `libswresample.a` into the wrapper. [scripts/build-app.sh](scripts/build-app.sh) compiles the same `ffmpeg_jni.cc`, unedited, with the same visibility and `-Bsymbolic` flags, against the shared libraries. It doesn't use CMake. Media3's Java classes for this module are compiled from the 1.11.1 source, unedited.

| Check, in the test app or on the built files | Result |
|---|---|
| FFmpeg libraries listed by the Android linker, after load and while both engines play | 6 FFmpeg, `libmpv`, wrapper, probe. Each listed once, same base address both times |
| Executable mappings in `/proc/self/maps` | One per library |
| `avcodec_send_packet`, `avcodec_receive_frame`, `av_malloc`, `swr_convert`, asked of the wrapper and of `libmpv` | Same address and same file for both, in each run |
| FFmpeg names defined in the wrapper, or in `libmpv` | 0 in each. The wrapper imports 22 and `libmpv` imports 225 |
| Static FFmpeg archives in the build | 0, so a static copy couldn't have been linked. FFmpeg is built with `--disable-static` |
| Wrapper size | 12,936 bytes on arm64, 10,376 on armeabi-v7a |

**Media3 really decoded audio, not just loaded.** Its own `FfmpegAudioRenderer` in a real `ExoPlayer`, with PCM counted just before the audio output ([spike.txt](results/arm64-v8a/spike.txt)):

| Clip | Decoder name | Input, output buffers | PCM | Peak |
|---|---|---|---|---|
| AC-3 5.1, alone | `ffmpegLavc63.1.102-ac3` | 315, 315 | 483,840 frames, 10.08 s at 48 kHz | 0.125 |
| AC-3 5.1, while libmpv plays MPEG-2 | same | 315, 315 | 483,840 frames, 10.08 s | 0.125 |
| TrueHD 5.1, alone | `ffmpegLavc63.1.102-truehd` | 150, 150 | 96,000 frames, 2.00 s | 0.125 |

The test tones weren't compared sample by sample, and with `-no-audio` nothing was heard. The file holds 2,400 TrueHD packets, and Media3 groups them into the 150 buffers shown.

**"One `.so`" isn't what these two need.** mpv links six FFmpeg libraries and Media3 uses three, so this is one shared *set*. A single merged `libffmpeg.so` wasn't tried.

**Media3 recommends FFmpeg 6.0.** Its 1.11.1 wrapper compiled against 9.0.2 and decoded AC-3 and TrueHD here. Other codecs and Media3's video renderer weren't tried.

## LGPL proof

From the built libraries on both ABIs ([arm64](results/arm64-v8a/licence-flags.txt), [armeabi-v7a](results/armeabi-v7a/licence-flags.txt)):

| Check | Result |
|---|---|
| FFmpeg configure | No `--enable-gpl`, no `--enable-nonfree`. Prints `License: LGPL version 2.1 or later` |
| FFmpeg `config.h` | `CONFIG_GPL 0`, `CONFIG_NONFREE 0`, `CONFIG_VERSION3 0` |
| All six FFmpeg libraries' own `*_license()` calls, on the emulator | `LGPL version 2.1 or later` |
| Configuration string stored in `libavcodec.so` | No GPL, non-free or version 3 switch |
| mpv | `-Dgpl=false`, `HAVE_GPL 0`. libmpv has no licence call |
| Static parts of libmpv | libplacebo and FriBidi LGPL 2.1, libass ISC, HarfBuzz Old MIT, FreeType dual licence (FTL is the non-GPL choice), NDK libc++ |

The `.so` text mentions x264 and Xvid. Those are FFmpeg's decoder workarounds for files those encoders made. Neither library is linked.

The two points for counsel from the Mac run still stand:

1. **mpv's own `Copyright` file says the switch "does not in itself create" an LGPL grant.** It leaves that to the files built, so this proof shows the flag, not the legal result.
2. **libplacebo and FriBidi are LGPL and sit statically inside libmpv here.** [plans/06](../../plans/06-android.md) expects shared `.so` files and published relinking materials. Either build these two shared or include their object files in those materials.

## Size

Bytes, for APKs split per ABI. Not minified, and the test app has a little of its own code ([arm64](results/arm64-v8a/static-proof.txt), [armeabi-v7a](results/armeabi-v7a/static-proof.txt)).

| | arm64-v8a | armeabi-v7a |
|---|---|---|
| Whole test APK | 30,152,876 | 28,449,158 |
| Native libraries, including probe | 22,879,064 | 21,199,336 |
| Native libraries without probe, each `gzip -9` (a rough download size) | 11,120,941 | 10,581,347 |
| Unminified code (`classes.dex`), including Media3 | 7,114,984 | 7,114,984 |

Largest on arm64: `libavcodec` 11.0 MB, `libmpv` 4.9 MB, `libavfilter` 3.5 MB. This has all decoders and demuxers on, no encoders or muxers. Trimming decoders could shrink it, and wasn't tried. A real build would also change with R8 and OpenGL in libplacebo.

## What had to change for Android

The Android path of `build-stack.sh` built first time. Two problems only showed up later, and the fixes are worth keeping for [AND-056](../../backlog/android.md#epic-and-e07--playback-engines-and-output):

1. **`libmpv` needs C++ library code.** It links as C, but static libplacebo uses `std::to_chars`. The link allows undefined names, so the build succeeded and the app failed at load (`cannot locate symbol`). I link NDK libc++ statically into `libmpv`, and `build-stack.sh` now fails if C++ names are left unresolved. The wrapper links its own static libc++ too, so the process holds two private copies. Nothing C++ crosses between them in this code. Product code should decide on this, probably by shipping `libc++_shared.so`.
2. **`libmpv` exported 1,423 names, same as on the Mac.** `-Wl,--exclude-libs,ALL` cuts that to the 54 `mpv_` names, on both ABIs.

Since 32-bit ARM can't run here, [scripts/android-checks.sh](scripts/android-checks.sh) confirms every imported name exists in the app's libraries or the API 28 platform stubs. None is missing on either ABI. That's a link check, not a run.

Two problems were in the test setup, not the stack:

- **A crash in my harness, fixed.** One early run aborted with `fdsan: failed to exchange ownership of file descriptor: fd 1`. My JNI code reused the Mac probe by calling `freopen(stdout)`. That frees fd 1 briefly, and another thread took it during the both-engines step. It now writes to its own file, and the three runs in this document came after the fix. It says nothing about FFmpeg sharing, and one run before the fix had passed by luck.
- **The emulator image crash-looped once.** On a later boot of a used data disk, `system_server` looped on `AdvancedProtectionService: Invalid feature flag`, before the app ran. `run-android.sh` now uses `-wipe-data`. Not investigated further.

## Not tested

- **Any real hardware**: Shield, Google TV Streamer, Chromecast with Google TV, Fire TV. [S-AND-2](../../plans/06-android.md) asks for "the same devices".
- **VC-1 anywhere.**
- **armeabi-v7a at run time.** It builds, links, aligns and packages. Apple Silicon can't run 32-bit ARM, and this image is 64-bit only (`abilist=arm64-v8a`). No code from this ABI has executed, and cheap TV sticks are where it matters.
- **x86_64.** Not built: the emulator here runs arm64-v8a. Nothing else needs it.
- **Running on a 16 KB page system.** Google's arm64 16 KB image uses a separate agreement, `android-sdk-arm-dbt-license`, outside Sean's approval, so I didn't install it. The x86_64 one can't run on this Mac. Alignment is checked statically only.
- **Real output**: `SurfaceView`, OpenGL, audio to a real device. The software renderer writes to memory. libplacebo's OpenGL is off, so `gpu-next` isn't available in this build.
- **Hardware decoding, HDR10** (S-AND-2 requires HDR10 on Shield), **performance on slow CPUs**, **Android versions other than 17**, even though the minimum is API 28.
- **Real films.** All clips are synthetic, and the clips are short loops.
- **An R8-minified build, and Media3's video renderer.**

The AND-005 question, subtitles over tunneled HDR, wasn't looked at.

## Other findings

- **Subtitles need selecting explicitly.** As on the Mac, the app passes `sid=1`. The app must choose the track itself.
- **Scoped storage blocks files pushed with `adb` into the app's own folder.** The test clips sit in `/data/local/tmp`.

## To rerun

Needs the SDK at `/Users/snds/Library/Android/sdk`, and the FFmpeg built by the `server-media` spike for the clips. `fetch-sources.sh` restores the sources, JDK and Gradle, all checksum-verified. The Android run needs the sandbox off, because Gradle talks to its daemon over loopback and the emulator needs the hypervisor.

```bash
cd /Users/snds/Projects/media-player/spikes/mpv-android && ./scripts/fetch-sources.sh && export ANDROID_HOME=/Users/snds/Library/Android/sdk NDK=/Users/snds/Library/Android/sdk/ndk/30.0.16248370 JAVA_HOME=$PWD/src/jdk/Contents/Home GRADLE=$PWD/build/tools/gradle-9.8.2/bin/gradle && ./scripts/build-stack.sh arm64-v8a && ./scripts/build-stack.sh armeabi-v7a && ./scripts/make-test-media.sh /Users/snds/Projects/media-player/spikes/server-media/build/ffmpeg/bin/ffmpeg && ./scripts/build-app.sh && ./scripts/run-android.sh && ./scripts/android-checks.sh
```

The Mac dry run from before this Android run is still in [results/host/](results/host/). `scripts/run-host.sh` and `scripts/host-checks.sh` rerun it.
