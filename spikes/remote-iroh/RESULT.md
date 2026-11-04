# SRV-008 spike: iroh from server to iOS, tvOS and Android

_Status: **partial. The gate stays open.** All of this ran on one Mac on one network, so no connection crossed two NATs or a CGNAT. Throwaway code, not product code._
_Run 2026-11-04. iroh 1.4.1, UniFFI 0.32.2, Rust 1.99.0, Xcode 26.1.1, iOS 26.1 and tvOS 26.1 simulators, Android 16 emulator. Raw output: [results/](results/)._

## Answer

**iroh runs from Swift and Kotlin, and relay fallback works, including mid-session.** A client with direct traffic blocked still connected through n0's public relay. A running session survived losing its direct path, moved to the relay, and moved back when the path returned.

**Hole punching itself is still unproven.** Every direct path in this spike used a LAN address. That is the main thing the gate asks for, and it needs real networks.

**Three things need decisions before the product relies on iroh:**

1. **Size.** iroh adds 7–13 MB on 64-bit targets, over the 6 MB per-arch budget in plans/02 before any of our core code exists.
2. **Stall on path loss.** With default settings, playback data stopped for 21 seconds when the direct path silently died. A 3-second setting cut that to about 5 seconds.
3. **tvOS.** iroh's dependencies don't build for tvOS without a local patch.

## Against the gate

[SRV-008](../../backlog/server.md) asks for two things.

| Gate item | Result |
|---|---|
| Connection succeeds across two consumer NATs and one CGNAT | **Not tested.** Needs other networks (see "Not proven") |
| Relay fallback observed | **Observed** on macOS and Android, at connect and during a session. Only through n0's public relays, not our own |

## Measurements

Times are the range across runs. "Direct" here means same-Mac or emulator-to-Mac traffic, so its throughput says nothing about a home network.

| Client | Direct: connect | Direct: throughput | Relay: connect | Relay: round trip | Relay: throughput |
|---|---|---|---|---|---|
| macOS, native | 1–4 ms | 551–574 Mbit/s | 129–166 ms | 44–47 ms | 11–21 Mbit/s |
| macOS, UDP blocked | n/a | n/a | 134–284 ms | 44–45 ms | 23–25 Mbit/s |
| iOS simulator, Swift | 1–2 ms | 507–517 Mbit/s | 207–224 ms | 45–46 ms | 13–24 Mbit/s |
| tvOS simulator, Swift (patched) | 1 ms | 516–525 Mbit/s | 131–236 ms | 46–49 ms | 13–24 Mbit/s |
| Android emulator, Kotlin | 19–67 ms | 72–80 Mbit/s | 192–312 ms | 46–47 ms | 19–23 Mbit/s |
| Android emulator, UDP blocked | n/a | n/a | 201–270 ms | 44–45 ms | 22–25 Mbit/s |

- **Relay transfers were only 4 MB each.** Don't read these as a sustained rate. The figures jump between about 12 and 24 Mbit/s, and I don't know whether n0 limits the rate. They don't show that the relay can carry a high-bitrate stream.
- **Dialling by endpoint ID alone** uses n0's public lookup service. It connected through the relay first in 140–534 ms, and the direct path took over 55–140 ms later on most runs.
- **With no relay and no lookup service,** a LAN address alone connected in under 1 ms at 545–556 Mbit/s (macOS). So LAN use doesn't need the internet.

### Losing the direct path during a session

Run on the Android emulator. A firewall rule inside the emulator dropped all UDP except DNS while a request ran every 200 ms.

| Setting | Longest stall | Requests lost | Back on direct after UDP returned |
|---|---|---|---|
| iroh default (1 run) | **21.0 s** | 0 | about 4 s |
| `default_path_max_idle_timeout` 3 s, keep-alive 1 s (3 runs) | **4.6–4.9 s** | 0 | about 2–6 s |

The session never failed, but a 21-second stall would empty most video buffers. This is the worst case, because packets vanish with no warning. A real network change gives iroh a signal it may act on sooner, which this test didn't cover. A shorter timeout also sends more keep-alive traffic, which wasn't measured.

### Size added by iroh

Measured against the same UniFFI and tokio build without iroh. Budgets, per arch: ≤ 6 MB in plans/02, ≤ 8 MB in [APL-003](../../backlog/apple.md) and [AND-003](../../backlog/android.md). The client doesn't need router port mapping, so "slim" leaves it out.

| Target | Full | Slim, no port mapping | Compressed (gzip), full |
|---|---|---|---|
| iOS device, static link | 12.6 MB | 10.4 MB | 4.1 MB |
| iOS device, whole dylib | 8.3 MB | 6.8 MB | 3.5 MB |
| tvOS device, static link | 12.6 MB | not built | 4.1 MB |
| Android arm64 | 8.6 MB | 7.1 MB | 3.7 MB |
| Android armeabi-v7a | 5.7 MB | 4.7 MB | not measured |

Sizes on disk are in bytes in [results/sizes-apple.txt](results/sizes-apple.txt). Only 32-bit Android stays under 6 MB. The static link is larger than the dylib here, and I didn't find out why. The Android library has the required 16 KB page alignment on arm64.

## Findings

1. **A newer `libc` breaks the iOS build.** With `libc` 0.2.191, `netdev` 0.46.3 fails to compile, because `in6_ifreq` became macOS-only. Pinning `libc` to 0.2.189, the version in iroh's own lockfile, fixes it. A real product needs a committed lockfile and a CI build for each target.
2. **tvOS needs a patch.** `netdev` and `netwatch` have no tvOS code. [scripts/patch-netdev-tvos.sh](scripts/patch-netdev-tvos.sh) treats tvOS like iOS. It's only a few `cfg` lines and it ran well on the simulator, but it means forking or upstreaming two crates. No real Apple TV has run it.
3. **iroh's default features use private Apple APIs.** `fast-apple-datapath` calls `sendmsg_x` and `recvmsg_x`, and iroh's own Cargo file says they are private. This spike turned it off. On, it measured 578–608 Mbit/s, against 551–574 off, so the gain is small. Whether App Review would object is unknown, and leaving it off avoids the question.
4. **Android worked with no special code.** It needed only the `INTERNET` permission and the same recipe as [CORE-002](../core-bindings/RESULT.md). The emulator sits behind its own user-mode NAT, so that's one real NAT layer, but the Mac stayed directly reachable. It isn't a hole-punching test.
5. **`online()` is slow when UDP is available.** It took about 3 s on macOS, against about 1 s with relay only. `connect` doesn't wait for it, so don't gate the UI on it.

## Not proven

- **Hole punching across two consumer NATs and across CGNAT.** This is the gate. It needs at least a second network, and a phone on mobile data would give the CGNAT case. This Mac reported an IPv4 address that didn't change by destination, and no IPv6, which says little about other networks.
- **Real iPhone, Apple TV and Android hardware.** The simulators share the Mac's network. They were run with `simctl spawn`, so they didn't show the iPhone Local Network prompt or any background behaviour.
- **Our own relay** ([CLD-040](../../backlog/cloud.md)), a relay's sustained throughput, its cost, and two endpoints on different relays. All tests landed on one n0 relay.
- **Port mapping.** It compiled in, but nothing here exercised it.
- **Video over iroh.** This spike moved zeros over a test protocol. How `AVPlayer` would get bytes from iroh is unsolved. The loopback proxy in [APL-135](../lan-tls/RESULT.md) is one candidate.
- **Battery, long sessions and switching between Wi-Fi and mobile data.**
- **Fallback on iOS and tvOS.** The relay-only runs worked there, but the UDP block only ran on macOS and Android, since neither filter reaches a simulator process.

## How direct was blocked

- **macOS:** `sandbox-exec` with [scripts/block-udp.sb](scripts/block-udp.sb) denies outgoing UDP for one process, except DNS. It needs no root and changes nothing on the Mac. A control confirmed UDP was refused and TCP still worked.
- **Android:** `iptables` inside the throwaway emulator, as root.

## Public relay use

About 100 MB in total went through n0's public relays. All endpoint IDs were throwaway, generated per run, with no keys saved. The results hide public addresses.

## To rerun

The `[patch.crates-io]` block in `Cargo.toml` points at `build/patched/`, which git ignores. On a clean checkout, comment that block out, run `cargo fetch` with `CARGO_HOME=$PWD/build/cargo`, run `scripts/patch-netdev-tvos.sh`, then restore the block.

```bash
cd /Users/snds/Projects/media-player/spikes/remote-iroh && cargo build --release --lib --bins && ./scripts/native.sh
```

Then, in `scripts/`: `build-libs.sh`, `build-apple.sh <rust-target> <sdk> <swift-triple>`, `run-apple.sh <ios-udid> <tvos-udid>`, `build-android.sh`, `run-android.sh` and `run-android-live.sh 3000`. After `cargo build`, generate bindings with `target/release/uniffi-bindgen generate --library target/release/libremote_iroh.dylib --language swift --out-dir gen`, and again with `--language kotlin --out-dir gen/kotlin`. Android tools come from `spikes/core-bindings/build/tools/`.
