# APL-135 spike: AVPlayer over LAN TLS

_Status: **partial.** All results come from tvOS and iOS simulators and macOS on one Mac. No Apple TV or iPhone ran this, and no public-CA certificate was tested. Throwaway code, not product code._
_Run 2026-11-04. Xcode 26.1.1, iOS 26.1 and tvOS 26.1 simulators, macOS 26.5 (Darwin 25.5). Raw output: [results/](results/)._

## Answer

**Keep the A6 certificate as the default.** A6 means our DNS name plus a real certificate. `AVPlayer` plays a certificate the operating system trusts with no extra code.

**`AVPlayer` refuses a self-signed certificate, and no resource-loader delegate fixes that.** The only workaround that played video and kept the certificate check is a small proxy inside the app. It listens on the device's own loopback address, 127.0.0.1, and fetches from the server through a `URLSession` that pins the certificate. Pinning means the app only accepts the one certificate it recorded at pairing.

**Proposed fallback for owners who decline the cloud helper:** the pinned loopback proxy on iOS and tvOS. Plain HTTP also plays, but it sends media and signed URLs unencrypted.

## What worked

The table is the same on tvOS simulator, iOS simulator and macOS, except where the last column says otherwise. Each case ran under five App Transport Security settings, and that setting changed none of these results. App Transport Security (ATS) is Apple's built-in rule set for app network connections.

| Approach | Self-signed | Local CA, not installed | Local CA, installed in the simulator | Note |
|---|---|---|---|---|
| `AVPlayer`, nothing special | **Fails**, error -1202 | **Fails**, -1202 | **Plays**, by IP and by name | macOS: installed case not run, to leave this Mac's trust settings alone |
| `URLSession`, default | Fails, -1202 | Fails, -1202 | Works | Control |
| `URLSession` with pin | Works | Works | Works | A wrong pin is refused, -999 |
| Resource loader answers the auth challenge | **Fails**, -1202 | not run | not run | The delegate was never called: 0 challenges in every run |
| Resource loader, custom URL scheme, serves every file | **Fails**, -12881 | not run | not run | Playlists load, then AVFoundation stops with "custom url not redirect". Segments can't be served this way |
| Resource loader, playlists served, segments redirected to https | **Fails**, -1202 | not run | not run | The redirect goes back to the same refused TLS connection |
| **Loopback proxy with pinned `URLSession`** | **Plays** | not run | not run | First frame about 40–90 ms. A wrong pin stops playback, -1008 |
| Plain HTTP, control | **Plays** | n/a | n/a | By IP and by `.local` name, even with no ATS keys |

`-1202` is `NSURLErrorServerCertificateUntrusted`. Full grids: [iOS](results/table-ios.md), [tvOS](results/table-tvos.md), [macOS](results/table-macos.md).

The local CA was a throwaway certificate authority (CA). It was installed with `simctl keychain add-root-cert` only on two simulators created for this spike. The same cases failed before the install and played after it, on both tvOS and iOS, so the install is the only difference. This is the closest test available for a real A6 certificate.

## App Transport Security

- **ATS was active.** Plain HTTP to a public name (`example.com`) failed with -1022 in every setting except `NSAllowsArbitraryLoads`, on all three platforms. So the results above are not an artefact of running without ATS.
- **ATS never rescues a self-signed certificate for `AVPlayer`.** `NSAllowsArbitraryLoads`, `NSAllowsArbitraryLoadsForMedia`, `NSAllowsLocalNetworking` and `NSExceptionAllowsInsecureHTTPLoads` on the `.local` name all still gave -1202.
- **Plain HTTP to a LAN IP or `.local` name needed no ATS key.** The loopback proxy also needed none. The product should still test this on a real device before relying on it.

## What this changes in the plans

1. [core/04 §4.2](../../engineering/core/04-identity-pairing-networking.md) says option C (self-signed with pinning) works on native apps. For `AVPlayer` on Apple, that is only true with the loopback proxy.
2. [tvos.md](../../engineering/surfaces/tvos.md) mentions "resource-loader workarounds". They don't work for HLS segments, so that wording should go.
3. Pinning itself is fine for API calls: `URLSession` with a pin worked everywhere, in about 5–30 ms.

## Known limits of the loopback proxy

- **AirPlay is not expected to work.** The receiver would be handed a 127.0.0.1 URL that points at itself. Not tested, because simulators can't do AirPlay.
- This spike's proxy buffers each segment in memory and closes the connection after each request. That is too crude for a 4K stream, and the bitrate tested was only about 2.6 Mbit/s.
- The proxy needs a decision on how it behaves when the app goes to the background. Not tested.

## Not proven

- **A public-CA certificate.** There is no domain to test with, so the local CA stands in for it. Public certificates also face Certificate Transparency rules that a locally installed root skips, so a real Let's Encrypt run is still needed. It depends on [SRV-180](../../backlog/server.md) and [SRV-121](../../backlog/server.md).
- **Real hardware.** A real Apple TV or iPhone may differ, including the Local Network prompt on iPhone, which simulators don't show.
- **Our DNS name answering with a private IP.** Routers with DNS rebinding protection may block it. The tests here used an IP and an mDNS `.local` name.
- **Timing.** The server ran on the same Mac, so first-frame numbers say nothing about Wi-Fi.
- **AirPlay, 4K, long sessions and seeking.** Each case only played 3 seconds of 720p H.264.

## This Mac

No trust settings on this Mac changed. Certificates and private keys stay in `build/certs/`, which git ignores. The shared simulators were not touched, and the two spike simulators were deleted afterwards.

## To rerun

```bash
cd /Users/snds/Projects/media-player/spikes/lan-tls && ./scripts/make-stream.sh && ./scripts/make-certs.sh 10.42.1.156 "$(scutil --get LocalHostName).local"
```

Then start `scripts/serve.py results/server.log 3600` in one terminal. Create and boot two new simulators, and run `scripts/run-matrix.sh <ios-udid> <tvos-udid>`. Use the Mac's own LAN address in place of `10.42.1.156`, and in `run-sim.sh` and `run-macos.sh` too.
