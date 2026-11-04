# CORE-005: Binding strategy and UniFFI pin

_Status: **Draft, awaits Sean.** Written 2026-11-04 by Claude. Nothing here is decided until Sean says so._
_Ticket: [CORE-005](../../backlog/core.md#epic-core-e01--foundations-and-spikes). Register: [DR-11 / E2](../../product/00-product-plan.md#123-engineering-decisions-e1e16), still open. Evidence: [CORE-002 spike result](../../spikes/core-bindings/RESULT.md)._

## 1. The recommendation

Use UniFFI, a Mozilla tool that generates Swift and Kotlin code from Rust, for every Swift and Kotlin app.
Pin it to exactly `=0.32.2`.
Use WebAssembly in a Web Worker for browsers and TVs, and Tauri's in-process messages for desktop.
Keep one interface crate, `bindings/api`, as the only source of all three.
Check for a new UniFFI version every quarter, but upgrade only when a release gives us something we need.

**What remains before CORE-005 is met.** The ticket needs a decision record "merged with pinned version and upgrade policy". This file is not committed and not reviewed. Sean needs to accept or change it, and then merge it through a pull request.

## 2. Why: what the spike showed

The [CORE-002 spike](../../spikes/core-bindings/RESULT.md) ran UniFFI 0.32.2 with Rust 1.99.0 on 3 Nov 2026.

| Target | Result | Caveat |
|---|---|---|
| iOS, tvOS, macOS | 14/14 checks passed | Simulators and a Mac, no Apple TV or iPhone |
| Android phone, Android TV | 14/14 checks passed | Emulators only |
| Kotlin on a Mac JVM | 13/13 checks passed | Not a real Android device |

The spike passes the CORE-002 gate on simulators and emulators.
It does not prove behaviour on real hardware, because no real device ran it.
The device list stays unbought for now ([DR-48](../../product/00-product-plan.md#125-experience-and-server-journey-questions)), so this gap will stay open for some time.

Seven findings change how we use UniFFI. Each becomes a rule in §4.

## 3. Options considered

| Option | For | Against | Verdict |
|---|---|---|---|
| **UniFFI, exact pin** | Passed the gate; typed async, errors and callbacks; about 1 MB added on Apple and about 850 KB on Android arm64 (harness included) | Pre-1.0, with breaking changes; JNA boundary is slow on Android; Swift cancel needs a wrapper | **Recommended** |
| UniFFI, loose version range | Picks up fixes without work | Bindings and library can drift apart, and a mismatch fails at run time ([0.31.0 changelog](https://github.com/mozilla/uniffi-rs/blob/main/CHANGELOG.md)) | Rejected |
| Hand-written C interface, thin wrappers per platform | Full control; no JNA cost if we write JNI | Two wrappers to hand-maintain; this is the drift the plan set out to avoid ([core/01 §5.3](../../engineering/core/01-app-core.md#53-the-stremio-lesson-applied)) | Fallback named in [plans/02 §6](../../plans/02-shared-core.md#6-phase-0-spikes), not needed now |
| Kotlin Multiplatform for Android logic | Native to Kotlin | Second logic implementation; contradicts E1 and A2 | Rejected |

For JavaScript hosts, [core/01 §5.2](../../engineering/core/01-app-core.md#52-transport-options-compared) already compares the options. This record does not reopen that comparison. Its WebAssembly choice stays gated by [CORE-097](../../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates), which has not run.

## 4. Proposed rules

### 4.1 Which tool on which host

| Host | Transport | Evidence so far |
|---|---|---|
| Swift: iOS, iPadOS, tvOS, macOS | UniFFI, proc-macro style, as in the spike | CORE-002 passed on simulators |
| Kotlin: Android phone, TV, Fire OS | UniFFI, proc-macro style | CORE-002 passed on emulators |
| Browser, TV web, Vega WebView, Cast receiver | `wasm-bindgen` in a Web Worker | **Not tested.** CORE-097 and CORE-004 are open |
| Desktop (Tauri) | Native library plus Tauri commands and events | **Not tested.** CORE-013 is Phase 4 |

"Proc-macro style" means marking up the Rust code directly, rather than writing a separate definition file.

### 4.2 What gets pinned

These are the versions the spike ran. Pin them in the real core when it starts.

| Item | Pin | Where it is set in the spike |
|---|---|---|
| UniFFI runtime and bindgen | `=0.32.2`, with the bindgen built from the same crate in our repo | [Cargo.toml](../../spikes/core-bindings/Cargo.toml) |
| Rust toolchain | `1.99.0` | [rust-toolchain.toml](../../spikes/core-bindings/rust-toolchain.toml) |
| JNA, the Java library the Kotlin bindings call Rust through | `5.19.1` | [app/build.gradle.kts](../../spikes/core-bindings/android/app/build.gradle.kts) |
| Android build tools | AGP 9.5.0, Kotlin 2.4.21, JDK 21, compile SDK 37 | Same file and [RESULT.md](../../spikes/core-bindings/RESULT.md) |
| Xcode | 26.1.1 | [RESULT.md](../../spikes/core-bindings/RESULT.md) |
| `Cargo.lock` | Committed | Spike already does this |

Rust has a floor for tvOS. Rust 1.93 had no prebuilt standard library for tvOS, and 1.99 has one.

### 4.3 How the interface must be written

1. **One call per screen update, never one per list row.** A call across the boundary cost 16,000–31,000 ns on the Android emulators, against about 10 ns in Swift. At 30 µs, a 16 ms frame fits about 500 calls.
2. **Every cancellable Swift call goes through a generated wrapper.** UniFFI's Swift code never cancels the Rust future, so the work keeps running. The [UniFFI docs](https://mozilla.github.io/uniffi-rs/latest/futures.html) confirm it has no cancellation support of its own. Kotlin cancel did reach Rust in the spike. [CORE-146](../../backlog/core.md#core-e16--spike-findings-2026-11-03-uniffi-bindings) owns the wrapper.
3. **Use pull streams for high-volume data.** A pull stream is a `next()` call over a bounded channel, so a slow reader slows the writer. The callback route has no such brake. Callbacks stay fine for small "this screen changed" notices.
4. **Compile every language on every interface change.** An error field named `message` compiled in Swift and broke Kotlin. [CORE-096](../../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) and [CORE-101](../../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates) own this gate.
5. **Install a panic hook.** A Rust panic arrives as a catchable error, but its text only goes to stderr. [CORE-147](../../backlog/core.md#core-e16--spike-findings-2026-11-03-uniffi-bindings) owns this.
6. **Nobody edits generated files.** This repeats [core/01 §5.3](../../engineering/core/01-app-core.md#53-the-stremio-lesson-applied).

### 4.4 Upgrade policy

UniFFI has no stated stability promise that I could find, and its [changelog](https://github.com/mozilla/uniffi-rs/blob/main/CHANGELOG.md) lists breaking changes in 0.30.0 (Oct 2025), 0.31.0 (Jan 2026) and 0.32.0 (Jun 2026).
That is three breaking releases in about nine months.

| Rule | Detail |
|---|---|
| **Check quarterly** | One short ticket each quarter: read the changelog and record "upgrade" or "stay". This keeps the [plans/02 §7](../../plans/02-shared-core.md#7-risks) quarterly rhythm, but makes it a check rather than a forced upgrade. A two-member team ([DR-47](../../product/00-product-plan.md#120-decision-log)) should not upgrade for its own sake. |
| **Upgrade when** | A release fixes a bug we hit, closes a security issue, or is needed for a new OS or toolchain. |
| **Never upgrade** | In the same change as an interface change, or close to a store submission. |
| **Runtime and bindgen move together** | [0.31.0](https://github.com/mozilla/uniffi-rs/blob/main/CHANGELOG.md) notes that mixing versions fails checksum comparisons. |
| **Proof before merge** | All languages generate and compile; the binding conformance suite passes ([CORE-100](../../backlog/core.md#core-e11--planning-set-v2-2026-10-29-runtime-bindings-and-shared-crates)); size and call cost are re-measured; a test confirms whether Swift cancel still needs the wrapper. |
| **Who decides** | Sean approves any upgrade that changes generated signatures. It also needs a `core-abi` bump under [core/01 §8.2](../../engineering/core/01-app-core.md#82-versioning-the-core--surface-abi). |

## 5. Known risks with this pin

- **The next upgrade will probably break our build scripts.** The spike runs `uniffi-bindgen generate --library`. The changelog marks `--library` as deprecated from 0.31.0, and its unreleased section removes the deprecated library-mode API.
- **Changelog gap (unverified).** [crates.io](https://crates.io/crates/uniffi) lists 0.32.2 as released on 23 Sep 2026, and shows it as the newest stable version. The changelog copy I read stops at 0.32.1. So I can't say what 0.32.2 changed.
- **Android boundary cost is not settled.** The emulators stall with or without Rust, so their numbers say nothing about hardware. [AND-155](../../backlog/android.md) measures this, and it needs a device.
- **Async methods implemented in Swift or Kotlin are untested.** The spike's only foreign interface is a plain function, `on_event`. The adapter contract ([core/05](../../engineering/core/05-surface-adapter-contract.md)) needs async adapter methods such as `PlayerEngine.load`. The UniFFI docs say such traits can be exported, but we haven't run one. See the proposed ticket in §7.
- **Never run:** armeabi-v7a at run time, R8 code shrinking (R8 must keep JNA classes), long sessions, background and suspend, and callbacks during app teardown ([RESULT.md](../../spikes/core-bindings/RESULT.md)).
- **Update 2026-11-04: `core_facade!` and the `api_*` macros in `core/bindings/api` now do this, with `ts-rs` added to the pins. Tauri's real webview is untested.** Original concern: the "one annotation set" is unproven. [core/01 §5.1](../../engineering/core/01-app-core.md#51-what-the-boundary-looks-like) sketches one `#[export]` read by three generators. No such tool is confirmed to exist. CORE-096 must either find one or write it, and it is the riskiest part of E2.

## 6. If we reverse this

Removal cost grows with every screen built on the bindings.
The facade is deliberately small ([core/01 §5.1](../../engineering/core/01-app-core.md#51-what-the-boundary-looks-like)), which limits the damage.
A swap would touch `bindings/uniffi` and the generated wrappers, not the feature logic.
The fallback is a hand-written C interface, as named in [plans/02 §6](../../plans/02-shared-core.md#6-phase-0-spikes).

## 7. Follow-ups, not applied here

- **Proposed ticket:** spike async foreign interfaces (a Swift and Kotlin `async` adapter method called from Rust), including cancel in that direction.
- **Proposed ticket:** quarterly UniFFI check, with the first check in February 2027.
- **Proposed edit to [plans/02 §7](../../plans/02-shared-core.md#7-risks) and [core/01 §11](../../engineering/core/01-app-core.md#11-risks):** "upgrade quarterly" becomes "check quarterly, upgrade on need".

## Sources

- [spikes/core-bindings/RESULT.md](../../spikes/core-bindings/RESULT.md), read 2026-11-04.
- [UniFFI changelog](https://github.com/mozilla/uniffi-rs/blob/main/CHANGELOG.md), [crates.io entry](https://crates.io/crates/uniffi), [UniFFI async docs](https://mozilla.github.io/uniffi-rs/latest/futures.html), all read 2026-11-04.
