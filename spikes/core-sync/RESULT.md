# CORE-003 spike: sync convergence

_Status: **gate partly failed.** Convergence passes. "No lost progress" passes only if nobody presses Start over. Throwaway code, not product code._
_Run 2026-11-04. Rust 1.99.0 on an arm64 Mac. No outside crates. Raw output: [results/](results/)._

## The answer

[CORE-003](../../backlog/core.md) asks for 10,000 random runs across 3 simulated devices that converge with no lost progress.

- **Converge: pass.** All 3 devices and the server matched in every run, under every clock attack.
- **No lost progress, no Start over: pass.** 0 of 10,000 runs lost progress, and 0 of 100,000 in a longer run.
- **No lost progress, with Start over: fail.** 523 of 10,000 runs lost progress at the plans' own ±10 minute clock skew.

The cause is one rule, not the whole model.
"Max position unless explicitly reset" never says which events a reset removes.
The plain reading is "everything with an earlier timestamp".
A wrong clock can make progress that truly came later look earlier, and the reset then wipes it.

No CRDT library is needed, so the fallback in [plans/02 S-CORE-2](../../plans/02-shared-core.md) looks unnecessary.
(A CRDT is a data type that merges without conflicts.)
A small change to the reset rule took losses to 0 in every run tested, but it has a cost, described below.
**Sean needs to decide the reset rule.** This spike does not change any plan.

## What was built

- A hybrid logical clock (HLC): a timestamp that mixes wall-clock time with a counter, so it stays ordered across devices.
- An event log with the plan's merge rules for progress, watched, ratings, track choice, playlists and Continue Watching removal, plus the tech-stack play count.
- A server that holds the log and serves pull by cursor.
- A seeded simulation with random offline periods up to 30 days, reordering, duplicates, lost acknowledgements, clock skew, restarts and cache purges.

Each run is judged against what really happened in simulated true time, which the device clocks cannot fake.
Progress counts as lost if the final position is below progress truly made after every reset.

The 10,000-run set with Start over exercised these faults:

| Fault | Count |
|---|---|
| Events written | 706,360 |
| Duplicate deliveries | 160,857 |
| Events arriving out of timestamp order | 520,986 |
| Restarts | 75,395 |
| Cache purges | 14,926 |
| Offline periods (longest 29.7 days) | 47,214 |

## Results, 10,000 runs per row

Lost runs and diverged runs are out of 10,000.
"Wrong last write" is the share of last-writer-wins fields that do not hold the truly last write.

| Scenario | Diverged | Lost progress runs | Hidden from Continue Watching | Wrong last write |
|---|---|---|---|---|
| **Plan rules, no Start over, ±10 min** | **0** | **0** | 249 | 0.83% |
| **Plan rules, Start over, ±10 min** | **0** | **523** | 238 | 0.73% |
| Same, perfect clocks (control) | 0 | 0 | 0 | 0.00% |
| Same, ±2 s | 0 | 6 | 2 | 0.01% |
| Same, ±1 min | 0 | 131 | 76 | 0.20% |
| Same, ±1 hour | 0 | 1,442 | 538 | 2.16% |
| Same, ±7 days | 0 | 4,719 | 1,341 | 10.18% |
| One device 1 year ahead | 0 | 5,163 | 1,491 | 11.04% |
| One device 1 year ahead, no Start over | 0 | 0 | 1,417 | 10.88% |
| One device 30 years behind | 0 | 3,748 | 860 | 7.54% |
| Clock jumps up to ±1 day at restart | 0 | 3,313 | 1,091 | 6.20% |

The largest single loss was 7,200 s, which is the whole simulated film.

**These rates are not field estimates.** The workload is deliberately harsh: 3 items, heavy contention, and Start over on about 7% of user actions.
Use them to compare rules, not to predict how often a person would see this.

## Findings

### Rules that lose progress or intent

1. **Reset wipes truly later progress.** This is the gate failure. In [seed 24](results/trace-a2-first-lost-seed.txt), device 0 presses Start over. Nine minutes later device 1, which has not seen that, reaches 3655 s. Its clock is slower, so its event sorts first and is wiped. It takes only ±2 s of skew (6 runs).
2. **Max position itself is immune to clocks.** With no reset, a clock a year off lost nothing. This is the strongest result for the plan's rule.
3. **A bad clock spreads.** One event from a device a year ahead moved healthy devices' clocks 365 days ahead after one pull. They stay there after the bad clock is fixed. Any offline device then loses every last-writer-wins write until it syncs. The plans set no limit and no recovery. See A12 and A13 in [results/attacks.txt](results/attacks.txt).
4. **Later progress can stay hidden.** A Continue Watching removal hid 249 of 18,756 items with later progress at ±10 min, and 1,417 of 18,729 with a clock a year ahead. Position is kept, and the next report after syncing brings the item back.
5. **Queue compaction as written loses progress.** [core/03 §2.2](../../engineering/core/03-data-sync-offline.md) says "compacted to the latest per item". After a rewind that drops the larger position, and 1,073 of 10,000 runs diverged. [CORE-120](../../backlog/core.md)'s "10 progress events push as one" has the same problem.

### Things the plans leave open

6. **The documents disagree.** [plans/02 §5.4](../../plans/02-shared-core.md) says max position. [tech-stack §4.12](../../docs/tech-stack-evaluation.md) says "Resume position: last writer wins", which lost progress in 8,362 of 10,000 runs. It also adds "played beats a stale in progress", which the plans omit.
7. **Mark unwatched has no defined effect on position.** Field rules alone leave a film unwatched but resuming 200 s from the end. If the server derives watched from the 90% point, the flag flips straight back. 512 items ended unwatched and past 90% in the no-reset set.
8. **The plans do not list which actions send a reset.** Without one, a rewind from 3000 s to 1200 s resumes at 3000 s elsewhere, and Play again resumes near the end. Max position can only go back by explicit reset.
9. **No tie-break is written down.** Without one, equal timestamps were decided by arrival order, and 83 runs diverged. Comparing device id then event id gave 0 of 10,000 across 10,055 ties.
10. **Idempotency keys are undefined.** A key built from the event's own fields drops a real event as a retry if a device loses its clock state. This was shown only in a hand-written attack (A10). Random runs did not hit it. Use a unique event id.
11. **The cursor must be arrival order.** A cursor kept as a timestamp missed events in 8,939 of 10,000 runs. The plans say only "cursor".
12. **Server compaction has no rule for resets and tombstones.** Forgetting them after 7 days diverged 75 runs. Keeping the newest per item forever gave 0, and matched a full replay of every event.
13. **Where the HLC is saved is not stated.** [core/03 §2.2](../../engineering/core/03-data-sync-offline.md) does not list it, and tvOS can purge the database. Losing it broke the HLC's ordering guarantee in 2,168 of 10,000 runs, though it did not raise the loss rate here.
14. **The counter width is unset.** A 16-bit counter wraps after about 7.6 days of playback while the time is stuck ahead (A11). This spike uses 32 bits.

## Candidate fixes tested

None of these is in the plans, and none is a decision.

| Candidate | Diverged | Lost progress runs | Cost |
|---|---|---|---|
| Reset carries the newest event seen per device, and clears only those and older | 0 | 0 at ±10 min, ±7 days and 1 year ahead | Start over is undone more often: 25.8% of reset items, against 2.2% |
| Above, plus queue keeps only non-redundant events | 0 | 0 | None measured |
| Queue keeps only non-redundant events, plan reset rule | 0 | 514, against 523 with no compaction, and final state matched a full replay | None measured |
| Server re-times events over 1 hour ahead, plan reset rule | 0 | 3,448, one year ahead | Healthy clocks stay correct, but losses remain |
| Server re-timing plus the reset change | 0 | 0, one year ahead | Assumes the server clock is right |

**The cost of the reset change is the real decision.** If someone presses Start over while another device holds unseen progress, that progress now returns.
That favours "never lose progress" over "Start over always sticks", and it fits D8.
The 25.8% comes from the harsh workload, so a real household should see far less, but this spike did not measure that.

A non-redundant event here means no later event from that device has an equal or larger position.
At most 7 such events per item were needed in any run.

My first version of the reset change listed exact event ids. It failed once combined with queue compaction, diverging 170 of 10,000 runs ([saved output](results/f8-id-list-form-failed.txt)). The per-device form fixed that and is smaller. That saved file came from the earlier code, so a rerun does not regenerate it.

## How the test was checked

- **Negative controls fail as they should.** Four deliberately bad options (last-writer position, two compactions, timestamp cursor) were caught, along with forgotten resets.
- **Two implementations check each other.** The incremental state must equal a naive sorted replay, and also a replay of every event ever written.
- **Arrival order was tested directly.** Each run's events are reapplied shuffled with duplicates, and must give the same state.
- **Seeds replay exactly.** A test confirms this.
- **Oracle bug found and fixed.** My first oracle treated progress written right after a reset as "before" it. The zero-skew control exposed this. All numbers here are from the fixed oracle.
- **Test generator bug found and fixed.** A hand-made test let a reset name progress on a different item, which the simulator cannot do.
- **Green does not mean all is well.** `cargo test` also asserts the failures above, so a green suite means this document still describes the code.

## Not tested

- Real storage (SQLite or the IndexedDB store), real networks, real devices or real clock behaviour.
- More than 3 devices, multiple profiles or federation between servers.
- A lost offline queue. [core/03 §7](../../engineering/core/03-data-sync-offline.md) already accepts this risk on TV web. Lost queued events are lost progress.
- A wrong server clock, or a deliberately malicious client.
- The idempotency table being cleared. If it expires before a long-offline device returns, retries would double count plays.
- Whether playlist results make sense to a person. Playlists converge, but the "insert after this item" operation shape is my own reading of "operation log". The log also cannot be compacted past the longest offline period.
- Sizes and speed at real scale, including [SRV-091](../../backlog/server.md)'s 500-event replay target.
- Field rates of any failure, or any user research on what Start over should do.
- The watched rule is simplified: a device marks watched on crossing 90%, while the experience plan says the server owns that rule.

## Proposed tickets

IDs are suggestions. Nothing in [backlog/](../../backlog/) was edited.

| ID | Title | Priority | Acceptance |
|---|---|---|---|
| CORE-148 | Decide and write the reset rule | P0 | Rule chosen by Sean; property test shows no truly later progress lost at any skew |
| CORE-149 | Sync rules spec: one source for every merge rule | P0 | Tech-stack §4.12 conflict resolved; covers tie-break, unique event ids, arrival cursor, HLC layout |
| CORE-150 | Table of user actions to sync events | P0 | Start over, Play again, rewind and Mark unwatched each have a defined effect on position and watched |
| CORE-151 | Clock sanity limit and recovery | P0 | A device a year ahead cannot move healthy devices' clocks; recovery path documented |
| CORE-152 | Keep the HLC through purges | P1 | Clock order holds after a tvOS purge while offline; extends [CORE-117](../../backlog/core.md) |
| SRV-252 | Compaction keeps newest reset and tombstone per item | P0 | Replay of compacted log equals replay of all events; extends [SRV-090](../../backlog/server.md) |

Also proposed: change [CORE-120](../../backlog/core.md)'s acceptance to "redundant updates push as one", and port this suite into [CORE-034](../../backlog/core.md) and [CORE-036](../../backlog/core.md).

## To rerun

```bash
cd /Users/snds/Projects/media-player/spikes/core-sync && ./scripts/run-all.sh
```

This overwrites `results/` in about 30 seconds on this Mac. To replay one failing run with a full trace:

```bash
cd /Users/snds/Projects/media-player/spikes/core-sync && ./target/release/core-sync replay --config a2-plan-with-reset --seed 24
```
