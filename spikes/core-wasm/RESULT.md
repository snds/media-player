# CORE-004 and CORE-097 spike: decision, mediainfo and app core as WebAssembly

_Status: **partial. Both gates stay open.** No TV has run this code. Throwaway code, not product code._
_Run 2026-11-04 on an Apple silicon Mac. Rust 1.99.0, wasm-bindgen 0.2.130, Binaryen 133, official Chromium snapshots 69, 76, 79, 85, 87, 94, and 151 from Playwright. Raw output: [results/](results/)._

> **This is not a TV measurement and does not close either gate.** CPU throttling on a Mac is a rough stand-in. The core here is a stand-in too.

## The answer

1. **Size has room.** `tv-lite` is 221–238 KB gzipped against a 600 KB budget. `decision` alone is 82 KB against 300 KB.
2. **A default Rust build does not load on any 2021 to 2023 TV engine.** It failed on every Chromium up to 94 because wasm-bindgen turns on reference types. Adding `-C target-cpu=mvp` on the stable compiler fixes it.
3. **Load time is too close to call.** Unthrottled `tv-lite` took 52–299 ms of core work on Chromium 76 and 79. At 13 to 17 times slower it took 486–710 ms, over the 400 ms limit. Only a TV can settle this.
4. **Memory is fine at 5,000 items, not at 50,000.** Linear memory was 4.3 MB and 30.6 MB, against a 24 MB limit. My search index is simple, so this is a design warning, not a verdict.
5. **Skipping `wasm-opt -Os` made `tv-lite` start about three times faster on Chromium 76 and smaller when gzipped.** This was unexpected, and I cannot fully explain it. See finding 3.

## Against the gates

| Ticket | Limit | Result here | Verdict |
|---|---|---|---|
| [CORE-004](../../backlog/core.md) | Loads and runs ≤ 100 ms on lab TVs | 25 ms of core work on Chromium 76; 106 ms at 5× slowdown; 325 ms at about 17× | **Open.** Needs a 2020–2021 TV |
| [CORE-097](../../backlog/core.md) | `tv-lite` ≤ 400 ms cold on lab sets | See the load table | **Open.** Needs webOS 6, Tizen 6, a Vega stick |
| [CORE-097](../../backlog/core.md) | `tv-lite` ≤ 24 MB on lab sets | 4.3 MB linear memory at 5,000 items; 13.3 MB at 20,000; 30.6 MB at 50,000 | **Open.** Whole-process memory not measured |
| [CORE-012](../../backlog/core.md) | ≤ 300 KB gzipped | 82 KB | Looks fine; the real crates are larger |
| [core/01 §9](../../engineering/core/01-app-core.md) `tv-lite` | ≤ 600 KB gzipped | 221–238 KB | Looks fine; stand-in code |
| [core/01 §9](../../engineering/core/01-app-core.md) `web` `full` | ≤ 1.2 MB gzipped | 909–918 KB **without iroh** | **Not tested as specified.** See limits |

The TypeScript fallback ([CORE-048](../../backlog/core.md)) is neither triggered nor ruled out.

## What the spike built

The crate has about 1,260 lines of Rust, before macro expansion, in three forms:

| Form | Contents |
|---|---|
| `decision` | Codec strings, ffprobe-shaped input, HDR and Dolby Vision detection, MP4 and Matroska sniffing, capability model, TV model table, the full ladder from [core/02 §3.2](../../engineering/core/02-playback-core.md), 27 reason codes, track picking |
| `tv-lite` | The above, plus real Fluent translation, action loop, player state machine, deep links, simple search, and 20 screen view-states stamped by a macro |
| `full` | The above, plus sync log, downloads, Unicode folding, real regex and **real SQLite** |

The macro models generated serde and reducer code. It does not model product behaviour. **Real crates will be larger, so read sizes and times as a lower bound.**

## Sizes

All are release builds with link-time optimisation. Glue JavaScript adds 13–24 KB raw and 3–4 KB gzipped.

| Form | Build | Raw | Gzip | Brotli |
|---|---|---|---|---|
| `decision` | `target-cpu=mvp`, no wasm-opt | 188,784 | **82,251** | not measured |
| `decision` | `target-cpu=mvp`, wasm-opt -Os | 174,788 | 83,512 | 71,458 |
| `tv-lite` | Default, wasm-opt -Os | 678,424 | 238,307 | 183,785 |
| `tv-lite` | `target-cpu=mvp`, wasm-opt -Os | 679,138 | 238,530 | 184,200 |
| `tv-lite` | `target-cpu=mvp`, **no wasm-opt** | 742,481 | **221,154** | 172,455 |
| `tv-lite` | Rust and wasm-opt at -Oz | 594,985 | 222,135 | 173,138 |
| `tv-lite` | Rust and wasm-opt at -O3 | 807,429 | 284,694 | 216,957 |
| `tv-lite` | std rebuilt for M76 features, -Os | 658,770 | 233,619 | 180,627 |
| `full` | `target-cpu=mvp`, wasm-opt -Os | 2,335,928 | 917,678 | 697,905 |
| `full` | `target-cpu=mvp`, no wasm-opt | 2,488,780 | 909,222 | not measured |

All rows are in [results/sizes.tsv](results/sizes.tsv).

## WebAssembly features against the engine table

Engine facts are in [tv-web-engines.md](../../research/surfaces/tv-web-engines.md). This table shows real loads in desktop Chromium, not a TV.

| Build | What it needs | 69 (Tizen 5.5) | 76 (Tizen 6) | 79 (webOS 6) | 85, 87 | 94 | 151 |
|---|---|---|---|---|---|---|---|
| Rust default | Reference types | **Fails** | **Fails** | **Fails** | **Fails** | **Fails** | Loads |
| `-C target-cpu=mvp`, stable | Bulk memory (M75) | **Fails** | Loads | Loads | Loads | Loads | Loads |
| Same, plus rebuilt std and `wasm-opt --mvp-features` | Nothing past the first WebAssembly version | Loads | Loads | Loads | Loads | Loads | not run |

Errors, from [results/](results/): "invalid local type" and "invalid value type 'externref'" for the default build; "unexpected section: Code" on 69, which is the data-count section that bulk memory brings.

## Settings the oldest engines need

**For the 2021 floor, this is enough, on the stable compiler:**

```
RUSTFLAGS="-C target-cpu=mvp"
wasm-bindgen --target no-modules
```

1. **Do not enable** SIMD, threads, reference types or multi-value. A 2021 TV lacks all but the threads check, and threads need headers a TV app may not be able to set.
2. **Set `-C target-cpu=mvp`, not just target features.** The stable prebuilt standard library still links in fine, because its features don't survive into the final module.
3. **Rebuilding the standard library is not worth it for the 2021 floor.** It needs a nightly flag and saved 2%. It only becomes necessary for 2020 sets.
4. **`--target no-modules`** because Samsung lists ES modules as only partly supported. The generated glue parsed and ran on Chromium 76 without any transpiling.
5. **If using wasm-opt, list features explicitly.** With no flags it adds sign-extension instructions by itself. `--mvp-features` stops that.

## Load time

Cold means a new process and a new profile on every run, so nothing is cached. "Core work" is compile, instantiate, first decision, new core and first snapshot. "Total" adds script and file loading from local disk. Medians of 5–7 runs.

"Slowdown" is the measured effect on a fixed JavaScript loop on the same thread, not the rate I asked for: rate 4 gave about 5×, and rate 10 gave about 13–17×.

| Build | Engine | Slowdown | Core work ms | Compile ms | Total ms |
|---|---|---|---|---|---|
| `tv-lite`, wasm-opt -Os | 76 | none | 161 | 142 | 175 |
| | 76 | 5× | 325 | 184 | 488 |
| | 76 | 17× | **710** | 266 | 1,324 |
| | 79 | none | 299 | 277 | 310 |
| | 79 | 5× | 425 | 290 | 541 |
| | 79 | 14× | **629** | 299 | 967 |
| `tv-lite`, no wasm-opt | 76 | none | 52 | 12 | 70 |
| | 76 | 5× | 182 | 43 | 292 |
| | 76 | 15× | **486** | 127 | 808 |
| | 79 | none | 60 | 11 | 72 |
| | 79 | 5× | 189 | 34 | 277 |
| | 79 | 13× | **580** | 183 | 947 |
| `decision`, no wasm-opt | 76 | none | 26 | 9 | 38 |
| | 76 | 5× | **106** | 34 | 220 |
| | 76 | 15× | **325** | 83 | 684 |

Bold is over the relevant limit: 400 ms for `tv-lite`, 100 ms for `decision`.

**Why this table likely flatters the result:**

- **Compile is under-throttled.** Slowdown reaches the page's main thread only. V8 compiles on other threads, so compile grew about 10× at most when it should grow with the whole CPU.
- **A plain sum says less room.** With compile forced onto one thread, core work for the no-wasm-opt build was 83 ms unthrottled. Multiplying by 15 gives about 1,200 ms, not the 505 ms measured.
- **The core will grow.** This is a stand-in.

**Why it may be unfair the other way:**

- **Rosetta.** Old Chromium is Intel-only here. The same Chromium 94 took 49–50 ms of core work under Rosetta and 19–22 ms native. Its first decision took 11 ms against 0.3 ms.
- **Harness overhead.** Total includes my harness files.

**Rough rule, not a measurement:** the 400 ms limit looks safe if a 2021 set is under about 5× slower than this setup, and looks lost above about 15×. I have no measured ratio for any TV.

### After load, on Chromium 76, no slowdown

| Work | `tv-lite` -Os | At about 17× |
|---|---|---|
| One decision (p50) | 0.04 ms | 1.3 ms |
| Load a 6-rail, 30-card home from JSON (p50) | 1.1 ms | 25 ms |
| Read the home snapshot (p50) | 0.2 ms | 5.6 ms |
| Index 5,000 items | 33 ms | 1,004 ms |
| Search (p50) | 2.4 ms | 67 ms |
| Player tick (p50) | 0.005 ms | below timer resolution |

This fits the plan's one-call-per-screen design, and search needs a debounce on TV.

## Memory

| Measure | `decision` | `tv-lite` | `full` |
|---|---|---|---|
| Linear memory after start | 1.18 MB | 1.25 MB | 1.77 MB |
| After 200 decisions and the workload, 5,000 items | 1.18 MB | 4.33 MB | 4.85 MB |
| With 20,000 items | | 13.3 MB | not run |
| With 50,000 items | | 30.6 MB | 31.1 MB |

Linear memory never shrinks. The JavaScript heap was another 3–4 MB used on the page. **I could not measure whole-process memory: the sandbox blocks `ps`.** So compiled code, the worker and the browser's own use are not in these numbers. The 24 MB limit is likely about the core's heap, but the ticket does not say so.

## Findings for the real core

1. **Pin the flag in CI.** The failure is silent at build time, and a modern test browser loads the wrong build happily. CI needs a check against the floor's feature set, plus a real load in Chromium 76. [`tools/wasmkit`](tools/wasmkit) does the first part in about 30 lines.
2. **Worker runs cannot be throttled here.** The fixed loop took the same time in a worker at every rate, so worker numbers show no slowdown at all. TV runs need their own numbers.
3. **Optimiser settings swing Chromium 76 start time by about three times, with no clear cause.** Rust -Os followed by wasm-opt compiled in 142–157 ms; the same input without wasm-opt took 12 ms, and Rust -O3 took 15 ms. Chromium 79 showed 277 against 11. Chromium 85, 87 and 94 compiled the -Os build in 13–18 ms, in single runs. The largest function (169 KB) is not the cause, since the -O3 build has a 230 KB one and is fast. **Fast starts have a cost:** decisions right after start took 1.2 ms rather than 0.04, likely until V8 finishes optimising in the background. I expect that window to be much longer on a TV. Test both builds on the lab sets before choosing.
4. **wasm-opt -Os made gzipped `tv-lite` larger** (238 KB against 221 KB), though raw was smaller. If TV packages are stored compressed, raw size matters less than this.
5. **Reference types decide the build, not SIMD.** The plans worried about SIMD and threads. The first failure is a feature nobody asked for, switched on by the toolchain.
6. **Search index memory needs a bound on TV.** My index costs about 0.6 MB per 1,000 items. `tv-lite`'s "smaller search index" needs a design and a test at 50,000 items, the size [core/01 §10](../../engineering/core/01-app-core.md) already uses.

## Limits of this result

- **No TV, no Vega stick, no ARM 32-bit.** All timings are one Mac. Vendor forks may differ from the snapshots, and these snapshots are not the same builds as the TVs' (76.0.3809.0 here, 76.0.3809.146 on Samsung).
- **Single process.** The sandbox blocks the Mach ports Chromium needs for child processes, so all runs use `--single-process`. I did not ask to disable the sandbox, as this mode got usable numbers.
- **No file packaging.** Files came from a local HTTP server, while TV apps load from their package.
- **Rate 20 on the page never finished.** On Chromium 76, three of three runs passed the time limit, so page runs stop at rate 10. Four other runs failed for no clear reason, all Chromium 79 worker runs: two "no devtools" and two timeouts. They are excluded from the medians.
- **`--no-liftoff` had no visible effect,** so I cannot say what happens on an engine without V8's baseline compiler, and I discarded the run as evidence.

### Blocked by the sandbox, and not worked around

- **iroh in `full` could not be built.** Its dependency `embedded-io` ships a `.vscode` folder, and the sandbox refuses to unpack it. The `full` figures therefore leave out iroh, the biggest size risk named in [core/01 §9](../../engineering/core/01-app-core.md).
- **`cargo install` of wasm-bindgen-cli and wasm-tools failed** for the same kind of reason (`.idea`, `.gitmodules`). I used the projects' official prebuilt tarballs instead.
- **`ps` is blocked**, as noted under memory.

## Rerun

```
cd /Users/snds/Projects/media-player/spikes/core-wasm && RUSTUP_USE_CURL=1 RUSTUP_HOME=$PWD/build/rustup CARGO_HOME=$PWD/build/cargo rustup toolchain install 1.99.0 --profile minimal --target wasm32-unknown-unknown --target wasm32v1-none --component rust-src
```

Then fetch the tools named above into `build/tools/bin`, the Chromium snapshots into `build/dl/chromium/`, and the wasi-sdk into `build/dl/wasi-sdk/` (SQLite needs a WebAssembly C compiler). After that, run `scripts/make-probes.sh`, `scripts/build.sh` and `scripts/matrix.sh`. `scripts/summarise.py` writes [results/summary.tsv](results/summary.tsv). The `v-*`, `d-noopt` and `f-noopt` builds were made by hand: they are `bindgen.wasm` with a chosen wasm-opt setting or none.
