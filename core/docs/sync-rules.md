# Sync rules

_The one source for every merge rule (CORE-149), and the table of user actions (CORE-150). The code is [core/crates/sync](../crates/sync). Written 2026-11-04 by Claude._

**Two parts here are working calls, not decisions.** The Start over rule (DR-52, section 3) and the action table (section 6) are Claude's calls until Sean reviews them. [CORE-148](../../backlog/core.md)'s acceptance says "rule chosen by Sean", so it is not met until he chooses. If he picks differently, this file and `START_OVER_RULE` in [rules.rs](../crates/sync/src/rules.rs) change together.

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

## 3. Start over: the reset rule (DR-52, working call)

A **reset** event carries the newest event its device has seen from each device, for that item. It clears only those events and older ones from each of those devices.

Progress from a device the reset never saw survives. So does anything newer from a device it did see.

**The cost.** If you press Start over while another device holds progress you have not seen, that progress comes back. In the simulator's harsh workload, about 26% of items with a Start over still show older progress at the end (5,900 of 22,873), and about 31% once Mark unwatched also resets (section 7). The old rule, "clear everything with an earlier timestamp", shows 2.2%, but it lost truly later progress in 523 of 10,000 runs at the plans' own ±10 minute skew. This workload is deliberately harsh, so a real home should see far less. Nobody has measured a real home.

**This favours "never lose progress" over "Start over always sticks".** That fits D8, but it is Sean's call.

**Swapping the rule is one line.** Both rules from DR-52 are always built. `START_OVER_RULE` in [rules.rs](../crates/sync/src/rules.rs) picks the one that ships, and every device and the server read it through `Rules::SHIPPED`. Rule A is `ResetRule::EarlierTimestamp`, rule B is `ResetRule::SeenPerDevice`. The reset event carries the same data under both, so the stored format doesn't change. If Sean picks rule A, change that line, this section, and the expected numbers in `core/sim` together.

How the two compare, with every other shipped rule on (simulator rows `p1` and `r1`, 10,000 runs at ±10 minutes):

| | Rule A: clear everything earlier | Rule B: clear only what was seen (ships) |
|---|---|---|
| Devices that disagree | 0 | 0 |
| Runs that lost truly later progress | 730 | 0 |
| Items still showing older progress after Start over | 2.4% | 31.4% |

With perfect clocks, rule A loses nothing either (row `r2`). Its losses come only from clock error.

Both rules are tested in [start_over_rules.rs](../crates/sync/tests/start_over_rules.rs): each against its own definition, in any order, with repeats, at skews up to a year, and through server compaction. Rule B never loses progress that truly came after the reset. Rule A loses it whenever the later device's clock runs slow enough.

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

The trait is `SyncStore` in [store.rs](../crates/sync/src/store.rs). The backends are `MemoryStore` and SQLite ([core/crates/store](../crates/store), CORE-030). The IndexedDB store is CORE-118. Each backend must pass the suite in [contract.rs](../crates/store/src/contract.rs).

- **Durable:** clock state and the queue. On tvOS these go in the `UserDefaults` journal, as one write ([core/03 §2.2](../../engineering/core/03-data-sync-offline.md)).
- **Cache:** the event log and the cursor. Safe to lose. After a purge the cursor restarts and the log rebuilds.
- `commit_local` must save events and clock state as one atomic step. Both must be durable before it returns.

## 10. Where each rule is checked

Run it with `core/sim/scripts/run-all.sh`. Results are in [core/sim/results](../sim/results).

- **Simulator rows named `p…`** run every rule above, with the action table. All must converge and lose nothing.
- **Rows named `r…`** run the same, with Start over rule A instead of rule B (section 3). They must converge. Their lost progress is counted, not failed, because it is rule A's known cost.
- **Spike rows** (`a1`, `x3`, `f1` and so on) run the spike's rules and workload, and match its saved numbers.
- **Rows marked MUST FAIL** run deliberately wrong rules. If they stop failing, the checks have gone blind.
- **Green does not mean every rule is good.** The suite also asserts the old rules still fail.

**On SQLite:** `core-sim matrix --store sqlite` runs the same matrix on SQLite in memory, and `sim/tests/convergence.rs` checks that SQLite gives the same outcome as memory, seed for seed, also on real files for a few runs. Results: [matrix-sqlite-10000.txt](../sim/results/matrix-sqlite-10000.txt).

**Not tested:** power loss (a killed process is tested, in `crates/store/tests/sqlite.rs`), real networks, real devices or real clock behaviour. More than 3 devices. Several profiles at once. A lost offline queue. A wrong server clock or a malicious client. Whether any of this makes sense to a person. Field rates of any failure.
