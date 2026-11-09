# The API client (CORE-020, CORE-021)

_Written 2026-11-07. Code: [`core/crates/api-client`](../crates/api-client)._

## Short answer

**The client's types come from the server's own spec, and a test fails when they drift.** `core-client-gen` reads `server/openapi/openapi.json` and writes `src/generated.rs`. The `spec_drift` test runs the same generator on every pull request and compares. If the server changes its spec, CI fails until someone regenerates and commits.

**A request is only tried again when doing so can't run it twice.** A `POST` is retried only when it never reached the server, or when the server said it refused before doing any work.

## What it covers

- Sign-in with a password, refresh, the session and sign-out. The client keeps the access token in memory and sends it as `Authorization: Bearer`. With a refresher it refreshes by itself (below); the refresh token is kept only through a `TokenKeeper`, which the facade puts over the app's secure storage (CORE-024).
- Signing in with a code (RFC 8628, CORE-023): `start_device_code` and `poll_device_code`. A poll that isn't approved yet comes back as a `400` problem with its `DEVICE.*` code, and the caller decides when to ask again, so the facade gives this client a policy of one try. The approved pair is returned, not used: the facade hands it to the CORE-024 path ([sync-rules.md](sync-rules.md) section 17).
- The server's discovery document.
- Libraries, one library, and a library's files.
- The catalogue the metadata cache keeps (CORE-031): libraries, a library's items (with `parent_id` for seasons and episodes), one item's details, the home rails and search, each returned as the server's JSON in one fixed form (keys sorted, no spaces) after checking it reads as the spec's type, so the cache can tell a real change ([sync-rules.md](sync-rules.md) section 18). And switching this device's session to another profile, with its PIN (`switch_profile`).
- Starting playback with `core_capabilities::DeviceCaps` and an optional `core_decision::UserChoice`, and stopping it.
- Saying where a session's player is (`report_playback_progress`, SRV-292), for the admins' live list. The facade sends it from its own thread ([sync-rules.md](sync-rules.md) section 13), with a client of its own that tries each request once.
- The event channel: a one-time ticket, and the WebSocket itself (CORE-022, [event-channel.md](event-channel.md)).
- Sync: pushing events, pulling one page of them, and a new device number (CORE-159). `src/sync.rs` turns events to and from their wire form, held to the examples the server's tests also read, and the facade's `SyncNow` runs the round ([sync-rules.md](sync-rules.md) section 11). A push is a `POST`, so the retry policy tries it again only when the server refused before starting; the next round sends it again otherwise, and the server drops repeats.

To cover another call, add its `operationId` to `OPERATIONS` in `src/codegen.rs`, run the generator, and write the method in `src/client.rs`. Then teach the fake server to answer it ([sim-server.md](sim-server.md)): add the id to `COVERED` in `core/sim/server/src/scenario.rs`. The `scenarios` test fails until the two lists match.

## Regenerating

From `core/`:

```
cargo run -p core-api-client --bin core-client-gen
```

The generator refuses any schema shape it doesn't know, rather than guessing. Every enum gets an `Other` value, because the spec says clients must accept values they don't know. Fields the client doesn't know are ignored.

## Retry rules

| What happened | `GET`, `PUT`, `DELETE` | `POST` |
|---|---|---|
| No connection made | Retry | Retry |
| Timeout, or the connection broke | Retry | Stop: it may have run |
| `429` with a problem marked `retryable` | Retry | Retry |
| `503` with a problem marked `retryable` | Retry | Retry |
| `500`, `502`, `504`, or `503` with no problem | Retry | Stop |
| Any problem marked `retryable: false` | Stop | Stop |
| Anything else | Stop | Stop |

- **Tries:** 3 in all, by default.
- **Wait:** "full jitter", a random time between zero and `min(4 s, 250 ms × 2^retry)`.
- **`Retry-After` in seconds** replaces that wait. If it's longer than 10 s, the client stops at once and returns the problem with the wait, so the app can say so.
- **Timeout:** 15 s for one try, from connecting to the last byte. Connecting has its own 5 s limit.

Tests replace the clock and the random numbers, so they never really wait.

## Silent refresh (CORE-024)

`ApiClient::set_refresher` gives a client a `Refresher`. `TokenRefresher` (`src/refresh.rs`) is the one the core uses, one per server, shared by every client of it.

- **A call the server answers with `401 AUTH.TOKEN_EXPIRED` refreshes once and is sent once more.** A call with no access token refreshes before its first try. The second answer stands, whatever it is: never a third try.
- **Many callers, one refresh.** The refresher holds its lock across the refresh request. A caller whose stale token isn't the latest gets the latest with no request. A refresh token works once, and the server signs a device out when one is reused, so two refreshes at once would sign the device out.
- **A refused refresh** (`401` or `403` from `POST /api/v1/auth/refresh`) is told to the `TokenKeeper` once, and every later caller gets the same answer with no request, until `use_token` starts a new sign-in.
- **Anything else** (no answer, `429`, `5xx`) fails that call only. The refresh is a `POST`, so the retry rules below send it again only when it never reached the server.
- **The new refresh token goes to the keeper** at once. If it can't keep it, the refresher holds it in memory and uses it next time, so a used one is never sent again.
- `ApiClient::renew_token` is the same refresh for a caller that sends the token itself: the event channel's upgrade uses it once after a `401`.

Tests: `tests/refresh.rs`, against the fake server.

## Errors and the catalogue

**Every `ApiError` maps to one entry in the shared error catalogue** (`core/crates/errors`, CORE-080). `ApiError::error_code()` gives the code, and `entry()` gives its severity, whether retrying can help, and the fix.

- A problem from the server maps to its own `code`. A code this build doesn't know becomes `API.UNKNOWN_PROBLEM`, so there's always an entry to show.
- Each kind with no server code has its own, such as `NET.SERVER_UNREACHABLE` for no connection.
- `field_codes()` maps each rejected field of a validation problem the same way.
- The server's own `retryable` flag wins over the catalogue's.

The catalogue's `server_drift` test reads the server's spec and source, and fails when the server can send a code the catalogue doesn't have.

## Not done yet

- **TLS.** The one transport today, `PlainHttp`, speaks plain HTTP only and refuses `https://`. A TLS transport needs a library whose licence passes `deny.toml` first.
- **WebAssembly.** The `Transport` trait is where the host's `fetch` goes. Nothing implements it yet.
- **The event channel** (CORE-022) has its own write-up: [event-channel.md](event-channel.md). The generator describes its WebSocket route like any other call, with `101` as its one success.
