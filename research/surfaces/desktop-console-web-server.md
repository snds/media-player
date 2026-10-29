# Surfaces: desktop, consoles, browsers and server install targets

_Status: research, written 2026-10-29. Documents only; nothing is built._
_Scope: Windows 10/11, Linux desktop (incl. Steam Deck / SteamOS), macOS distribution only, Xbox, PlayStation 5, Nintendo Switch 2, Meta Quest, web browsers, and every place the server installs._
_Reads with: [program plan](../../plans/00-program-plan.md), [plan 01 server](../../plans/01-server.md), [plan 03 web](../../plans/03-web-and-tv-web.md), [plan 04 desktop](../../plans/04-desktop-windows-linux.md), [desktop/web/server teardown](../teardown/desktop-web-server.md)._
_Anything marked **(verify)** was not confirmed from a primary source in this pass._

## Short answer

1. **Windows is the strongest desktop target, and it is now almost all Windows 11.** Windows 10 fell to about 28–30% of Windows web traffic by mid-2026, but consumer security updates (ESU) now run to **12 October 2027**, so we should still support Windows 10 22H2 at launch.
2. **Shipping on Windows is cheap now.** The Microsoft Store is free for individual developers since September 2025 and accepts normal Win32 installers. Code signing costs about $9.99/month with Azure Artifact Signing (US/Canada individuals only), but **no signing method gives instant SmartScreen trust any more**, so signing is not something to defer to the end.
3. **Linux HDR is real in late 2026, but only on KDE Plasma 6.4+ and GNOME 48+ under Wayland**, with mpv 0.40+ as the client. Flathub is the right primary channel; it builds from source with no network and asks for minimal permissions, which affects how we bundle LGPL FFmpeg and libmpv.
4. **Xbox is the only console we can realistically ship to.** Any developer can publish a non-game UWP app to Xbox through Partner Center, and a retail console can be put in Developer Mode for testing. But apps get only **1 GB of memory in the foreground**, must be x64 UWP (not Win32, not WinUI 3), and HDR/refresh switching go through Xbox-only APIs. That makes our Tauri + mpv desktop design **not portable** to Xbox; it would be a separate app.
5. **PlayStation 5 is partner-only** (company approval, paid dev kit, gated certification). **Switch 2 is n/a.** **Meta Quest** can take our Android app as a 2D panel app with modest work.
6. **Browsers cover the "everywhere" role but never match native.** HEVC works in Chrome/Edge (hardware only), Safari, and now Firefox on all three desktop OSes; AV1 is near-universal except Safari on older Apple chips; HDR video works in Chrome, Edge, Safari and (since Firefox 153, July 2026) Firefox on Windows. There is **no audio passthrough and no TrueHD/DTS in any browser**. iPhone Safari has MSE only as **ManagedMediaSource** (iOS 17.1+).
7. **Server packaging is where hardware access breaks.** Docker on macOS has no GPU, Synology's 2025 "x25" models ship **without the Intel GPU driver** (no Quick Sync), the DS925+ has no GPU at all, and Raspberry Pi 5 has no H.264 hardware at all. Our self-test and plain-language "why can't I transcode" screens (SRV-071) matter more than any single encoder path.

## Comparison table

| Surface | Min version we should support | App tech for us | HDR out | Refresh switching | Audio passthrough | Store / channel | Fee | Review | Fit for v1 |
|---|---|---|---|---|---|---|---|---|---|
| Windows 10/11 | Win 10 22H2 + Win 11 23H2+ (x64, ARM64) | Tauri v2 + WebView2 + libmpv (plan 04) | Yes (Advanced Color, per monitor) | Yes (DisplayConfig / ChangeDisplaySettingsEx) | Yes (WASAPI exclusive, IEC 61937) | Direct download, winget, Microsoft Store (Win32 or MSIX) | Store free for individuals; signing ~$120/yr | Store: automated + manual, typically 1–3 days (verify) | **Yes** (Phase 4) |
| Linux desktop | Ubuntu 24.04 LTS, Fedora current, Debian 13, Arch/SteamOS | Tauri v2 + WebKitGTK + libmpv | Wayland only: KDE 6.4+, GNOME 48+; not X11 | X11 xrandr; Wayland per compositor | Yes (ALSA direct / PipeWire IEC958) | Flathub (primary), AppImage, deb/rpm repo, Snap (optional) | Free | Flathub human PR review | **Yes** (Phase 4) |
| Steam Deck / SteamOS / Steam Machine | SteamOS 3.7+ | Same Flatpak | Deck OLED + gamescope (verify per path) | Fixed panels / gamescope | HDMI via dock (verify) | Flathub via Discover; Steam store unlikely | — | — | Yes, via Flatpak |
| macOS (dist. only) | macOS 14+ (Apple plan) | SwiftUI (plan 05) | EDR | Yes | Limited | Mac App Store or Developer ID + notarization | $99/yr | Notarization minutes; MAS review ~1–2 days | Covered by Apple plan |
| Xbox Series X\|S / One | Current Xbox OS; x64 only | UWP (C++/WinRT or C#/XAML, WebView2 in UWP (verify)) | Yes (HdmiDisplayInformation) | Yes (same API) | Some, via MediaPlayer (verify) | Microsoft Store (Xbox device family) | Free (individual) | Store + extra Xbox review | **Later** (separate app) |
| PlayStation 5 | — | Sony SDK, partner-only | Yes (platform) | — | — | PlayStation Store via Sony partnership | Dev kit purchase; contract | Gated certification (40+ items) | **No** for v1 |
| Nintendo Switch 2 | — | Not open to media apps | — | — | — | — | — | — | **n/a** |
| Meta Quest 3/3S | Horizon OS; target SDK Android 14 | Our Android app as 2D panel | No (LCD) | n/a | n/a | Meta Horizon Store (App Lab merged) | Free | VRC checks + data-use checkup | Optional, cheap |
| Browsers | Chrome/Edge last 2 majors, Firefox ESR 140+, Safari 17.1+ | SolidJS web app (plan 03) | Chrome/Edge/Safari; Firefox 153+ (Win) and macOS | No | **None** | The web; PWA install | — | — | **Yes** (Phase 1) |
| Server targets | See §9 | Rust static binary + separate FFmpeg | — | — | — | Docker Hub/GHCR, NAS stores, our repos | Free–varies | Synology/QNAP vendor review | **Yes** (Phase 1, NAS Phase 5–6) |

---

## 1. Windows 10 and 11

### 1.1 Reach
- **Share.** StatCounter's July 2026 table of Windows versions shows Windows 11 at 68.9% and Windows 10 at 29.8% ([PCWorld](https://www.pcworld.com/article/3075245/windows-11-market-share-keeps-climbing-despite-all-the-issues.html), [Guru3D](https://www.guru3d.com/story/windows-11-surpasses-global-market-share-as-windows-10-declines/)). Windows 10 lost about 21 points in the year after support ended. October 2026 numbers were not found (verify on gs.statcounter.com).
- **Support status.** Windows 10 mainstream support ended 14 October 2025. Microsoft's ESU page now says consumer ESU runs **"through October 12, 2027"** ([microsoft.com ESU](https://www.microsoft.com/en-us/windows/extended-security-updates)). Many secondary sources still say October 2026; Microsoft's page is the one to trust.
- **Our minimum.** Windows 10 22H2 and Windows 11 23H2+, on x64 and ARM64 (Snapdragon X laptops are a real tier now). Reason: one-third of Windows users is too large to drop at launch, and WebView2 Evergreen still runs on Windows 10. Plan to drop Windows 10 when ESU ends (October 2027), which lines up with our 1.0 window.
- **Hardware tiers that matter for playback.**
  - Low: Intel N100/N150 mini-PCs (popular HTPCs). HEVC 10-bit and AV1 hardware decode, HDMI 2.0 (verify per board).
  - Mid: Intel 11th gen+ iGPU, AMD Ryzen 6000+ iGPU, NVIDIA GTX 16-series+. All decode HEVC 10-bit; AV1 from Intel 11th gen, RTX 30, RX 6000.
  - High: RTX 40/50, Arc, RX 7000+; HDMI 2.1 to TVs.
  - ARM64: Snapdragon X; D3D11 video decode works; mpv and FFmpeg build for ARM64 (verify the LGPL build in CI).

### 1.2 App tech allowed
- Anything: Win32, WinUI 3 / Windows App SDK, WPF, Tauri (WebView2), Electron, Qt.
- Rust core links in-process (plan 04). No sandbox for direct-download Win32 apps. MSIX packages run with "full trust" if declared, so the Store does not restrict us either.
- **WebView2 + D3D composition constraint.** WebView2 supports only fully opaque or fully transparent background colour, not partial alpha ([ICoreWebView2Controller2](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2controller2)). The web view renders in a separate browser process via DirectComposition, so a separate D3D swapchain under it must be stacked as a sibling HWND or DirectComposition visual, and premultiplied alpha is the only mode DirectComposition composites ([Construct blog](https://construct.net/en/blogs/ashleys-blog-2/trying-show-steam-overlay-1861)). Nobody we found has published a working "transparent WebView2 over HDR swapchain" recipe. This is exactly what DSK-001 must prove. Using the **visual hosting / composition controller** mode of WebView2 (instead of windowed hosting) is the most promising variant to test (verify).

### 1.3 Playback capability
- **Codecs.** Through D3D11VA / DXVA2: H.264, HEVC 8/10-bit, VP9, AV1 (GPU-dependent). mpv decodes everything else in software. Note: some Dell and HP entry laptops have **disabled HEVC hardware decode in firmware** since late 2025 over licence costs (secondary source, verify) ([ForaSoft AV1 2026](https://www.forasoft.com/learn/video-encoding/articles/av1-state-2026)). Our capability probe must test, not assume.
- **HDR.** Windows "Advanced Color" covers HDR10 output and SDR wide-gamut. Apps detect state per monitor via DXGI (`IDXGIOutput6::GetDesc1`) and toggle with `DisplayConfigSetDeviceInfo` (`DISPLAYCONFIG_SET_ADVANCED_COLOR_STATE`; 24H2 adds a separate HDR-state call (verify exact name)). Windows 11 24H2 also gained a separate **Dolby Vision** toggle on supported laptops ([ElevenForum](https://www.elevenforum.com/tags/hdr/)), and reports say 24H2 splits HDR for games and for video, with automatic switching (verify; [3dnews](https://3dnews.ru/1109683/v-windows-11-sborki-24h2-poyavitsya-avtomaticheskoe-pereklyuchenie-hdr)). **No general PC path outputs Dolby Vision to a TV**; plan 04's tone-map note stands.
- **Refresh rate.** `QueryDisplayConfig` gives exact rational modes (24000/1001); `SetDisplayConfig` / `ChangeDisplaySettingsEx` switch them. Works on every GPU; some TVs blank for 2–5 s.
- **Audio.** WASAPI exclusive mode with IEC 61937 framing carries AC-3, E-AC-3 (incl. Atmos), DTS, DTS-HD MA and TrueHD (incl. Atmos) to an AV receiver over HDMI. mpv's `audio-spdif` does this today. FLAC/PCM multichannel in shared or exclusive mode. Spatial audio (Windows Sonic/Dolby Atmos for headphones) is a separate path we can ignore.
- **Subtitles.** libass (ASS), PGS, SRT, VobSub all inside mpv.
- **Max resolution.** 8K where the GPU decodes it; 4K120 over HDMI 2.1.
- **DRM.** Not needed.

### 1.4 Input and context
- Mouse, keyboard, touch, pen; XInput / GameInput controllers; CEC is **not** native on PCs (needs a Pulse-Eight style adapter or GPU vendor tools), so the HTPC mode should accept remotes that look like keyboards (most do).
- OS integration: System Media Transport Controls (lock-screen/overlay media controls), jump lists, toast notifications, protocol handlers for deep links, Start-menu tiles are gone in Windows 11.

### 1.5 Accessibility
- WebView2 exposes the DOM to UI Automation; Narrator and NVDA work. High-contrast themes map to `forced-colors`. Captions settings: Windows has system caption styling (`Windows.Media.ClosedCaptioning.ClosedCaptionProperties`) we can read and apply to mpv (verify reachability from Rust via the `windows` crate).
- Law: **European Accessibility Act** (in force 28 June 2025) covers e-commerce and audiovisual media services in the EU, including apps that give access to them; a free self-hosted player is probably out of scope but a paid tier sold in the EU may not be (verify with counsel). **CVAA** (US) applies to video players for programming shown on TV; build to it anyway.

### 1.6 Networking and background
- No local-network permission prompt, but the **Windows Defender Firewall** prompts the first time an app listens (only relevant if the desktop app ever accepts casting). mDNS works via the OS (Windows 10 1803+) or our own responder.
- No background limits for Win32. Battery saver may throttle; HDR on battery can be disabled by the OS ("HDR video streaming on battery" setting).

### 1.7 Store and distribution
- **Direct download.** MSI via Tauri/WiX (DSK-060). Self-update via Tauri updater (DSK-063).
- **Code signing.** Options ([Microsoft code-signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options)):
  - **Azure Artifact Signing** (formerly Trusted Signing): about **$9.99/month**; individuals only in the **US and Canada**; companies need some history (verify current rules).
  - OV certificate from a CA: about $150–300/year; keys must live on a hardware token or cloud HSM since 2023.
  - EV certificates **no longer** buy instant SmartScreen trust (Microsoft changed this in 2024).
  - Microsoft's own Q&A says new files show SmartScreen warnings **until file and certificate build reputation** ([Microsoft Q&A](https://learn.microsoft.com/en-us/answers/questions/5855805/artifact-signing-account-with-public-trust-certifi)). Reputation builds with downloads over days to weeks.
  - **Implication:** plan 04 defers signing. That is risky: every unsigned beta trains users to click through warnings, and reputation can only start once we sign. Start signing at the first public beta (PGM-033).
- **winget.** Submit a manifest PR to `microsoft/winget-pkgs`; automated validation, then a moderator merges (usually days). Free. Needs a stable versioned download URL and a silent-install switch. Good fit for the server too.
- **Microsoft Store.**
  - Registration is **free for individuals** since September 2025; company accounts still pay (about $99 one-time, verify) ([Windows Developer blog](https://blogs.windows.com/windowsdeveloper/2025/09/10/free-developer-registration-for-individual-developers-on-microsoft-store/)).
  - Two listing types. **MSIX**: Microsoft hosts, signs for free and updates it. **Win32 EXE/MSI**: we host the installer, it must be signed by us with a trusted CA, must install silently, and we update it ourselves ([Store expansion, Build 2025](https://blogs.windows.com/windowsdeveloper/2025/05/19/microsoft-store-expands-opportunities-for-windows-app-developers/)).
  - Commerce: non-game apps may use their own payment system and keep 100%; if they use Microsoft's, the cut is 15% for apps (secondary source, verify).
  - Review: automated security and policy checks plus manual review, usually 1–3 business days (verify). Reviewers need to see the app work, so a **demo server or bundled demo media** will be needed — Store policy 10.1 asks that the app "provide value" and be testable (verify wording).
  - Age rating via the IARC questionnaire.
- **Self-hosted-media rules.** We found no Microsoft policy against media-server clients; Plex, Jellyfin and Kodi are listed. Avoid piracy-adjacent copy and screenshots (PGM-015).

### 1.8 Risks
| Risk | Severity |
|---|---|
| Transparent WebView2 over HDR swapchain has no published working recipe | **High** (already the program's #1 risk, DSK-001) |
| SmartScreen warnings if signing is deferred; reputation takes weeks | Medium |
| Azure Artifact Signing not available to individuals outside US/Canada | Low–Medium (depends on our legal entity) |
| HEVC hardware disabled in some laptop firmware | Low (mpv falls back to software) |
| Windows 10 support cost until Oct 2027 | Low |

### 1.9 What this means for our plan
- Keep Windows 10 22H2 as minimum; set a drop date of October 2027 in DSK-060's acceptance.
- Move code signing from "deferred" to "first public beta" (DSK-064, SRV-197). Budget about $120/year (Artifact Signing) or $200–300 (OV), plus an entity in the US/Canada or an OV route.
- Add winget for both desktop and server (new small tickets next to DSK-060 and SRV-191).
- For the Store (DSK-066), list the **Win32 MSI** first (no repackaging, our updater keeps working); MSIX later only if we want Store-managed updates.
- DSK-001 should test **both** WebView2 hosting modes (windowed HWND and composition/visual hosting).
- DSK-025 should implement both the Advanced Color toggle and read the 24H2 "video HDR" setting so we don't fight the OS.

---

## 2. Linux desktop (including Steam Deck, SteamOS and Steam Machine)

### 2.1 Reach
- Linux desktop is about 4–5% of desktops (StatCounter, verify current). Steam's survey puts Linux near 3% of Steam users, with SteamOS the largest single distro (verify).
- **Targets:** Ubuntu 24.04 LTS (and 26.04 LTS, due April 2026 (verify)), Fedora current, Debian 13, Arch/SteamOS. Desktops: GNOME and KDE Plasma (both Wayland by default); X11 as a fallback session. Plasma 6.8 (14 Oct 2026) moved further to Wayland-only ([Linux Journal](https://linuxjournal.com/content/kde-plasma-68-marks-30-years-major-shift-wayland-and-more-powerful-linux-desktop)).
- **Steam Deck / SteamOS.** Deck LCD and OLED (OLED panel is HDR). **Steam Machine** shipped 29 June 2026 running SteamOS 3 (Arch + KDE Plasma desktop mode) and is a living-room device, which makes it a real HTPC target ([Wikipedia](https://en.wikipedia.org/wiki/Steam_Machine), [Engadget](https://engadget.com/gaming/pc/valves-steam-machine-launches-in-2026-everything-we-know-so-far-200458597.html)). Its HDR/CEC/HDMI details were not confirmed (verify).

### 2.2 App tech allowed
- Anything native. Our plan: Tauri v2 over **WebKitGTK** (slower than Chromium; S-DSK-2 covers this).
- Rust core in-process. No sandbox outside Flatpak/Snap.
- **Flatpak sandbox** limits: GPU through `--device=dri`; PipeWire/PulseAudio sockets; Wayland/X11 sockets; D-Bus names for MPRIS and portals. Files through the document portal. Flathub asks for "absolute minimum" static permissions and portals where they exist ([Flathub requirements](https://docs.flathub.org/docs/for-app-authors/requirements)). Raw ALSA HDMI devices for passthrough may need `--device=all` (justify to reviewers) (verify whether PipeWire IEC958 passthrough avoids this).

### 2.3 Playback capability
- **Codecs.** VA-API (Intel, AMD), NVDEC/Vulkan Video (NVIDIA), all exposed to mpv. mpv 0.41 prefers Vulkan hardware decode ([Phoronix](https://www.phoronix.com/news/MPV-0.41-Released)).
- **Flatpak codecs.** From Freedesktop runtime **25.08**, the old `ffmpeg-full` and `openh264` extensions are replaced by **`codecs-extra`**; `intel-vaapi-driver` was removed (use `intel-media-driver`), and an NVIDIA VA-API driver extension was added ([Flathub discourse: 25.08](https://discourse.flathub.org/t/freedesktop-sdk-25-08-0-released/10399)). Because we ship our own LGPL FFmpeg inside libmpv, we mainly need the VA driver extensions.
- **HDR on Wayland (late 2026).**
  - Protocol: `wp-color-management-v1` merged in wayland-protocols 1.41 (Feb 2025) ([Phoronix](https://www.phoronix.com/news/Wayland-Q1-2025)).
  - KDE: KWin since Plasma 6.4 (June 2025); v2 of the protocol in Plasma 6.6 (secondary source, verify).
  - GNOME: Mutter 48 (March 2025) first; colour-representation in 49; v2 in 50 (March 2026) (secondary sources, verify).
  - wlroots/Sway: partial support (verify).
  - Clients: **mpv 0.40+** outputs HDR on Wayland; 0.41 makes `gpu-next` the default and adds v2 and colour-representation ([Linuxiac](https://linuxiac.com/mpv-0-41-media-player-switches-to-gpu-next-renderer/)). Chromium also renders HDR video on Wayland now ([Linuxiac](https://linuxiac.com/hdr-video-playback-lands-in-chromium-on-wayland/)).
  - X11 has **no HDR**.
- **Refresh switching.** X11: xrandr. Wayland: no standard client protocol; KDE has `kde-output-management`, wlroots has `wlr-output-management` (for privileged clients). GNOME has none for apps (verify). Realistic: KDE + X11 only, matching DSK-028.
- **Audio.** ALSA `hdmi:` / `iec958:` devices carry AC-3, E-AC-3, DTS, TrueHD, DTS-HD. PipeWire supports IEC958 passthrough per node with codec lists set in config (verify defaults on Ubuntu/Fedora). mpv `audio-spdif` works over both.
- **Subtitles, resolution.** Same as Windows (all in mpv).
- **Steam Deck game mode** runs apps inside **gamescope**, Valve's compositor, which supports HDR for games; whether mpv reaches HDR there through gamescope's Wayland path needs a lab test (verify).

### 2.4 Input and context
- Keyboard/mouse, touch (some laptops), gamepads via SDL. CEC via libcec and a USB adapter, or built-in on some boards. Steam Deck game mode maps controller to keyboard/mouse via Steam Input unless the app reads the gamepad directly.
- Launcher integration: `.desktop` files, MPRIS media controls (GNOME/KDE show them), D-Bus activation for deep links (`x-scheme-handler/`).
- **Game mode on SteamOS:** our Flatpak is added via "Add a non-Steam game"; there is no "continue watching" integration.

### 2.5 Accessibility
- WebKitGTK exposes AT-SPI to **Orca**. Quality is behind Chromium's (verify current state). GNOME has high contrast, large text and reduced motion settings exposed via the Settings portal (`org.freedesktop.appearance`); we should read them and map to our tokens.

### 2.6 Networking and background
- No local-network permission. mDNS via Avahi (in Flatpak, through the D-Bus socket or our own responder). No background limits. Flatpak network permission is a static `--share=network`.

### 2.7 Store and distribution
- **Flathub (primary).**
  - Free. Pull request to `flathub/flathub` (target the `new-pr` branch, title "Add <app-id>") ([Submission](https://docs.flathub.org/docs/for-app-authors/submission)).
  - Rules that hit us: **no network during build**; everything built **from source** (no prebuilt binaries in the PR); all sources listed with public URLs; stable releases only (no new apps straight to beta); complete English UI; AppStream metainfo that validates; content must be legally redistributable ([Requirements](https://docs.flathub.org/docs/for-app-authors/requirements)).
  - App ID must use a domain we control (new `com.github.*` IDs are not accepted; `io.github.*` is). **Verification** proves ownership of that domain and shows a "verified" badge; unverified apps are labelled as such ([Verification](https://docs.flathub.org/docs/for-app-authors/verification)).
  - Rust: crates must be vendored via `flatpak-cargo-generator`; JS deps via `flatpak-node-generator`. Builds of a Tauri + libmpv + FFmpeg stack from source on Flathub's builders are heavy but doable.
  - Reviewers must be able to test "full functionality": give them a **demo server**.
  - Proprietary? Allowed, but non-redistributable parts must use `extra-data`. If we are open source, none of this applies.
- **AppImage.** No store; self-update via Tauri updater or AppImageUpdate. Needs FUSE 2 or the new type-2 runtime (verify on Ubuntu 24.04).
- **deb/rpm.** Our own apt and dnf repositories with GPG keys (DSK-062, DSK-064). Getting into **Debian or Fedora proper** is unrealistic: they forbid bundled libraries, and Fedora strips HEVC/H.264 decoders from its FFmpeg (RPM Fusion route instead).
- **Snap Store.** Canonical review is automatic for strict confinement; classic confinement needs a manual request. Plex HTPC ships as a Snap. Optional, low priority.
- **Steam store.** Steam Direct ($100 per product) is for games; non-game software is accepted only in a few content-creation categories through a separate route ([Steam Direct](https://partner.steamgames.com/steamdirect)). A media player is **unlikely to be accepted** (verify by asking Valve). Kodi and Jellyfin are not on Steam.

### 2.8 Risks
| Risk | Severity |
|---|---|
| WebKitGTK performance and accessibility behind Chromium | Medium (S-DSK-2) |
| Wayland subsurface + transparent WebKitGTK over mpv: untested combination | Medium |
| Flathub from-source build of the full stack (Rust, Node, FFmpeg, libmpv) is long and fragile | Medium |
| HDR only on two compositors; refresh switching not possible on GNOME Wayland | Low (best effort is already the plan) |
| Passthrough in Flatpak may need `--device=all` that reviewers question | Low–Medium |

### 2.9 What this means for our plan
- DSK-061/065: target Freedesktop 25.08+ runtime; use `codecs-extra` only if needed; add the NVIDIA VA-API extension; reserve an app ID on our own domain and verify it on day one.
- DSK-029: set "HDR on KDE Plasma 6.4+ and GNOME 48+ with mpv ≥ 0.41" as the support statement.
- DSK-072: add **Steam Machine** to the Linux lab matrix and test HDR and CEC in game mode.
- Drop "Steam store listing" from plans; document "Add as non-Steam app" instead.
- A demo server (see Cross-surface) is needed for Flathub review too.

---

## 3. macOS (distribution and signing only)

The Apple research covers playback. Only the differences from App Store distribution are listed.

1. **Reach.** Apple plan sets macOS 14+.
2. **Tech.** SwiftUI app (plan 05). The **server** on macOS is a separate signed binary.
3. **Developer ID.** Outside the Mac App Store, apps are signed with a Developer ID certificate (Apple Developer Program, **$99/year**), use the hardened runtime, and are **notarized** with `notarytool` (minutes, automated). Gatekeeper blocks un-notarized downloads; since macOS 15 users can no longer Control-click to bypass (they must go to System Settings) (verify wording).
4. **Updates.** **Sparkle 2** is the standard self-updater for Developer ID apps; it signs updates with EdDSA keys and supports beta channels. Mac App Store apps update through the store only.
5. **Sandbox.** Mac App Store requires the App Sandbox; Developer ID apps may skip it. The server needs broad file access, so **ship the server outside the Mac App Store** (Developer ID + notarized `.pkg`).
6. **Background.** Server runs as a launchd LaunchAgent (per-user, needed for menu-bar app) or LaunchDaemon (system-wide, before login). `SMAppService` (macOS 13+) registers login items and agents from inside the app.
7. **Local Network privacy.** macOS 15 Sequoia added the Local Network permission prompt for apps; system daemons are reportedly exempt (verify). Our Mac client and the menu-bar app will trigger it.
8. **Risk.** Low. Notarization is routine.
9. **Plan impact.** SRV-192 should specify Developer ID + notarized pkg + Sparkle-style updates via SRV-196; SRV-197 must include notarization, not just signing.

---

## 4. Xbox (Series X|S and One)

### 4.1 Reach
- Roughly 30 million Series X|S consoles (estimate, verify). Many households already have one under the TV, which matters for a TV-first product.
- Xbox One is still supported by the store but has weaker hardware (no AV1, limited HDR on base One).

### 4.2 App tech allowed
- **Only UWP apps** for non-game titles: C++/WinRT, C#/XAML, or a packaged web app. **x64 only**; "Xbox no longer supports x86 app development or x86 app submissions" ([Xbox FAQ](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/frequently-asked-questions)). Win32, WinUI 3 / Windows App SDK and Tauri do **not** run on Xbox (verify for WinAppSDK).
- **UWP games are no longer accepted**; games go through ID@Xbox and the GDK ([same FAQ](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/frequently-asked-questions)). Media apps stay in the UWP "app" lane.
- **Resource limits for apps** ([System resources](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/system-resource-allocation)):
  - Memory: **1 GB foreground** for apps (games: 5 GB); **128 MB in background** (background music only).
  - CPU: share of 2–4 cores. GPU: share of 45%. DirectX 11/12 at feature level 11.0 on Series X|S.
- **Rust core.** Can be built as a DLL for UWP (`*-uwp-windows-msvc` targets are tier 3, or the normal MSVC target restricted to UWP-allowed APIs) and called from C++/WinRT (verify toolchain maturity). UniFFI has no C++ binding officially; a C ABI layer works.
- **libmpv on Xbox.** Kodi ships its own FFmpeg-based player on Xbox, which proves FFmpeg works in UWP; mpv on UWP is unproven (verify). The safer path is **Windows.Media.Playback.MediaPlayer** (Media Foundation) plus FFmpeg for demux (the "FFmpegInteropX" pattern used by community Jellyfin/Emby clients) (verify).

### 4.3 Playback capability
- **Codecs.** H.264, HEVC 10-bit, VP9; AV1 on Series X|S (verify). Through MediaPlayer or FFmpeg + D3D11 decode.
- **HDR and Dolby Vision.** Series X|S support HDR10 and **Dolby Vision for streaming apps** since 2021 ([GSMArena](https://gsmarena.com/xbox_series_x_and_series_s_get_dolby_vision_support_for_gaming-news-51173.php)). Whether a non-partner UWP app can trigger DV output through MediaPlayer is unconfirmed (verify). A Kodi user reported Series X does **not** support DV profile 7 ([Kodi forum](https://forum.kodi.tv/printthread.php?tid=362358)).
- **Display mode and refresh.** Xbox exposes `Windows.Graphics.Display.Core.HdmiDisplayInformation`, which lets an app list HDMI modes and request a mode with HDR10 and a chosen refresh rate (Kodi uses this for HDR10 on Xbox) (verify API details). Kodi 21 lists **HDR10 passthrough** on Xbox ([Generación Xbox](https://en.generacionxbox.com/kodi-will-be-updated-for-xbox-adding-hdr-compatibility/)).
- **Audio.** Atmos output requires the user to install **Dolby Access**. A Kodi developer found that Microsoft's MediaPlayer sample **passed HD audio through** when the console's bitstream setting was on, while XAudio2 had no passthrough ([Kodi forum](https://forum.kodi.tv/printthread.php?tid=362358)). TrueHD/DTS-HD passthrough for third-party apps: unconfirmed (verify).
- **Subtitles.** We'd render ourselves (libass compiled for UWP, or our own renderer).

### 4.4 Input and context
- Controller (D-pad + A/B), Xbox Media Remote, voice via headset, keyboard/mouse. HDMI-CEC to the TV exists at OS level.
- Launcher integration: pins, "Continue" area on Home (Microsoft decides what appears) (verify). Background audio uses the `backgroundMediaPlayback` capability with System Media Transport Controls.

### 4.5 Accessibility
- **Narrator** on Xbox reads UWP UI Automation trees. Xbox has system caption settings apps should honour. Same CVAA/EAA notes as Windows.

### 4.6 Networking and background
- Local network works (UWP needs the `privateNetworkClientServer` capability). Background: 128 MB and audio only.

### 4.7 Store and distribution
- **Publish:** through Partner Center with a developer account. UWP apps "go through the same ingestion, review, and publication process that Windows conducts today, with additional reviews to meet today's Xbox One standards" ([Xbox FAQ](https://learn.microsoft.com/en-us/windows/uwp/xbox-apps/frequently-asked-questions)). Free for individual accounts since 2025.
- **Dev Mode:** any retail Xbox becomes a dev kit via the **Xbox Dev Mode** app and an activation code on Partner Center; limited activations per account ([Dev Mode activation](https://learn.microsoft.com/windows/uwp/xbox-apps/devkit-activation)). Apps can be sideloaded via the Device Portal. Dev Mode is for development; it is **not a consumer distribution channel**, and users lose retail features while in it.
- **Precedent.**
  - **Kodi** ships on the Xbox store but has no test track, so release candidates go straight to the store, and store rollout timing is "outside of our control" ([Kodi 21.3](https://kodi.tv/article/kodi-21-3-omega-release/)).
  - **Jellyfin's** official Xbox client is dormant; community replacements are in progress ([Jellyfin forum](https://forum.jellyfin.org/t-xbox-client)).
  - **Plex** and **Emby** have Xbox apps; Emby rebuilt as WinUI 3 on Windows and UWP on Xbox (teardown).
- **Payments:** Microsoft lets non-game apps use their own payment systems (verify for Xbox specifically).

### 4.8 Risks
| Risk | Severity |
|---|---|
| 1 GB memory cap for a rich TV UI + video + Rust core | **High** |
| Tauri/WebView2 shell can't run; needs a separate UWP codebase | **High** (cost) |
| Dolby Vision and HD audio passthrough for third-party apps unconfirmed | Medium |
| UWP is in maintenance mode at Microsoft; future of Xbox app model unclear | Medium |

### 4.9 What this means for our plan
- Keep Xbox in **Phase 7 "Later"** (program plan §2). Build its business case on HTPC demand and Kodi/Plex usage.
- If pursued: a **UWP C++/WinRT shell + XAML or a web UI in WebView2-for-UWP (verify)**, the Rust core as a DLL, MediaPlayer + FFmpeg demux, our TV-web components and tokens. Spike first: "Solid TV UI + 4K HDR playback under 1 GB on Series S."
- Do **not** promise Xbox parity in marketing until DV and passthrough are proven.

---

## 5. PlayStation 5

1. **Reach.** Large (≈ 90 million units, verify), but closed.
2. **Tech.** Sony's own SDK; you must "become a part of their PlayStation Partners and, once approved, purchase the DevKit" ([Bitmovin](https://bitmovin.com/blog/an-engineers-pov-on-developing-the-bitmovin-player-for-playstation-5/)). Docs are gated; Bitmovin reported a requirement list of **40+ items**.
3. **Playback.** HDR10 and 4K in partner apps; Plex's PS5 app has weak format support (MKV needed transcoding at launch, per user reports) ([Plex forum](https://forums.plex.tv/t/ps5-plex-app/733335.md)). No Dolby Vision on PS5 (verify).
4. **Input.** DualSense, Media Remote, CEC.
5. **Accessibility.** Screen reader and captions at system level; app requirements gated.
6. **Network.** Unknown (gated).
7. **Store.** Business entity, partner approval, contract, paid dev kit. **No sideloading.** Jellyfin has no PS5 app ([Jellyfin forum](https://forum.jellyfin.org/t-stream-on-playstation-ps5)).
8. **Risks.** Approval itself (High); a self-hosted media app may not fit Sony's partner model (unknown).
9. **Plan.** **Not for v1.** The browser on PS5 is hidden/limited, so even the web app is not a fallback. Record as "partner-only, revisit with a company and traction."

---

## 6. Nintendo Switch 2

**n/a.** Nintendo does not offer an open media-app program; Switch 2 launched without Netflix, Disney+ or Prime Video, and even YouTube had not shipped a Switch 2 app in the reports we found ([Notebookcheck](https://www.notebookcheck.net/Hulu-app-removal-reminds-Switch-2-owners-it-s-an-even-worse-streaming-device-but-YouTube-lurks.1201793.0.html)). No action.

---

## 7. Meta Quest (3, 3S)

1. **Reach.** Tens of millions of headsets (verify). Horizon OS is Android-based.
2. **Tech.** Our **Android app** can run as a 2D panel app. **No Google Mobile Services** (no Play Billing, Firebase, Google sign-in). Target SDK **Android 14** enforced from 1 March 2026 ([Meta blog](https://developers.meta.com/horizon/blog/meta-quest-apps-android-14-march-1)). APK signature scheme v2.
3. **Playback.** Media3/ExoPlayer works. HEVC and AV1 decode on Quest 3 (XR2 Gen 2) (verify). LCD panels, so **no HDR**. No audio passthrough.
4. **Input.** Controllers, hand tracking, Bluetooth keyboard/gamepad.
5. **Accessibility.** Horizon OS has system captions and some screen-reader support (verify).
6. **Network.** Standard Android rules.
7. **Store.** Meta Horizon Store; App Lab is no longer separate. Apps pass **Virtual Reality Checks (VRCs)** and a **Data Use Checkup** ([Publish](https://developers.meta.com/horizon/resources/publish-submit/)). Free developer account; organisation verification.
8. **Risks.** Low (small effort, small audience). Store review may question a 2D-only app's value (verify).
9. **Plan.** Optional "Later" item reusing AND builds: a build flavour without GMS. Cheap if the Android app already avoids GMS for sign-in and push.

---

## 8. Web browsers (Chrome, Edge, Safari, Firefox)

### 8.1 Reach
- Chrome ~65–70%, Safari ~17–20% (most iPhone traffic), Edge ~5%, Firefox ~2–3% (StatCounter, verify current).
- **Our minimums:** last two major versions of Chrome and Edge; Firefox ESR 140+ and current; **Safari 17.1+** (needed for ManagedMediaSource on iPhone). This drops iOS 16, which is acceptable.

### 8.2 App tech allowed
- Plain web; WebAssembly for the Rust `decision` core (A2) and JASSUB. Safari limits WebAssembly memory on iPhone (verify ceiling), so keep WASM modules small.

### 8.3 Playback capability

| Capability | Chrome | Edge | Safari | Firefox |
|---|---|---|---|---|
| H.264 | Yes | Yes | Yes | Yes |
| HEVC | **Hardware only**: Windows, macOS, ChromeOS, Android since 107; Linux via VA-API (verify) ([StreamingMedia](https://www.streamingmedia.com/Articles/Editorial/Featured-Articles/Google-Chrome-Plays-HEVC-What-Does-it-Mean-155572.aspx)) | Hardware; Windows may need HEVC Video Extensions (verify) | Yes (Apple hardware) | Windows 134+, macOS 136+, Linux 137+ (VA-API) ([Jellyfin forum](https://forum.jellyfin.org/t-firefox-137-0-now-supports-hevc-playback-on-linux?pid=56890)); some Windows machines still don't expose it ([Mozilla support](https://support.mozilla.org/no/questions/1588979)) |
| AV1 | Yes (software dav1d + hardware) | Yes | **Hardware only** (newer Apple chips, e.g. A17 Pro/M3+, verify) | Yes |
| VP9 | Yes | Yes | Yes (macOS/iOS 14+) | Yes |
| 10-bit | Yes | Yes | Yes | Yes |
| HDR10 / HLG | Windows (Windows HDR on), macOS, ChromeOS; Linux Wayland newer builds | Yes (Windows) | Yes on HDR/EDR Apple displays | macOS since 100; **Windows since 153 (July 2026)**, needs full Windows HDR mode, no tone mapping yet ([Gigazine](https://gigazine.net/gsc_news/en/20260715-firefox-windows-hdr-video/)) |
| Dolby Vision | No | Partial (verify) | Profiles 5/8 on Apple hardware (HLS) | No |
| AC-3 / E-AC-3 | No (except some ChromeOS/Android) | Yes on Windows (verify) | Yes | No |
| TrueHD / DTS | **No** | No | No | No |
| FLAC / Opus | Yes | Yes | Yes | Yes |
| Audio passthrough | **None anywhere** | None | None (Apple handles AirPlay) | None |
| MSE | Yes | Yes | Mac/iPad: MSE; **iPhone: ManagedMediaSource only (17.1+)** ([WebKit 17.1](https://webkit.org/?p=14735)) | Yes |

- **Capability queries.** `MediaCapabilities.decodingInfo()` accepts `hdrMetadataType`, `colorGamut` and `transferFunction` ([W3C explainer](https://github.com/w3c/media-capabilities/blob/main/hdr_explainer.md)). Display capability is separate: CSS `@media (dynamic-range: high)` and `(video-dynamic-range: high)`. Browsers are inconsistent, so WEB-014's probe should combine both plus a tiny test-clip decode.
- **ManagedMediaSource notes.** hls.js 1.5+ supports it on iOS 17.1+ ([hls.js docs](https://tessl.io/registry/tessl/npm-hls-js/files/docs/browser-support.md)). On iPhone it reportedly activates only when the page also offers an AirPlay alternative or sets `disableRemotePlayback` (verify). The browser may also evict buffered data at will, so the player must handle `bufferedchange` and re-fetch.
- **Subtitles.** WebVTT natively (limited styling, fine for SRT). ASS via **JASSUB** (libass in WASM, WEB-055). PGS via a canvas renderer. All four browsers support `OffscreenCanvas` and workers needed by JASSUB (Safari 17+, verify for Safari 16.4).
- **Max resolution.** 4K and up where the hardware decodes it.
- **EME.** Available everywhere; not needed.

### 8.4 Input and context
- Mouse, keyboard, touch, Gamepad API. Media Session API for OS media controls and lock screen on Android/iOS/desktop. No launcher rows.

### 8.5 Accessibility
- Native DOM accessibility; best of all our surfaces. `prefers-reduced-motion`, `prefers-contrast`, `forced-colors` all supported. No browser API exposes OS caption-style preferences except Safari's native caption styling for `<track>` (verify), so our caption settings live in the app.

### 8.6 Networking and background
- **Mixed content.** A page served over HTTPS cannot fetch from `http://192.168.x.x`. Chrome is rolling out **Local Network Access** permission prompts for public sites reaching private IPs (verify current state). This is why the server must offer HTTPS on LAN and remote (plan 01 §5.9) and the web app should usually be served **by the server itself**.
- **Background on mobile.** Android Chrome keeps playing **audio** in the background with Media Session; video pauses unless in PiP (auto-PiP available). iOS Safari pauses video in the background; PiP works; background audio in Safari tabs continues, in home-screen web apps it is less reliable (verify).
- No downloads beyond Cache Storage/OPFS quotas; offline video in a browser is not practical.

### 8.7 Store and distribution (PWA install)
- **Chrome and Edge:** installable PWAs on Windows, macOS, Linux, ChromeOS and Android.
- **Safari macOS 14+:** "Add to Dock" for any site.
- **iOS/iPadOS 26:** **every site added to the Home Screen opens as a web app by default** ([WebKit WWDC25](https://webkit.org/?p=16993), [heise](https://heise.de/-10749652)). The EU removal planned for iOS 17.4 was reversed ([Apple forums](https://developer.apple.com/forums/thread/745414?page=2)).
- **Firefox:** installable on Android; desktop Windows got "taskbar tab" web apps in 2025 (verify).
- **Meta Quest, ChromeOS:** PWAs can be submitted to Meta's store and Play (via Trusted Web Activity) respectively.

### 8.8 Risks
| Risk | Severity |
|---|---|
| Users judge quality from the browser (no TrueHD/DTS, no DV, no passthrough) | Medium (honest stream panel, WEB-056) |
| HTTPS/mixed-content/local-network rules break LAN-only setups | **High** if not designed in |
| HEVC unpredictability (hardware, OS extension, firmware) | Medium (probe + remux/transcode fallback) |
| ManagedMediaSource eviction and AirPlay quirk on iPhone | Medium |

### 8.9 What this means for our plan
- WEB-014: probe = `MediaCapabilities` + CSS dynamic-range + test decode; send to server on every start (already planned).
- WEB-051: add a **ManagedMediaSource adapter path** in hls.js config and test on iPhone; fall back to native HLS.
- SRV-079 (audio-only transcode) is P0 for browsers: TrueHD/DTS always become E-AC-3 (Safari/Edge) or AAC/Opus.
- Make "server serves the web app over HTTPS with a real certificate" a Phase 1 requirement (ties to remote access A6 and cloud DNS-01 helper).
- Support statement: Safari 17.1+, so iPhone users on iOS 16 get native HLS only (or nothing); acceptable.

---

## 9. Server install targets

### 9.1 Reach
- Most self-hosters run **Docker on Linux** (including Unraid and TrueNAS), then Synology, then Windows. Exact shares unknown (verify via r/selfhosted surveys).
- Reference hardware in plan 01 is an Intel N100 mini-PC; that is the right "typical" box.

### 9.2 App tech and per-target notes

| Target | Install form | Service manager | Hardware transcode access | Notes |
|---|---|---|---|---|
| **Windows** | MSI + tray app; winget | Windows service (session 0) | NVENC, QSV (D3D11), AMF all work from a service | Firewall rule at install; SMB paths need a service account with share rights |
| **macOS** | Notarized pkg + menu-bar app | launchd agent/daemon | **VideoToolbox** (Apple Silicon: H.264/HEVC encode, ProRes) | Local Network prompt for the menu-bar app (verify daemon exemption) |
| **Linux** | Static musl binary; deb/rpm repo; tarball | systemd unit, `render`/`video` group for `/dev/dri` | VA-API/QSV (needs `intel-media-driver`), NVENC (proprietary driver), AMD VA-API | musl static binary + separate FFmpeg (plan 01 §5.17) is right |
| **Docker / Podman** | amd64 + arm64 images | Container runtime | Intel/AMD: map `/dev/dri/renderD128` + group GID; NVIDIA: **NVIDIA Container Toolkit** ([Jellyfin HW accel](https://jellyfin.org/docs/general/post-install/transcoding/hardware-acceleration)) | Rootless Podman needs `--group-add keep-groups` for `/dev/dri` (verify). **Docker Desktop on macOS: no GPU.** WSL2: NVIDIA CUDA/NVENC works, Intel QSV limited (verify) |
| **Synology** | SPK (Package Center) or Container Manager | DSM | See below; varies by model | Biggest NAS brand; hardware lottery |
| **QNAP** | QPKG (App Center) or Container Station | QTS / QuTS hero | Intel models with `/dev/dri` | Signed packages expected (verify) |
| **Unraid** | Community Apps Docker template | Docker | Intel GPU TOP / NVIDIA Driver plugins | Easiest store to enter |
| **TrueNAS SCALE 25.10** | App in catalogue (Docker Compose-based) | Docker (since 24.10) | GPU passthrough to apps: Intel, NVIDIA | Community "train" maintained by community |
| **Raspberry Pi** | arm64 binary / image | systemd | **Pi 5: no H.264 hardware decode or encode; HEVC decode only** (verify) | Direct play + remux only; say so in setup |
| **Rockchip (RK3588 boards, some NAS)** | arm64 | systemd/Docker | RKMPP + RGA via Rockchip's MPP (Jellyfin-ffmpeg fork) ([Jellyfin](https://jellyfin.org/docs/general/post-install/transcoding/hardware-acceleration)) | Upstream FFmpeg support weaker; needs vendor kernel (verify) |

- **Codec notes for transcoding.** No Intel, NVIDIA or AMD GPU decodes **H.264 10-bit**; only Apple Silicon and Rockchip do ([Jellyfin docs](https://jellyfin.org/docs/general/post-install/transcoding/hardware-acceleration)). NVIDIA consumer cards cap concurrent NVENC sessions (raised to 8 in 2024 drivers, verify). AMD AMF is Windows-first; on Linux use VA-API.

### 9.3 Synology specifics (most important NAS)
- **2025 "x25" models (DS225+, DS425+, Celeron J4125)** ship **without the Intel i915 GPU driver**, so Quick Sync is unavailable to Plex/Jellyfin/Emby; Synology cited HEVC licence costs. An unofficial script restores it but is unsupported ([NASCompares](https://nascompares.com/guide/how-to-get-hardware-transcoding-back-on-your-synology-nas/)).
- **DS925+ / DS1525+ (Ryzen V1500B)** have **no GPU at all**: software transcoding only, and Synology itself doesn't recommend it for Plex transcoding ([Plex forum](https://forums.plex.tv/t/synology-ds925-vs-ds425/925447.md)).
- **Package Center rules.** DSM 7 packages run with **lower privileges** (no root), and to appear in Package Center they must be reviewed and **signed by Synology**; apply via the developer site, accept the Developer Distribution Agreement, give a download link and screenshots; reviewers check install/start/stop across DSM versions and models ([Synology submit](https://help.synology.com/developer-guide/publish_package/summit_package_for_approval.html), [review](https://help.synology.com/developer-guide/appendix/publication_review.html)). `os_min_ver` ≥ 7.0-40000 ([INFO fields](https://help.synology.com/developer-guide/synology_package/INFO_necessary_fields.html)). Review time unknown (verify).
- Container Manager runs only on x86 and some ARM models (verify list).

### 9.4 Other NAS stores — how they certify
- **QNAP App Center.** Developers apply with a QNAP ID; QNAP reviews and tests each version before publishing; apps are listed only on the platforms the developer tested ([QNAP guide](https://www.qnap.com/en-ca/how-to/faq/article/3rd-party-developer-software-submission-guide), [QNAP community](https://community.qnap.com/t/qts-vs-quts-apps/1469)). QDK supports code-signing for third-party QPKGs; QTS warns on unsigned apps (verify default). QNAP's security history (ransomware campaigns) means extra scrutiny of network-exposed apps.
- **Unraid Community Apps.** No vendor certification. Requirements: a public repo with an **OSI-approved licence** for the templates, valid XML templates (`<Name>`, `<Repository>`), a `ca_profile.xml`, and a validate-and-scan step in the submission portal ([ca.unraid.net/submit](https://ca.unraid.net/submit)). Moderators can delist abandoned or risky apps.
- **TrueNAS apps.** Apps are Docker Compose definitions in the `truenas/apps` repository; the **community train** is maintained by the community with community support only; additions are by PR ([TrueNAS contributing](https://apps.truenas.com/getting-started/contributing-to-apps), [community apps](https://truenas.com/docs/truenasapps/communityapps)).

### 9.5 Accessibility
- The admin console is our web app; same browser accessibility applies. Installers (MSI, pkg) must be screen-reader usable (WiX standard UI is).

### 9.6 Networking and background
- Server must advertise via mDNS on all targets. In Docker, mDNS needs **host networking** or an mDNS reflector; bridge networking breaks discovery (common Plex/Jellyfin support issue). Document `network_mode: host` as the default compose file.
- UPnP/NAT-PMP from inside Docker bridge also fails; same fix.
- NAS sleep/HDD spin-down: background jobs (trickplay, intro detection) should respect a "quiet hours / let disks sleep" setting.

### 9.7 Store and distribution
- **Docker Hub / GHCR:** free for open source; Docker Hub pull rate limits for anonymous users push us to GHCR as primary (verify current limits).
- **Synology/QNAP:** vendor review + vendor signing. **Unraid/TrueNAS:** PR-based, OSI licence for Unraid templates.
- **Signing:** Authenticode (Windows), Developer ID + notarization (macOS), GPG (apt/dnf), cosign/Sigstore for container images (add).
- **Licence fit:** a GPL FFmpeg build on the server is optional (plan 01); NAS stores don't object, but Synology's own HEVC licence stance suggests they may question bundled HEVC **encoders** (verify).

### 9.8 Risks
| Risk | Severity |
|---|---|
| NAS hardware with no usable GPU (Synology x25, DS925+, Pi 5) leads to "it can't transcode" complaints | **High** (expectation, not code) |
| Docker bridge networking breaks discovery and port mapping | Medium |
| Synology/QNAP review timelines and privilege rules unknown | Medium |
| Hardware driver drift breaks transcoding after OS/NAS updates | Medium (self-test, SRV-071) |
| macOS Docker users expect GPU and get none | Low (docs) |

### 9.9 What this means for our plan
- SRV-071 (self-test) and the Overview screen must say, in plain words, "This NAS has no video hardware our server can use. Most devices will still direct play. Here's what will need the CPU."
- SRV-190: ship a compose file with `network_mode: host`, `/dev/dri` mapping, NVIDIA variant; publish to GHCR first; sign images with cosign.
- SRV-194 (Synology + Unraid, Phase 5): Synology package must run unprivileged; start the Synology developer application early because review time is unknown. Unraid needs an OSI licence on the template repo regardless of PGM-001's outcome.
- SRV-195 (QNAP, TrueNAS): TrueNAS via a community-train PR is cheap; QNAP needs signing and per-platform testing.
- Add Raspberry Pi 5 and an RK3588 board to PGM-020's device lab, labelled "direct play / remux tier."
- SRV-191/193: add winget and our apt/dnf repos.
- SRV-192: Developer ID + notarization; VideoToolbox is the only GPU path on Mac.

---

## Cross-surface implications

1. **One demo server for every store.** Microsoft Store, Flathub, Synology, Meta and every TV store reviewer needs to see the app work. Build a public, read-only **demo server with legally licensed sample media** (Blender open films, our reference library subset from PGM-021) and a reviewer account. Add it as a program ticket next to PGM-034.
2. **Signing is not deferrable on Windows.** SmartScreen reputation only builds after we sign. Start at first public beta; budget for Artifact Signing or OV and pick a legal entity location that qualifies.
3. **The Tauri + mpv shell covers Windows and Linux only.** Xbox needs a separate UWP app with a 1 GB memory cap; plan it as its own "Later" epic with its own spike, not as a desktop port.
4. **"Native owns the video" fails in the browser, by design.** The browser is the reach client: always remux, always convert TrueHD/DTS audio, show the reason. The server must serve the web app itself over HTTPS so LAN use works under mixed-content and local-network rules.
5. **HDR support statements should be per-surface and honest.** Windows: HDR10 yes, DV tone-mapped. Linux: HDR on KDE 6.4+/GNOME 48+ Wayland with mpv ≥ 0.41. Browsers: HDR10/HLG in Chrome/Edge/Safari, Firefox 153+ on Windows. Xbox: HDR10 proven by Kodi, DV unproven.
6. **Hardware transcoding is a lottery on NAS boxes.** Design the admin console to explain it before users discover it (Synology x25, DS925+, Pi 5). This affects copy (SRV-147) as much as code.
7. **Open-source licence choice (PGM-001) touches stores.** Unraid templates need an OSI licence; Flathub is simpler for open source (no extra-data); Synology and the Microsoft Store don't care.
8. **Steam Machine is a new living-room Linux box.** Treat it as an HTPC target inside the Linux plan (Flatpak + game mode), not via the Steam store.

## Could not confirm (follow-ups)
- October 2026 StatCounter Windows split; Linux and browser shares.
- Exact Windows 24H2 HDR-state API name and whether automatic HDR switching for video shipped.
- Any working published recipe for transparent WebView2 over an HDR swapchain.
- Xbox: DV and TrueHD/DTS-HD passthrough for third-party UWP apps; AV1 on Series X|S; WebView2 availability in UWP on Xbox; whether WinAppSDK can target Xbox.
- PS5 requirements (gated) and whether Sony accepts self-hosted media apps.
- Steam Machine HDR/CEC behaviour in game mode; whether Valve would list a media player.
- Synology, QNAP review times; QNAP unsigned-app default.
- Raspberry Pi 5 codec block details; NVIDIA consumer NVENC session cap in current drivers.
- Chrome Local Network Access rollout status; ManagedMediaSource AirPlay requirement on iPhone.
