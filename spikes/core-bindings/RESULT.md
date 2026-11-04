# CORE-002 spike: UniFFI async, streams and errors

_Status: **gate passed on simulators and emulators.** No real hardware has run this. Throwaway code, not product code._
_Run 2026-11-03. UniFFI 0.32.2, Rust 1.99.0, Xcode 26.1.1, AGP 9.5.0, Kotlin 2.4.21, Android 16 images. Raw output: [results/](results/)._

## Against the gate

[CORE-002](../../backlog/core.md) needs async calls, streams and error mapping to work on iOS, tvOS, Android phone and Android TV, in SwiftUI and Compose.

| Target | Result | Worst stall with Rust | Control, no Rust |
|---|---|---|---|
| iOS simulator (iPhone 17 Pro) | **Pass**, 14/14 | 2.1 ms | not measured |
| tvOS simulator (Apple TV 4K 3rd gen) | **Pass**, 14/14 | 3.8 ms | not measured |
| Android phone emulator (Pixel 8 profile, Android 16) | **Pass**, 14/14, three runs | 22–57 ms | 37–64 ms |
| Android TV emulator (1080p, Android 16) | **Pass**, 14/14 | 18.1 ms | 14.2 ms |
| macOS | **Pass**, 14/14 | about 7 ms | not measured |
| Kotlin on a Mac JVM | **Pass**, 13/13 | not measured | not measured |

Each 14-check run includes a SwiftUI or Compose screen updating live from a Rust stream, and screenshots confirmed they render.

## Budgets

| Measure | Limit | Result | Caveat |
|---|---|---|---|
| Size added, Apple | ≤ 6 MB per arch (plans/02), ≤ 8 MB (APL-003) | About 1 MB on iOS and tvOS, including the harness | The real core will be much larger. This shows UniFFI and tokio are cheap, not that the core will fit |
| Size added, Android | ≤ 6 MB per arch (plans/02), ≤ 8 MB (AND-003) | 670 KB core + 177 KB JNA on arm64; 427 KB + 126 KB on armeabi-v7a | Same caveat |
| Page alignment | 16 KB (TV-G6) | `0x4000` on the core (both ABIs) and JNA (arm64) | Confirmed with `llvm-readelf` |
| Main-thread stall | ≤ 16 ms (APL-003) | Apple simulators pass | **Android is not decided.** The emulators stall with or without Rust, so these numbers say nothing about hardware |
| CI build | < 15 min (plans/02) | Not measured | No CI exists yet |

## Findings for the real core

1. **Swift task cancel does not reach Rust.** UniFFI's generated Swift never cancels the Rust future, so the work keeps running. Workaround tested and passing: pass a `CancelToken` and cancel it from `withTaskCancellationHandler`. Every cancellable Swift call needs this wrapper, so generate it ([CORE-146](../../backlog/core.md)). Kotlin coroutine cancel reaches Rust without a token.
2. **Crossing the boundary costs far more on Android.** A sync call cost about 10 ns in Swift, about 4,800 ns on the JVM and 16,000–31,000 ns on the Android emulators. Stream throughput was about 300,000 events a second in Swift and 12,000–21,000 on Android and the JVM. Removing blocking code from my Kotlin bridge did not change the JVM figure, so the cost is in the JNA boundary, not the harness. At 30 µs a call, a 16 ms frame fits about 500 calls. So: one call per screen update, never one per list row. Measure on real hardware ([AND-155](../../backlog/android.md)).
3. **Error field names can break one language only.** A field called `message` compiled in Swift and failed in Kotlin, because the generated code clashes with the built-in exception property. CI must generate and compile every language on every interface change ([CORE-096](../../backlog/core.md), [CORE-101](../../backlog/core.md)).
4. **The Rust version has a floor for tvOS.** Rust 1.93 has no prebuilt standard library for tvOS, and 1.99 does. Pin the toolchain in the repo.
5. **Panics are survivable.** A Rust panic arrives as a catchable error and the core keeps answering. The panic text still only goes to stderr, so the real core needs a panic hook ([CORE-147](../../backlog/core.md)).
6. **Prefer pull streams for high-volume data.** The callback path has no backpressure. The pull stream (`next()` over a bounded channel) has it.
7. **The Android toolchain moves fast.** The current Compose libraries required compiling against API 37, and JDK 27 was too new, so the spike pinned JDK 21.

## Not tested

- Real hardware on any platform.
- armeabi-v7a at runtime. It compiles and is packaged, but no emulator ran it. [AND-003](../../backlog/android.md) stays open until it runs on a 32-bit TV device.
- R8 shrinking. The APK is unminified, and R8 must keep JNA classes.
- Memory over long sessions, background and suspend behaviour, callbacks during app teardown.
- Compose for TV components. The TV app uses plain Compose with focusable rows.

## To rerun

```bash
cd /Users/snds/Projects/media-player/spikes/core-bindings && ./scripts/build-macos.sh
```

Then, in `scripts/`: `build-sim.sh ios`, `build-sim.sh tvos`, `run-jvm.sh`, `build-android.sh`, `run-android.sh phone` and `run-android.sh tv`. The Android steps expect the SDK, JDK 21 and Gradle in `build/tools/`, which git ignores.
