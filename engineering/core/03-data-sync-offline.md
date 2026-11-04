# Core 03 — Data, sync and offline

_Status: plan for review. Nothing is built. Written 2026-10-29._
_Extends [plans/02 §5.4–5.5](../../plans/02-shared-core.md) and [plans/01 §5.10](../../plans/01-server.md). Backlog: CORE-E04, CORE-E08; SRV-090–092, SRV-160–163._

## 1. The answer first

Every surface **shows cached content first, then refreshes** (principle 5, "fast is a feature").
Every change the user makes (progress, watched, ratings, playlist edits, track choices) becomes an **event** in a local log, which syncs to the server when it can (A5).
Continue Watching is therefore right on every device, even after a week offline (D8).

What differs per surface is **where the data can live**:
- Phones, tablets and desktops have durable storage and get the full store, downloads included.
- Apple TV can lose anything except about 500 KB of settings and the Keychain, so its store is a **rebuildable cache** (E12).
- Browsers and TV web apps get an IndexedDB-backed key-value store with small quotas.

## 2. Store design

### 2.1 One storage abstraction, three backends

| Backend | Used by | Contents | Durability |
|---|---|---|---|
| **SQLite** (rusqlite) through `FileStore` paths | `ios`, `ipados`, `macos`, `android-*`, `fire-os`, `windows`, `linux` | Metadata cache, image-cache index, event log, offline queue, downloads index, search index, settings | Durable |
| **SQLite in Caches** | `tvos` | Same schema, but treated as purgeable | **Purgeable** — tvOS may delete it while the app isn't running ([apple.md §3.2](../../research/surfaces/apple.md)) |
| **KV over IndexedDB** (via the WASM host) | `web`, `webos`, `tizen`, `vega-os` | Metadata cache (bounded), event log, offline queue, settings | Durable-ish; quotas small on TVs (a few MB, verify) ([smart-tv.md §1.6](../../research/surfaces/smart-tv.md)) |

The `store` crate exposes typed repositories (items, rails, playstate, event log, downloads). The backend is chosen at `start`. Tests run every repository against all three backends.

### 2.2 Data classes and where each must survive

| Class | Examples | Must survive purge? | tvOS location | Web/TV location |
|---|---|---|---|---|
| Secrets | Access/refresh tokens, device key | Yes | Keychain (`SecureStore`) | `SecureStore` adapter (see core/05 for limits) |
| Small settings | Server ID, last profile, player preferences | Yes | `UserDefaults` (< 500 KB budget) | localStorage / IndexedDB |
| Unsynced events | Progress made offline, watched toggles | **Yes, until acknowledged** | `UserDefaults` journal (bounded, compact) **and** SQLite | IndexedDB |
| Metadata cache | Items, rails, artwork index, search index | No (rebuildable) | Caches SQLite | IndexedDB (bounded LRU) |
| Downloads | Media files + offline metadata | Yes | **Not offered** | **Not offered** |

**tvOS rule:** pending events are tiny (one per progress change, compacted to the non-redundant events per item, as in [the sync rules](../../core/docs/sync-rules.md); keeping only the latest lost progress), so they fit the guaranteed space. If the cache is purged, the app shows the last profile's home from the server within the home budget, not a blank screen.

### 2.3 Migrations

- Versioned SQL migrations per backend, tested up and down (CORE-030).
- **Caches are never migrated.** A schema bump on a cache table drops and rebuilds it. Only the event log, settings and downloads index are migrated.
- This avoids Stremio's pattern of 13 hand-written storage migrations over key→string blobs in preferences ([stremio-channels.md §Android 4](../../research/teardown/decompile/stremio-channels.md)).

## 3. Cache-first reads

1. A screen's `update` emits `LoadFromCache` and `Refresh` effects together.
2. The cache answer arrives first (target ≤ 30 ms for home on the reference laptop, CORE-091); view-state shows `LoadStatus::Cached{age}`.
3. The network answer replaces it; only changed rails re-render (core/01 §4.1).
4. WebSocket events (CORE-022) patch the cache live: new items, progress from another device, library changes.
5. Offline: `LoadStatus::Offline` with the cached content and greyed play buttons for anything not downloaded ([context-of-use.md §2.8](../../research/surfaces/context-of-use.md)).

**Image cache:** an index in the store; the bytes are kept by each platform's own image cache (URLCache, Coil, the browser cache) within a cap set by the core (CORE-032). On TV web, images are requested at the exact rendered size from the server's resizer (SRV-057) to save RAM.

## 4. Sync

### 4.1 Model (unchanged from A5)

- Each change is an event: `(entity, field, value, HLC timestamp, device_id, profile_id)`.
- Per-field rules: progress = max position unless explicitly reset; watched = last writer wins; ratings = last writer wins; playlist order = operation log; track choices = last writer wins per show; Continue Watching removal = tombstone with timestamp.
- The server keeps the authoritative log, compacts it, and serves push/pull by cursor (SRV-090, SRV-091). Plex's choice to store watch state per account and **stable content ID** is copied so state survives file moves and re-scans ([decompile summary, finding 10](../../research/teardown/decompile/00-summary.md)).
- On reconnect: push pending events → pull since cursor → rebuild only the affected view-states.

### 4.2 Offline queue

Findroid's simple "queue of offline changes waiting to sync" is the shape ([decompile summary, ideas to borrow](../../research/teardown/decompile/00-summary.md)). Ours adds:
- **Idempotency keys** per event so a retried push never double-applies.
- **Compaction** before push (ten progress updates on one item become one).
- **Bounded size** with a visible warning if a device has been offline so long the queue nears its cap (tvOS journal especially).

### 4.3 Continue Watching and handoff timing

- Progress is saved locally on every report (≥ every 10 s and on pause/stop, CORE-060) and pushed at once if online.
- Other devices of the same profile receive it over WebSocket and update Continue Watching within 3 s on LAN (target for GP-10; J13).
- The "Playing on Bedroom iPad — continue here?" banner is a core view-state derived from the server's live sessions feed, shown when the same profile opens the app within a time window (to be tuned in testing, [context-of-use.md §2.3](../../research/surfaces/context-of-use.md)).

### 4.4 Tests

- Property tests: 10,000 random offline/online sequences across 3 simulated devices converge (CORE-003).
- ±10 min clock skew and 30-day offline scenarios (CORE-036).
- **New:** tvOS purge scenario — cache deleted mid-offline; pending journal still pushes; home rebuilds (CORE-117).
- **New:** cross-backend scenario — same event script on SQLite and KV backends gives identical playstate (CORE-119).

## 5. Downloads and offline playback

### 5.1 Where downloads exist

| Surface | Downloads | Reason |
|---|---|---|
| `ios`, `ipados`, `android-mobile`, `macos`, `windows`, `linux` | **Yes** | Portable devices; durable storage |
| `tvos` | No | Storage is purgeable; no background transfer modes ([apple.md §3.6](../../research/surfaces/apple.md)) |
| `android-tv`, `fire-os`, `vega-os`, `webos`, `tizen` | No | Fixed in the home, on the LAN; low storage; TV web has no background work ([smart-tv.md §1.6](../../research/surfaces/smart-tv.md)) |
| `web` | No | Browser storage quotas make offline video impractical ([desktop-console-web-server.md §8.6](../../research/surfaces/desktop-console-web-server.md)) |
| `car-audio` | Plays the phone's downloaded music | Phone does the downloading |

### 5.2 How it works (unchanged core, clearer split)

- The core decides **what** and **at which quality** (rules: next N unwatched, season, playlist, item; storage cap; Wi-Fi only; auto-delete watched) (CORE-072/073).
- If the original is too big or won't play on the device, the core asks for a **download rendition** using the decision engine with an "offline" network profile (CORE-074, SRV-161). Plex persists the decision parameters with each download so it can be re-decided later; we do the same ([plex.md §1](../../research/teardown/decompile/plex.md)).
- The surface's `BackgroundWork` adapter runs the transfer: iOS `URLSession` background, Android `WorkManager` + foreground data-sync service, desktop a core-owned task (no OS limits) (CORE-075).
- Resumable range requests and checksum verification (CORE-071, SRV-162).
- **Every download ends in done or failed-with-a-reason** (D15). The reason uses the same catalogue as playback.
- Offline playback uses the same decision engine with `Delivery::Local{path}`, so offline files get the same engine choice, track rules and display switching.

## 6. Privacy and data inventory

- The core keeps a machine-readable **data inventory**: every table/key, what it holds, whether it leaves the device, and where to (CORE-085). This feeds the App Store privacy label and privacy manifest (`PrivacyInfo.xcprivacy`), Play data-safety form and Amazon's declaration ([apple.md §8.4](../../research/surfaces/apple.md), [google-amazon.md §8.2](../../research/surfaces/google-amazon.md)).
- Default answer: "Data Not Collected" by us. Data goes only to the user's own server.
- Diagnostics bundles are built locally and previewed before sending (CORE-083).

## 7. Risks

| Risk | Impact | Mitigation |
|---|---|---|
| tvOS purges the cache often | Slow home after idle | Server home endpoint within budget (SRV-047); small persisted "last home" summary in `UserDefaults` (verify size) |
| TV web storage quotas tiny or cleared | Lost offline queue on TV | Events pushed immediately; queue only matters during short outages on TVs |
| Event log grows without bound on server | Storage and sync cost | Server compaction (SRV-090); snapshots per profile (SRV-092) |
| Two backends behave differently | Subtle sync bugs on web | Cross-backend scenario tests (CORE-119) |

## 8. Changes to existing plans

- [plans/02 §5.4](../../plans/02-shared-core.md): add the storage abstraction with SQLite / Caches-SQLite / KV backends; tvOS cache rule (E12).
- [plans/05 §6.4](../../plans/05-apple.md): no downloads on tvOS (already implied); tvOS DB lives in Caches; pending-event journal in `UserDefaults`.
- [plans/03 §5.1](../../plans/03-web-and-tv-web.md): the IndexedDB data layer is the core's KV backend, not a separate TS cache.

## 9. Proposed tickets (imported to backlog 2026-10-29; IDs are final)

| ID | Title | Type | Priority | Phase | Size | Depends on | Links | Acceptance |
|---|---|---|---|---|---|---|---|---|
| CORE-117 | tvOS purgeable-cache mode with persisted event journal | feature | P0 | 2 | M | CORE-030, CORE-033 | D8, E12 | After a forced Caches purge, pending events push and home rebuilds within the tvOS home budget. |
| CORE-118 | KV store backend over IndexedDB for WASM builds | feature | P0 | 1 | M | CORE-030 | D8 | All store repositories pass the same test suite on SQLite and KV backends. |
| CORE-119 | Cross-backend sync convergence scenario | test | P0 | 1 | S | CORE-118, CORE-003 | A5 | Identical event scripts give identical playstate on SQLite and KV backends. |
| CORE-121 | Machine-readable data inventory feeding store privacy forms | docs | P0 | 3 | S | CORE-085 | A12, D17 | Inventory generates Apple privacy manifest entries and Play data-safety answers. |
| CORE-120 | Idempotent, compacted offline queue with size warning | feature | P0 | 1 | S | CORE-033 | D8 | Retried pushes never double-apply; 10 progress events on one item push as one; warning at 80% cap. |
