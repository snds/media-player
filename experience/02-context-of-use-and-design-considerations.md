# Context of use and design considerations, per surface class

_Status: experience plan, part A. Documents only. Date: 2026-10-29._
_Main source: [research/surfaces/context-of-use.md](../research/surfaces/context-of-use.md). Platform facts: [apple.md](../research/surfaces/apple.md), [google-amazon.md](../research/surfaces/google-amazon.md), [smart-tv.md](../research/surfaces/smart-tv.md), [desktop-console-web-server.md](../research/surfaces/desktop-console-web-server.md)._

## The answer first

A surface class is a way of using the product, not a device brand.
Apple TV, Google TV and an LG TV with arrows are one class (TV with remote). An LG TV with the pointer out is another (TV with pointer).
Each class below says who uses it, where, how they hold it, how much attention they give, what they press, what they need, and the rules with numbers.
Designers use the checklist at the end on every screen, once per class.

The TV rules are the base. Every other class keeps the same content and words and changes only density, input and timing ([00 §Principles](00-experience-plan.md#principles)).

| Class | Surfaces in it (IDs from [00](00-experience-plan.md#surface-tiers)) |
|---|---|
| TV with remote | `tvos`, `android-tv`, `fire-os`, `vega-os`, `webos`, `tizen`; desktop 10-foot (HTPC) mode; later `roku`, `xbox`, `vidaa` |
| TV with pointer remote | `webos` (LG Magic Remote); some `android-tv` sets with pointer or touch (Google's TV-TO criterion) |
| Tablet | `ipados`; `android-mobile` at medium/expanded widths (tablets, foldables open, ChromeOS) |
| Phone | `ios`; `android-mobile` at compact width |
| Desktop / laptop | `macos`, `windows`, `linux` (incl. Steam Deck desktop mode) |
| Web browser (incl. admin) | `web` |
| Car audio | `car-audio` (CarPlay, Android Auto) |
| Casting | sender: `ios`, `ipados`, `android-mobile`, `web` (Chrome); receiver: `cast-receiver`, `airplay` targets |
| Head-mounted (later) | `visionos` |

---

## 1. TV with remote (the golden class)

| | |
|---|---|
| **Who** | Everyone in the home: P3 Casual Watcher, P1 Enthusiast, P8 Parent and their children, guests on the sofa ([docs/01](../docs/01-user-roles-and-personas.md)) |
| **Where** | Living room or bedroom, often with dimmed lights |
| **Distance and posture** | About 3 m (10 ft); lean-back; sometimes moving around the room ([context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)) |
| **Attention** | Split: talking, eating, phone in hand. About 48% of TV time is co-viewing |
| **Session** | Short browse, long watch (often hours) |
| **Input** | D-pad (up, down, left, right, OK, Back), Play/Pause, often a mic. Extras: Siri Remote clickpad, game controller, phone as remote |

**Ease-of-use needs.** Few choices per screen. The shortest path to play. Predictable focus. Nothing to read beyond one or two lines. No typing.

**Accessibility needs.** TV screen readers (VoiceOver, TalkBack, Samsung Voice Guide, LG Audio Guidance, Fire TV VoiceView). Captions one press from the player, with styling and preview. High-contrast focus. Reduced motion. Larger text (tvOS 27 adds larger text options; verify how apps read them, [apple §3.5](../research/surfaces/apple.md#35-accessibility)).

**Design rules with numbers.**

| Rule | Number |
|---|---|
| Canvas | 1920 × 1080 px |
| Safe margin for focused items and text | 5%: 96 px left/right, 54 px top/bottom. Roku (later): critical text inside 80% title-safe |
| Body / title / minimum type | 28–32 px / 48–72 px / 24 px |
| Focus scale | 1.05–1.10, plus raised tone and glow; 2–3 px outline in high contrast. Never colour alone |
| Gaps between cards | Leave space for focus growth (Apple's grid: 40 pt across, ≥ 100 pt between rows) |
| Rows visible | 2–3 |
| Presses from one edge to the other | ≤ 6 |
| Control height in the player | ≥ 64 px |
| Focus response | ≤ 100 ms p95 |
| Player controls auto-hide | 4 s |
| Information per screen | About what a phone shows, not a desktop (Microsoft) |
| Motion on low-power TVs | Transform and opacity only; one large image animating at a time |

**Failure modes to design against.** Lost focus. Laggy focus on slow chips. Back that exits unexpectedly, or a Back that loops. Typing passwords with a remote. The wrong profile active. Text cut off by overscan. Tiny player buttons. Tooltips that pop up on focus. Mature artwork on a shared screen.

---

## 2. TV with pointer remote

| | |
|---|---|
| **Who / where / posture** | Same as §1 |
| **Input** | LG Magic Remote: a pointer you aim, a scroll wheel, plus D-pad, OK, Back (key 461) and a mic. Pointer is LG's main mode, but every app must also work in arrows mode. Pressing an arrow switches to arrows; shaking the remote brings the pointer back ([context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface); [smart-tv §2.4](../research/surfaces/smart-tv.md#24-input--context)) |

**Ease-of-use needs.** Pointing must feel direct; switching back to arrows must not lose your place.

**Accessibility needs.** As §1. Some people find aiming hard (tremor, low vision). Arrows mode must stay complete.

**Design rules with numbers.**
- Hover equals focus: the hovered item gets the full focus style, not a lighter hover style.
- When the pointer hides (`cursorStateChange`), arrow focus continues from the last hovered item ([TVW-018](../backlog/web.md)).
- Targets stay TV-sized (≥ 64 px tall). Pointer accuracy at 3 m is poor.
- The scroll wheel scrolls the row or grid under the pointer by one card per notch (assumption).
- Pointer-only extras are allowed: row arrows that appear at the row ends on hover; dragging the scrub bar. Nothing may be reachable *only* by pointer.

**Failure modes.** Focus jumping when the pointer wakes up. Hover menus that need precise aiming. Two focus states visible at once (pointer and arrow).

---

## 3. Tablet

| | |
|---|---|
| **Who** | Members, children (tablets are a common "kids' device"), curators (P5) on the sofa |
| **Where** | Sofa, bed, kitchen, travel, back seat of a car |
| **Posture** | Two hands, on a stand, on a lap, lying down. Landscape to watch; either way to browse |
| **Attention** | Medium. Often a second screen while the TV plays something else |
| **Session** | Medium to long |
| **Input** | Touch first; sometimes keyboard and trackpad (iPad, Android desktop mode, ChromeOS); game controllers |

**Ease-of-use needs.** Use the width (no stretched phone layout). Act as a big remote for the TV. Download for travel. Quick metadata fixes for curators.

**Accessibility needs.** Text scaling to 200%. VoiceOver/TalkBack, Switch Control, captions. Full keyboard focus when a keyboard is attached.

**Design rules with numbers.**
- Lay out by window size class, not by device: compact < 600 dp, medium 600–840, expanded 840–1200, large 1200–1600, extra-large ≥ 1600 ([context-of-use §1.2](../research/surfaces/context-of-use.md#12-tablet)).
- Medium and up: a side rail or sidebar instead of bottom tabs. Expanded and up: list–detail (library left, details right).
- Touch targets ≥ 44 × 44 pt (Apple) / 48 × 48 dp (Android).
- iPadOS keyboard focus groups: Tab moves between areas, arrows move within. This reuses the TV focus model.
- Handle any window size: iPadOS 26 free-form windows and Stage Manager; Android multi-window and foldable posture changes ([apple §2.3](../research/surfaces/apple.md#23-playback)).
- External displays: treat as mirroring at best quality, not as a TV mode (HDR and refresh switching are not app-controlled on iPad; verify).
- Kids' tablets keep the TV rules for child profiles: PIN to exit, locked relaunch.

**Failure modes.** Stretched phone layout. TV focus rings on a touch device. Downloads failing in the background. A child leaving their profile.

---

## 4. Phone

| | |
|---|---|
| **Who** | Everyone; especially P6 Mobile Commuter, P4 Music Collector, P2 Family Admin (as remote and admin tool) |
| **Where** | On the move (train, bed, queue, gym, car passenger); on the sofa as a remote |
| **Posture** | About 49% one-handed, 36% cradled, 15% two-handed; thumbs make about 75% of touches (Hoober, observational) |
| **Attention** | Low and often interrupted |
| **Connectivity** | Unreliable. Offline is normal, not an error |
| **Session** | Short browsing; listening can run for hours in the background |
| **Input** | Touch, gestures, voice, lock-screen and Control Center controls, headphone buttons |

**Ease-of-use needs.** One-thumb reach for main actions. Survive interruption. Downloads that finish or explain. Be the TV's keyboard and remote. Quick admin (approve a TV, see why something buffered).

**Accessibility needs.** Font scaling, screen readers, haptics as feedback, captions on when the system caption setting is on.

**Design rules with numbers.**
- Bottom tab bar with 4–5 items; primary actions in the bottom half.
- Touch targets ≥ 44 pt / 48 dp.
- Browse in portrait; the player rotates to landscape. Rotation never restarts playback or loses position.
- Player controls hide after 3 s; tap shows them; double-tap left/right seeks ±10 s ([plans/05 §5.3](../plans/05-apple.md)).
- Save progress on every pause, background, call and process death, within 5 s ([APL-068](../backlog/apple.md), [AND-071](../backlog/android.md)).
- Every screen renders from cache offline. "Offline" is a calm state line, not a dialog.
- Downloads show state (queued, downloading, paused, failed, done), size and quality, with one-tap retry.
- No profile picker on launch: the phone belongs to its owner. Switching profile lives behind the avatar ([context-of-use §4.2](../research/surfaces/context-of-use.md#42-tensions-when-porting-tv-first-design-to-other-surfaces)).
- Explain the local-network permission in one plain sentence before the system prompt (iOS Local Network; Android `ACCESS_LOCAL_NETWORK` from API 37) ([apple §1](../research/surfaces/apple.md#short-answer); [google-amazon §1.6](../research/surfaces/google-amazon.md#16-networking-and-background)).

**Failure modes.** Silent download failures. Lost offline progress. Controls out of thumb reach. Rotation resets. Casting state out of sync with the TV. A permission prompt with no context, denied, and discovery silently broken.

---

## 5. Desktop and laptop (native app)

| | |
|---|---|
| **Who** | P1 Enthusiast (home-theatre PC), P5 Curator, P2 Admin, P4 Music Collector, solo watchers |
| **Where** | A desk at 50–70 cm. Or a home-theatre PC on a TV, which is the TV class (10-foot mode) |
| **Posture and attention** | Upright, focused, often multitasking on another window or monitor |
| **Session** | Long for watching, music, curation and admin |
| **Input** | Mouse or trackpad with hover; full keyboard; media keys; sometimes a remote or gamepad |

**Ease-of-use needs.** Density (more per screen). Keyboard shortcuts. Windows that remember size, position and monitor. Bit-perfect audio and correct display modes for enthusiasts.

**Accessibility needs.** Full keyboard access with a visible focus ring. Screen readers (VoiceOver, Narrator, NVDA, Orca). OS high-contrast modes (`forced-colors` on Windows). Zoom.

**Design rules with numbers.**
- Same components, denser tokens (`desktop` density mode, [plans/07 §4.3](../plans/07-design-system.md#43-modes)): smaller cards, more per row, side navigation, tables for admin.
- Hover is an enhancement (preview, quick actions, row arrows). Nothing is reachable only by hover.
- Keyboard focus uses the TV focus style, thinner (2 px ring, no scale).
- Shortcuts: Space play/pause; ←/→ seek; ↑/↓ volume; F full screen; M mute; C captions; J/K/L back/pause/forward (verify for our audience); Esc leaves full screen; "?" shows all shortcuts.
- Support media keys and the OS now-playing controls (System Media Transport Controls on Windows, MPRIS on Linux, Now Playing on macOS) ([desktop-console-web-server §1.4, §2.4](../research/surfaces/desktop-console-web-server.md#14-input-and-context)).
- 10-foot mode is the TV design, switched on by a setting or when started full-screen on a TV-sized display with a remote or gamepad ([plans/04](../plans/04-desktop-windows-linux.md); [DSK-054](../backlog/desktop.md), [APL-108](../backlog/apple.md)).
- Below 600 px window width, use the phone layout (assumption).
- The admin console opens in windowed mode only ([plans/04](../plans/04-desktop-windows-linux.md)).

**Failure modes.** A TV-like "toy" UI with huge type. No shortcuts. No refresh-rate switching. Full screen on the wrong monitor. HDR shown washed out because Windows HDR is off and we didn't say so.

---

## 6. Web browser, including the admin console

| | |
|---|---|
| **Who** | Guests opening a shared link (P3, R5); admins (P2, P5) running the server; people on a work or borrowed computer |
| **Where** | Unknown device, unknown screen, unknown network |
| **Session** | Short for guests ("watch this one thing"); long for admin |
| **Input** | Unknown: mouse, touch, keyboard, screen reader |

**Ease-of-use needs.** An invite link opens straight to the content, with no account wall before the first play. Admin pages that are dense and fast. Honest playback limits.

**Accessibility needs.** WCAG 2.2 AA is the floor ([context-of-use §1.5](../research/surfaces/context-of-use.md#15-web-browser)). The browser has the best accessibility tooling of any surface, so it is also our reference for screen-reader patterns.

**Design rules with numbers.**
- Responsive across all size classes, from 360 px phone width to wide monitors.
- Pointer targets ≥ 24 × 24 CSS px (WCAG 2.5.8); our default is 40 px.
- Focus is never hidden by sticky bars, the mini-player or cookie banners (WCAG 2.4.11).
- Meet Focus Appearance (2.4.13, AAA) anyway; our TV focus style already exceeds it.
- Say plainly when the browser can't play a file directly and what the server is doing about it. Browsers have no audio passthrough and no TrueHD/DTS at all ([desktop-console-web-server §8.3](../research/surfaces/desktop-console-web-server.md#83-playback-capability)).
- Offer "This is a shared computer" at sign-in (no "remember me", shorter sessions) and "Sign out of this browser".
- Serve the web app from the server itself over HTTPS, so LAN use works under mixed-content and local-network rules ([desktop-console-web-server §8.6](../research/surfaces/desktop-console-web-server.md#86-networking-and-background)).
- Admin console: tables, filters, bulk actions, plain-language health cards and the session timeline ([plans/07 §6.2](../plans/07-design-system.md#62-inventory) admin patterns).

**Failure modes.** The browser can't play the codec, so the server transcodes and the guest blames the product. A shared computer left signed in. Links that demand an account first. Self-signed certificates blocking a LAN-only setup.

---

## 7. Car audio (CarPlay, Android Auto)

| | |
|---|---|
| **Who** | The driver (audio only) and passengers |
| **Attention** | The driver's eyes belong on the road |
| **Input** | Steering-wheel buttons, the car's touchscreen or rotary knob, voice |
| **Main tasks** | Resume audio; pick a playlist, album, audiobook or podcast; skip; like |

**Ease-of-use needs.** One glance, one tap. Voice that understands titles.

**Accessibility needs.** Handled by the car platform. Our job is short, sayable titles and good voice intents.

**Design rules with numbers.**
- No single glance away from the road of 2 s or more; at most 12 s eyes-off-road per task (NHTSA, voluntary) ([context-of-use §1.6](../research/surfaces/context-of-use.md#16-car-carplay-android-auto-android-automotive)).
- We send data, not screens. CarPlay list/grid templates and a limited number of tabs (reported 4 for audio; verify). Read the car's item limit at runtime (`maximumItemCount`).
- Android for Cars: content loads within 10 s.
- Browse trees two levels deep where possible. "Continue listening" and "Recently played" first.
- Titles short enough to read in one glance; artwork square.
- Audio only. No video while moving. Android Auto parked video exists from 2026 but is out of scope ([google-amazon §5.3](../research/surfaces/google-amazon.md#53-playback)).
- Downloads must work in tunnels and dead zones.

**Failure modes.** Deep menus, long lists, slow loading, needing the phone in hand, video in the car.

---

## 8. Casting: sender and receiver

Casting splits one experience across two devices. The phone (sender) holds the controls; the TV (receiver) shows the video.

| | Sender (phone, tablet, Chrome) | Receiver (Cast device, AirPlay target) |
|---|---|---|
| **Who** | The person who started it, often P2 or P3 | Everyone in the room watching |
| **Attention** | Glances at the phone; mostly watching the TV | Lean-back, like §1 |
| **Input** | Touch on the phone | Usually none; the TV remote may send play/pause through the receiver's media session |

**Ease-of-use needs.** One obvious way to start. The phone always controls the TV, even if someone changed playback from another device. Leaving and coming back to the app finds the session.

**Accessibility needs.** Sender accessibility comes from the phone app. Receiver captions are styled by the receiver; we send our style choices with the session where the receiver allows.

**Design rules with numbers** ([Google Cast design checklist via context-of-use §1.8](../research/surfaces/context-of-use.md#18-casting--sender-and-receiver)).
- The Cast/AirPlay button sits in the same place on every screen where casting is possible.
- While casting, a mini controller stays visible at the bottom of the sender app; tapping it opens an expanded controller with artwork.
- Android: media notification and lock-screen controls for the cast session.
- The receiver has an idle screen that looks good with no sender.
- **Between our own apps, prefer handoff over Cast.** "Play on Living Room TV" hands the session to our TV app, which plays with its full engine; Cast and AirPlay are fallbacks for TVs without our app ([J13](../docs/02-user-journeys.md#j13--hand-off-or-cast-between-devices--s)).
- Before casting, say what the receiver will get when it is less than the phone or our TV app would: "Chromecast will show this in HDR10." Cast receivers take no MKV and no ASS/PGS subtitles, so the server remuxes and converts ([google-amazon §4.3](../research/surfaces/google-amazon.md)).
- AirPlay hands over a URL; custom headers are not reliably passed, so the server uses short-lived signed URLs ([apple §7.1](../research/surfaces/apple.md#71-sending-to-apple-tv--airplay-tvs)).

**Failure modes.** Sender and receiver out of sync. A session nobody can stop because the sender left. Styled subtitles silently lost. A self-signed LAN certificate rejected by the receiver ([google-amazon §4.6](../research/surfaces/google-amazon.md#46-networking)).

---

## 9. Head-mounted (visionOS, later)

| | |
|---|---|
| **Who / where** | Alone, seated or reclining, headset on |
| **Session** | Shorter than TV (comfort, battery; verify typical length) |
| **Input** | Eyes plus a pinch; sometimes a keyboard or controller |

**Ease-of-use needs.** A cinema-style player. Nothing that needs precise looking.

**Accessibility needs.** VoiceOver, Pointer Control, captions placed comfortably in space.

**Design rules with numbers.**
- Hit regions ≥ 60 × 60 pt; item centres ≥ 60 pt apart or a 16 pt margin around each ([context-of-use §1.9](../research/surfaces/context-of-use.md#19-visionos-short)).
- Reuse the TV components (big targets, focus-by-looking) with visionOS materials, not the phone layout.
- Never launch into fully immersive video without warning.
- Ship the iPad build as "Designed for iPad" on visionOS first; a native target is Phase 7 ([apple §5](../research/surfaces/apple.md#5-apple-vision-pro-visionos--later-platform); [APL-128](../backlog/apple.md)).

**Failure modes.** Small targets, eye strain from busy chrome, surprise immersion.

---

## Per-screen checklist (run once per screen, per surface class)

Mark each item Pass, Fail or N/A. A screen ships when every applicable item passes on a real device of that class ([DS-137](../backlog/design-system.md) for TV legibility).

**Content and words**
1. Same content, same order and same strings (keys) as the TV version of this screen. Any difference is listed in [03-surface-variances.md](03-surface-variances.md).
2. Every error has one plain sentence and one next action. No code in the first line.
3. Every quality change has a recorded reason, presented only if the stream fails ([01 §silent vs tell](01-golden-path-tv.md#what-we-do-silently-and-what-we-tell-the-user)).

**Input**
4. Works with this class's baseline input alone: D-pad (TV), touch (phone/tablet), keyboard alone and mouse alone (desktop/web), templates (car).
5. TV: one element focused at all times; default focus and return focus match [01 §Default focus](01-golden-path-tv.md#default-focus-where-focus-lands).
6. TV: Back goes to the parent; repeated Back reaches the system home; no exit dialog of ours.
7. TV: edge to edge in ≤ 6 presses; nothing hidden behind a Menu-only key.
8. Pointer/hover: hover never reveals something you can't reach otherwise.
9. No typing on TV if another route exists; on other classes, typed fields have the right keyboard type and autofill.

**Layout and legibility**
10. Text at or above the class minimum (TV ≥ 24 px; body 28–32 px), checked at viewing distance.
11. Focused items and text inside the safe area (TV 5%); nothing hidden under notches, sticky bars or the mini-player.
12. Targets at or above the class minimum (TV ≥ 64 px in the player; 44 pt / 48 dp touch; 24 CSS px web; 60 pt visionOS).
13. Layout set by window size class on handheld, desktop and web, tested at the smallest and largest supported sizes.

**Speed**
14. Renders from cache first; meets the class budget ([01 §Timing budgets](01-golden-path-tv.md#timing-budgets-tv)); a spinner appears only after 1 s.
15. Focus or touch feedback within 100 ms.

**Shared use and safety**
16. Child profile: nothing above the ceiling in this screen's data, artwork, search or links.
17. Shows which profile is active where it matters (Home, player info).
18. Shared devices (TV, web on a shared computer): no personal admin data shown to members.

**Accessibility**
19. Screen reader reads label, role, state and position ("4 of 20") in a sensible order; on TV web, real DOM focus moves (Samsung Voice Guide and LG Audio Guidance read the focused element, [smart-tv §A.6](../research/surfaces/smart-tv.md#a-shared-technical-rules-for-every-web-based-tv-shell)).
20. Works at 200% text (handheld/web) or the platform's large-text setting (TV).
21. Reduced-motion variant for every motion on the screen.
22. High-contrast: focus has an outline, not only scale or colour.
23. Captions and audio tracks reachable in one step from any player screen; caption style previewable.

**States**
24. Loading, cached, empty, error, offline and child states all designed ([APL-041](../backlog/apple.md), [AND-041](../backlog/android.md)).
