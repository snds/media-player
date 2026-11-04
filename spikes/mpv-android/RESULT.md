# AND-002 spike: libmpv LGPL fallback sharing FFmpeg with Media3

_Status: **gate not run on Android.** Nothing here ran on an emulator or device. The Android SDK, NDK and emulator are no longer on this Mac, and reinstalling them means accepting Google's SDK licence, which needs Sean's yes. What did run is a dry run on this Mac. Throwaway code, not product code._
_Run 2026-11-04. FFmpeg 9.0.2, mpv 0.41.0, libplacebo 7.351.0, libass 0.17.5, HarfBuzz 15.1.0, FriBidi 1.0.18, FreeType 2.14.3, Media3 1.11.1 JNI source, Apple clang 21, Temurin JDK 21.0.13. Raw output: [results/](results/)._

| [AND-002](../../backlog/android.md#epic-and-e01--phase-0-spikes-and-decisions) acceptance | On Android | On this Mac (not evidence for the gate) |
|---|---|---|
| VC-1 plays | **Not run** | **Not run.** No legal clip exists ([manifest](../../research/reference-media/manifest.csv), row `V-VC1`). FFmpeg reports a VC-1 decoder, but that isn't playback |
| MPEG-2 plays | **Not run** | Plays: 237 frames rendered, 0 errors |
| Styled ASS plays | **Not run** | Plays: colour, outline, rotation and attached font all visible |
| One FFmpeg serves both engines | **Not run** | Media3's wrapper and libmpv load one set of FFmpeg files in one process. **Not one `.so`: see below** |
| 16 KB alignment, APK size per ABI | **Not run** | Doesn't apply |

## What stopped the Android run

The earlier spikes kept the SDK, NDK, JDK and emulators in `spikes/core-bindings/build/tools/`. That folder was deleted to save disk. A search of the home folder found no `adb`, `sdkmanager` or `ndk-build`. Only Gradle's cache remains.

`sdkmanager` won't install anything until its licence is accepted, and Google's text calls that a legally binding contract. Sean's approval covered external builds, not this, so I did not accept it, write the licence file by hand or fetch the NDK around it. No permission check refused anything this time: the libmpv build itself ran.

## LGPL proof, Mac build

| Check | Result |
|---|---|
| FFmpeg configure | No `--enable-gpl`. Prints `License: LGPL version 2.1 or later` |
| FFmpeg `config.h` | `CONFIG_GPL 0`, `CONFIG_NONFREE 0`, `CONFIG_VERSION3 0` |
| All six FFmpeg libraries' own `*_license()` calls | `LGPL version 2.1 or later` |
| mpv | `-Dgpl=false`, `HAVE_GPL 0`. libmpv has no licence call |
| Static parts of libmpv | libplacebo and FriBidi LGPL 2.1, libass ISC, HarfBuzz Old MIT, FreeType dual licence (FTL is the non-GPL choice) |

No upstream prebuilt or script was used, and nothing forced GPL. Two things for counsel:

1. **mpv's own `Copyright` file says the switch "does not in itself create" an LGPL grant.** It leaves that to the files built, so this proof shows the flag, not the legal result.
2. **libplacebo and FriBidi are LGPL and sit statically inside libmpv here.** [plans/06](../../plans/06-android.md) expects shared `.so` files and published relinking materials. Either build these two shared or include their object files in those materials.

## Playback on this Mac

10-second clips made by stream copy from the reference clips, using libmpv's software renderer with `hwdec=no` through its public API.

| Clip | Decoder | Frames rendered | Packets in file | Errors in log, API |
|---|---|---|---|---|
| MPEG-2 TS | MPEG-2 video | 237 | 236 | 0 |
| H.264, reference ASS, attached font | H.264 | 240 | 240 | 0 |
| H.264, my styled ASS, attached font | H.264 | 240 | 240 | 0 |

The MPEG-2 count is one higher than the packets. I didn't find out why, and a repeated render is my guess.

**ASS styling.** The same frame at 1.0 s, with and without the subtitle track: 12,155 pixels changed, 2,765 of them red fill and 7,624 green outline, all in one tilted block. Fonts came only from the file, with system fonts switched off. See [the frame](results/host/styled-with.png).

## Sharing FFmpeg with Media3

1. **"One `.so`" isn't what these two need.** mpv links six FFmpeg libraries, and Media3 uses three of them (`avcodec`, `avutil`, `swresample`). So this is one shared *set*. A single merged `libffmpeg.so` wasn't tried.
2. **Media3 won't share as shipped.** Its `CMakeLists.txt` links FFmpeg statically into `libffmpegJNI.so`, which is exactly the duplicate copy we want to avoid. It has to link the shared libraries instead, and the module isn't on Maven, so we'd build it from source.
3. **Media3 recommends FFmpeg 6.0.** Its 1.11.1 wrapper compiled against 9.0.2 with no errors on this Mac. That's a compile check with a stubbed Android log header, not decoding.

On this Mac, with `ffmpeg_jni.cc` linked to the shared libraries:

| Check | Result |
|---|---|
| Both loaded in one process | Each FFmpeg library mapped once, same files for both |
| Exported names shared by wrapper, libmpv and FFmpeg | 0 |
| FFmpeg code copied into libmpv (three spot checks) | None |
| Wrapper in a JVM alongside libmpv, using my stub classes, not Media3's | Version call works; AC-3 decoder context opens. No audio decoded |

macOS and Android link libraries differently, so this suggests the plan works and doesn't show it. The Android linker can still surface clashes this can't.

## Size

Mac arm64, uncompressed, all decoders and demuxers on, no encoders or muxers: **23.2 MB** (`libavcodec` 11.4, `libmpv` 4.4, `libavfilter` 3.9, the rest 3.5). The wrapper adds 36 KB. This is a rough guide, not an APK figure. A real build also needs OpenGL output, and trimming decoders could shrink it. No Android ABI was built.

## Other findings

- **Subtitles need selecting explicitly.** With `sid=auto` the track wasn't shown and frames hashed the same with both subtitle files. Passing `sid=1` fixed it. The app must choose the track itself.
- **libmpv exports far too much on this Mac.** 1,423 names, 54 of them `mpv_`; the rest include HarfBuzz, libplacebo, libass and FreeType. Check this on Android and hide them if it's the same.
- **libplacebo's tarball omits its submodules.** I added Vulkan-Headers and fast_float as headers. OpenGL in libplacebo is off here, so `gpu-next` output isn't available in this build.

## Not tested

Anything on Android: emulator, device, `arm64-v8a`, `armeabi-v7a`, `x86_64`, 16 KB alignment, APK size, Media3 inside a real app, audio through the extension, real `SurfaceView` output, hardware decoding, HDR10 on Shield ([plans/06](../../plans/06-android.md) S-AND-2) and VC-1 anywhere. Real films too: all clips are synthetic.

The Android paths in `scripts/build-stack.sh` have never run, so expect fixes. The test app isn't written yet.

## To rerun

Downloads are pinned in `scripts/fetch-sources.sh`, with checksums in [results/sources.sha256](results/sources.sha256). The Media3 and JDK tarballs were deleted to save 651 MB, and the script fetches them again. `make-test-media.sh` needs the FFmpeg built by the `server-media` spike.

```bash
cd /Users/snds/Projects/media-player/spikes/mpv-android && ./scripts/fetch-sources.sh && ./scripts/build-stack.sh host && ./scripts/make-test-media.sh /Users/snds/Projects/media-player/spikes/server-media/build/ffmpeg/bin/ffmpeg && ./scripts/run-host.sh && ./scripts/host-checks.sh
```

Android needs the SDK first, and the licence decision comes before that.
