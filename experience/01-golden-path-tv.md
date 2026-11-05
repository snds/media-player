# Golden path on TV (GP-1 … GP-10)

_Status: experience plan, part A. Documents only; nothing is built. Date: 2026-10-29._
_Read with: [00-experience-plan.md](00-experience-plan.md) (principles and tiers), [02-context-of-use-and-design-considerations.md](02-context-of-use-and-design-considerations.md) (rules per surface class), [03-surface-variances.md](03-surface-variances.md) (what changes on each surface)._

## The answer first

The golden path is one evening in a shared living room.
Someone picks up the remote, sees their own Continue Watching row in about a second, presses OK twice, and the film starts with the right picture and sound, with no questions asked.
Everything on this page serves that moment.

Four rules carry most of the weight:

1. **Arrows, OK and Back do everything.** Voice, pointer, touch and the phone are extras ([context-of-use §4.1](../research/surfaces/context-of-use.md#41-tv-first-golden-rules)).
2. **Nothing blocks play.** We resume without asking, choose the best version, the best tracks and the best display mode for this TV, and explain changes afterwards, not before.
3. **The room is shared.** The right profile is active, one press can change it, and a child cannot reach adult content or artwork.
4. **Every failure has one sentence and one next action.** No error codes first.

The reference device is a mid-range 2021–2024 TV setup: an Apple TV 4K (2nd gen or later), a Google TV device, a Fire TV stick, or an LG/Samsung TV app.
Where these differ, the difference is listed in [03-surface-variances.md](03-surface-variances.md), not here.

---

## Cross-cutting definitions

These apply to every step below. A designer should treat them as fixed inputs to wireframes.

### Canvas and type

- Design canvas: 1920 × 1080 px. Keep focused items and all text inside a 5% safe margin (96 px left/right, 54 px top/bottom). Artwork and rows may bleed to the edge ([context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface); [plans/07 §5](../plans/07-design-system.md#5-foundations)).
- Type: body 28–32 px, titles 48–72 px, nothing under 24 px ([DS-022](../backlog/design-system.md)). Medium weight for body.
- Two to three rows visible on Home. Leave room for a focused card to grow 1.05–1.10× without covering its neighbour.
- Dark theme only on TV. No large pure-white areas.

### Default focus (where focus lands)

Focus is never on nothing. When a screen opens for the first time, focus goes to the item most likely to be pressed next. When you come back to a screen, focus returns to the item you last had.

| Screen | First entry | On return |
|---|---|---|
| Home | First card in Continue Watching. If empty: first card in Next Up. If both empty: first card of the first library row. Brand-new library: the "Browse your libraries" card. | Last focused card in its row |
| Navigation (tab bar or drawer) | The current destination | — |
| Library grid | First item, or the item you last opened | Last focused item |
| Title page (movie) | Primary button: **Resume** (with time left) or **Play** | Primary button |
| Title page (series) | Primary button: **Resume S2 E4** or **Play S2 E5** (next unwatched) | Primary button |
| Episode list | Next unwatched episode | Last focused episode |
| Search | Voice hint if the remote has a mic; otherwise the first key of the keyboard | The query field with the last query kept |
| Player, controls showing | The scrub bar (row 1) | Same |
| Audio & subtitles panel | The track now in use | — |
| Up next card | **Play now** | — |
| Skip intro | The **Skip intro** button (the one allowed focus jump, see GP-8) | — |
| Profile picker | The last active profile | — |
| PIN entry | First digit | — |
| Any error or notice | Its one next action (for example **Try again**) | — |

### Back behaviour

Back goes to the *parent* screen, which is not always the previous one. Repeated Back always reaches the system home. There is never an "Are you sure you want to exit?" dialog, and splash screens are never in the back stack ([context-of-use §1.1 Back](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)).

| Where you are | First Back | Next Back |
|---|---|---|
| Player, controls hidden | Stop, save position, return to the screen that started playback with focus on that item | — |
| Player, controls showing | Hide the controls (playback continues) | Stop (as above) |
| Player, scrubbing | Cancel the scrub and jump back to where you were | Hide controls |
| Player, a panel open | Close the panel | Hide controls |
| Up next countdown | Cancel the countdown and keep watching the credits | Stop |
| A row, focus past the first card | Jump to the first card of that row | Move focus to the navigation |
| Navigation, on Home | Leave the app to the system home | — |
| Title page, episode list, library, search | Go to the screen that opened it | … up to Home |
| Opened from a deep link (Top Shelf, launcher row, voice) | Title page of that item | Home, then system home |
| Child profile Home | Leave the app (the next launch is still the child profile) | — |

Platform notes (details in [03 §Per-surface](03-surface-variances.md#per-surface-notes)):
- webOS 6+ shows its own exit popup when an app calls `webOS.platformBack()` ([smart-tv §2.4](../research/surfaces/smart-tv.md#24-input--context)). That is the platform's dialog, not ours, and is allowed.
- Samsung remotes have Return *and* Exit. Exit always leaves the app. Samsung may also want visible on-screen Return/Exit controls (verify).

### Remote mapping (D-pad baseline)

| Key | Browsing | Player, controls hidden | Player, controls showing |
|---|---|---|---|
| Arrows | Move focus | Left/Right: seek −10/+10 s with a slim progress bar. Up/Down: show controls | Move focus between the two control rows |
| OK | Open / select | Pause and show controls | Activate the focused control |
| Hold OK or Menu/Options key | Context menu (Mark watched, Remove from Continue Watching, Go to show, Versions) | — | — |
| Hold Left/Right | Fast scroll in long rows | Scrub with thumbnails, speeding up the longer you hold | Same |
| Play/Pause | Play the focused item | Always toggles | Always toggles |
| Back | See table above | | |
| Voice / mic | Opens search with listening on | "Skip intro", "turn on subtitles", "pause" where the platform passes intents | Same |

On Apple TV, a light *tap* on the clickpad during playback does nothing. Only a *press* acts. People tap by accident when they pick up or pass the remote ([context-of-use §1.1 Remote specifics](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)).

### Copy tone

- Plain words, sentence case, short. One idea per sentence.
- Say what happened, then the one next step. No error codes in the first line; a code may appear in small text under "Details".
- No blame. "Can't reach Home Server" — not "You are offline" or "Invalid server".
- Name people and devices: "Waiting for Sam to approve", "Playing on Sam's iPhone".
- Technical words live only in the stream details panel, which is for enthusiasts (P1).
- Every string is a shared key in the core (`strings/i18n`), so every surface uses the same words ([00 §Invariants](00-experience-plan.md#experience-invariants)).

### Timing budgets (TV)

| Measure | Golden target | Ceiling by device class | Source |
|---|---|---|---|
| Launch to **playable Home** (Continue Watching drawn from cache and focusable) | ≤ 1.5 s | Apple TV ≤ 1.2 s; good Android TV ≤ 1.2 s; cheap Android/Fire OS ≤ 2.0 s; TV web 2021 sets ≤ 2.5 s warm, ≤ 4.0 s cold | [D5](../docs/03-experience-deltas.md#delta-table); [plans/05 §5.9](../plans/05-apple.md); [plans/06 §5.8](../plans/06-android.md); [plans/03 §4.7](../plans/03-web-and-tv-web.md) |
| Focus moves after a key press | ≤ 100 ms p95 | ≤ 60 ms on good Android TV | [plans/07 §14](../plans/07-design-system.md#14-tv-focus-and-selection-spec-summary) |
| Title page shown from Home | ≤ 300 ms from cache (assumption) | ≤ 800 ms on TV web 2021 (assumption) | — |
| Search: first results after a letter | ≤ 150 ms (local index) | — | [J14](../docs/02-user-journeys.md#j14--search-everything-including-by-voice-on-tv--s) |
| Pairing, end to end | ≤ 60 s | Local approval path ≤ 20 s (assumption) | [J3](../docs/02-user-journeys.md#j3--pair-a-tv-or-new-device--m) |
| Press Play to **first frame**, LAN direct play | ≤ 1.5 s | ≤ 2.0 s on cheap TV and TV web | plans/03, 05, 06 |
| Press Play to first frame, remote or transcode | ≤ 3 s remote; ≤ 4 s transcode | — | same |
| Display mode switch (frame rate / HDR) | Not counted in first frame, but capped | Show backdrop, not black, during the switch; Android TV waits for `onDisplayChanged` + about 2 s ([google-amazon §3.3](../research/surfaces/google-amazon.md#33-playback-capability)) | — |
| Seek on LAN | ≤ 0.8 s | — | plans/05 |
| Trickplay thumbnail follows the scrub | ≤ 100 ms | — | [APL-065](../backlog/apple.md), [AND-068](../backlog/android.md) |
| Audio or subtitle switch | ≤ 1 s, no restart from the beginning (assumption) | — | — |
| Remote control from phone | ≤ 300 ms on LAN (≤ 100 ms target for focus moves) | — | [SRV-023](../backlog/server.md), [APL-095](../backlog/apple.md) |
| Handoff to another device | ≤ 3 s | — | [J13](../docs/02-user-journeys.md#j13--hand-off-or-cast-between-devices--s) |

Any visible spinner appears only after 1 s of waiting. Before that, show the pressed state and a transition, so the press feels answered.

### What we do silently, and what we tell the user

**Changes in how a stream plays are silent ([DR-55](../product/00-product-plan.md#120-decision-log)).** Transcoding is a settings control, and nothing is presented to the viewer unless a stream fails to play. Sean's words: "The only time anything should be presented to the user is if a stream fails to transcode."
Every change is still recorded, so the stream details panel can explain it to someone who opens it.
The playback decision in the core returns one of three levels with every play ([CORE-136](#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)).

| Level | When | What the viewer sees | Examples |
|---|---|---|---|
| **Recorded** | The stream plays, however it got there | Nothing during play. The stream details panel records what happened and why. | Container remux; audio or video transcode; Dolby Vision played as HDR10; TrueHD Atmos played as 7.1 PCM on Apple TV; resolution cap for remote guests; HDR tone-mapped to SDR; subtitles burned in |
| **Subtitle error** | A wanted subtitle track can't be shown ([DR-58](../product/00-product-plan.md#120-decision-log)) | The film keeps playing. An error state names the track and why, and offers another track or a connected subtitle service, or a way to connect one. It always offers turning subtitles off, even with nothing else to offer, so it's never a dead end. Choosing off clears the error and leaves the picture and sound as they were | Forced subtitles with transcoding off; burn-in failed; format unsupported |
| **Stop** | It can't play, or a rule blocks it | A dialog with one recommended action focused | Every way to play it failed, including transcoding; transcoding needed but turned off in settings; stream limit reached; rating above the profile ceiling (PIN); file missing |

Stream limits, PINs and missing files aren't quality changes, so they stay in Stop. No per-profile "tell me" setting exists.

---

## GP-1 · Server ready

**Viewer's goal.** "I want to see our library on this TV."
The owner has already set up a working server ([docs/02 J1](../docs/02-user-journeys.md#j1--set-up-a-server-for-the-first-time--m); the server journeys are in part B). The viewer side starts here, at the first launch of the TV app.

**What the screen shows.**
- Title: "Let's find your library."
- A live list of servers found on the home network, each with its name and the owner's name ("Home Server · Sam's").
- While scanning: a calm animated dot, never an empty screen. Scanning lasts up to 5 s, then the list stays live.
- Two secondary actions: **I have a server — add it** (opens a QR so the phone can send the address) and **Set up a new server** (QR to the setup guide on a computer).

**Focus and remote.** Focus starts on the first server found. If none is found after 5 s, focus moves to **I have a server — add it** (the item under focus disappeared or never existed, which is the allowed case for moving focus).

**Timing.** First server listed within 3 s on the LAN ([APL-033](../backlog/apple.md)).

**Errors and edge states.**

| Situation | What we show |
|---|---|
| No server found | "We couldn't find a library on this network." Actions: **Add with your phone** (QR), **Try again**. Small text: "Your TV and server need to be on the same Wi-Fi." |
| Platform cannot scan the network (LG, Samsung, Vega web view) | Skip the scan. Show QR + code first: "Scan with your phone to connect." The phone tells the TV where the server is ([03 §webos](03-surface-variances.md#webos)). |
| Local-network permission needed (Android TV when we target API 37) | Explain before the system prompt: "To find your library, allow this app to look for devices on your network." Prefer the system picker so no permission is held ([google-amazon §1.6](../research/surfaces/google-amazon.md#16-networking-and-background)). |
| Server found but asleep | "Home Server is asleep." **Wake it** if Wake-on-LAN is set up; otherwise **Try again**. |

**Copy.** Friendly, not technical. Never say "mDNS", "IP" or "port" on this screen.

**Accessibility.** Screen reader reads "Found 1 library: Home Server, Sam's. Button, 1 of 3." The QR always has a short code next to it for people who cannot scan.

**Success measures.** 90% of lab participants reach GP-2 without help (moderated test). Median time to first server listed ≤ 3 s in the lab.

---

## GP-2 · Pair this device / sign in

**Viewer's goal.** "Let me in without typing on the TV."

**What the screen shows.** One screen with two routes side by side. The fast route is on the left and focused.

```
┌───────────────────────────────────────────────────────────────┐
│  Join Home Server                                             │
│                                                               │
│  [ Ask to join ]  ← focused          │   Or scan with a phone  │
│  Sam and Alex will get a request     │   ┌──────┐              │
│  on their phones.                    │   │ QR   │   Code: K7M-4QD│
│                                      │   └──────┘   New code in 9:41│
│  Status: Waiting for approval…       │   example.link/tv        │
└───────────────────────────────────────────────────────────────┘
```

1. **Local approval (first choice).** Pressing **Ask to join** sends "Living Room TV wants to join Home Server. Allow?" to the owner, admins, and members allowed to approve. Approval can include "Bind this TV to a profile" for unattended TVs (role R7, a kids' room or kiosk) ([docs/01 roles](../docs/01-user-roles-and-personas.md#roles-permission-model)).
2. **QR + short code (always shown).** The QR opens our approval page with the code filled in; the person confirms the code matches the TV ([RFC 8628 pattern, context-of-use §2.2](../research/surfaces/context-of-use.md#22-pairing-and-sign-in-on-tvs); [WEB-039](../backlog/web.md)).
3. **Platform shortcuts** where they exist: on Apple TV, Continuity Keyboard and "Sign in with Apple Device" (verify fit with our passkey/OIDC sign-in, [A7](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together)).

**Never:** a password field, an email field or a server address field on the TV, if any other route exists. No cloud account is needed on the home network ([D10](../docs/03-experience-deltas.md#delta-table)).

**Focus and remote.** Focus on **Ask to join**. Right moves to **New code**. The QR itself is not focusable (it is not an action). Back returns to GP-1.

**Timing.** Under 60 s end to end ([APL-034](../backlog/apple.md), [AND-034](../backlog/android.md), [TVW-015](../backlog/web.md)). The code lives 10 minutes (assumption) with a visible countdown and a **New code** action.

**Code rules.** Six characters in two groups, no look-alikes (0/O, 1/I/L), shown at title size (≥ 48 px).

**Errors and edge states.**

| Situation | What we show |
|---|---|
| Nobody approves in 2 minutes | "No answer yet. You can also scan the code." Keep waiting; focus stays. |
| Request declined | "Sam declined this request." Action: **Ask again**. |
| Code expired | A new code appears automatically, with a brief highlight. No dialog. |
| Server's certificate changed since the last pairing | Level 3 ask, shown to the admin only on their phone: "Home Server's identity changed. Was it reinstalled?" The TV says "Waiting for Home Server to be confirmed." ([AND-127](../backlog/android.md)) |
| Away from home (no LAN server) | QR + code only; approval runs through remote access or the optional cloud directory. |

**Accessibility.** The code is read character by character ("K, 7, M, dash, 4, Q, D"). The countdown is announced at 1 minute left, not every second.

**Success measures.** Median pairing time ≤ 30 s on the local route, ≤ 60 s on the code route (lab). Zero characters typed on the TV.

---

## GP-3 · Who's watching

**Viewer's goal.** "Make sure it's *my* stuff — or the kids' — without a ritual every time."

**Default behaviour.**
1. On launch, show **the last profile's Home immediately**, with a small, focusable profile avatar in the navigation.
2. If the platform reports which person is using the TV (Apple TV user profiles, Google TV profiles), map that person to our profile and switch silently ([context-of-use §2.1](../research/surfaces/context-of-use.md#21-who-is-watching-profiles-on-shared-devices)). Do not rely only on the system signal; tvOS user-switch events were reported broken in tvOS 26.4–27 (verify).
3. A per-device setting **Ask who's watching on launch**. Default: off for households with 1–2 profiles, on for 3 or more (assumption; to test in research).
4. After first pairing, the picker always appears once.

**What the picker shows.** Large round avatars (at least 160 px), names under them, one row, centred. Child profiles carry a small "Kids" tag. A PIN-protected profile shows a lock. A last tile: **Add profile** only if the paired account is allowed to add.

**Focus and remote.** Focus on the last active profile. OK selects; a PIN-protected profile opens PIN entry (a 4-digit number pad, D-pad driven, with "Ask on my phone instead" which sends an approval to that person's phone).

**Switching later.** One press from Home: move to the avatar in the navigation and press OK. In the player, the info panel shows "Watching as Sam · **Switch**".
Switching in the player offers **Move this to Alex's profile**: the session continues; progress from now on saves to Alex. This fixes the most common shared-room mistake, the wrong profile being active ([context-of-use §1.1 failure modes](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)).

**Kids in the shared room (rules).**

| Rule | Behaviour |
|---|---|
| Leaving a child profile | Always needs a PIN or a parent's approval on their phone ([SRV-037](../backlog/server.md)) |
| Relaunching | If the last profile was a child, the app opens on that child's Home, still locked |
| Seeing adult profiles from a child profile | The picker is not reachable without the PIN. The child sees only their own Home |
| Content above the ceiling | Never appears in rails, search, artwork, voice results or deep links. A deep link to it asks for a parent PIN ([J10](../docs/02-user-journeys.md#j10--set-up-and-use-a-child-profile--s); [SRV-036](../backlog/server.md)) |
| Time limits and bedtime | A gentle notice 5 minutes before ("5 minutes of TV left today"). At the limit, the current episode finishes, then the child Home shows "That's all for today" (assumption: finish-the-episode is a parent setting, on by default) |
| Adult profile left open in a shared room | Per-device setting **Hide mature artwork on this TV**: items above a chosen rating show a plain title card on Home and in rows ([CORE-139](#proposed-tickets-imported-to-backlog-2026-10-29-ids-are-final)) |
| TV bound to a child profile (R7) | No picker at all. Leaving needs an admin PIN |
| Platform kids modes (Google TV kids profiles) | Our app opens in its child profile when launched from a platform kids profile (verify which signal Google TV gives third-party apps) |

**Child Home.** Same structure, fewer things: Continue Watching, Favourites, then libraries the parent allowed. Bigger artwork, no text-heavy rows, search by voice and picture tiles, no keyboard by default.

**Timing.** Switching profile shows the new Home in ≤ 1 s from cache (assumption).

**Errors.** Wrong PIN: the dots shake once (or a reduced-motion fade) and clear; "That PIN didn't match." After 5 wrong tries, a 1-minute wait and an offer to ask a parent's phone (assumption).

**Accessibility.** "Who's watching? Sam, profile, 1 of 4, selected last time." PIN digits are announced as "digit 2 of 4 entered", never the digit itself.

**Success measures.** In moderated household tests, "wrong profile active" happens in fewer than 1 in 20 sessions. No child participant reaches above-ceiling content in the red-team test (all routes).

---

## GP-4 · Home

**Viewer's goal.** "Carry on with what I was watching, or see what's next, in one or two presses."

**What the screen shows.**

```
┌───────────────────────────────────────────────────────────────────┐
│ [nav: Home · Search · Movies · Shows · Kids · Music ·   (Sam ◯)] │  ← top tab bar on Apple TV;
│                                                                   │     left drawer / rail elsewhere
│  BACKDROP of the focused item (top ~45%, legibility gradient)     │
│  The Bear                                                         │
│  S2 E4 · "Honeydew" · 38 min left · Ends at 22:41                 │
│                                                                   │
│  Continue Watching                                                │
│  [■■■■■■■▭▭ focused 16:9] [16:9] [16:9] [16:9] [16:9] →          │
│  Next Up                                                          │
│  [16:9] [16:9] [16:9] [16:9] [16:9] →                             │
│  Recently Added in Movies                                         │
│  [2:3] [2:3] [2:3] [2:3] [2:3] [2:3] [2:3] →                      │
└───────────────────────────────────────────────────────────────────┘
```

- **Row order** comes from the core rail model ([CORE-062](../backlog/core.md)) and is the same on every surface: Continue Watching, Next Up, then the user's pinned rows (Recently Added per library, collections, playlists). Users pin, hide and reorder rows; this syncs per profile ([D6](../docs/03-experience-deltas.md#delta-table)).
- **Continue Watching cards** are landscape, show a thin progress bar and the time left in words ("38 min left").
- **The focused card drives the backdrop** and the two lines of facts above the rows. No autoplaying trailers on Home by default; a muted backdrop loop is allowed only as a per-profile option.
- **No outside content.** Discovery of things outside the user's library is off by default ([plans/00 §6.1](../plans/00-program-plan.md#61-experience-principles), principle 2).
- **Navigation** keeps the same destinations in the same order on every TV: Home, Search, the user's pinned libraries, Music (when on), then profile and Settings. The container differs per platform ([03 F-1](03-surface-variances.md#tv-surfaces)).

**Focus and remote.**
- Default focus: first Continue Watching card (see the table above).
- Rows scroll so the focused card stays in a fixed focus column. Recommendation: left-aligned focus column (Netflix-style) as the starting hypothesis, confirmed in the TV focus spike ([plans/07 §14](../plans/07-design-system.md#14-tv-focus-and-selection-spec-summary)).
- Moving into a row restores that row's last focused card.
- Edge to edge in ≤ 6 presses: long rows end with a **See all** card at position 30 at most (assumption).
- Context menu (hold OK or the Options key): Play from start, Mark watched, Remove from Continue Watching, Go to show, Versions.

**Timing.** Playable Home in ≤ 1.5 s from cache; then refresh in place without moving focus. New items fade in at row ends, never above the focused row.

**Errors and edge states.**

| Situation | What we show |
|---|---|
| Server unreachable at home | Cached Home stays. Play buttons dim. A top banner: "Can't reach Home Server. It may be off or asleep." Actions: **Try again**, **Wake** (if set up). Never clear the cache because the server is offline ([context-of-use §2.8](../research/surfaces/context-of-use.md#28-onboarding-when-the-server-is-missing-or-unreachable)). |
| Away from home, remote access off | "Home Server is only available at home." Admins see the one-step fix on their phone. |
| Away from home, remote access failing | One sentence naming the step that failed (direct, tunnel, relay); members see "Ask Sam to check remote access". |
| Library still scanning | Rows fill live. A quiet line: "Adding your library — 1,240 items so far." ([D13](../docs/03-experience-deltas.md#delta-table)) |
| Empty Continue Watching (new profile) | The row is hidden; Next Up or the first library row takes its place. No "nothing here" message on Home. |
| Another device is playing for this profile | GP-10 banner at the top (see GP-10). |

**Copy.** Row titles are short nouns. Times are human: "38 min left", "Ends at 22:41", "New episode".

**Accessibility.** Screen readers announce row, item and position: "Continue Watching, row 1. The Bear, Season 2 Episode 4, 38 minutes left, 1 of 12" ([APL-110](../backlog/apple.md), [AND-107](../backlog/android.md), [TVW-019](../backlog/web.md)). High-contrast mode adds a 2–3 px outline to focus. Reduced motion swaps scale-and-glow for an outline and instant backdrop changes.

**Success measures.** Launch-to-playable-Home within budget on every lab device (CI). In moderated tests, 80% of "carry on watching" tasks take ≤ 2 presses after launch. Zero "lost focus" findings in the scripted focus walk ([DS-091](../backlog/design-system.md), [DS-093](../backlog/design-system.md)).

---

## GP-5 · Find (browse, search, voice)

**Viewer's goal.** "Find that thing — fast — without typing."

**Browse.** A library opens as a poster grid (5–6 columns at 1080p). The top row holds **Sort** and **Filter** chips (Unwatched, Genre, Year, Resolution). Large libraries get an A–Z jump list on the right edge (assumption; test against a simple "fast scroll").

**Search.**
1. **Voice first** where the remote has a microphone. Pressing the mic opens search already listening.
2. **Opening search focuses input at once.** On Apple TV and Android TV, use the system keyboard so phone typing and dictation work ([context-of-use §2.5](../research/surfaces/context-of-use.md#25-search-and-text-entry-on-tv)). On TV web, our own keyboard ([DS-083](../backlog/design-system.md), [TVW-014](../backlog/web.md)).
3. **Before any typing:** recent searches and "Popular in your library".
4. **Results update after every letter** from the local index (≤ 150 ms), grouped: Movies, Shows, Episodes, People, Music, Collections.
5. **Forgiving search:** typos and initials work ("lotr" finds *The Lord of the Rings*).
6. **The phone as keyboard:** if a phone of the same profile is on the network, it shows "Type for Living Room TV" ([context-of-use §2.4](../research/surfaces/context-of-use.md#24-the-phone-as-a-remote)).

**Focus and remote.** Keyboard on the left, results on the right. Right from the keyboard edge enters results; Back from results returns to the keyboard; Back from the keyboard leaves search with the query kept.

**Errors.** No results: "Nothing called 'xyz' in your library." Suggest the nearest match if one exists. Voice not understood: "Didn't catch that. Try again or type." Child profile: results obey the ceiling silently (no "hidden results" message, which would invite curiosity).

**Accessibility.** Keyboard keys announce letter and position; results announce group and count ("Movies, 3 results").

**Success measures.** Search task "find this film" done in ≤ 20 s median (moderated, mixed voice and keyboard). First results ≤ 150 ms in lab.

---

## GP-6 · Detail (title page)

**Viewer's goal.** "Is this the one? Play it."

**What the screen shows.**
- Full backdrop with a title logo (or title text), then one line of facts: year · rating · runtime · "Ends at 22:41".
- **Badges for what this TV will play,** not just what the file contains. A Dolby Vision file on a Samsung TV shows "HDR10" with a small marker; focusing it explains "This TV shows Dolby Vision titles as HDR10." This sets honest expectations before Play (principle 1).
- **Primary action** (focused): **Resume · 38 min left** or **Play**. For series: **Resume S2 E4** or **Play S2 E5**.
- Secondary actions in one row: **Start over** (only when there is progress), **Trailer**, **Audio & subtitles** (shows the languages that will be used, so people can check before playing), **Versions** (only when there are several), **Mark watched**, **Add to list**.
- Synopsis: three lines, then **More**.
- Series: a season selector and an episode list, focused on the next unwatched episode.
- Cast & crew row, then "More like this" from the same library (no outside content).

**Versions.** The core picks the best version for this device and says so: "4K Dolby Vision · best for this TV". People can change it under **Versions**; the choice is remembered per title.

**Focus and remote.** Down from the actions row goes to seasons/episodes, then cast. Up from the actions returns nothing (no hidden header items). Play/Pause on the remote plays the primary action from anywhere on the page.

**Timing.** Page shell (backdrop, title, primary button) from cache in ≤ 300 ms (assumption); cast and extras may fill in after.

**Errors.** File missing on the server: Play replaced by "This file isn't available right now." with **Try again**; the admin gets a health alert. Above a child's ceiling via deep link: PIN gate (GP-3).

**Accessibility.** The facts line is read as one sentence. Badges have text labels ("Dolby Vision, shown as HDR10 on this TV").

**Success measures.** Detail-to-play in 1 press for 95% of plays (opt-in telemetry, [A12](../plans/00-program-plan.md#3-decisions-that-tie-the-plans-together)).

---

## GP-7 · Start playback

**Viewer's goal.** "It just plays — right, and right away."

**What happens, in order.**
1. **Press** (0 ms): the button shows its pressed state; the backdrop starts to fill the screen (≤ 100 ms).
2. **Decide** (in the core, from cache): version, video path, audio path, subtitle and audio language (from per-show, per-profile memory, [J9](../docs/02-user-journeys.md#j9--pick-audio-and-subtitles--m)), display mode, and the notice level.
3. **Display mode** (if the TV allows matching): switch frame rate and dynamic range before the first frame ([APL-130](../backlog/apple.md); Android `setFrameRate` / `preferredDisplayModeId`). Keep the backdrop on screen, not black, during the switch.
4. **First frame** within budget (≤ 1.5 s LAN direct play).
5. **Resume** at the saved position, minus 5 s so people regain context (assumption). Never ask "Resume or start over?" — Start over is on the title page ([Apple HIG via context-of-use §1.1](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)).
6. **Show the top band for 4 s:** title and the formats actually in use, with no comment on any change. Then hide.

**No prompts.** Nothing asks a question between Play and the first frame, except a level-3 block (above).

**When the TV cannot match the display.** If the user has turned off frame-rate matching (Apple's Match Content, Android's Match content frame rate), we cannot switch. We do not nag at play time. A one-time tip appears in the stream details panel and in Settings: "Your Apple TV isn't set to match frame rate. Turn on Match Content in Settings → Video and Audio." ([apple §3.3](../research/surfaces/apple.md#33-playback-capability))

**Errors and edge states.**

| Situation | Level | What we show |
|---|---|---|
| Container not playable on this device | 0 | Server remuxes. Nothing shown. |
| Audio format not decodable or not passable (DTS on Samsung, TrueHD on Vega) | Recorded | Server converts audio only, recorded in the panel. |
| Video codec not supported (for example AV1 on an older stick) | 2 | Server transcodes; notice "Converting this video for your TV. Quality may be lower." |
| Server busy (transcode slots full) | 3 | "Home Server is busy converting other videos." Actions: **Play a lower quality** (if a direct option exists), **Try again**. |
| Stream limit reached (guest) | 3 | "You've reached your limit of 2 streams. Stop one to watch this." Shows where the other streams are. |
| Start takes longer than 4 s | — | After 4 s, one line: "Still starting…" After 10 s: "This is taking longer than usual." **Keep waiting** / **Report a problem** (starts [J12](../docs/02-user-journeys.md#j12--why-did-that-buffer-diagnose-playback--m)). |
| Playback fails | 3 | "This video stopped because the TV couldn't decode it." **Try again** (the core retries with the next engine or a server conversion first, automatically, once) and **Report a problem**. |

The core always restores the display mode on stop or error ([apple §3.3](../research/surfaces/apple.md#33-playback-capability), Plex's old bug).

**Accessibility.** If the profile or system setting says captions on, captions start with the first frame. Audio description tracks are preferred when the system preference says so ([apple §1.5](../research/surfaces/apple.md#15-accessibility)).

**Success measures.** Zero-prompt plays ≥ 98% on the reference library (lab, scripted). First frame within budget at p90 on every lab device. Zero unexplained quality changes: every level ≥ 1 change has a reason string (automated check on the playback decision).

---

## GP-8 · Watching

**Viewer's goal.** "Stay out of my way — but let me skip, pause, rewind and fix subtitles in one or two presses."

**Player layout (1920 × 1080, controls showing).**

```
┌──────────────────────────────────────────────────────────────────────┐
│ The Bear · S2 E4 "Honeydew"            [4K] [Dolby Vision] [Atmos]  │ top band
│                                                     Watching as Sam │
│                                                                      │
│                              (video)                                 │
│                                                                      │
│                                                   [ Skip intro ]     │ only when active
│          ┌────────┐                                                  │
│          │ thumb  │  ← trickplay thumbnail above the playhead        │
│ 12:31 ━━━━━━━━━━━●──┬─────────┬──────────────────────────  −38:02    │ row 1: scrub bar,
│                       chapter marks                      Ends 22:41  │ chapter ticks
│ [⟲ 10] [❚❚] [10 ⟳] [⏭ Next episode]        [Audio & subtitles] [Info]│ row 2: buttons
└──────────────────────────────────────────────────────────────────────┘
```

- **Two rows.** Row 1 is the scrub bar alone; row 2 holds the buttons ([context-of-use §1.1 Player on TV](../research/surfaces/context-of-use.md#11-tv--the-golden-surface)). Controls are at least 64 px tall.
- **Quiet by default.** Controls hide after 4 s without input while playing ([plans/07 §7](../plans/07-design-system.md#7-motion-system)). While paused, controls stay; after 2 minutes paused the screen dims to protect OLED panels (assumption). The video is never dimmed while playing.
- **Scrubbing.** Focus on row 1, Left/Right moves a preview position with thumbnails; holding speeds up; OK jumps there; Back cancels. Chapters show as ticks and can be stepped with Up while scrubbing (assumption).
- **Audio & subtitles** opens a side panel with two columns. Labels are human first, technical second: "English · Atmos (TrueHD 7.1)", "English · SDH", "English · Forced only", "Director's commentary". The current track is focused. The choice is remembered per show and per profile ([J9](../docs/02-user-journeys.md#j9--pick-audio-and-subtitles--m)).
- **Subtitle style** is one step from that panel, with a live preview on the paused frame: size, background, colour, edge. Saved per profile. Styled ASS renders as authored unless the person turns "Use my style" on ([context-of-use §2.7 FCC note](../research/surfaces/context-of-use.md#27-playback-controls--per-platform-conventions)).
- **Info** opens a panel with: synopsis, chapters, "Watching as Sam · Switch", **Report a problem**, and **Stream details** — the enthusiast view: "Direct play · Dolby Vision profile 8.1 · 23.976 Hz · TrueHD Atmos → PCM 7.1 (this Apple TV can't pass TrueHD)" ([APL-066](../backlog/apple.md), [AND-069](../backlog/android.md), [DS-104](../backlog/design-system.md)).
- **Panels** are "a step or two" deep at most and return to the video fast.

**Skip intro and skip credits.** The button appears at the server's intro marker ([SRV-065](../backlog/server.md)) and **takes focus** so one OK skips. This is the only time we move focus for the user. It never takes focus while the person is scrubbing or has a panel open. It stays for the length of the intro or 10 s, whichever is shorter, then moves into row 2 until the intro ends. A per-profile setting **Skip intros automatically** is off by default (assumption).

**Remote behaviour while watching.** As in the remote mapping table. Play/Pause always toggles. On Apple TV, taps on the clickpad are ignored during playback; presses act.

**Errors and edge states.**

| Situation | What we show |
|---|---|
| Buffering | Spinner only after 1 s. If it lasts more than 5 s: "Buffering — the connection to Home Server is slow." **Details** in the info panel (session timeline for admins, [J12](../docs/02-user-journeys.md#j12--why-did-that-buffer-diagnose-playback--m)). |
| Server lost mid-play | Keep playing what is buffered. Then pause on the last frame: "Lost connection to Home Server." **Try again**. Position is saved locally and syncs later ([D8](../docs/03-experience-deltas.md#delta-table)). |
| Quality drops mid-play (remote) | Recorded in the panel. Nothing presented. |
| Subtitle track fails to load | Recorded; the panel offers another track. See [CORE-162](../backlog/core.md) for forced subtitles. |
| Display mode change fails | Keep playing in the current mode, recorded; restore on stop. |

**Accessibility.** Screen readers announce the control focused and the time ("Play, 12 minutes 31 seconds of 50 minutes"). The panel lists tracks with their type ("subtitle, English, for deaf and hard of hearing"). Captions are always one press from the player (Down, then **Audio & subtitles**).

**Success measures.** Turn subtitles on in ≤ 3 presses from playback (scripted). Skip intro used with 1 press. No accidental pauses from clickpad taps in the hand-over test (Apple TV).

---

## GP-9 · Finish

**Viewer's goal.** "Roll on to the next one — or stop cleanly."

**Episodes.** At the credits marker (or 30 s before the end if there is no marker), an **Up next** card appears bottom-right: the next episode's still, title and "Starts in 10". **Play now** is focused. Back or **Watch credits** cancels the countdown ([APL-067](../backlog/apple.md), [AND-070](../backlog/android.md)). The credits shrink into the top-left (assumption; reduced motion: no shrink).

**Still watching?** After three episodes in a row with no input, the next countdown becomes "Still watching?" with **Continue** focused, and stops after 60 s (assumption). This protects sleeping viewers' progress.

**Last episode of a season or series.** An end card: "That's the end of Season 2." **Play Season 3** if it exists, otherwise **Back to show**.

**Movies.** Credits play. When the film passes the "watched" point (90% or the credits marker, whichever is first — assumption; the server owns the rule), it leaves Continue Watching. Back at any time returns to the title page with focus on the primary action, now **Play again**.

**Rate.** A light, optional thumbs up/down on the end card for profiles that turn ratings on (off by default). Never a blocking prompt.

**Errors.** Next episode missing on disk: the card says "Next episode isn't in your library yet." **Back to show**.

**Accessibility.** The countdown is announced once ("Next episode starts in 10 seconds. Play now, button.") and not every second.

**Success measures.** Binge sessions continue with 0 presses when wanted, and stop with 1 press. "Lost my place" reports at zero in diary studies.

---

## GP-10 · Continue elsewhere

**Viewer's goal.** "Pick up on another screen at the same second."

On TV, GP-10 has three roles. The TV is a **target**, almost never a source of offline viewing.

1. **Resume banner (TV as target).** When the same profile was playing on another device in the last 10 minutes (assumption; to test), Home shows a top banner: "Playing on Sam's iPhone — 24:10 · **Continue here**". It is focusable but not focused; Up from the first row reaches it. Pressing it starts playback at that second ([CORE-065](../backlog/core.md)).
2. **Handoff from the phone.** "Play on Living Room TV" on a phone sends the session to our TV app, which plays with its own engine (not Cast) and resumes within 3 s. The phone turns into a remote: a persistent "Living Room TV" bar with play/pause, ±10 s, tracks, and a keyboard field ([APL-095](../backlog/apple.md), [AND-099](../backlog/android.md)). The TV shows a short toast: "Sam's iPhone is in control."
3. **Fallbacks.** If our app isn't on that TV, phones use Cast or AirPlay ([J13](../docs/02-user-journeys.md#j13--hand-off-or-cast-between-devices--s)). On Apple TV, AirPlay arrives through the system, not our app.

**Leaving the TV.** Stopping on the TV saves the position at once; the phone shows "Continue from Living Room TV — 1:02:13" the next time it opens.

**Offline.** Downloads are not a TV feature (tvOS storage can be purged; TVs stay at home). See [03 F-7](03-surface-variances.md#variance-matrix).

**Errors.** Handoff target not responding in 3 s: "Living Room TV didn't answer. Is it on?" **Try again** / **Play here**. Profiles differ between sender and TV: the TV switches to the sender's profile for the session, and says so ("Watching as Sam").

**Accessibility.** The remote screen on the phone mirrors the TV focus state to the phone's screen reader where possible (verify), so a blind user can drive the TV from the phone.

**Success measures.** Handoff ≤ 3 s on LAN at p90 (lab). The resume banner's position matches the source within 2 s.

---

## Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-136 | Return a level (Recorded or Stop) and reason with every playback decision | feature | P0 | 1 | M | CORE-040 | J5, D4 | Every decision in the reference-library test carries a level and a plain-language reason key. |
| CORE-125 | Map platform users (tvOS, Google TV) to our profiles with a fallback | feature | P1 | 2 | M | CORE-062 | J4, J10 | Switching the system user switches our profile; a missing signal falls back to the last profile. |
| CORE-137 | "Ask who's watching on launch" rule per device | feature | P1 | 2 | S | CORE-125 | J4 | Default on for 3+ profiles, off otherwise; overridable per device. |
| CORE-139 | "Hide mature artwork on this TV" device setting | feature | P2 | 2 | S | SRV-036 | J10, R6 | Items above the chosen rating show a title card on Home and rows. |
| CORE-140 | Move the current session to another profile | feature | P2 | 2 | S | CORE-125 | J4 | Progress after the switch saves to the new profile; earlier progress stays. |
| DS-156 | Wireframes for GP-1 … GP-10 on TV in all states | design | P0 | 1 | L | DS-022 | J3, J4, J9 | Every step has loading, cached, empty, error, offline and child states, reviewed on a real TV at 3 m. |
| DS-157 | Subtitle style panel with live preview, one step from the player | design | P0 | 1 | M | DS-104 | J9, P10 | Style changes preview on the paused frame and persist per profile. |
| DS-158 | Up next, "Still watching?" and end-of-series cards | design | P1 | 1 | S | DS-105 | J4 | Countdown, cancel and end states designed with reduced-motion variants. |
| PGM-042 | Golden-path walk test per TV surface each release | test | P0 | 2 | M | DS-156 | D5 | Scripted GP-1 … GP-10 run on each lab TV with timings recorded against this page. |
