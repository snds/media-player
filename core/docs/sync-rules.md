# Sync rules

_Status: the Start over rule (section 3) is **decided**: Sean chose rule B, clear only the events the reset had seen, on 2026-11-09 ([CORE-148](../../backlog/core.md)). Rule A is removed. The action table (section 6) is still Claude's working call._

_The one source for every merge rule (CORE-149), and the table of user actions (CORE-150). The code is [core/crates/sync](../crates/sync). Written 2026-11-04 by Claude._

**One part here is a working call, not a decision:** the action table (section 6), until Sean reviews it. The Start over rule (section 3) is Sean's decision.

## 1. The answer first

Every change a person makes becomes an **event**. Events reach every device through the server. Each device works out the same answer from the same events, in any order, with any repeats.

- **Position never goes down by accident.** It only goes down through an explicit reset.
- **A reset only clears what its device had seen.** Progress it could not have known about survives.
- **A wrong clock can't lose progress.** Position does not use clocks at all.
- **A wrong clock can still pick the wrong "last writer"** for watched, rating and track choice. Section 8 says how far.

## 2. Events and their order

An event holds an event id, a time, a profile and a change to one item or playlist.

| Rule | What it says | Why |
|---|---|---|
| **Hybrid logical clock (HLC)** | A timestamp that mixes wall-clock time with a counter. 64-bit milliseconds, then a 32-bit counter. Compare milliseconds, then counter. | A 16-bit counter wraps after about 7.6 days of playback while the time is stuck ahead. |
| **Order of events** | HLC, then device id, then event id. | With no tie-break, equal times were decided by arrival order, and 83 of 10,000 runs diverged. |
| **Event id** | The device id plus that device's own rising number. It is the idempotency key, the thing that makes a retry harmless. | A key built from the event's own fields dropped real events as retries. |
| **Pull cursor** | A position in the server's arrival order. Never a timestamp. | A timestamp cursor missed events in 8,939 of 10,000 runs, because an offline event can arrive late with an old time. |
| **Clock state** | The HLC and the next event number are saved with every local write, in the same durable place as the unsent queue. They survive a tvOS cache purge. | Losing the HLC broke clock order in 2,168 of 10,000 runs. |
| **If clock state is lost anyway** | The device takes a new device id, and starts its clock after everything it still holds. | Keeping the old id would repeat event ids, and real events would be dropped as retries. |

## 3. Start over: the reset rule (DR-52, decided)

_Status: **decided.** Sean chose rule B on 2026-11-09 ([CORE-148](../../backlog/core.md)). It is the only rule the core and the server build; rule A and its switch were removed. The numbers below are kept as the record of why._

A **reset** event carries the newest event its device has seen from each device, for that item. It clears only those events and older ones from each of those devices.

Progress from a device the reset never saw survives. So does anything newer from a device it did see.

**The cost.** If you press Start over while another device holds progress you have not seen, that progress comes back. In the simulator's harsh workload, about 26% of items with a Start over still show older progress at the end (5,900 of 22,873), and about 31% once Mark unwatched also resets (section 7). The old rule, "clear everything with an earlier timestamp", shows 2.2%, but it lost truly later progress in 523 of 10,000 runs at the plans' own ±10 minute skew. This workload is deliberately harsh, so a real home should see far less. Nobody has measured a real home.

**This favours "never lose progress" over "Start over always sticks".** That fits D8, and it is what Sean chose.

**One rule everywhere.** Every device and the server read it through `Rules::SHIPPED` ([rules.rs](../crates/sync/src/rules.rs)), as `ResetRule::SeenPerDevice`. Rule A (`ResetRule::EarlierTimestamp`) now exists only behind the simulator's `rule-variants` feature, because the spike's own rules (`SPIKE_PLAN`, the spike rows of section 10) used it; no app builds it.

How the two compared before the decision, with every other shipped rule on (simulator rows `p1` and `r1`, 10,000 runs at ±10 minutes; the `r` rows were removed with rule A, and their last numbers stay in [matrix-10000.txt](../sim/results/matrix-10000.txt)):

| | Rule A: clear everything earlier (removed) | Rule B: clear only what was seen (ships) |
|---|---|---|
| Devices that disagree | 0 | 0 |
| Runs that lost truly later progress | 730 | 0 |
| Items still showing older progress after Start over | 2.4% | 31.4% |

With perfect clocks, rule A lost nothing either (row `r2`). Its losses came only from clock error: in the tests removed with it, it lost truly later progress whenever the later device's clock ran slow enough.

Rule B is tested in [start_over_rules.rs](../crates/sync/tests/start_over_rules.rs): against its definition, in any order, with repeats, at skews up to a year, and through server compaction. It never loses progress that truly came after the reset, at any of 511 skews.

## 4. Merge rules, field by field

| Field | Rule | Notes |
|---|---|---|
| **Position** | The largest position among events not cleared by a reset. | [Tech-stack §4.12](../../docs/tech-stack-evaluation.md) says "last writer wins" for position. **That is wrong.** It lost progress in 8,362 of 10,000 runs. Max position replaces it. |
| **Watched** | Last writer wins, by the order in section 2. | |
| **Rating** | Last writer wins. | |
| **Track choice** | Last writer wins. | Per show in the plans. Here the key is whatever item id the caller passes. |
| **Continue Watching removal** | A tombstone (a marker that says "removed") with its order. Newest wins. | The item shows again if it has progress newer than the removal. |
| **Play count** | Every counted event adds one. Each event id counts once. | |
| **Playlist order** | An operation log, applied in event order. | Add, remove and move, where "after: none" means the top. Whether the results make sense to a person is untested. |

## 5. The queue and the server

### The offline queue

- Local writes are saved first, then shown. A failed save changes nothing and uses up no event number.
- Events stay queued until the server acknowledges them. A lost reply only causes a harmless retry.
- **Compaction keeps only non-redundant events.** A progress event is redundant when a later event from that device has an equal or larger position. Any reset that spares the older event also spares the newer one, so the older one can never decide the answer.
- Other kinds of event are never compacted.
- So [CORE-120](../../backlog/core.md)'s "10 progress events push as one" becomes **"redundant updates push as one"**. Ten rising reports send one event. After a rewind, the high point and the current point both go.
- A compacted event also leaves the device's own log. Otherwise a stale copy with an old time could later make that device differ from the server.
- [core/03 §2.2](../../engineering/core/03-data-sync-offline.md)'s "compacted to the latest per item" is **wrong**. It diverged 1,073 of 10,000 runs.
- **The cap is soft.** Compaction starts at 80%, and a warning shows if the queue is still at 80% after it. Nothing is ever dropped to make room. The cap is 2,000 events, a working number sized for the 500 KB tvOS journal at about 250 bytes an event. Nobody has measured the real event size yet.

### The server

- It drops repeats by event id, and tells the device the time it stored for each event, retries included.
- **It re-times events more than 1 hour ahead of its clock.** The event keeps its id and gets the server's time. The device takes that time from the reply, or from a pull.
- Pulling back an event still in the queue also counts as an acknowledgement.
- **Compaction keeps, forever:** the newest reset and the newest tombstone per item, plus every reset that still holds a cleared mark for some device, the winning write per field, the progress events that can still decide the position, the newest progress event per item, and every play count and playlist operation.

**The instruction for this rule said "the newest reset and tombstone". That is not enough once DR-52 is in use, so this goes further.** Two resets can clear different amounts, and the older one by time can be the one that cleared more. If it is dropped, cleared progress comes back on any device that starts from the compacted log. Simulator row `n6` shows this: 31 of 10,000 runs diverged. Row `p12` keeps those resets as well, and 0 diverged. The spike tested server compaction only with the old reset rule.

## 6. What each user action sends (working call)

| Action | Events sent | Position | Watched |
|---|---|---|---|
| Ordinary playback, or seeking forward | Progress | Rises to the new position | Unchanged |
| **Ordinary rewind** | Progress, **no reset** | **Unchanged.** The synced position never drops. Other devices resume at the high point. | Unchanged |
| **Start over** | Reset | Clears what this device has seen | Unchanged |
| **Play again** | Reset | Same as Start over | Unchanged. A film you are rewatching still counts as watched. |
| **Mark unwatched** | Reset, then watched = false | Same as Start over | False |
| Mark watched | Watched = true | Unchanged | True |
| Set rating, set track | That field | Unchanged | Unchanged |
| Remove from Continue Watching | Tombstone | Unchanged | Unchanged |

**When playback saves progress (CORE-060).** A `PlaybackSession` in [session.rs](../crates/sync/src/session.rs) turns what the player reports into progress events. While playing it saves at least every 10 seconds. Pause and stop always save. It never sends the same position twice, and never saves after a stop. A host clock that jumps back restarts the 10-second window rather than stopping saves.

Apps drive it through the facade with `Action::Player { item, positionSecs, event }`, where `event` is `started`, `tick`, `seeked`, `paused`, `resumed`, `stopped`, `stalled` or `stallEnded`. One session runs at a time: `started` for another item stops the one before and saves its last position, and reports for any other item are ignored. `Action::PlayerFailed` saves the position and ends the session. Screens hear about a change only when progress actually saved.

Things the table leaves open:

- **The 90% rule.** The simulator marks an item watched when a device crosses 90%. The experience plan says the server owns this. Real code for it does not exist yet.
- **Mark unwatched leaves the item in Continue Watching at position 0.** So does Start over. The plans don't say whether it should. The rule in section 4 only compares times.

## 7. Clock sanity limit and recovery (CORE-151)

The limit is **1 hour**. It has two guards, and each works alone.

1. **The server re-times** events more than 1 hour ahead of its clock.
2. **Clients ignore** remote times more than 1 hour ahead of the later of their own clock and the server's clock. The event still counts. Their clock just doesn't move.

Using the server's clock in guard 2 matters. A device stuck 30 years in the past would otherwise see every honest event as "from the future", and never catch up.

**Recovery.** Every push reply and pull page carries the server's time.

| Situation | What happens |
|---|---|
| A healthy device receives a bad time | Guard 2 ignores it. Its clock stays correct. |
| A device's clock is wrong and later fixed | On its next sync, the saved HLC is over 1 hour ahead of the server. The clock drops to the server's time plus 1 hour, the latest time an honest event can carry. Its queued events get re-timed by the server when they arrive. |
| A device's clock stays wrong, ahead | Its events are re-timed on arrival, so they never harm anyone. It recovers on each sync and jumps ahead again on its next write. |
| A device's clock stays wrong, behind | It catches up by observing other events through the server. Until then its own last-writer writes lose. Position is safe. |

**What recovery costs.** Lowering a clock breaks strict clock order for that device's own events from while its clock was bad. In the simulator's clock-jump row (`p5`) this shows in 3,685 of 10,000 runs, and never for an event whose own time was within the limit. Position is unaffected. A last-writer field could briefly keep the older write.

## 8. Known limits

- **Last writer goes by clock.** Inside the 1-hour limit, a skewed clock can still pick the wrong writer: 0.73% of last-writer fields at ±10 minutes, 7.2% with one device a year ahead, 10.9% at ±7 days, in the harsh workload. Position is not affected. The next write corrects it.
- **A removal can hide later progress the same way**: 237 of about 18,500 items at ±10 minutes. The position is kept, and the next report brings the item back.
- **The server's clock is trusted.** A wrong server clock is untested.
- **The server's idempotency table is kept forever.** Clearing it would let a late retry double-count a play.
- **Play counts and playlist operations are never compacted**, so they grow without limit.

## 9. What store backends must do

The trait is `SyncStore` in [store.rs](../crates/sync/src/store.rs). The backends are `MemoryStore`, SQLite ([core/crates/store](../crates/store), CORE-030) and `KvStore`, the key-value store the browser keeps in IndexedDB ([kv.rs](../crates/store/src/kv.rs), CORE-118, section 15). Each backend must pass the suite in [contract.rs](../crates/store/src/contract.rs), and all three do.

- **Durable:** clock state and the queue. On tvOS these go in the `UserDefaults` journal, as one write ([core/03 §2.2](../../engineering/core/03-data-sync-offline.md)).
- **Cache:** the event log and the cursor. Safe to lose. After a purge the cursor restarts and the log rebuilds.
- `commit_local` must save events and clock state as one atomic step. Both must be durable before it returns.

## 10. Where each rule is checked

Run it with `core/sim/scripts/run-all.sh`. Results are in [core/sim/results](../sim/results).

- **Simulator rows named `p…`** run every rule above, with the action table. All must converge and lose nothing.
- **Rows named `r…`** ran the same with Start over rule A. They were removed with rule A when Sean chose rule B (section 3); their last numbers stay in the results files as a record.
- **Spike rows** (`a1`, `x3`, `f1` and so on) run the spike's rules and workload, and match its saved numbers.
- **Rows marked MUST FAIL** run deliberately wrong rules. If they stop failing, the checks have gone blind.
- **Green does not mean every rule is good.** The suite also asserts the old rules still fail.

**On every store (CORE-119):** `core-sim matrix --store sqlite` runs the same matrix on SQLite in memory, and `--store kv` on the browser's key-value store, reloaded from what it wrote at every restart, as a page reload does. `sim/tests/stores.rs` runs each `p…` row on memory, SQLite and the key-value store, seed for seed, and checks they give the same run step for step: the same view on each device, the same clock, cursor and unsent queue, the same batch offered to the server, and the same event log after every restart, every sign-out and once more at the end. A few rows also run on real SQLite files, closed and opened at each restart. Row `p16` adds sign-outs: one last round sends what is unsent, then the store is erased and the device signs in again with a new number. CI runs 12 seeds a row; `CORE_SIM_STORE_RUNS=2000` runs more, and a failure names the row and seed to replay. `bindings/api/tests/cross_store.rs` does the same through the facade, comparing screens, on two devices against the fake server. Results: [matrix-sqlite-10000.txt](../sim/results/matrix-sqlite-10000.txt), [matrix-kv-10000.txt](../sim/results/matrix-kv-10000.txt).

**Not tested here:** power loss (a killed process is tested, in `crates/store/tests/sqlite.rs`), real networks, real devices or real clock behaviour. More than 3 devices. Several profiles at once. A lost offline queue. A wrong server clock or a malicious client. Whether any of this makes sense to a person. Field rates of any failure. Section 11 adds one real server, on this machine's loopback address.

## 11. On the wire, and a sync round (CORE-158, CORE-159)

**The wire format.** An event crosses the network as one flat object with a `kind`, as `SyncEvent` in [the server's spec](../../server/openapi/openapi.json) says. Pushes send `{"events": [...]}` to `POST /api/v1/sync/events`, and pulls read pages from `GET /api/v1/sync/events?cursor=…&limit=…`.

| Core | Wire |
|---|---|
| Event id: device, seq | `device_id`, `seq` |
| HLC: milliseconds, counter | `time.wall_ms`, `time.counter` |
| Profile | `profile_sync_id` |
| Item or playlist | `item_id`, `playlist_id` |
| Progress, reset, watched, rating, track | `kind` plus `position_secs`, `seen` (a list of `device_id` and `seq`), `is_watched`, `rating`, `track` |
| Continue Watching removal, play counted | `kind` alone: `continue_watching_removed`, `play_counted` |
| Playlist add, remove, move | `kind` plus `item_id`, and `after_item_id` for add and move. Left out means the top. |
| Pull cursor | `next_cursor`, a string. Today it holds the arrival number, and the core keeps it as a number. |

**One example per kind** is in [wire-examples.json](../crates/sync/wire-examples.json), each paired with the same event in the core's own form. The client's converter ([sync.rs](../crates/api-client/src/sync.rs)) and the server's ([routes/sync.rs](../../server/crates/api/src/routes/sync.rs)) both have a test that reads every example both ways. So if either side changes its reading, a test fails.

**A pulled event the core can't read is skipped, and counted.** That covers a `kind` newer than the app. It is logged as a warning, and the cursor still moves past it, so one such event can't stop sync for good. The app needs an update to see it.

**A sync round** is what `Action::SyncNow` runs, in the facade:

1. **The first round with a server takes the server's numbers.** It reads the profile's number from `GET /api/v1/auth/session`, and asks `POST /api/v1/sync/device-ids` for a new device number. When the app gives the core a data folder (section 12), or the browser opens its store (section 15), the number and the server are saved with the clock state, so a restart keeps them and takes no new number. Without either the store is in memory, every start has lost its clock state, and section 2 says such a device must take a new number, so each start uses up one.
2. **Events written before that are kept.** No one has seen them, so they are renamed to the new numbers, in order, with their times. A reset's marks for the old device move with them, so a Start over made offline still clears what it cleared. Renaming them and saving the server is one atomic step.
3. **Push** the queue, then mark what the server acknowledged, taking any time it changed.
4. **Pull** pages of 200 from the saved cursor until a page is empty. A pull also brings back this device's own events, which is how a lost push reply is acknowledged.

A failure at any step shows as the `SyncStatus` problem, with its catalogue code, and is logged. Nothing queued is lost: the next round sends it again, and the server drops repeats. Only one round runs at a time. One asked for during another waits, then runs, so a change that arrived meanwhile is still pulled.

**Live updates.** When a push lands, the server tells the profile's other devices on the event channel, as `watch_state.changed`. The core's own channel then runs a round by itself. It does the same after a reconnect, because the server keeps nothing for a closed channel ([event-channel.md](event-channel.md)).

**Where it is tested.** `bindings/api/tests/sync_now.rs` runs two devices through the shared fake server on every run. The fake stores pushes, serves pages by cursor, and refuses a device number it didn't give. `bindings/api/tests/sync_real_server.rs` runs two devices through the real `mp-server` binary when `MP_SERVER_BIN` names one. The core's CI doesn't build the server, so there it says it was skipped.

**Not done yet.** A browser host has no way to give the core its `fetch`, so `SyncNow` only works on native targets for now. Nothing runs a round on a timer, or when the network comes back.

## 12. The facade's store on disk (CORE-161)

**What survives a restart.** A native app starts the core with a data folder: `startWithDataDir` in Swift and Kotlin, `Core::start_in` in Rust, and the Tauri host uses the app's data folder by itself. One SQLite file there, `sync.sqlite3`, holds the unsent queue, the clock state with the device number, the pull cursor, the event log, and the server those numbers belong to (migration 2 in [migrate.rs](../crates/store/src/migrate.rs)). So after a restart a change made offline is still queued and pushed by the next round, the round pulls on from the saved cursor, and the device keeps its number.

**Without a folder** the store is in memory, as before: a restart loses what wasn't synced, and the next round takes a new number. The WebAssembly build has no SQLite; it keeps the same state in the browser's IndexedDB instead (section 15), or in memory when started with `CoreHandle.start`.

**A file that can't be read never stops the app.** At start the core reads the whole file once. If it can't (not a database, a damaged event, a newer schema than this build knows, or a server binding with no clock state), it moves the file aside as `sync.sqlite3.unreadable-<ms>`, with its `-wal` and `-shm` files, and starts a fresh one. Nothing is deleted. The fresh file has no clock state, so the next round takes a new number and the old one is never reused (section 2). A binding with no clock state counts as unreadable for the same reason: its number is gone, and making one up could repeat one. `SyncStatus` then shows `CORE.STORE_RESET`, a warning with nothing to do: "Your unsent changes on this device may have been lost; syncing again." Changes this device hadn't synced before the damage are lost; the rest comes back from the server. If even a fresh file can't be made, the core runs in memory and shows `CORE.STORE_FAILED`, which is blocking. Both go in the log.

**Which SQLite.** Apple builds link the system's SQLite (`-lsqlite3`): every Apple OS ships one, and bundling a second copy nearly doubled the core in a linked app. The package declares the link in its module map and in `Package.swift`, so apps need do nothing. The store needs SQLite 3.14 or newer (rusqlite's floor; it uses WAL, from 3.7.0, and `WITHOUT ROWID`, from 3.8.2); the package's floors are iOS, tvOS and macOS 26, which ship far newer. Android, Windows and Linux compile SQLite into the core (`bundled`), because Android's NDK gives apps no system SQLite.

**Once synced with a server, always that server.** Its events carry that server's numbers, and with a folder that holds across restarts. Pointing it at another server shows `CORE.BAD_REQUEST`. Until a sign-out, or forgetting the server, clears it (section 14).

**The access token is never saved and never printed.** `Action`'s Rust `Debug` blanks any field named like a token, password or secret. The core blanks every token it was given from each log line, from the log when it is read out (lines restored from before a restart included), and from a sync problem's text. An error from the JSON router never quotes a string it was given. What Swift, Kotlin and TypeScript print for their own copy of an `Action` is generated code the core doesn't control, so hosts must not log actions.

**Where it is tested.** `bindings/api/tests/sync_restart.rs` restarts devices against the fake server: an offline change survives and is pushed after the restart, the device number is kept, the cursor is kept, a damaged file and a lost clock both lead to a fresh store and a new number, a different server is still refused, and a folder that can't be made runs in memory. `bindings/api/tests/secrets.rs` checks the token never shows. `sync_real_server.rs` restarts the phone part way through, against the real server.

## 13. Live progress for admins is not watch history (SRV-292)

**The answer first.** While a server playback session runs, the core tells the server where the player is, so an admin's list of sessions shows it live. That report is only for the admin's screen. Resume points, Continue Watching and watched marks come from the watch history in sections 2 to 6, which `SyncNow` pushes and pulls. A progress report never writes an event, never touches the queue, and the server never reads a resume point from it.

**How the core learns the session.** The host starts the session itself (`POST /api/v1/playback/sessions`) and passes its `session_id` with `Action::ServerSession { item, sessionId }`, before or after `Player` `started` for that item. It lasts until the core's session for the item ends. A newer one replaces it; an empty id forgets it.

**What is sent, and when** (`PUT /api/v1/playback/sessions/{id}/progress`, in [report.rs](../bindings/api/src/report.rs)):

| What the player did | Sent |
|---|---|
| Started, paused, resumed, stalled, stall ended (a change of state) | At once: `playing`, `paused` or `buffering`, with the position |
| Ticks and seeks (a new position, same state) | At most every 10 s (`REPORT_EVERY_MS`), counted from the last report queued |
| Stopped, failed, or another item started | The last position once, as `paused`: the server has no stopped state. Ending the server session is the host's `DELETE`. |

- **One request at a time.** A report made while another is on its way waits, and a newer one replaces it, so only the latest is ever sent.
- **A failure waits.** 5 s after the first failure in a row, doubling to 5 minutes; a success starts again from nothing. The next try sends the latest report. A `404` means the session has ended or isn't this profile's: nothing more goes to that session until the host names it again.
- **Playback never waits on it.** Reports go from their own thread, with a client that tries each request once with a 5 s limit. Failures show on no screen.
- **Offline, or no session: nothing is sent.** With no server (`UseServer`) or no named session, reports are dropped, not queued. Watch history still saves as always, and syncs when the network is back.
- **Native builds only for now.** The WebAssembly build has no threads to send from, so it sends nothing yet. The web app calls the route itself, by these same rules, in `web/apps/browser/src/progress.ts`; when leaving the player or hiding the page, its last report gets one try at once instead of waiting out a failure's back-off, since the session is about to end.
- **The 10 s is a constant**, not a `CoreConfig` field: adding a field to that record would break the ABI.

**Where it is tested.** `bindings/api/tests/progress_reports.rs` runs it against the fake server: the cadence, a change of state at once, one request at a time with the ones in between dropped, the waits after failures, a `404` ending it, and nothing sent without a session or a server. The rules alone are unit tests in `report.rs`. `bindings/api/tests/progress_real_server.rs` starts a real session on a real `mp-server` with a film FFmpeg makes, and reads each state, and a position clamped to the film's end, back from `GET /api/v1/admin/playback-sessions` as the owner. It runs when `MP_SERVER_BIN` and `MP_TEST_FFMPEG` are set, and says it was skipped otherwise.

## 14. Signing out, and forgetting a server (CORE-169)

**The answer first.** `Action::SignOut { forgetUnsent }` sends what this device hasn't sent yet, tells the server to sign the device out, then forgets the server and everything the core kept for it. Afterwards the core is as on a first start: the next sign-in, to this server or another, is accepted and takes a fresh device number. Watch history that reached the server stays there, for the person's other devices and their next sign-in. `Action::ForgetServer` is for a server that is gone for good: the same, with no network at all.

**The steps, in order** (`sign_out` in [facade.rs](../bindings/api/src/facade.rs)):

1. **The event channel stops.** Every channel opened with `open_event_channel` is told to close, so none starts a sync round meanwhile. The core keeps only a stop handle for each: the host still holds the channel, and closing or dropping it joins its thread.
2. **Playback and live progress stop.** A running playback session ends and saves where it got to, so the next step can send it. Live progress reports (section 13) are dropped, including one waiting to be retried, and a request already on its way is not retried.
3. **One last sync, if anything is unsent** and `forgetUnsent` is false. Changes set aside for another profile count as unsent (section 19); they can't go until that profile is on, so the refusal says so. If changes are still unsent after it, **sign-out is refused**, nothing is forgotten, and `SyncStatus` shows `CORE.UNSENT_CHANGES` (blocking, retryable, fix `retry`): "2 changes haven't reached the server yet. Try again when it can be reached, or sign out anyway and lose them." with the reason the sync failed after it. The app offers trying again, or signing out anyway with `forgetUnsent: true`. The event channel stays stopped; the app can start it again if the person stays signed in. A sign-out with no server named since the app started can't send anything, so it is refused the same way when changes are unsent.
4. **The server is told** with `POST /api/v1/auth/sign-out`, signed in with the device's access token. The server then refuses the device's access and refresh tokens, and closes its event channel. It is tried once, for at most 5 s. A failure is logged as a warning and never stops the sign-out: the person asked to leave, and the server can't be reached to say no. Until the server learns of it some other way, those tokens keep working there. `ForgetServer` skips this.
5. **Everything is forgotten.** The token is overwritten with zeros in the core's two clients and in its list of secrets to blank from logs, after one last blanking pass over the log ring. The server binding, the device number, the pull cursor, the unsent queue and the event log go from the store in one step. On disk, SQLite's `secure_delete` overwrites freed space with zeros, `VACUUM` rebuilds the file without its old pages, and a `TRUNCATE` checkpoint empties the write-ahead log, so nothing of the old account can be read from the files. Any older copy set aside as unreadable (section 12) holds the same account's history, so it is deleted too. The engine starts again on this install's own numbers. Every item screen that showed history hears that it changed, and so do `SyncStatus` and `LiveEvents`.

**If the store can't be cleared**, the core goes on with an empty store in memory, so the old account's history isn't used again while the app runs, and `SyncStatus` shows `CORE.STORE_FAILED`: "Signed out, but the watch history saved on this device couldn't be cleared, so it may come back when the app restarts."

**What the core doesn't do.** Since CORE-024 the core deletes the refresh token it kept in the app's secure storage (section 16) as part of step 5; a refresh token the app kept itself, outside `SignedIn`, is still the app's to delete. Copies of the token made briefly for a request, and the app's own copies, are freed without being overwritten; the core can only wipe the copies it keeps. There is no confirmation step inside the core: the app asks the person first.

**Where it is tested.** `bindings/api/tests/sign_out.rs`, against the fake server: signing out with nothing unsent, then another server accepted across a restart with a fresh number; unsent changes sent first and still on the server for another device; with the network cut, refused with the count, then `forgetUnsent: true` going ahead with no last sync; no token, server address or item id left in any file, the set-aside copy deleted; the old access token refused by the server; the event channel's thread ending; `ForgetServer` sending not one request; a sign-out after a restart with no server named. Unit tests in `facade.rs` check the token is gone from the core's memory, a refused sign-out keeps it, and a progress report waiting to be retried is dropped. `bindings/api/tests/sync_real_server.rs` signs out of a real `mp-server`: the unsent change reaches another device, the old refresh and access tokens are both refused, no token is in the files, and a second real server is accepted.

## 15. The browser's store (CORE-118)

**The answer first.** In a browser, the core keeps the same sync state as the native file in section 12: the unsent queue, the pull cursor, the device number with its clock, the event log, and the server they belong to. It keeps them in the browser's IndexedDB, so a reload or a closed tab keeps them, and the device keeps its number. The host asks for this with `CoreHandle.open(configJson, optionsJson)` instead of `CoreHandle.start`, which still keeps everything in memory.

**How it is kept** ([kv.rs](../crates/store/src/kv.rs), [bindings/wasm](../bindings/wasm/src/lib.rs)). IndexedDB only answers later, and the engine wants its answers at once. So the core holds the state in memory as `KvStore`, and after each call hands the host what changed. The host writes it in one IndexedDB transaction before that call's promise resolves, so the steps the engine makes atomic stay atomic. Writes go one after another: a write that fails is kept, shown as `CORE.STORE_FAILED`, and written again before anything newer. A tab closed while a call is still running loses that call's change only, as if it had not happened; nothing of it was sent. Each value is a JSON string under a plain key (`clock`, `cursor`, `binding`, `queue/<n>`, `log/<device>/<seq>`, and `format`, now 1). A newer format is refused, never guessed at.

**Options.** `{"storage": "browser" | "memory", "name": "…"}`, both optional. `name` is the database, `mp-core` by default; one per app.

**One tab writes.** Two tabs of the same app must not both write: each would write over the other's queue and clock, and could repeat an event number. The tab that opens the store first takes the Web Lock `mp-core-store:<name>` and holds it until it closes, or calls `close()`. A tab that finds the lock taken runs in memory, and `SyncStatus` shows `CORE.STORE_FAILED`, saying "this app is open in another tab of this browser, which keeps the changes". Its changes last only while it is open, and it never takes the store over, even after the first tab closes; a reload does. The web app's own locks (`mp-events:<deviceId>` for the event channel, `mp-refresh` for token refresh) have other names, so they never meet this one. A browser without Web Locks runs in memory the same way, rather than risk two writers. Web Locks only exist on https pages and on localhost, so **a server reached over plain http on the home network keeps nothing in the browser**, and says so.

**When the store can't be used.**

| What happened | What the core does |
|---|---|
| The saved entries can't be read: not text, not JSON, a newer format, an unknown key, an event under the wrong key, or a server binding with no clock state | Moves every entry to `unreadable-<ms>/<key>` in one transaction, deleting nothing, and starts fresh, which takes a new number at the next round. `CORE.STORE_RESET`, a warning, as in section 12. |
| The browser refuses storage (blocked, turned off, an error opening the database) | Runs in memory. `CORE.STORE_FAILED`, with the browser's reason. |
| Another tab holds the store, or there are no Web Locks | Runs in memory. `CORE.STORE_FAILED`, saying which. |
| A write fails (storage full, for one) | Keeps the writes for the next call. `CORE.STORE_FAILED` until an action saves again. |

**Private windows.** Today's browsers give a private window a store of its own and delete it when the window closes. The core can't tell it from a normal one, so it works there as usual, and the browser forgets it at the end. Where a browser refuses storage instead, the core runs in memory and says so, as above.

**Shared computers.** A sign-in marked shared-computer (the server's `shared_computer`, read in `web/apps/browser/src/session.ts`) must leave nothing on the computer. The host opens the core with `{"storage": "memory"}`. Then the core makes no database, writes nothing to the browser, and shows no problem, because it is by choice. The host has to know which kind of sign-in it is before it opens the core. If a sign-in turns out to be shared-computer after the core opened the browser's store, the host signs out (below) and opens it again in memory. The web app doesn't run the core yet, so nothing calls this today.

**Signing out** (section 14) clears every entry in one transaction, the set-aside copies too, and writes only the fresh clock of this install's own numbers. The browser, not the core, decides when the freed space on disk is overwritten: unlike SQLite's `secure_delete`, the core can't wipe it.

**Size.** The WebAssembly build (`release-size`, before wasm-bindgen) went from 1,305,810 to 1,444,543 bytes, 138,733 more (11%); gzipped, from 333,444 to 373,615, 40,171 more. That is the key-value store, reading its JSON, and IndexedDB's bindings from `web-sys`. No new crate came in: `web-sys` is from the wasm-bindgen project (MIT or Apache-2.0) and was already in the lock file, and each of its features adds only the calls it names. The size check (`size-baseline.tsv`) has no WebAssembly rows yet, so these numbers are only here.

**What it doesn't do yet.** The browser still can't sync (section 11), so a browser device keeps its own install's numbers until it can; the server binding and its number are kept and tested natively. The simulator's cross-backend check (CORE-119) doesn't run on `KvStore` yet.

**Where it is tested.** `crates/store/tests/contract.rs` runs the whole backend contract on `KvStore`, loading it again from its written entries at each reopen. `crates/store/tests/kv.rs` checks what it refuses to load, that set-aside copies are skipped and a sign-out clears them, and that a failed write goes first and a newer one wins. `bindings/api/tests/browser_store.rs` runs the facade on it against the fake server, with a map standing in for IndexedDB: a reload keeps the queue, the number, the cursor and the server; a different server is still refused; damage and a lost clock start fresh with a new number; sign-out and forgetting the server leave only the fresh clock; a failed write is shown and written next time. `scripts/browser-store-test.sh` runs [bindings/wasm/tests/browser](../bindings/wasm/tests/browser/run.mjs) in headless Chromium on real IndexedDB: a page reload keeps the queue and the number, with no event number used twice; damage (bad JSON, a value that isn't text) starts fresh and sets the old entries aside; sign-out leaves only the fresh clock; a shared-computer sign-in makes no database; a second tab runs in memory, says so and writes nothing, and a later tab takes the store over; `close()` hands it over; refused storage and a browser without Web Locks run in memory and say so. CI runs it in the bindings job.

## 16. Tokens, secure storage and silent refresh (CORE-024)

**The answer first.** An app signs in by itself (a password, a device code or a passkey) and hands the core both tokens with `Action::SignedIn { serverUrl, accessToken, refreshToken }`. The core keeps the access token in memory and the refresh token only in the app's secure storage, and refreshes by itself from then on. A call the server answers with `401 AUTH.TOKEN_EXPIRED` refreshes once and is sent once more, and many calls at once cause one refresh. If the server refuses the refresh, the core signs the device out cleanly and `SyncStatus` shows `CORE.SIGN_IN_ENDED`. No token is ever written to a file, the SQLite store, the browser's store or the log.

**Secure storage is a callback the app implements** (`SecureStore`, core/05 section 3.5): `get(key)`, `set(key, value) -> bool` and `delete(key)`, each quick and synchronous. The core keeps one entry, under `mp.core.refresh-token` (`REFRESH_TOKEN_KEY`).

| Host | How it gives one | What it keeps the token in |
|---|---|---|
| Swift | `handle.useSecureStore(store)`, a class conforming to `SecureStore` | The Keychain, not synced to iCloud |
| Kotlin | `handle.useSecureStore(store)`, a class implementing `SecureStore` | Keystore-backed encrypted storage |
| WebAssembly | `handle.useSecureStore({get, set, delete})`, or `wasmTransport(start, { secureStore })` | In a browser, nothing: the server keeps the refresh token in its `refresh_cookie`, which no script can read. A packaged TV web app: its own encrypted store |
| Tauri | `Bridge::use_secure_store`, from the desktop app's Rust | The Keychain, Credential Manager or the Secret Service |

Give it right after starting, before `SignedIn`. A refresh token given before it is kept in memory and moves there when it comes. With no secure storage at all, the refresh token stays in memory only: syncing works until the app closes, and the next start needs a new sign-in.

**After a restart** the app sends `Action::ResumeSignIn { serverUrl }`. The core then has no access token, so its first call refreshes with the kept refresh token and goes on as after `SignedIn`. With a data folder the device keeps its sync number too (section 12). `UseServer` still works as before, for an app that refreshes by itself; the core then has no refresh token, and an expired answer shows as `AUTH.TOKEN_EXPIRED`.

**Silent refresh** (`core_api_client::refresh`, [api-client.md](api-client.md)). Each server link has one refresher, shared by the sync round, live progress reports and the event channel.

1. **Once per call.** A call that gets `AUTH.TOKEN_EXPIRED`, or is made with no access token, gets a fresh one and is sent once more. If that fails too, its answer is the call's: never a third try.
2. **Many callers, one refresh.** The refresh holds the refresher's lock across the network. A caller that waited for it gets the new token with no request of its own. This is not only tidiness: a refresh token works once, and the server signs the device out when one comes back (RFC 9700, threat model TOK-3).
3. **The event channel** sends the access token on its upgrade. A `401` there refreshes once and tries the upgrade once more, before stopping as `NotSignedIn`.
4. **No answer is not a refusal.** A refresh that gets no answer, or a busy server, fails that call and changes nothing; the next call tries again with the same refresh token. The refresh is a `POST`, so the retry policy sends it again only when it never reached the server: one that may have run is never repeated, since a repeat would look like reuse.
5. **The new refresh token goes to secure storage at once**, in place of the old one. If the store won't keep it (a locked keychain, say), the core holds it in memory and uses it next time, so the used one is never sent again, and `SyncStatus` shows `CORE.STORE_FAILED`: "Your sign-in couldn't be saved on this device, so you'll need to sign in again after the app closes."

**A refused refresh ends the sign-in.** The server answers `401` when the device was signed out or revoked, the refresh token ran out, or a used one came back. The refresher then sends nothing more, and every waiting caller gets the same answer. At the end of that call, or at the start of the next one if it happened on another thread, the facade signs out as `ForgetServer` does (section 14, with no network: the server has already ended it), which also deletes the refresh token from secure storage. `SyncStatus` shows `CORE.SIGN_IN_ENDED` (blocking, fix `sign_in`, code 94): "This device was signed out, because the server no longer accepts its sign-in (AUTH.TOKEN_REVOKED). Sign in again.", with how many unsent changes were lost, if any. It stays shown through later actions until the next sign-in or sync, so the person sees why.

**Secrets.** Every token the app gives, and every pair a refresh makes, goes on the core's list of secrets and is blanked by value from every log line and problem text, as in section 14; the log ring also blanks anything shaped like `mpa_…` or `mpr_…`. The core's own copies are overwritten with zeros when replaced and at sign-out.

**Where it is tested.** `crates/api-client/tests/refresh.rs`: one refresh and one more try; never a third; eight callers on two clients at once cause one refresh; a refused refresh is told once and never sent again; no answer keeps the sign-in; a token the keeper can't keep is used from memory; no token at all refreshes first. `bindings/api/tests/token_refresh.rs`, through the facade: an expired token refreshed during a sync, with the new refresh token in secure storage and the same device number; eight syncs and the event channel at once cause one refresh; a restart resumes from the kept refresh token; a refused refresh signs out with `CORE.SIGN_IN_ENDED`, deletes the kept token and sends nothing more, and a new sign-in works; one refused on the channel's thread signs out at the next call; a locked keychain; sign-out deletes the token; no token (old or new, access or refresh, with or without a prefix) in any file of the data folder, the log or the browser's store. `bindings/wasm/tests/browser/run.mjs` checks in headless Chromium that the refresh token reaches the host's store, not IndexedDB, and that sign-out deletes it.

**Not done yet.** The browser build has no network transport (section 11), so it doesn't refresh: the web app refreshes through its cookie itself. `SecureStore` keeps text, where core/05 sketches bytes, and has no `capabilities()` yet (core/07 section 6.3, issue 2). Signing in with a code is in the core since CORE-023 (section 17), on native builds; another kind of sign-in is still the app's own, ending with `SignedIn`.

## 17. Signing in with a code (CORE-023)

**The answer first.** A TV signs in with a code the way RFC 8628 describes, and the server has offered since SRV-033. The app calls `startDeviceSignIn(serverUrl, deviceName)` and draws the `DeviceSignIn` screen: a short code such as `BCDF-GHJK`, the address to type it at, and the same address with the code filled in for a QR code. A person signed in on a phone or computer approves it. The core then signs in exactly as after `Action::SignedIn` (section 16): the access token in memory, the refresh token only in the app's secure storage. Nothing to poll or time in the app.

**How each host starts it.**

| Host | Start | Cancel |
|---|---|---|
| Swift, Kotlin | `handle.startDeviceSignIn(serverUrl, deviceName)`; listeners hear each change from the core's thread | `handle.cancelDeviceSignIn()` |
| Rust (tests, Tauri later) | `core_api::start_device_sign_in(&core, url, name, settings, after)` | `core.cancel_device_sign_in()` |
| WebAssembly | `handle.startDeviceSignIn(...)` shows `failed` with `CORE.DEVICE_SIGN_IN_UNAVAILABLE` (below) | `handle.cancelDeviceSignIn()` |

The platform sent to the server is the `surface` the core started with. `deviceName` is what the person approving sees.

**What the screen shows** (`ViewState::DeviceSignIn`, `DeviceSignInState`):

| State | Means | Code shown | Ends it |
|---|---|---|---|
| `idle` | Nothing started since the core did | no | |
| `starting` | Asking the server for a code | no | |
| `waiting` | Showing the code, asking at the server's interval | yes | |
| `networkTrouble` | The last try got no answer, or a `5xx`; still trying, waiting longer each time | yes | |
| `approved` | Signed in | no | yes |
| `expired` | The code ran out (`DEVICE.CODE_EXPIRED`) | no | yes |
| `denied` | Turned down on the server (`DEVICE.ACCESS_DENIED`) | no | yes |
| `cancelled` | The app cancelled, or signed out | no | yes |
| `failed` | It couldn't start, or the server gave another answer that ends it; `problem` says why | no | yes |

`expiresInSecs` is the code's whole life, `secondsLeft` what was left when the screen was read (count down from it on the app's own timer: the screen changes with the state, not every second), and `pollEverySecs` the wait before the next question.

**Rules.**

1. **One at a time.** Starting again stops the one before; its code is never asked about again.
2. **The server's interval.** The first question goes one interval after the code arrives. `DEVICE.SLOW_DOWN` adds 5 s for the rest of that code's life (RFC 8628 section 3.5). A `429` waits for its `Retry-After`, at least.
3. **No answer is not the end.** A poll with no answer, or a `5xx`, shows `networkTrouble`, with the code still on screen and the `NET.*` problem, and the core waits twice as long each time, from the interval up to 60 s, never past the code's end. The next answer puts it back to `waiting` at the server's interval. A start that gets no answer shows `failed`; the app offers starting again.
4. **It stops for good** on approval, denial, the code running out (by the server's answer or the core's own count, whichever is first), a cancel, or sign-out (`SignOut` and `ForgetServer` cancel one still waiting). Nothing more is sent after that.
5. **Approval goes through section 16.** The pair is handed on as `SignedIn` hands it: the refresh token to secure storage and nowhere else.
6. **A late or wrong approval is not used.** Tokens that arrive after a cancel, or for a server other than the one this core already syncs with (that shows `failed` with `CORE.BAD_REQUEST`), are never kept. The core signs them out on the server, once, for at most 5 s, so no forgotten sign-in is left working there.
7. **The device code is a secret.** It is kept in memory only, blanked by value from the log and problem texts (the log ring also blanks anything shaped like `mpd_…`), and overwritten when the flow ends. The short user code is meant to be seen, but the log has no need of it either. The core's own log lines say only which state it reached.
8. **The core holds itself weakly.** The polling thread holds the core weakly, so a TV app that closes its core stops it too.

**The WebAssembly build** has no threads to poll from and no network transport (section 11), so there `startDeviceSignIn` shows `failed` with `CORE.DEVICE_SIGN_IN_UNAVAILABLE` (new, code 96, fix `update_app`). A packaged TV web app signs in by code itself for now, and sends `SignedIn`.

**Where it is tested.** `bindings/api/tests/device_sign_in.rs`, against the fake server with a 20 ms "second": approval signs in with the refresh token only in secure storage, and syncing works; denial; expiry by the server's word, and by the core's own count with every poll dropped; `DEVICE.SLOW_DOWN` adds 5 s and the core keeps to it; a cancel while waiting stops at once; tokens that arrive after a cancel are signed out on the server and never kept; a dropped network shows `networkTrouble` with growing waits and recovers; a start with no server fails; starting again replaces the first; sign-out cancels; an approval for another server is not used; no token or device code in any file, the log or the keychain beyond the refresh token. `bindings/api/tests/sync_real_server.rs` runs an approval against a real `mp-server` at its own 5 s interval. `bindings/wasm/tests/browser/run.mjs` checks the WebAssembly build says it can't. `src/device.rs` has unit tests for the backoff and for reading each answer.

**Not done yet.** The WebAssembly build (above). Tauri's `Bridge` has no start call: a desktop app has a keyboard, and signs in with a password. Signing in from the local network's admin queue (`POST /api/v1/device-codes/local-requests`, SRV-039) isn't in the core. The screen's text comes from design (CORE-081).

## 18. The metadata cache, and which profile sees it (CORE-031)

**The answer first.** Screens read the catalogue from the core's own cache, at once, and the core then asks the server again. A cached answer belongs to the profile it was fetched for, and is shown only to that profile, and only while the core knows for certain which profile this device is on. During a profile switch, and after one that may or may not have reached the server, no screen shows anything cached. A child's profile never sees a grown-up's answer, not even for a moment.

**What is cached.** The first page of five questions, each the server's JSON as it came (keys sorted, no spaces, so the same content always reads the same):

| `CatalogueQuery` | Call | Read it as |
|---|---|---|
| `libraries` | `GET /api/v1/libraries` | `LibraryList` |
| `libraryItems { libraryId, parentId }` | `GET /api/v1/libraries/{id}/items`, with `parent_id` for a show's seasons or a season's episodes | `ItemList` |
| `item { itemId }` | `GET /api/v1/items/{id}` | `ItemDetail` |
| `home` | `GET /api/v1/home` | `Home` |
| `search { text }` | `GET /api/v1/search?q=…` | `SearchResults` |

They live in the same store as the sync state on every host ([cache.rs](../crates/store/src/cache.rs)): two cache tables in the SQLite file (rebuilt, never migrated, when their version changes), `cache/<profile>/<query>` and `cache-owner` entries in the browser's store, and a map beside the sync state in memory. The rules are written once, in `MetadataCache`, over all three, so they can't differ.

**Reading and refreshing.**

1. `snapshot(Catalogue { query })` gives the cached answer at once (`bodyJson`), with `ageSecs`, how old it is, and `stale`, set when a server event said it may be out of date. Nothing goes over the network. With nothing kept for this profile, `bodyJson` is empty.
2. The app then sends `Action::RefreshCatalogue { query }`, off the main thread. The core asks the server and keeps the answer for the profile it asked for.
3. The `Catalogue` screen is named as changed only when what it shows changed: a new body, a stale one made fresh, or a problem that came or went. The same answer again changes nothing, though the age starts again from zero.
4. A failed refresh keeps the cached answer and shows `problem`. Two failures change the cache: `404` (the item or library is gone, or out of reach now) forgets that answer, and `POLICY.OUTSIDE_TIME_WINDOW` (SRV-037) forgets everything kept for that profile.

**The profile rule.** The profile is the server's profile ID (`prf_…`). The cache records who its answers belong to: the server, and the profile the server last confirmed this device is on, or "unknown". Three guards hold the rule, and each has a test that fails without it.

1. **A read names the profile.** The cache never returns another profile's record, whatever the store holds. With the profile unknown, nothing shows.
2. **A switch makes the profile unknown first.** `Action::SwitchProfile { profileId, pin }` sets the profile to unknown, in the store too, and names every `Catalogue` screen read so far as changed, before the request leaves. Only the server's answer names the new profile; its answers then show, marked stale, since events for it may have been missed while it wasn't on. If the app stops half way, the next start shows nothing until the server is asked (`GET /api/v1/auth/session`). A refused switch (`4xx`, such as a wrong PIN, `AUTH.BAD_CREDENTIALS`) goes back to the profile before, which the server kept; any other failure leaves it unknown. The problem shows on `SyncStatus`. The PIN is blanked like a token.
3. **An answer that crossed a change is thrown away.** Every refresh notes the epoch it started in, and the epoch moves on at every profile change, server change and sign-out. An answer that comes back in a later epoch, or for another profile, is neither kept nor shown: the server may have answered it for either profile.

A profile is learned from the server when unknown: at the first refresh, and after a switch that may not have landed. The core is the only one that may switch the profile; a host that switched it some other way would make guard 3 blind until the next start.

**What each server event marks stale.** Only what it touches, of every profile.

| Event | Marks |
|---|---|
| `library.changed`, `created` or `updated` (its name or type) | the library list |
| `library.changed`, `folders_changed`, `deleted`, or a change this build doesn't know | the library list, everything in that library (its item lists, its items' details), home and every search |
| `library.items_changed`, an item `updated` | every answer that shows that item |
| `library.items_changed`, an item `added` (or a change this build doesn't know) | every answer that shows it, the list it joins (that library, under its parent), home and every search |
| `library.scan_progressed`, `finished` or `ended` | the library list, everything in that library, home and every search |
| `library.scan_progressed`, `running` | nothing |
| `watch_state.changed` | home |
| The event channel reconnected (events were lost) | everything |

"Shows" means the item's ID is somewhere in the answer. Each marked screen is named as changed, so it reads again and shows the `stale` mark, and the app refreshes it.

**Size.** At most 1,000 answers and 16 MB of JSON, all profiles together (`CacheLimits::default`). Past either, the answers written longest ago go first; a refresh counts as a write. The answer just written always stays, even if it alone is over the cap. Reads don't count, so a read never writes.

**Clearing everything.** A sign-out and forgetting a server (section 14) erase the store, cache included: SQLite deletes the rows with `secure_delete` and `VACUUM`, the browser's store clears every entry. Every `Catalogue` screen read so far is named as changed, and shows nothing. Naming another server with `UseServer` (only possible before the first sync, section 11) clears every answer from the first server first. A tvOS cache purge clears it too.

**Where it is tested.** `crates/store/tests/cache.rs` runs every rule on memory, a SQLite file and the browser's store, with reopens, and checks the three agree: no profile reads another's record; only a real change counts; each row of the event table marks exactly its answers, and the marks survive a reopen; the oldest-written go first and the newest stays; removing, forgetting a profile and clearing last through a reopen; sign-out erases the cache on disk and in the browser; a damaged cache entry costs the cache, not the sync state. `bindings/api/tests/catalogue_cache.rs`, through the facade against the fake server: a restart shows the cached home at once with its age, asking the server nothing, then a refresh brings the change; the same answer again names no screen, for each kind; each server event and a reconnect mark exactly their screens; a missing item is forgotten while a server that's away keeps the answer; sign-out leaves no answer, after a restart or in the file's bytes; another server never shows the first one's answers; a child sees none of the grown-up's answers, keeps its own through a restart, and a wrong PIN changes nothing; with the switch held at the fake server, nothing shows and the store already says "unknown"; a child's refresh answered for the grown-up after a switch is kept for neither; and one script of refreshes, events, switches, restarts and a sign-out shows the same on memory, SQLite and the browser's store (memory has no restart, so its last problems aside).

**Not done yet.** Later pages of a list or a search aren't cached. Time windows are the server's: offline, a child's profile still shows its own cached answers outside its hours, though nothing can play without the server. Switching the profile moves sync with it (section 19). The browser build can't refresh, having no network transport (section 11), so there the cache only holds what a host could give it, which today is nothing. CORE-062's home view model and CORE-064's local search will read from this cache.

## 19. Sync after a profile switch

**The answer first.** `Action::SwitchProfile` moves sync to the new profile with it. Changes the profile before hadn't sent go to the server first. Any that can't go are set aside on the device, tied to that profile, and sent the next time it is on. One profile's watch state is never sent as another's. The device number and the clock stay; the pull cursor and the event log start again for each profile.

**What the server does.** It keeps one log per profile ([server/crates/sync](../../server/crates/sync/src/lib.rs)). A push is checked against the profile the device's token is on *now*: one event naming any other profile refuses the whole batch with `403 SYNC.WRONG_PROFILE`, and nothing of it is stored. A pull returns only that profile's events, and its cursor is that profile's own arrival number. The switch route (`PUT /api/v1/auth/session/profile`, SRV-037) keeps the device's tokens, which name the new profile from the next request, and the same device numbers. So once the server has switched, the old profile's events can't be pushed at all, and a cursor from one profile means nothing in another's log.

**The rules.**

| Rule | What it says | Why |
|---|---|---|
| **Send first** | Before the switch request leaves, playback stops (saving where it got to, under the profile it was watched on), and one round sends what is unsent, while the server is still on that profile. | The only moment the old profile's changes can be pushed. |
| **Set aside what didn't go** | When the server confirms the switch, every unsent event is set aside under the profile it names, durable like the queue. The new profile's own set-aside events come back as its queue, in the order they were made. | A failed send loses nothing, and can't go as the new profile's. |
| **Event log and cursor start again** | They are emptied at each switch. The next round pulls the new profile from its start. | The server's cursor is per profile. Both are a cache (section 9), so nothing is lost. |
| **Device number, clock and next event number stay** | They belong to the device, so an event id is never used twice, whatever the profile. A device that loses its clock state starts after the set-aside events too. | The server's repeat check is per profile, but one counter leaves no doubt. |
| **Before the first sync, refuse** | Changes made before this device ever synced carry no server profile yet: the first round names them for whichever profile is on then. If any are still unsent after the send, the switch is refused, nothing changes, and `SyncStatus` shows `CORE.UNSENT_CHANGES`. | Otherwise they'd count for the new profile. |
| **A refused switch changes nothing** | A `4xx` (a wrong PIN, say) leaves sync on the profile before. | The server kept it. |
| **A switch in doubt is asked about** | Any other failure may or may not have reached the server. The next round first asks `GET /api/v1/auth/session` which profile the device is on, and moves sync there. The doubt is kept in the store (the cache's "unknown" profile, section 18), so a restart still asks. | A push made blind would be refused, or worse, a pull would read one profile's events into another's view. |
| **Two more guards** | A push the server refuses with `SYNC.WRONG_PROFILE`, or a pulled page holding another profile's events, also makes the round ask, move sync to the server's profile, and push or pull again from there, once. | They catch a switch the core didn't see land, whatever the reason. |
| **Sign-out counts set-aside changes** | They count as unsent (section 14). They can only go while their profile is on, so the refusal says so. | Signing out would lose them. |

**What the person sees.** After a switch, `PlayState` screens show only the new profile's watch state: its own set-aside changes at once, the rest after the next `SyncNow`. Every item either profile had events for is named as changed. `SyncStatus` counts only the profile that is on; set-aside changes show in the sign-out refusal. A send that failed before the switch is logged, not shown: nothing was lost.

**Where it is kept.** The store trait gained `switch_profile` and `set_aside` ([store.rs](../crates/sync/src/store.rs)); each backend makes the switch one atomic step and passes the same contract tests ([contract.rs](../crates/store/src/contract.rs)). SQLite keeps set-aside events in a `set_aside` table (migration 3) and moves its server binding to the new profile in the same transaction. The browser's store keeps them as `aside/<arrival>` entries, still format 1, written in the same transaction as the rest. Memory keeps them beside the queue, and loses them with everything else at a restart.

**Where it is tested.** `crates/store/tests/contract.rs`, on memory, a SQLite file and the browser's store: a switch sets the queue aside, empties the log and the cursor, keeps the clock, survives a reopen and a purge, and brings the events back for their own profile; the engine never pushes one profile's events as another's and finds its change again after a switch back. `crates/sync/tests/engine.rs`: a lost clock starts after set-aside events; a switch the store can't make changes nothing. `bindings/api/tests/profile_switch.rs`, against the fake server, which refuses another profile's events as the server does, on all three stores: a switch then a sync works, and switching back picks up where it was; with pushes cut, the old profile's change is neither lost nor sent as the new one's, and goes as its own once that profile is on; set-aside changes survive a restart; sign-out counts them; a switch whose answer was lost is asked about before the next push, in the same run and after a restart; a push refused as another profile's, and a pull of another profile's events, move sync to the server's profile. `bindings/api/tests/sync_real_server.rs` runs a switch, a sync, and a switch back against the real `mp-server` when `MP_SERVER_BIN` names one.

**Not done yet.** Each switch pulls the new profile's whole history again, since the log and cursor aren't kept per profile; fine for a household, untested at large sizes. A playback session doesn't follow the switch: it ends, and the new profile starts its own (moving it is CORE-140). Set-aside changes of a profile that is never switched to again stay on the device until sign-out, which refuses while they're there. A host that switches the profile some other way than through the core is caught only by the guards above.
