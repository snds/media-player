# Context of use, per surface

_Research date: 2026-10-29. Status: research input for the experience plan. Nothing here is a decision yet._

## The answer first

**The TV is the golden experience, and it is also the hardest surface to design for.**
On a TV, people sit about 3 m (10 ft) away, share the screen, hold a remote with about six buttons, and cannot type.
A design that works there is simple, focus-driven, and readable from across a room.
Most of that simplicity transfers well to every other surface.
What does *not* transfer is the input model: phones are touched, desktops are clicked and typed, cars are glanced at, and casting splits one experience across two devices.

Five findings shape everything below:

1. **Platform rules agree on the basics.** Apple, Google, Microsoft, Roku, Samsung and LG all say the same core things: big type, one clear focus, a safe margin from the screen edge, Back always goes up, and as few clicks as possible. Our design-system numbers in [plans/07-design-system.md §5](../../plans/07-design-system.md#5-foundations) already sit inside those rules.
2. **Typing on a TV is about 6 words a minute.** Research puts on-screen keyboard entry with a remote at roughly 5–9 words per minute. So the TV must almost never ask for typing. Pairing, sign-in, search and setup should move typing to a phone.
3. **The TV is a shared room, not a personal device.** About half of TV time is watched with someone else. "Who is watching" and "is a child in the room" are core design questions, not settings.
4. **Every other surface is a variation, not a copy.** Phone, desktop and web keep the same *content model* (rails, details, player, Continue Watching) and the same *words*, but change density, input and timing.
5. **Server setup fails on networks and permissions, not on screens.** The top setup failures are carrier-grade NAT (shared internet addresses that block incoming connections), hardware-transcode driver permissions in Docker, and folder permissions on NAS boxes. Best-in-class setup (Home Assistant, Channels, Tailscale) wins by *detecting* problems and naming the fix.

Journey and persona IDs (J1…, P1…) come from [docs/02-user-journeys.md](../../docs/02-user-journeys.md) and [docs/01-user-roles-and-personas.md](../../docs/01-user-roles-and-personas.md).

### How this was researched, and its limits

- Primary sources first: platform design guides (Apple, Android TV, Microsoft Xbox, Roku, Samsung, LG, Google Cast, Android for Cars), W3C, US NHTSA and FCC documents, and published HCI (human-computer interaction) papers.
- Apple's Human Interface Guidelines were read from Apple's own published page data, so their numbers are quoted directly.
- Some vendor pages (Samsung UX checklist, LG webOS) were only seen in search summaries. Those items are marked **(verify)**.
- I found no Nielsen Norman Group study specific to TV apps. TV-specific usability evidence comes from academic papers and platform guides instead.
- Forum evidence (Plex, Jellyfin, Synology) shows *what goes wrong*, not *how often*. Treat it as a list of failure modes, not as rates.

---

## Part 1 — Surface profiles

Each profile answers: who, where, posture, attention, input, session length, main tasks, failure modes, ease-of-use needs, accessibility needs, and concrete design rules.

### 1.1 TV — the golden surface

**Covers:** Apple TV (tvOS), Google TV / Android TV, Fire TV, Roku, Samsung Tizen, LG webOS, Xbox, and a desktop "10-foot mode" for home-theatre PCs.

| Dimension | What the evidence says |
|---|---|
| **Who** | Everyone in the household, including people who never chose the app (P3 Casual Watcher), children (P8), and enthusiasts (P1). |
| **Where** | Living room or bedroom. Lights often dimmed. |
| **Distance** | Apple: "often 8 feet or more", and people "sometimes continue to interact … as they move around the room" ([Apple HIG, Designing for tvOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-tvos)). Google: average 3 m / 10 ft ([Android TV, Design for TV](https://developer.android.com/design/ui/tv/guides/foundations/design-for-tv)). |
| **Posture and attention** | Lean-back and relaxed. Attention is split: talking, eating, phone in hand. Google warns that complex layouts "are not ideal for such leanback experiences". |
| **Input** | D-pad remote (up, down, left, right, OK, Back) on every platform. Plus: Siri Remote touch surface (Apple), pointer "Magic Remote" (LG), game controller (Xbox), voice button (most), phone apps. |
| **Session** | Long. Apple notes sessions "often lasting hours". Browsing is short; watching is long. |
| **Main tasks** | Continue watching; pick something; play; change audio or subtitles; skip intro; next episode. |
| **Shared use** | About 48% of all TV viewing time is co-viewing ([MediaPost on GfK MRI](https://www.mediapost.com/publications/article/330553/tv-co-viewing-climbs-comprises-48-of-all-tv-time.html)). Half of parents in one survey said the child mostly chooses what the family watches ([Advanced Television on WildBrain/nScreenMedia, 2020](https://www.advanced-television.com/2020/12/03/report-family-co-viewing-here-to-stay/)). One person usually controls the remote ([Oregon State, 2009](https://news.oregonstate.edu/news/new-study-battle-over-remote-control-reflects-gender-differences)). |
| **Failure modes** | Lost focus (nothing highlighted). Laggy focus on slow TV chips. Back that exits the app unexpectedly. Typing passwords with a remote. Wrong profile active. Text too small. Content cut off by overscan. Tiny buttons in the player. |
| **Ease-of-use needs** | Few choices per screen. Shortest path to play. Predictable movement. Nothing that needs reading paragraphs. |
| **Accessibility needs** | Screen readers on TV (VoiceOver, TalkBack, Samsung Voice Guide, LG Audio Guidance). Captions that are quick to reach and style. High-contrast focus. Reduced motion. Large text. |

**Concrete design rules (TV)**

*Canvas and safe areas*
- Design on a 1920×1080 canvas (Apple, Xbox) — equivalent to Android's 960×540 dp at 2× ([Android TV layouts](https://developer.android.com/design/ui/tv/guides/styles/layouts); [Microsoft, Designing for Xbox and TV](https://learn.microsoft.com/en-us/windows/apps/design/devices/designing-for-tv)).
- Keep essential content inside the safe area:
  - Apple: 60 pt top and bottom, 80 pt left and right ([Apple HIG, Layout](https://developer.apple.com/design/human-interface-guidelines/layout)).
  - Android TV and Xbox: 5% — 48 dp sides, 27 dp top and bottom (96 × 54 px at 1080p). Google's page also quotes 58/28 dp elsewhere, so the guide is internally inconsistent.
  - Roku is the strictest: "action safe" is 90% of the screen (96, 53 px inset) and "title safe" is 80% (192, 106 px inset) ([Roku, Streaming Store graphics](https://developer.roku.com/dev/docs/graphics)).
- **Recommendation:** our 5% margin (96 × 54 px) is a safe superset of Apple and Google. On Roku, keep *critical text* (titles, error messages) inside the 80% title-safe zone (verify whether Roku certification enforces this or treats it as advice).
- Let artwork and scrolling rows bleed to the screen edge. Keep the *focused item* inside the safe area. Microsoft describes exactly this pattern ([Microsoft, Designing for Xbox and TV](https://learn.microsoft.com/en-us/windows/apps/design/devices/designing-for-tv)).

*Type at distance*
- Apple tvOS body text is 29 pt and the minimum is 23 pt; Title 1 is 76 pt, Title 3 is 48 pt, Caption 2 is 23 pt ([Apple HIG, Typography](https://developer.apple.com/design/human-interface-guidelines/typography)).
- Microsoft: main text at least 15 epx and supporting text at least 12 epx at 200% scale — that is 30 px and 24 px on a 1080p screen.
- Our scale (body 28–32 px, titles 48–72 px, nothing under 24 px) matches both. Keep it.
- Use medium weight for body on TV. Apple's tvOS styles default to Medium, not Regular.

*Focus*
- Exactly one element has focus at any time ([Android TV, Focus system](https://developer.android.com/design/ui/tv/guides/styles/focus-system)).
- Focus must be visible from across the room. Google lists scale (1.025×, 1.05×, 1.1×), glow (2–32 dp), outline and border as focus signals. Apple uses scale plus parallax tilt on posters.
- Leave room for focus growth. Apple's grid specs use 40 pt horizontal gaps and at least 100 pt vertical gaps between rows so a scaled item does not cover its neighbour.
- Do not move focus on the user's behalf. The one exception is when the focused item disappears: move focus to the nearest item ([Apple HIG, Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection)).
- Every element must be reachable with arrows. "If there isn't a straight path to get to a control, consider relocating it" ([Android TV, Navigation](https://developer.android.com/design/ui/tv/guides/foundations/navigation-on-tv)).
- Moving from one screen edge to the other should take no more than **six clicks** ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/design/devices/designing-for-tv)).
- Controls are at least 32 epx tall (64 px at 1080p) on Xbox. Apple's general hit region is 44 × 44 pt ([Apple HIG, Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons)).

*Back, Home and exit*
- Back opens the *parent* screen, which is not always the previous screen (Apple, [Remotes](https://developer.apple.com/design/human-interface-guidelines/remotes)).
- Repeated Back must reach the system home. No "Are you sure you want to exit?" gate, no splash screen in the back stack, no on-screen Back button ([Android TV, Navigation](https://developer.android.com/design/ui/tv/guides/foundations/navigation-on-tv)).
- Samsung reportedly asks for on-screen Return/Exit controls for apps used without a remote (verify against the [Samsung UX checklist](https://developer.samsung.com/smarttv/design/ux-checklist.html)). This conflicts with Google. Treat it as a per-platform variance.

*Remote specifics*
- Siri Remote: tell a *press* (intentional) from a *tap* (often accidental). Apple advises not responding to taps during live video, because people tap when they pick the remote up or hand it over ([Apple HIG, Remotes](https://developer.apple.com/design/human-interface-guidelines/remotes)).
- Play/Pause must always play or pause.
- LG Magic Remote: pointer mode is the primary mode, but every app must also work in 5-way (arrow) mode. Pressing an arrow switches to arrows; shaking the remote brings the pointer back ([LG webOS, Magic Remote](https://webostv.developer.lge.com/develop/guides/magic-remote)). So TV layouts need hover states too, on LG only.
- Xbox: a gamepad button (Y) is the expected shortcut to search; always also provide a visible search entry ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/design/devices/designing-for-tv)).

*Density, colour and motion*
- Microsoft: the amount of information on a TV "should be comparable to what you'd see on a mobile phone, rather than on a desktop".
- Avoid tooltips on TV. They appear on focus and distract.
- Colour differs between TVs. Do not rely on subtle colour differences. Very saturated or extreme values can band or bloom (Microsoft). Our "no large pure-white areas" rule fits this.
- Focus visuals respond in under 100 ms. That is the classic "feels instant" limit ([NN/g, response time limits](https://www.nngroup.com/videos/3-response-time-limits-interaction-design/)). Our target in [D5](../../docs/03-experience-deltas.md#delta-table) matches.
- On low-power TVs, animate only transform and opacity (already in our design-system plan).

*Player on TV*
- Use a two-row transport: the scrub bar on its own row, buttons on a second row. Microsoft recommends this for gamepad and remote navigation.
- Resume automatically. Apple: "Avoid asking people if they want to resume playback" ([Apple HIG, Playing video](https://developer.apple.com/design/human-interface-guidelines/playing-video)). Offer "Start over" as a secondary action instead.
- Provide trick-play thumbnails for scrubbing. Apple suggests a thumbnail track with images 160 px wide.
- Keep in-player panels to "a step or two" and return people to the video fast (Apple).
- When the system asks to play for a specific profile, switch to that profile first (Apple).

### 1.2 Tablet

| Dimension | What the evidence says |
|---|---|
| **Who** | Members, children (a common "kids' device"), curators on the sofa. |
| **Where** | Sofa, bed, kitchen, travel, back seat of a car. |
| **Posture** | Held in two hands, propped on a stand or lap, or lying down. Landscape for watching; either orientation for browsing. |
| **Attention** | Medium. Often a personal screen while the TV plays something else ("second screen"). |
| **Input** | Touch first. Sometimes a keyboard and trackpad (iPad with keyboard, Android desktop mode). Apple Pencil is irrelevant here. |
| **Session** | Medium to long. |
| **Main tasks** | Watch alone, browse to pick something for the TV, act as a big remote, download for travel, admin edits (P5 curator fixing metadata). |
| **Failure modes** | A stretched phone layout (wasted space). A TV layout with focus rings that touch users cannot use. Downloads failing in the background. |
| **Accessibility** | Dynamic Type / font scaling to 200%, screen reader, Switch Control, captions. |

**Design rules (tablet)**
- Use window size classes, not device type. Material breakpoints: compact under 600 dp, medium 600–840 dp, expanded 840–1200 dp, large 1200–1600 dp, extra-large 1600 dp and up ([Android, Window size classes](https://developer.android.com/develop/adaptive-apps/guides/use-window-size-classes)).
- Medium and expanded widths get a navigation rail or sidebar instead of a bottom tab bar.
- At expanded width, use list–detail: library on the left, item details on the right.
- Touch targets at least 44 × 44 pt (Apple) or 48 × 48 dp (Android).
- iPadOS has a keyboard focus system with *focus groups*: Tab moves between areas (sidebar, grid), arrows move within an area ([Apple HIG, Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection)). This is the bridge to the TV focus model. Support it for keyboard users.
- Tablets are the best "kids' device". Child-profile lock and exit PIN matter as much here as on TV.

### 1.3 Phone

| Dimension | What the evidence says |
|---|---|
| **Who** | Everyone, but especially P6 Mobile Commuter, P4 Music Collector, and P2 Family Admin (as a remote control and admin tool). |
| **Where** | On the go: train, bed, queue, gym, car (as a passenger). Also on the sofa as a remote. |
| **Posture** | Hoober observed 49% one-handed, 36% cradled (one hand holds, the other taps), 15% two-handed; thumbs drive about 75% of touches ([Hoober, UXmatters 2013](https://www.uxmatters.com/mt/archives/2013/02/how-do-users-really-hold-mobile-devices.php)). The study is observational, not a controlled experiment. |
| **Attention** | Low and broken. People are interrupted by calls, stations, notifications. |
| **Input** | Touch, gestures, voice, lock-screen and Control Center media controls, headphone buttons. |
| **Connectivity** | Unreliable. Offline is normal, not an error. |
| **Session** | Short browsing; listening can be hours in the background. |
| **Main tasks** | Continue on the go; download tonight, watch tomorrow ([J7](../../docs/02-user-journeys.md#j7--download-for-offline-and-sync-back--m-mobile)); music; cast to the TV; control the TV; approve a TV pairing; quick admin (approve an invite, check "why did it buffer"). |
| **Failure modes** | Silent download failures. Lost offline progress. Player controls out of thumb reach. Rotation resetting the player. Casting state out of sync with the TV. |
| **Accessibility** | Font scaling, screen readers, haptics as feedback, captions on by default when the device's system caption setting is on. |

**Design rules (phone)**
- Put primary actions in the bottom half, within thumb reach. Use a bottom tab bar (4–5 items).
- Portrait for browsing; the player rotates to landscape. Rotation must never restart or lose position.
- Every screen works offline from cache. Show "offline" as a calm state, not an error dialog.
- Treat interruption as normal: save progress on every pause, background, or call.
- Background audio, lock-screen controls and Picture-in-Picture are core features, not extras.
- The phone is the TV's keyboard and remote. Design a dedicated "remote" screen (see §2.4).
- Downloads show storage use, quality, and state (queued, downloading, paused, failed, done) with one-tap retry.

### 1.4 Desktop and laptop (native app)

| Dimension | What the evidence says |
|---|---|
| **Who** | P1 Enthusiast (home-theatre PC), P5 Curator, P2 Admin, P4 Music Collector, students and solo watchers. |
| **Where** | Desk, about 50–70 cm away (the "2-foot experience" in Microsoft's terms). Or a home-theatre PC on the TV, which is a TV surface. |
| **Posture** | Upright, focused, often multitasking. |
| **Input** | Mouse or trackpad with hover; full keyboard; media keys; sometimes a remote or gamepad (home-theatre PC). |
| **Window** | Resizable, can be small, can be on a second monitor, can be full-screen on one monitor while working on another. |
| **Session** | Long for watching and music; long for admin and curation. |
| **Main tasks** | Watch in a window or full-screen; music with bit-perfect output; bulk metadata edits; server admin. |
| **Failure modes** | A TV-like UI with huge type and nothing per screen ("feels like a toy"). No keyboard shortcuts. No refresh-rate switching. Full-screen on the wrong monitor. |
| **Accessibility** | Full keyboard access, visible focus ring, screen readers (VoiceOver, Narrator, NVDA, Orca), OS high-contrast modes, zoom. |

**Design rules (desktop)**
- Use higher density: more rows, smaller cards, side navigation, tables for admin. Same components, denser tokens.
- Hover is allowed as an *enhancement* (preview, quick actions). Nothing may be reachable *only* by hover.
- Keyboard shortcuts follow well-known media conventions: Space = play/pause (Apple calls this an expected interaction on every platform), arrows = seek and volume, F = full screen, M = mute, C = captions, J/L = seek back/forward (YouTube convention, verify for our audience), Esc = leave full screen. Show a shortcuts sheet on "?".
- Support media keys and the OS "now playing" controls.
- A "10-foot mode" for home-theatre PCs is simply the TV design, switched on by setting or when a gamepad/remote is detected.
- Remember window size, position, and monitor per window.

### 1.5 Web browser

| Dimension | What the evidence says |
|---|---|
| **Who** | Guests opening a shared link (P3, R5), admins (P2, P5) managing the server, people on a work or borrowed computer. |
| **Where** | Unknown device, unknown screen, unknown network. |
| **Input** | Unknown: mouse, touch, keyboard, screen reader. |
| **Session** | Short for guests ("watch this one thing"); long for admin. |
| **Main tasks** | Accept an invite; watch; approve a TV pairing code; run setup ([J1](../../docs/02-user-journeys.md#j1--set-up-a-server-for-the-first-time--m)); admin dashboard. |
| **Failure modes** | Browser cannot play the codec, so the server transcodes (the biggest direct-play gap in [D1](../../docs/03-experience-deltas.md#delta-table)). Shared computer left signed in. Links that require an account first. |
| **Accessibility** | WCAG 2.2 AA is the baseline. |

**Design rules (web)**
- Fully responsive across all Material size classes, from phone width to a wide monitor.
- WCAG 2.2 AA, including:
  - 2.5.8 Target Size (Minimum): pointer targets at least 24 × 24 CSS px, or spaced so a 24 px circle around each does not overlap another ([W3C, What's new in WCAG 2.2](https://www.w3.org/WAI/standards-guidelines/wcag/new-in-22/)).
  - 2.4.11 Focus Not Obscured (Minimum): the focused element is never fully hidden by sticky headers, mini-players or cookie bars. This matters for our persistent mini-player.
  - 2.4.13 Focus Appearance is AAA. Meet it anyway, because our TV focus style already exceeds it.
- Invite links open straight to the content and a guest profile. No account wall before the first play.
- "Sign out of this browser" and "this is a shared computer" options for guests.
- Show plainly when the browser cannot play a file directly, and what the server is doing about it.
- The admin console is web-first and can be dense (tables, filters), because admins sit at a desk.

### 1.6 Car (CarPlay, Android Auto, Android Automotive)

| Dimension | What the evidence says |
|---|---|
| **Who** | The driver (audio only) and passengers. |
| **Attention** | The driver's eyes belong on the road. |
| **Input** | Steering-wheel buttons, a car touchscreen or rotary knob, voice. |
| **Main tasks** | Resume audio; pick a playlist, album, audiobook or podcast; skip; like. |
| **Failure modes** | Deep menus, long lists, slow loading, video while driving. |

**Design rules (car)**
- The US guideline for in-car screens: no single glance away from the road of 2 seconds or more, and no more than 12 seconds of total eyes-off-road time per task ([NHTSA Visual-Manual Driver Distraction Guidelines, via US DOT](https://www.transportation.gov/briefing-room/us-dot-releases-guidelines-minimize-vehicle-distractions)). These are voluntary, but platforms build their templates around them.
- We do not design the car screen. CarPlay and Android Auto give us fixed templates. CarPlay audio apps get list and grid templates, a limited number of tabs (reported as 4 for audio, verify against [CPTabBarTemplate](https://developer.apple.com/documentation/carplay/cptabbartemplate)), and a per-car item limit read at runtime (`maximumItemCount`).
- Android for Cars sets a 10-second content-load limit for media apps ([Car app quality](https://developer.android.com/docs/quality-guidelines/car-app-quality)).
- Design implication: the *data* we send must be car-shaped. Short, shallow browse trees (two levels where possible), "Recently played" and "Continue listening" at the top, short titles, and good voice search ("play my audiobook").
- No video in the car while moving. Offer music and audiobooks only.

### 1.7 Wearables and voice (as remote controls)

- **Watch (Apple Watch, Wear OS):** glance-and-tap. Main tasks: play/pause, skip, volume, "what is playing", and controlling playback on phone or TV. The system Now Playing app covers much of this if we publish correct media-session data (verify the current watchOS Now Playing behaviour for third-party apps). A dedicated watch app is low priority.
- **Voice assistants (Siri, Google Assistant, Alexa, Home Assistant Assist):** "Play *Dune* on the living room TV", "pause", "skip intro", "turn on subtitles". The key work is good media intents and titles that are easy to say. Voice search on TV is also the best answer to the text-entry problem (§2.5).
- **Accessibility:** voice and watch control help people with limited hand mobility. Treat them as accessibility features, not novelties.

### 1.8 Casting — sender and receiver

Casting splits one experience across two devices. The phone (sender) holds the controls. The TV (receiver) shows the video.

**Design rules (from the [Google Cast design checklist](https://developers.google.com/cast/docs/design_checklist))**
- Show the Cast button wherever casting is possible, in the same place on every screen.
- When casting, show a **mini controller** near the bottom of the sender app that stays visible while browsing.
- Provide an **expanded controller** that shows the title or artwork. Tapping the mini controller opens it.
- The sender must always be able to control the receiver. Sender and receiver must stay in sync even when someone changes playback from another device.
- On Android, show a media notification and lock-screen controls (Android only; iOS has no equivalent hook in the Cast SDK).
- The receiver needs an idle screen and must look good with no sender attached (verify the exact receiver idle rules on the receiver checklist pages).

**Our twist:** between our own apps, "Play on Living Room TV" should not use Cast at all. It should hand the session to our TV app, which then plays with its full engine ([J13](../../docs/02-user-journeys.md#j13--hand-off-or-cast-between-devices--s)). The phone then becomes a remote. Cast and AirPlay are fallbacks for TVs without our app.

### 1.9 visionOS (short)

- Seated or reclining, alone, headset on. Sessions shorter than TV because of comfort and battery (verify typical session length).
- Input is eyes plus a pinch. Apple asks for 60 × 60 pt hit regions, and item centres at least 60 pt apart or 16 pt margin around each ([Apple HIG, Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons); [Eyes](https://developer.apple.com/design/human-interface-guidelines/eyes)).
- Do not launch people into a fully immersive video without warning ([Apple HIG, Playing video](https://developer.apple.com/design/human-interface-guidelines/playing-video)).
- The TV layout is closer to visionOS than the phone layout: big targets, focus by looking, a cinema-style player. Reuse TV components with visionOS materials.

---

## Part 2 — Cross-surface patterns

### 2.1 Who is watching: profiles on shared devices

**Evidence**
- Apple TV supports several user profiles. Switching changes Up Next, recommendations and settings. Only one user is active at a time. Switching is in Control Center ([Apple TV User Guide](https://support.apple.com/guide/tv/switch-the-active-user-profile-atvb07c60378/tvos)).
- Apple's tvOS guidance: make sign-in "easy and infrequent", and switch profiles automatically when the viewer changes ([Apple HIG, Designing for tvOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-tvos)).
- Third-party developers reported that tvOS 26.4 broke the app-side signal for user switching, with reports that it persists in tvOS 27 ([Firecore forum](https://community.firecore.com/t/user-switching-still-broken-on-tvos-27/60764)) (verify). Do not depend only on the system signal.
- Google TV has its own profiles and kids profiles. Exiting a kids profile needs the adult's PIN or password. Third-party apps must be opted in by the parent ([Google TV Help](https://support.google.com/googletv/answer/10070481)).

**Recommended pattern**
1. On TV launch, show the last profile's home *immediately*, with a small, focusable profile avatar at the top.
2. If the platform reports a user (Apple TV, Google TV), map that system user to our profile and switch silently.
3. Optional "Ask who's watching on launch" setting per device, for busy households. Default off for single-member homes, on for homes with 3+ profiles (verify with testing).
4. Profile switching is one press from the home screen and from the player's info panel.
5. Child profiles never show the profile picker's adult avatars without a PIN gate. Leaving a child profile always needs a PIN.
6. Each profile can have a short PIN. Never a full password on a TV.

### 2.2 Pairing and sign-in on TVs

**Evidence**
- Remote typing is slow (§2.5), so all major services avoid it.
- Netflix: scan a QR code with the phone camera, or enter a code at a short web address ([Netflix Help](https://help.netflix.com/en/node/100591) (verify URL)).
- Plex: a code entered at plex.tv/link. Users have asked for a QR code on that screen for years ([Plex forum](https://forums.plex.tv/t/qr-code-on-link-screen/198676)).
- Jellyfin Quick Connect: the TV shows a 6-character code that a signed-in device approves. The admin must enable it first, which is a common reason it "doesn't work" ([Jellywatch guide](https://jellywatch.app/doc/android-tv/tv-connecting-server)).
- Apple TV: "Sign in with Apple Device" sends a prompt to a nearby iPhone (tvOS 15+). The Continuity Keyboard puts a typing notification on the iPhone whenever a text field is focused ([Apple TV User Guide](https://support.apple.com/guide/tv/atvb827791d6/tvos)).
- The standard behind TV codes is the OAuth Device Authorization Grant ([RFC 8628](https://www.rfc-editor.org/rfc/rfc8628)). It defines a short user code, a short web address to type, and an optional "complete" address with the code built in, which is what a QR code encodes. When using a QR code, the person should still confirm the code matches the one on the TV.

**Recommended pattern ([J3](../../docs/02-user-journeys.md#j3--pair-a-tv-or-new-device--m))**
1. **Local first.** The TV finds servers on the home network automatically. A signed-in phone or the admin console gets a prompt: "Living Room TV wants to join. Allow?" No code needed.
2. **QR + short code** as the universal fallback. QR opens our approval page with the code filled in; the person confirms the code matches.
3. **Platform shortcuts** where they exist: Sign in with Apple Device; Android TV's phone sign-in prompts (verify current Google API).
4. **Device as role R7:** "unattended" TVs (kiosk, kids' room) bind to a profile with a revocable device token.
5. **Never** require a cloud account to pair a TV on the home network ([D10](../../docs/03-experience-deltas.md#delta-table)).
6. Codes are short, avoid look-alike characters (0/O, 1/I/L), and show a visible countdown and "new code" action.

### 2.3 Continue watching and handoff

- Continue Watching is the first row on every surface, in the same order everywhere. It is the main "trust" signal for P3 ([D8](../../docs/03-experience-deltas.md#delta-table)).
- Resume automatically; offer "Start over" second (Apple's guidance on resume).
- Show progress on the artwork (a thin bar) and the time left in words ("38 min left").
- Handoff: on any device, a "Playing on Bedroom iPad — continue here?" banner appears when the same profile opens the app within a short time window (verify ideal window in testing). Target < 3 s ([J13](../../docs/02-user-journeys.md#j13--hand-off-or-cast-between-devices--s)).
- Let people remove items from Continue Watching. Mixed viewers on one profile pollute it.

### 2.4 The phone as a remote

- When our TV app is on the same network and the same profile, the phone shows a persistent "Living Room TV" control bar (the same idea as the Cast mini controller).
- The remote screen has: a large touch area for swipes and taps (like the Siri Remote), play/pause, ±10 s, audio and subtitle pickers, volume (if the TV allows), and a **keyboard** field that types into whatever TV text field has focus.
- The phone can also *browse* and send a title to the TV. This is often faster than browsing on the TV.
- Remote control needs fast feedback. Aim for under 100 ms from tap to TV focus move on the home network (NN/g's "instant" limit).

### 2.5 Search and text entry on TV

**Evidence**
- On-screen keyboards with a remote average about 5.8 words per minute ([SpeeG2, ICMI 2013](https://wise.vub.ac.be/publication/speeg2-speech-and-gesture-based-interface-efficient-controller-free-text-entry)).
- With an infrared remote, people reached about 9 words per minute only after about 100 minutes of practice (EuroiTV 2012, cited in the same research summary; verify).
- Earlier studies found people prefer a physical keyboard to arrows plus an on-screen keyboard ([Journal of Usability Studies, 2016](https://uxpajournal.org/wp-content/uploads/sites/7/pdf/JUS_Choi_May2016.pdf)).
- Microsoft: open the on-screen keyboard immediately when search opens; full-screen search works better on TV.

**Recommended pattern ([J14](../../docs/02-user-journeys.md#j14--search-everything-including-by-voice-on-tv--s))**
1. Voice first where the remote has a microphone.
2. Opening search focuses the keyboard at once. Results update after every letter (instant results from the local index, target < 150 ms).
3. Use the platform keyboard on Apple TV and Android TV, so phone keyboard handoff and dictation work.
4. Show "recent searches" and "popular in your library" before any typing.
5. Typo-tolerant and initials-tolerant search ("lotr" finds *The Lord of the Rings*).
6. Never ask for passwords, server addresses or email on a TV keyboard if any other route exists.

### 2.6 Parental controls in shared rooms

- The risk on TV is not only the child's profile. It is an adult's profile left open in a shared room, with mature artwork on the home screen.
- Child profiles: a rating ceiling, an allowed-library list, time limits, and bedtime ([J10](../../docs/02-user-journeys.md#j10--set-up-and-use-a-child-profile--s)). Search and artwork both obey the ceiling.
- PIN to leave a child profile, to change its settings, and to play anything above the ceiling (Google TV uses the same idea).
- Optional "hide mature artwork on the home screen" for adult profiles on shared TVs.
- Parents manage child profiles mostly from the phone, not the TV.

### 2.7 Playback controls — per-platform conventions

| Control | TV (all) | Apple TV specifics | Phone/tablet | Desktop/web |
|---|---|---|---|---|
| Play/pause | OK or Play/Pause | Play/Pause always toggles | Tap centre | Space, click on video |
| Seek | Left/right in ±10 s steps; hold to speed up | Press, then swipe to scrub; thumbnails | Double-tap sides ±10 s; drag the bar | Arrow keys; drag; hover preview |
| Show controls | Any press; hide after ~5 s idle (verify) | Swipe down for info panel | Tap | Mouse move |
| Skip intro / credits | A focused button that takes focus when it appears, for a few seconds | Same | Button bottom right | Button + key (verify a convention) |
| Next episode | Countdown card at credits; Back cancels | Same | Same | Same |
| Audio / subtitles | One press from the player | Info panel tab | One tap | Button + key C |
| Chapters | In the scrub bar (marks) and a chapter list | Info panel | Bottom sheet | Side panel |

Rules:
- "Skip intro" is the one case where we *move focus for the user*: it appears and is focused, so one OK press skips. It must not steal focus while someone is mid-scrub. This is an explicit, tested exception to "never move focus".
- Never respond to accidental touch-surface taps during playback on Apple TV.
- The FCC now requires caption *display settings* to be "readily accessible" on covered devices, judged on proximity, discoverability, previewability, and consistency and persistence ([FCC Third Report and Order 24-79; Wiley summary](https://www.wiley.law/alert-Readily-Accessible-Closed-Captioning-Requirements-Take-Effect-on-September-16-2024)). Whether our apps are "covered apparatus" is a legal question (verify). Design to it anyway: caption style settings one step from the player, with a live preview, remembered per profile.

### 2.8 Onboarding when the server is missing or unreachable

Most competitor apps show a blank screen or "Unable to connect". The TV is often the first device a family member opens.

| Situation | What the app shows |
|---|---|
| No server found, first launch | "Let's find your library." Scans the home network. Offers QR: "Set up a server on a computer" and "I have one, add it." |
| Server found but not approved | "Waiting for approval from [admin name]." Sends a push to admins. Shows a QR fallback. |
| Server was known, now unreachable at home | Cached home screen stays visible (greyed play buttons). Plain message: "Can't reach *Home Server*. It may be off or asleep." Actions: Retry, Wake (if Wake-on-LAN is set up), Use downloaded items. |
| Away from home, remote access off | "This server is only available at home." Admin sees the one-step fix. |
| Away from home, remote fails | Explain which step failed (direct, tunnel, relay) in one sentence. Members see "Ask [admin] to check remote access"; admins see the fix. |

Rules: never lose the cached library just because the server is offline; never show a technical error code first; always give one next action.

---

## Part 3 — Server-owner context

### 3.1 Who sets up a home server

| Persona | Typical hardware | Skill | What they need from setup |
|---|---|---|---|
| **P2 Family Admin** | Old Windows PC, Mac mini, a Synology or QNAP NAS bought "for photos" | Moderate; follows a guide | A wizard, defaults that work, "it works" confirmation, no networking jargon |
| **P1 Enthusiast** | Mini PC with Intel graphics, Nvidia Shield as client, NAS for storage | High on AV, moderate on Linux | Hardware transcode that just works, direct-play proof, codec details |
| **P5 Curator / data hoarder** | Unraid, TrueNAS, Proxmox, Docker Compose with the *arr stack | High | Docker image with clear variables, API tokens, logs, file-naming rules |
| **Newcomer switching from Plex** | Whatever ran Plex | Mixed | Import of users, watch history and libraries ([D18](../../docs/03-experience-deltas.md#delta-table)) |

**Where it runs:** NAS package or Docker container (most common for power users), Windows or macOS installer (most common for families), Linux packages, Docker on a mini PC.

### 3.2 Common failure points

| Failure | What happens | Evidence | Design response |
|---|---|---|---|
| **CGNAT / double NAT** (the internet provider shares one public address among many homes, so incoming connections are blocked) | Remote access flips between "available" and "not available outside your network" | [Plex forum, CGNAT thread](https://forums.plex.tv/t/help-with-plex-server-behind-cgnat/932023) | Detect CGNAT automatically (compare router address and public address). Skip port-forward advice and go straight to tunnel or relay. Say it in one sentence. |
| **Relay too slow** | Plex Relay caps streams at 2 Mbps, so remote video is transcoded down | [Plex support, Relay](https://support.plex.tv/articles/216766168-accessing-a-server-through-relay/) | Prefer a peer-to-peer tunnel; show the real expected quality before a guest presses play. |
| **Port forwarding** | Router menus differ; UPnP (automatic port opening) is often off | Plex/Jellyfin forums | Try UPnP and NAT-PMP automatically; test from outside; only then show router-specific help. |
| **Hardware transcode permissions in Docker** | `/dev/dri/renderD128: Permission denied`; works until restart; people resort to `chmod 777` | [Jellyfin forum, render group](https://forum.jellyfin.org/t-solved-transcoding-fails-in-docker-image-due-to-missing-render-group) | Server self-test on first run: "GPU found, but the container can't use it. Add this line to your compose file:" plus the exact `group_add` value detected. |
| **Folder permissions on NAS** | Container user (PUID/PGID) does not match the shared folder owner, so libraries look empty | [Jellyfin forum, Synology guide](https://forum.jellyfin.org/t-guide-running-jellyfin-in-synology-s-dsm-7-using-docker-compose) | When a folder is empty or unreadable, say so: "I can see this folder but not read its files," with the user ID that needs access. |
| **Claim/link timing** | Plex claim tokens expire within about 4–5 minutes, so slow Docker setups fail to link | [Plex Docker image](https://hub.docker.com/r/plexinc/pms-docker/) | Claim on the server's own local page; no time-limited token pasted into config. |
| **File naming and metadata matching** | Wrong movie or episode, anime order wrong | [niche-players research, §11](../competitive/niche-players-and-pain-points.md) | Match preview before apply, field locks, "Fix match" in three actions ([J2](../../docs/02-user-journeys.md#j2--fix-wrong-metadata-or-artwork--s)). |
| **Scans block the UI** | Nothing to see for an hour | [D13](../../docs/03-experience-deltas.md#delta-table) | Items appear live during scans. |

### 3.3 What best-in-class setup looks like

- **Home Assistant:** opens at a friendly local address (`homeassistant.local`). Steps: create the owner account (or restore a backup), set home location with one-tap detect, choose analytics (off by default), review *automatically discovered* devices, finish ([Home Assistant onboarding](https://www.home-assistant.io/getting-started/onboarding/)). Lessons for us: restore is offered as step one, privacy defaults are off, and discovery shows value before any configuration.
- **Channels DVR:** web admin on a fixed local port (`:8089`). It finds HDHomeRun tuners automatically; the user only picks a country and postcode ([Channels quick guide](https://getchannels.com/docs/channels-dvr-server/quick-guide/installation-setup/)). Lesson: detect hardware, ask only for what cannot be detected. A known gap: auto-added devices are hard to remove, so always pair "auto-add" with "remove".
- **Tailscale (with Home Assistant):** remote access without port forwarding; a private address under `*.ts.net`. Guides warn people *not* to use "Funnel" (public exposure) when "Serve" (private) is what they want ([Tailscale + Home Assistant guide](https://natchecker.com/blog/tailscale-home-assistant)). Lesson: make the private option the default and the public option explicit and scary.
- **Plex:** the best-known first-run wizard, but it requires a cloud account to claim the server. Lesson: copy the wizard's simplicity, drop the forced account.
- **Synology Package Center:** one-click install for families, but Docker routes push people into PUID/PGID and folder permissions. Lesson: ship a NAS package that sets permissions itself; keep Docker for power users with a self-test.

**Our setup bar ([J1](../../docs/02-user-journeys.md#j1--set-up-a-server-for-the-first-time--m)):** first play on a TV in under 10 minutes, no cloud account. Concretely: local setup page + QR to continue on phone; folder type detection; live scan; a hardware transcode self-test; a remote-access test that names the path (direct, tunnel, relay) and its expected quality; then "Install on your TV" with a pairing QR.

### 3.4 Recurring admin and curator tasks

| Task | Role | Frequency | Best surface |
|---|---|---|---|
| Approve a new device or invite | Owner/Admin | Weekly | Phone push → one tap |
| Answer "why did it buffer?" ([J12](../../docs/02-user-journeys.md#j12--why-did-that-buffer-diagnose-playback--m)) | Admin | Weekly | Phone or web: session timeline |
| Fix a wrong match or artwork | Curator | Weekly | Desktop/web (bulk); tablet (single) |
| Add a library or folder | Admin | Monthly | Web |
| Check health (disk, updates, remote access) | Admin | Monthly, or when alerted | Phone notification → web |
| Manage users, limits, child profiles | Admin/Parent | Monthly | Phone or web |
| Update the server | Owner | Monthly | Web, with automatic option |
| Back up and restore ([J16](../../docs/02-user-journeys.md#j16--move-back-up-or-recover-a-server--s)) | Owner | Rarely, but critical | Web |

Admin work almost never belongs on the TV. The TV shows only: "approve this device" (if the admin is the one holding the remote), and a calm health notice that points to the phone.

---

## Part 4 — TV-first golden rules and porting

### 4.1 TV-first golden rules

These should anchor the experience plan. Each is backed by the platform evidence above.

1. **One focus, always visible, never lost.** Exactly one item is focused; you can see it from 3 m; it never lands on nothing.
2. **Four arrows, OK and Back do everything.** Every feature works with a basic D-pad. Pointer, touch, voice and phone are extras.
3. **Back goes up, and eventually out.** No exit dialogs, no loops, no splash screens in the back stack.
4. **Read from the sofa.** Body ≥ 28 px, nothing under 24 px at 1080p; essential content inside a 5% safe margin (title-safe 10% on Roku).
5. **Phone-level density.** About as much information as a phone screen. ≤ 6 clicks from edge to edge.
6. **Play is the shortest path.** Continue Watching first; resume without asking; one press to play from details.
7. **Never type on the TV.** Pair, sign in and set up with a phone, QR or local approval. Voice or instant search for finding things.
8. **The room is shared.** Profiles are one press away; child profiles are locked; mature artwork can be hidden.
9. **Instant feedback.** Focus moves in under 100 ms; home in under 1.5 s from cache; nothing waits on the network to respond to a key press.
10. **Calm player.** Two-row controls, short panels, captions and audio one press away, skip intro as the only allowed focus jump.
11. **Explain in one sentence.** Every error and every degraded stream says what happened and the next step, in plain words.
12. **Accessible from across the room.** Screen-reader support with position ("4 of 20"), caption styling with preview, reduced motion, high-contrast focus.

### 4.2 Tensions when porting TV-first design to other surfaces

| Tension | TV behaviour | Problem elsewhere | Recommended resolution |
|---|---|---|---|
| **Density** | Few, large items | Wastes space on desktop and tablet; feels like a toy | Same components and order; density tokens per size class (fewer pixels per card, more rows). Content model stays identical. |
| **Focus vs touch** | Focus state drives everything; focused item shows extra info | Touch has no focus; extra info is never seen | Move "focus-only" info into the card itself or the details screen. Never hide needed information behind focus. |
| **Focus vs hover** | Focus = highlight | Hover is not the same as focus (keyboard users need focus, mouse users get hover) | On desktop/web: hover gives a light preview; keyboard focus uses the same TV focus style (thinner ring). Both must exist. |
| **Selection gesture** | Focus, then press OK | Touch selects on tap; a second "press" step is wrong | Tap = select. Long-press or right-click = the TV context menu (same items). |
| **Back button** | Hardware Back | iOS has no Back button; web has browser Back | Map TV "Back goes to parent" to the platform: iOS nav bar back and edge swipe; Android system back; browser history on web. Keep the same hierarchy so "parent" means the same thing. |
| **Keyboard shortcuts** | None (remote) | Desktop power users expect them | Add shortcuts on desktop/web as a layer; never require them. Same verbs as the TV remote (Space = OK/play, Esc = Back). |
| **Rows (horizontal rails)** | Natural with left/right | Horizontal scroll is awkward with a mouse; hard to discover on desktop | Rails on phone and TV; on desktop add arrow buttons on hover and a "See all" grid; on wide screens show more cards per row. |
| **Motion and scale-on-focus** | Scale 1.05–1.10, glow | Distracting at desk distance; jitter in dense grids | Smaller scale (or none) on desktop; respect reduced-motion everywhere. |
| **Auto-hide controls** | Hide after a few seconds | Touch users may not know how to bring them back | Tap reveals; same hide timing; captions and audio pickers never hidden behind more than one tap. |
| **Shared vs personal** | Profile picker, child lock | Phones are personal; asking "who's watching" is annoying | Phones skip profile picking (device owner); profile switching lives in settings. Child-locked tablets keep the TV behaviour. |
| **Typing** | Avoid | Phones and desktops type well | Allow typed search, server addresses and admin forms on phone/desktop. Use the phone to type *for* the TV. |
| **Admin** | Hidden | Admins want power | Watch surface identical everywhere; manage surface exists only on web, desktop, tablet and phone. |

### 4.3 Per-surface variance summary

| Surface | Keep from TV | Change on purpose |
|---|---|---|
| Tablet | Rails, details, player, words, Continue Watching | Touch; side rail at medium width; list–detail; kids' mode as on TV |
| Phone | Content order, words, player features | Bottom tabs; thumb-zone actions; offline-first; remote control screen; no profile picker |
| Desktop | Content model, words, player | Density; hover; shortcuts; windows and monitors; 10-foot mode = TV design |
| Web | Same as desktop | Unknown device; guest links; WCAG 2.2 AA; admin console |
| Car | Continue listening, words | Platform templates only; shallow trees; audio only |
| Watch / voice | Verbs (play, pause, skip, subtitles) | No browsing; intents and Now Playing |
| Cast | Player behaviour | Controls on phone; mini and expanded controllers; sync both ways |
| visionOS | TV components and big targets | Eye + pinch; 60 pt targets; no surprise immersion |

---

## Accessibility and regulation notes

- **WCAG 2.2 AA** is the baseline for web and the reference for apps ([W3C](https://www.w3.org/WAI/standards-guidelines/wcag/new-in-22/)).
- **European Accessibility Act (EAA):** applied from 28 June 2025. It covers "services providing access to audiovisual media services", which commentators read as including streaming platforms and programme guides ([Taylor Wessing](https://www.taylorwessing.com/en/interface/2025/media-hot-topics-2025/access-to-audiovisual-media-services-under-the-european-accessibility-act)). Whether a self-hosted player (no content of ours) is in scope is unclear (verify with legal). Designing to it costs little.
- **US CVAA (21st Century Communications and Video Accessibility Act):** FCC rules require accessible user interfaces and readily accessible caption settings on covered video devices. The caption-settings rule took effect 16 September 2024; its compliance date was to be announced separately (verify the date and whether apps count as covered apparatus) ([Federal Register 2024-17479](https://govinfo.gov/content/pkg/FR-2024-08-15/pdf/2024-17479.pdf)).
- **TV screen readers:** every TV platform has one. Announce label, position and state on focus. Test on real hardware, not emulators.

## Open questions for the experience plan

1. Left-aligned "focus column" or centred focus for rails? (Already in the TV spike in [plans/07-design-system.md §14](../../plans/07-design-system.md#14-tv-focus-and-selection-spec-summary).)
2. Top navigation or a left drawer on TV? Google supports both; Apple's tvOS apps mostly use a top tab bar. Pick one per platform or one everywhere?
3. Default for "Ask who's watching on launch": by household size, or always off?
4. How long should "Continue here?" handoff banners stay valid?
5. Which TV platforms need the on-screen Back/Exit button (Samsung), and how do we hide it on others?
6. Are we "covered apparatus" under the CVAA and in scope of the EAA? Needs legal review.

## Sources

Platform guides
- Apple HIG: [Designing for tvOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-tvos), [Layout](https://developer.apple.com/design/human-interface-guidelines/layout), [Typography](https://developer.apple.com/design/human-interface-guidelines/typography), [Focus and selection](https://developer.apple.com/design/human-interface-guidelines/focus-and-selection), [Remotes](https://developer.apple.com/design/human-interface-guidelines/remotes), [Playing video](https://developer.apple.com/design/human-interface-guidelines/playing-video), [Buttons](https://developer.apple.com/design/human-interface-guidelines/buttons), [Eyes](https://developer.apple.com/design/human-interface-guidelines/eyes), [Designing for visionOS](https://developer.apple.com/design/human-interface-guidelines/designing-for-visionos)
- Android TV: [Design for TV](https://developer.android.com/design/ui/tv/guides/foundations/design-for-tv), [Layouts](https://developer.android.com/design/ui/tv/guides/styles/layouts), [Typography](https://developer.android.com/design/ui/tv/guides/styles/typography), [Focus system](https://developer.android.com/design/ui/tv/guides/styles/focus-system), [Navigation on TV](https://developer.android.com/design/ui/tv/guides/foundations/navigation-on-tv)
- Android: [Window size classes](https://developer.android.com/develop/adaptive-apps/guides/use-window-size-classes), [Car app quality](https://developer.android.com/docs/quality-guidelines/car-app-quality)
- Microsoft: [Designing for Xbox and TV](https://learn.microsoft.com/en-us/windows/apps/design/devices/designing-for-tv)
- Roku: [Streaming Store graphics (safe zones)](https://developer.roku.com/dev/docs/graphics)
- LG: [webOS Magic Remote](https://webostv.developer.lge.com/develop/guides/magic-remote)
- Samsung: [Smart TV UX checklist](https://developer.samsung.com/smarttv/design/ux-checklist.html), [Design principles](https://developer.samsung.com/tv/design/design-principles) (verify contents)
- Google Cast: [Design checklist](https://developers.google.com/cast/docs/design_checklist)
- Apple CarPlay: [CPTabBarTemplate](https://developer.apple.com/documentation/carplay/cptabbartemplate), [CPListTemplate](https://developer.apple.com/documentation/carplay/cplisttemplate)

Standards and regulation
- [W3C, What's new in WCAG 2.2](https://www.w3.org/WAI/standards-guidelines/wcag/new-in-22/)
- [RFC 8628, OAuth 2.0 Device Authorization Grant](https://www.rfc-editor.org/rfc/rfc8628)
- [US DOT/NHTSA driver distraction guidelines](https://www.transportation.gov/briefing-room/us-dot-releases-guidelines-minimize-vehicle-distractions)
- [FCC caption display settings, Federal Register](https://govinfo.gov/content/pkg/FR-2024-08-15/pdf/2024-17479.pdf); [Wiley summary](https://www.wiley.law/alert-Readily-Accessible-Closed-Captioning-Requirements-Take-Effect-on-September-16-2024)
- [Taylor Wessing on the EAA and audiovisual services](https://www.taylorwessing.com/en/interface/2025/media-hot-topics-2025/access-to-audiovisual-media-services-under-the-european-accessibility-act)

Research
- [NN/g, 3 response-time limits](https://www.nngroup.com/videos/3-response-time-limits-interaction-design/)
- [Hoober, How do users really hold mobile devices (UXmatters, 2013)](https://www.uxmatters.com/mt/archives/2013/02/how-do-users-really-hold-mobile-devices.php)
- [SpeeG2 text entry (ICMI 2013)](https://wise.vub.ac.be/publication/speeg2-speech-and-gesture-based-interface-efficient-controller-free-text-entry); [Choi, Journal of Usability Studies 2016](https://uxpajournal.org/wp-content/uploads/sites/7/pdf/JUS_Choi_May2016.pdf); [IBM TNT keypad text input](https://research.ibm.com/publications/tnt-a-numeric-keypad-based-text-input-method)
- Co-viewing: [MediaPost on GfK MRI](https://www.mediapost.com/publications/article/330553/tv-co-viewing-climbs-comprises-48-of-all-tv-time.html); [Advanced Television, 2020](https://www.advanced-television.com/2020/12/03/report-family-co-viewing-here-to-stay/); [Oregon State, 2009](https://news.oregonstate.edu/news/new-study-battle-over-remote-control-reflects-gender-differences)

Products and communities
- Apple TV User Guide: [switch profiles](https://support.apple.com/guide/tv/switch-the-active-user-profile-atvb07c60378/tvos), [iPhone keyboard](https://support.apple.com/guide/tv/atvb827791d6/tvos); [Firecore forum on tvOS user switching](https://community.firecore.com/t/user-switching-still-broken-on-tvos-27/60764)
- [Google TV kids profiles help](https://support.google.com/googletv/answer/10070481)
- Plex: [Relay](https://support.plex.tv/articles/216766168-accessing-a-server-through-relay/), [Docker image](https://hub.docker.com/r/plexinc/pms-docker/), [CGNAT thread](https://forums.plex.tv/t/help-with-plex-server-behind-cgnat/932023), [QR request](https://forums.plex.tv/t/qr-code-on-link-screen/198676)
- Jellyfin: [render group in Docker](https://forum.jellyfin.org/t-solved-transcoding-fails-in-docker-image-due-to-missing-render-group), [Synology DSM 7 guide](https://forum.jellyfin.org/t-guide-running-jellyfin-in-synology-s-dsm-7-using-docker-compose), [Quick Connect guide (third party)](https://jellywatch.app/doc/android-tv/tv-connecting-server)
- [Home Assistant onboarding](https://www.home-assistant.io/getting-started/onboarding/); [Channels DVR setup](https://getchannels.com/docs/channels-dvr-server/quick-guide/installation-setup/); [Tailscale + Home Assistant guide](https://natchecker.com/blog/tailscale-home-assistant)
