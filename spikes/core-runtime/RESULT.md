# CORE-095 and APL-003 spike: one `update` drives every screen

_Status: **both tickets pass as far as simulators, an emulator and a headless browser can show.** No Apple TV, iPhone, Android TV device or TV browser has run this. Throwaway code, not product code._
_Run 2026-11-04. UniFFI 0.32.2, Rust 1.99.0, Xcode 26.1.1, AGP 9.5.0, Kotlin 2.4.21, tv-material 1.1.0, Android 16 TV image, Chromium 151. Raw output: [results/](results/)._

## Verdict

| Ticket | Verdict | Why | What it does not prove |
|---|---|---|---|
| [CORE-095](../../backlog/core.md#L138) | **Pass** | One `update` function drew byte-identical home screens on tvOS simulator, Android TV emulator and Chromium, plus iOS simulator and macOS | Real hardware, TV browsers, a real server, the real adapters |
| [APL-003](../../backlog/apple.md#L14) | **Pass on macOS and the simulators** | Async calls and callback streams work; adds about 1.3 MB against the 8 MB limit; no stall above 16 ms that Rust caused | iOS and tvOS hardware. One 19 ms stall on macOS needs reading below |

## What was built

A Rust core with one pure `update(msg, state) -> (state, effects)` in [src/update.rs](src/update.rs).
It has no I/O, no clock and no platform code.
A small real HTTP process, the fake server, supplies the library, so effects cross a real socket.
UniFFI binds the core to SwiftUI and to Compose for TV; wasm-bindgen binds it to a Solid page, with the core in a Web Worker.

Each surface runs the same script: load, remove a card, refresh, open a card.
After each step it writes out what it is about to draw, using its own language's types.

## The same view-state on every surface

| Surface | Checks passed | Text the surface drew (SHA-256) | Core's view-state digests (SHA-256) | Screenshot |
|---|---|---|---|---|
| tvOS simulator, SwiftUI | 8/8 | `e347143fd2508ec9` | `fb96ea3e36e89ea7` | [tvos-home.png](results/tvos-home.png) |
| Android TV emulator, Compose for TV | 8/8 | `e347143fd2508ec9` | `fb96ea3e36e89ea7` | [android-tv-home.png](results/android-tv-home.png) |
| Chromium, Solid and WASM in a worker | 6/6 | `e347143fd2508ec9` | `fb96ea3e36e89ea7` | [browser-home.png](results/browser-home.png) |
| iOS simulator, SwiftUI | 8/8 | `e347143fd2508ec9` | `fb96ea3e36e89ea7` | [ios-home.png](results/ios-home.png) |
| macOS, SwiftUI | 8/8 | `e347143fd2508ec9` | `fb96ea3e36e89ea7` | [macos-home.png](results/macos-home.png) (see limits) |

The two hashes cover 49 lines of drawn text and five view-state digests across the script's steps ([compare.txt](results/compare.txt)).
The home screen's digest, `cd6bdb18da125e51`, is printed at the bottom of each screenshot.
The browser has two fewer checks because its facade has no `ping_server` async call.

Real input also went through the loop, from a surface to `update` and back:
- **Android TV:** real D-pad key events moved focus and selected a card ([android-tv-dpad.png](results/android-tv-dpad.png)).
- **Browser:** real Tab and Enter key events did the same ([browser-keyboard.png](results/browser-keyboard.png)).
- **SwiftUI:** a script sent the actions. I found no command-line way to press the tvOS remote.

## APL-003 numbers

### Size added

Stripped app, compared with a one-screen SwiftUI app with no Rust. The figure includes this spike's own screen, so it overstates the core slightly.

| Target | Added | Added, gzip | Limit |
|---|---|---|---|
| iOS device build (linked, not run) | 1,301 KiB | 478 KiB | 8 MB |
| tvOS device build (linked, not run) | 1,305 KiB | 479 KiB | 8 MB |
| iOS and tvOS simulator | 1,297 KiB | 488 KiB | 8 MB |
| macOS, arm64 only | 1,336 KiB | 504 KiB | 8 MB |

The real core will be much larger, so this shows the runtime and bindings are cheap, not that the core will fit.
It adds UniFFI, tokio, serde_json and a TCP client; CORE-002 measured about 1 MB without serde_json or networking.

### Main-thread stall

The test ran the full loop with one update per frame, so SwiftUI really redraws: 100 cycles of remove and refresh, about 300 redraws each round.
A control round makes the same redraws from saved data with no Rust calls.
A stall is the longest gap between 4 ms main-thread ticks, the same method as CORE-002.

Five runs of two rounds each, on a machine shared with other agents (load average 4 to 9):

| Target | Rust: worst round | Rust: median round | Rust: ticks over 16 ms | Control: worst round | Control: ticks over 16 ms |
|---|---|---|---|---|---|
| macOS | 6.4 ms | 4.1 ms | 0 of 11,064 | **22.7 ms** | 3 of 13,019 |
| tvOS simulator | 9.3 ms | 7.7 ms | 0 of 10,667 | 8.7 ms | 0 of 12,406 |
| iOS simulator | 5.9 ms | 5.1 ms | 0 of 9,833 | 6.8 ms | 0 of 12,473 |

**One stall went over the limit with Rust running.** In an earlier single macOS run, a Rust round hit 19.2 ms with 2 ticks over 16 ms. That was 1 of the 18 macOS Rust rounds I ran.
Control rounds with no Rust went over twice in 18, up to 22.7 ms, so I read this as machine noise and not the core.
That reading is a judgement: the sample is small and this machine was busy. The log of that run was overwritten, so only this note records it. The five repeats are in [stall-repeats.txt](results/stall-repeats.txt).

### Async calls and callback streams

Both work on all three platforms in this loop: an async call returned, a dead server mapped to a typed Swift error, and 600 change events arrived in each run.
[CORE-002](../core-bindings/RESULT.md) already proved these more thoroughly, so I did not repeat its cancellation and panic checks.

## Other numbers

| Measure | tvOS sim | iOS sim | macOS | Android TV emulator | Chromium |
|---|---|---|---|---|---|
| One snapshot, 7 cards, mean | 0.039 ms | 0.037 ms | 0.046 ms | 0.043 ms | 0.036 ms |
| One snapshot, 100 cards, mean | 0.52 ms | 0.50 ms | 0.64 ms | 0.23 ms | 0.27 ms |
| One snapshot, 100 cards, worst of 500 | 0.62 ms | 0.62 ms | 0.78 ms | **15.6 ms** | 0.70 ms |

- **Android stall is still not decided.** Worst Rust rounds were 57.5 and 18.9 ms in the last run; control rounds were 19.4 and 32.1 ms, and an earlier run gave the same mixed picture. The emulator stalls with or without Rust, as CORE-002 found.
- **Android size:** `libcore_runtime.so` is 833 KB on arm64.
- **WASM size:** 141,588 bytes, 61 KB gzipped, against the 1.2 MB budget in [core/01 §9](../../engineering/core/01-app-core.md). This core is tiny, so the margin means little.
- **WASM start:** 8 ms to initialise in the worker, about 110 ms from page start to core ready, on this Mac. This says nothing about 2021 TVs.

## Findings for the real core

1. **The design holds.** `update` needed no change for any surface. Only the actor and the HTTP transport differ per host: tokio and a TCP socket on native, the worker and `fetch` in WASM.
2. **A snapshot is not free once it crosses the boundary.** [core/01 §6](../../engineering/core/01-app-core.md) calls snapshots cheap `Arc` values. That holds inside Rust, but each binding then copies the whole record: about 0.5 ms for 100 cards. That is fine at one call per screen update. The one 15.6 ms outlier on Android means a large screen should not assume a main-thread read is safe.
3. **Focus behaves differently with an identical view-state.** When the focused card left and came back, tvOS focus returned to the first card each time (402 focus changes) and Android stayed on the neighbouring card. Focus belongs to the surface, but [core/05 §3.10](../../engineering/core/05-surface-adapter-contract.md) says the core knows the default focus target. That target needs a rule for lists that change.
4. **`CoreClient` must send strings to the worker.** A Solid store value is a proxy, and `postMessage` can't clone one. Only a real key press exposed this, because the scripted path used plain objects.
5. **WASM optimiser flags can break the browser.** `wasm-opt --all-features` emitted an import form Chromium rejects by default. The build now lists its features. It saved 8% raw but nothing after gzip, so it may not earn its place. Old TV browsers support fewer features, so [CORE-097](../../backlog/core.md#L140) should check what the Rust 1.99 default output needs on Chromium 76 and 79. I did not check that.
6. **A bare file path as a macOS argument stops the window appearing.** The app then waits forever with no output. I blamed a dying server and `NSApplication` first; both guesses were wrong. Removing the path argument fixed it.
7. **Rust field naming held up.** Error fields avoid `message`, following CORE-002, and Kotlin compiled first time.

## Limits

- **Simulators are not hardware.** Simulators run on the Mac's CPU and the emulator is slowed by virtualisation. Only the macOS numbers come from the real target, and that is one busy Mac.
- **Worker messages use JSON and TypeScript types are hand-written.** [CORE-096](../../backlog/core.md) still has to generate them.
- **Stall measures the main thread only.** It would not catch frames dropped by the system compositor.
- **The stall work is not a like-for-like across platforms.** Android redrew about 205 times in Rust rounds and about 300 in control rounds, because Compose merged some updates.

## Not tested

- Any real device, TV browser, Safari or Firefox. The browser is Chromium in headless mode.
- The tvOS focus engine with remote input. It was only logged while a script changed the list.
- iOS touch and macOS clicks.
- The real facade: `Msg` for translated text, the `Env` trait, the sixteen adapters, and the bounded effect queues. Effects run through one plain function per host.
- Artwork, long lists, scrolling performance, memory over time, suspend and resume.
- R8 shrinking, armeabi-v7a, Android Baseline Profiles (ahead-of-time compile hints).
- Swift task cancel, which CORE-002 covered.

## Known cosmetic faults

- The focused tvOS card is clipped at the left of its rail, because the horizontal scroll view clips it.
- The macOS screenshot is drawn off-screen with `ImageRenderer` from the live view-state, using a plain progress bar. A window capture needs a Screen Recording permission I did not ask for.

## Proposed tickets

Not added to the backlog, as instructed.

| Title | Why |
|---|---|
| Repeat APL-003 stall and snapshot cost on a real Apple TV and iPhone | Simulators can't settle it. Depends on the device lab decision ([PGM-049](../../backlog/program.md#L79)) |
| Rule for default focus when a list changes, in view-state, tested on tvOS, Android TV and web | Finding 3 |
| Per-binding snapshot budget, with a CI check on a 100-card screen; say when to read off the main thread | Finding 2. Extends [AND-155](../../backlog/android.md) to snapshot cost |
| Add to CORE-097: list the WASM features the build needs against Chromium 76 and 79; ban `--all-features` | Finding 5 |
| Add to CORE-096: `CoreClient` passes actions as JSON strings | Finding 4 |

## To rerun

```bash
cd /Users/snds/Projects/media-player/spikes/core-runtime && ./scripts/run-all.sh
```

This builds everything, runs all five surfaces against one fake server on port 8810 and writes `results/compare.txt`.
It reuses the Android SDK, JDK 21 and Gradle in `spikes/core-bindings/build/tools/`, so CORE-002's tool setup must exist first.
It uses emulator port 5556 and leaves simulators booted.
A macOS window opens briefly.
The fake server keeps running afterwards. This stops it:

```bash
pkill -f core-runtime/target/release/fake-server
```

Single surfaces: `scripts/run-apple.sh macos|ios|tvos`, `scripts/run-android.sh`, `scripts/run-web.sh`. `cargo test --lib` runs the five pure `update` tests.
