# TV web engines per model year (TVW-001)

_Status: desk research plus desktop browser tests. No TV has run any of this. Researched 2026-11-04._
_Ticket: [TVW-001](../../backlog/web.md). Starts from [smart-tv.md](smart-tv.md) and [google-amazon.md](google-amazon.md)._
_Used by: [TVW-004 draft](../../docs/adr/TVW-004-tv-support-floor.md), [core-wasm spike](../../spikes/core-wasm/RESULT.md)._

## The answer

1. **The oldest engine on a 2021 floor is Chromium 76, on Samsung Tizen 6.0.** LG webOS 6 is Chromium 79. Both numbers come from the vendors and match what smart-tv.md recorded.
2. **Vega is the newest engine, not the oldest.** Amazon says the WebView in Vega SDK 0.24 is based on Chromium 144. It has no model years, and SDK 2.0 does not restate the number.
3. **Every 2021 to 2023 TV lacks WebAssembly reference types.** They arrived in Chromium 96. Rust's default WebAssembly build fails to load on all of those sets, so the build must opt out. See [the spike](../../spikes/core-wasm/RESULT.md).
4. **SIMD (one instruction working on several numbers at once) is missing from 2021 and 2022 TVs.** It arrived in Chromium 91, so it starts with the 2023 sets.
5. **Model year does not fix the engine on newer sets.** Samsung says 2023 and later TVs can take OS upgrades that change the user agent. LG upgrades 2022 and later sets through webOS Re:New, but says nothing about the engine.
6. **Neither LG nor Samsung publishes a WebAssembly feature table.** Every feature cell for a TV below is inferred from the Chromium version. A TV build may differ, so the lab must confirm them.

## How to read the tags

Each cell carries its source. Square brackets name the source. **Unverified** means no vendor source says it for that device.

| Tag | Source | Kind |
|---|---|---|
| S1 | [Samsung Web Engine Specifications](https://developer.samsung.com/smarttv/develop/specifications/web-engine-specifications.html) | Vendor |
| S2 | [Samsung Retrieving Platform Information](https://developer.samsung.com/smarttv/develop/guides/fundamentals/retrieving-platform-information.html) (user agents) | Vendor |
| S3 | [Samsung WebAssembly page](https://developer.samsung.com/smarttv/develop/extension-libraries/webassembly/webassembly.html) | Vendor |
| S4 | [Samsung General Specifications](https://developer.samsung.com/smarttv/develop/specifications/general-specifications.html) (OS Upgrade) | Vendor |
| L1 | [LG Web API and Web Engine](https://webostv.developer.lge.com/develop/specifications/web-api-and-web-engine) | Vendor |
| L2 | [LG newsroom, Re:New, 4 Jan 2024](https://www.lg.com/global/newsroom/news/media-entertainment-solution/more-lg-smart-tv-owners-set-to-enjoy-the-latest-webos-upgrade-making-their-tvs-feel-brand-new/) | Vendor |
| A1 | [Vega SDK 0.24 release notes](https://developer.amazon.com/docs/vega/0.24/vega-release-notes) | Vendor |
| A2 | [Vega 0.21 WebGL best practices](https://developer.amazon.com/docs/vega/0.21/webview-webgl-best-practices) | Vendor |
| A3 | [Vega 2.0 WebView overview](https://developer.amazon.com/docs/vega/2.0/overview-of-webview) | Vendor |
| A4 | [Vega SDK 2.0 release notes](https://developer.amazon.com/docs/vega/2.0/vega-release-notes.html) | Vendor |
| W | [WebAssembly feature table data](https://github.com/WebAssembly/website/blob/main/features.json), Chrome column | Standards body |
| B | [MDN browser-compat-data](https://github.com/mdn/browser-compat-data) 8.1.8 | Standards reference |
| M | Measured here in a desktop Chromium snapshot of that major version ([raw results](../../spikes/core-wasm/results/)) | Local test, not a TV |
| D | Derived: the vendor's Chromium number combined with W, B or M | Inference, **unverified on the TV** |
| R | Earlier research, secondary source, cited in [smart-tv.md](smart-tv.md) | Secondary, **unverified** |

## Engine per model year

### Samsung Tizen

Samsung states the engine per model year. Its user agent strings give the exact build.

| Model year | Tizen | Engine [source] | User agent build [source] | WebAssembly [source] | In the proposed floor? |
|---|---|---|---|---|---|
| 2026 | 10.0 | Chromium M130 [S1] | 130.0.6723.116 [S2] | Yes [S3] | Yes |
| 2025 | 9.0 | Chromium M120 [S1] | 120.0.6099.5 [S2] | Yes [S3] | Yes |
| 2024 | 8.0 | M108 [S1] | 108.0.5359.1 [S2] | Yes [S3] | Yes |
| 2023 | 7.0 | M94 [S1] | 94.0.4606.31 [S2] | Yes [S3] | Yes |
| 2022 | 6.5 | M85 [S1] | 85.0.4183.93 [S2] | Yes [S3] | Yes |
| **2021** | **6.0** | **M76** [S1] | **76.0.3809.146** [S2] | Yes [S3] | **Yes, the oldest** |
| 2020 | 5.5 | M69 [S1] | 69.0.3497.106.1 [S2] | Yes, the first year [S3] | No |
| 2019 | 5.0 | M63 [S1] | Not in the string [S2] | No, per "from Tizen 5.5" [S3] | No |
| 2018 | 4.0 | M56 [S1] | Not in the string [S2] | No [S3] | No |

The engine type cell is blank in Samsung's table for 2024 and older, and says Chromium only for 2025 and 2026 [S1]. The M numbers and the older `TV Safari` strings make Chromium the plain reading, but that is **an inference**.

### LG webOS

LG gives the engine per webOS version and release year. It publishes no feature charts for webOS 4.0 and later, and points to MDN instead, warning that webOS-specific functions may differ [L1].

| Release year | webOS TV | Engine [source] | WebAssembly | In the proposed floor? |
|---|---|---|---|---|
| 2026 | 26 | Chromium 132 [L1] | Yes [D] **unverified** | Yes |
| 2025 | 25 | Chromium 120 [L1] | Yes [D] **unverified** | Yes |
| 2024 | 24 | Chromium 108 [L1] | Yes [D] **unverified** | Yes |
| 2023 | 23 | Chromium 94 [L1] | Yes [D] **unverified** | Yes |
| 2022 | 22 | Chromium 87 [L1] | Yes [D] **unverified** | Yes |
| **2021** | **6.x** | **Chromium 79** [L1] | Yes [D] **unverified** | **Yes, the oldest** |
| 2020 | 5.x | Chromium 68 [L1] | Likely, conflicting report below | No |
| 2018–2019 | 4.x | Chromium 53 [L1] | No, Chrome 57 added it [B] [D] | No |

LG publishes nothing on WebAssembly that I could find. One [forum thread](https://forum.webostv.developer.lge.com/t/is-web-assembly-supported/3026) has a user reporting it worked in the webOS 6.0 simulator and failed on a TV reporting 5.4.3. No LG staff answered, so treat that as **an open warning about webOS 5**.

### Amazon Vega

Vega has no model years. The engine follows the OS and WebView version, not the device.

| Vega OS / SDK | Devices | Engine [source] | WebAssembly [source] |
|---|---|---|---|
| OS 2.0 / SDK 2.0 (latest; page modified 28 Oct 2026) | Stick 4K 3rd gen, Stick HD 2026, Stick 4K Select [A4] | "Chromium engine … optimized for Vega", **no version stated** [A3] | **Unverified** for OS 2.0 |
| OS 1.2 / SDK 0.24 | Vega sticks [A1] | **Chromium 144** [A1] | Yes [A2] for an older OS, [D] here |
| OS 1.1 / SDK 0.21 | AFTCA002 in a sample report [A2] | Chrome/118.0.5993.159, from a sample user agent [A2] | "Vega WebView supports WASM" [A2] |

**Unverified:** that OS 2.0 still carries Chromium 144 or newer. A stick in developer mode can answer this by reading `navigator.userAgent`, which [TVW-106](../../backlog/web.md) makes possible. Vega 2.0 "rolled out to all Vega-powered Fire TV devices", and Amazon warns future devices might not get the latest OS [A4]. The floor is therefore an OS version, not a device.

## JavaScript and WebAssembly features per engine

Rows are Chromium majors. The next table maps them to TVs. **For a TV, every cell here is an inference from the major version.** Tag M means I loaded that desktop Chromium and asked it directly. Samsung's own ES6 table [S1] confirms only the basics: classes, destructuring, promises, proxies, typed arrays and weak maps are all "Yes" from 2018 or 2019 onward.

| Chromium | `?.` and `??` | WeakRef, FinalizationRegistry | Private methods | Multi-value | SIMD | Reference types | Bulk memory, saturating float-to-int | Sign extension, mutable globals | Wasm threads check passes |
|---|---|---|---|---|---|---|---|---|---|
| 69 | No [M][B] | No [M][B] | No [M][B] | No [M][W] | No [M][W] | No [M][W] | **No** [M][W] | Yes [M] (W lists 74) | No [M] |
| 76 | **No** [M][B] | **No** [M][B] | **No** [M][B] | **No** [M][W] | **No** [M][W] | **No** [M][W] | Yes [M][W] | Yes [M][W] | Yes [M] |
| 79 | **No** [M][B] | **No** [M][B] | **No** [M][B] | **No** [M][W] | **No** [M][W] | **No** [M][W] | Yes [M][W] | Yes [M][W] | Yes [M] |
| 85 | Yes [M][B] | Yes [M][B] | Yes [M][B] | Yes [M][W] | **No** [M][W] | **No** [M][W] | Yes [M][W] | Yes [M][W] | Yes [M] |
| 87 | Yes [M][B] | Yes [M][B] | Yes [M][B] | Yes [M][W] | **No** [M][W] | **No** [M][W] | Yes [M][W] | Yes [M][W] | Yes [M] |
| 94 | Yes [M][B] | Yes [M][B] | Yes [M][B] | Yes [M][W] | Yes [M][W] | **No** [M][W] | Yes [M][W] | Yes [M][W] | Yes [M], needs isolation |
| 108 | Yes [B] | Yes [B] | Yes [B] | Yes [W] | Yes [W] | Yes [W] | Yes [W] | Yes [W] | Yes [W], needs isolation |
| 120 | Yes [B] | Yes [B] | Yes [B] | Yes [W] | Yes [W] | Yes [W] | Yes [W] | Yes [W] | Yes [W], needs isolation |
| 130, 132, 144 | Yes [B] | Yes [B] | Yes [B] | Yes [W] | Yes [W] | Yes [W] | Yes [W] | Yes [W] | Yes [W], needs isolation |

"Needs isolation": `SharedArrayBuffer` was missing from the page in Chromium 94 here, because it now requires cross-origin isolation headers. **Do not plan on threads anywhere on TV.** A packaged TV app's ability to set those headers is unverified.

Also measured:

- `Array.prototype.at`: missing through 87, present in 94 [M].
- `String.replaceAll`, `Promise.any`, logical assignment: missing through 79, present from 85 [M].
- `Promise.allSettled`, `globalThis`, `Object.fromEntries`, `String.matchAll`, class fields, private fields, numeric separators: missing in 69, present from 76 [M].
- Class static blocks: missing through 87, present in 94 [M].
- `structuredClone`: missing through 94 [M].
- Later WebAssembly features per W: tail calls 112, garbage collection 119, memory64 133.

## What each model year can run

This joins the two tables. **Everything here is [D], unverified on a TV.**

| Year | Tizen engine | webOS engine | `?.` native | Multi-value | SIMD | Reference types | Rust build that should load |
|---|---|---|---|---|---|---|---|
| 2021 | 76 | 79 | No | No | No | No | `-C target-cpu=mvp` |
| 2022 | 85 | 87 | Yes | Yes | No | No | `-C target-cpu=mvp` |
| 2023 | 94 | 94 | Yes | Yes | Yes | No | `-C target-cpu=mvp` |
| 2024 | 108 | 108 | Yes | Yes | Yes | Yes | Default or `-C target-cpu=mvp` |
| 2025 | 120 | 120 | Yes | Yes | Yes | Yes | Default or `-C target-cpu=mvp` |
| 2026 | 130 | 132 | Yes | Yes | Yes | Yes | Default or `-C target-cpu=mvp` |
| Vega (OS 1.2) | 144 [A1] | | Yes | Yes | Yes | Yes | Default or `-C target-cpu=mvp` |

So one `-C target-cpu=mvp` build should serve every engine in the proposed floor. That build loaded in desktop Chromium 76, 79, 85, 87, 94 and 151. The JavaScript build target for [TVW-005](../../backlog/web.md) is Chromium 76.

## Upgrades: why year is not a safe key

| Platform | What the vendor says | What is unknown |
|---|---|---|
| Samsung | "2023 lineup onwards will support OS Upgrade", and the General Features "can be changed every year" [S4]. The user agent "is not fixed" [S2]. | Whether the engine moves with it. The user agent string suggests so, but no page says it. **Unverified.** |
| LG | Re:New brings new webOS to the 2022 OLED lineup and more [L2]. Secondary sources give four upgrades in five years [R]. | Whether the engine moves. LG's table keys engine to webOS version, which suggests so. **Unverified**; [TVW-094](../../backlog/web.md) already covers it. |
| Vega | "Most Vega devices update to the latest OS version" [A4]. | The engine on OS 2.0. |

**Rule for the build:** read the engine at runtime from the user agent. Never assume it from the model name.

## Things found while reading that other tickets need

- **Stick HD 2026 on OS 2.0 has no HEVC hardware decoder.** HEVC streams "load indefinitely without an error event". This is a listed known issue with a workaround: query for a decoder first and fall back to H.264 [A4]. It affects the [Vega table rows](../../backlog/web.md) and the capability probes.
- **Samsung lists ES modules as "Yes (partially)" for 2020 to 2026, and "No" before** [S1]. The spike therefore loads its glue as a classic script.
- **Samsung names its own Emscripten SDK as the way to build WebAssembly** [S3]. Nothing says a Rust build is or is not accepted in review. **Unverified.**
- **Hosted and packaged apps may differ.** The forum user above suspected this. LG's docs do not say it. Test packaged builds on the lab sets.

## Not verified

1. Any feature cell on a real TV. All come from version numbers and desktop builds.
2. That vendor Chromium forks keep every WebAssembly feature of the matching desktop major. Samsung's 76.0.3809.146 and my 76.0.3809.0 snapshot are not even the same build.
3. The Vega engine on OS 2.0.
4. Whether OS upgrades on Samsung and LG change the engine.
5. WebAssembly on webOS 5, should the floor ever drop to 2020.
6. 32-bit behaviour. Many TVs may run 32-bit browsers, and my tests ran a 64-bit one. Memory limits can differ. No vendor page I read states this.
7. Vega WebAssembly on OS 2.0, and whether RN 0.72 and RN 0.83 WebView tracks differ. A1 says the WebView "is based on Chromium 144" and supports both.
