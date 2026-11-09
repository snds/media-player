# The fake API server (CORE-090)

_Written 2026-11-07. Code: [`core/sim/server`](../sim/server)._

## Short answer

**One fake server for core tests and UI teams, built from the server's own spec.** It answers the calls the API client covers, on the loopback address only. Every answer starts from an example in `server/openapi/openapi.json`, and is checked against that file before it goes out. So when the server changes its spec, the fake either follows on its own or a test says what no longer fits.

**It can also be a bad network.** Latency, jitter, dropped connections, stalls, cut-off bodies and a server that hangs. Faults are seeded, so a run replays exactly.

## Running it

From `core/`:

```
cargo run -p core-sim-server -- --scenario signed-in --port 8096
```

It prints its address and the "kept" token pair, which is the spec's example `TokenSet`. An app can use those as if it had signed in earlier, or sign in with any username and any password except `wrong password`.

Network flags: `--latency-ms N`, `--jitter-ms N`, `--drop N`, `--partial N` and `--hang N`, where N is a chance per thousand requests. `--stall-ms N` makes every answer wait N ms and then hang up. `--seed N` picks the run.

## Scenarios

| Name | What the server is like |
|---|---|
| `signed-in` | One library with one film. The kept tokens work. |
| `token-expired` | The kept access token has run out (`AUTH.TOKEN_EXPIRED`). The kept refresh token gets a new pair, once. Signing in again works. |
| `token-revoked` | The device was signed out on the server. Both kept tokens get `AUTH.TOKEN_REVOKED`. Only signing in again works. |
| `empty-server` | No libraries yet. |
| `empty-library` | One library with nothing in it. |
| `server-busy` | The first playback starts get `429 PLAYBACK.SERVER_BUSY` with `Retry-After`. `--busy-retry-after SECS` and `--busy-times N` set it; the default is 2 seconds, twice. |
| `unplayable` | Starting playback answers `200`: nothing on this device can play it, and no session is made. |

Every scenario also answers the usual mistakes: an unknown library or file is `404`, a bad body is `400`, a missing or made-up token is `401 AUTH.TOKEN_INVALID`, and a session can be stopped once.

"Server busy" is only on starting playback, because that's the only covered call where the spec lists `429` or `503`. The fake never sends a status the spec doesn't list.

## How it stays in step with the spec

- **Answers come from the spec's examples.** The spec is read at build time, so a changed example changes the fake.
- **Each answer is checked as it's sent.** The status must be one the spec lists for that call, and the body must match its schema. Fields the spec doesn't have are refused too, which is stricter than JSON Schema on purpose. Anything that fails is written down, and every test asserts there was nothing.
- **A new kind of schema rule is refused, not skipped.** The checker knows the keywords the spec uses today. If the spec starts using another one, such as `maxLength`, the checks fail until someone teaches it.
- **The fake answers exactly what the client covers.** The `scenarios` test in `core-api-client` compares the two lists, and checks each call's method, path, token and success statuses against the spec.

## In tests

```rust
let sim = SimServer::start(Scenario::TokenExpired, Conditions::none());
let client = ApiClient::new(sim.url(), PlainHttp::default());
// ...
assert!(sim.violations().is_empty());
```

`Conditions::none().with_scripted(0, Fault::Drop)` drops only the first request. `with_fault(Fault::Drop, 300)` drops 3 in 10. `FakeServer::start(|n, request| reply)` still takes a hand-written script, for a test that needs an answer no scenario gives.

## The event channel

`GET /api/v1/events` is a real WebSocket on the fake (CORE-022), signed in with the bearer token or a one-time ticket from `POST /api/v1/events/tickets`. Each connection starts with `connection.ready`. Tests drive it through `sim.api.events()`:

- `send(type, member, data)` sends an event, checked against `ServerEvent` in the spec. `send_raw(text)` sends anything, such as a malformed or future event.
- `ping(payload)`, `close(code, reason, closing)`, `hang_up()` and `hang_up_next(n)` drive the connection. `set_keepalive(heartbeat, idle)` sets what `connection.ready` says. The fake never pings by itself.
- `seen()` reports connections opened and how, pongs, and the client's closes. `wait_for` waits for one of them.
- Signing out through the API closes the channel with 4001 after `connection.closing`, like the server.
- Client frames must be masked and at most 4 KiB, like the server. Anything else is written down as a violation.

## Sync

Since CORE-159 the fake keeps a sync log, like the server: pushes are stored once per event ID, in arrival order, and pulls page through them by `cursor` and `limit` (1 to 200). A repeated event is acknowledged again with the time stored first, and a time over an hour ahead of the fake's clock is replaced by its clock. Each sign-in is a new device with its own sync number, and `POST /api/v1/sync/device-ids` gives another; a push with a number that token wasn't given, or another profile, gets `403`. The session lists the token's numbers. A push tells every open event channel `watch_state.changed`. Tests read the log with `sim.api.sync_log()`.

## Tokens (CORE-024)

A refresh keeps the device and its sync numbers, as the server does, and signing out stops the device's refresh token as well as its access token. Tests change the tokens with `sim.api.expire_access_tokens()`, after which every access token issued so far gets `401 AUTH.TOKEN_EXPIRED` while its refresh token still works, and `sim.api.revoke_refresh_tokens()`, after which every refresh token issued so far gets `401 AUTH.TOKEN_REVOKED`, as when an admin signs the device out.

## Signing in with a code (CORE-023)

`POST /api/v1/device-codes` and `POST /api/v1/device-codes/token` behave like the server's (SRV-033, RFC 8628). A start gives a new `mpd_…` device code and an eight-letter user code such as `BCDF-GHJK`, with the spec example's `verification_uri` and the code filled into `verification_uri_complete`. A poll sooner than the code's interval is told `DEVICE.SLOW_DOWN` and the interval grows by 5 s; otherwise it is `DEVICE.AUTHORIZATION_PENDING` until someone answers. Approval gives a new device's token pair once, after which the code counts as expired; a denied code is `DEVICE.ACCESS_DENIED`; an expired, used or made-up code is `DEVICE.CODE_EXPIRED`. Tests drive it through `sim.api`:

- `set_pairing_timing(PairingTiming { interval_secs, expires_in_secs, second })` sets what new codes say and how long one of their seconds really is, so a test never waits 5 s. The default is the spec example's 5 s and 600 s, in real seconds.
- `user_codes()` lists the codes started; `approve_device_code(code)` and `deny_device_code(code)` answer one, as the web app's page does (false if it isn't waiting, or has run out).
- `expire_device_codes()` runs out every code now; `slow_down_next(n)` tells the next `n` polls to slow down whatever their timing.
- `use_plain_device_codes()` makes device codes without the `mpd_` mark, so a test can tell the core blanks them by value.

## Playback progress

`PUT /api/v1/playback/sessions/{id}/progress` behaves like the server's (SRV-292). A session belongs to the profile of the token that started it; the fake has one account, so the profile stands for account and profile. Only that profile may report, and to anyone else the session answers `404 PLAYBACK.SESSION_NOT_FOUND`, the same as a missing or stopped one. A position past the film's end (the example `MediaFile`'s `duration_ms`, 60 s) counts as the end. A state other than `playing`, `paused` or `buffering`, or a missing field, is `400`. Tests read what a session's player last said with `sim.api.progress(id)`, and get a token for another profile with `sim.api.other_profile_token()`.

## Profiles and the catalogue (CORE-031)

The fake's one account has two profiles: the main one (the spec example `Session`'s, `adult_profile_id()`) and a child's (`CHILD_PROFILE_ID`, rating ceiling 7, PIN `CHILD_PIN`). `PUT /api/v1/auth/session/profile` moves a token's session between them, as the server does: the token stays the same and answers for the new profile from then on, its sync profile number changes with it, and leaving the child's profile needs its PIN (`403 AUTH.BAD_CREDENTIALS` without it). The session shows the profile the token is on.

Libraries, a library's items, an item, home and search answer for that profile. By default the main profile sees the example library with the example film (`Item`, `ItemDetail`), and the child sees the library but not the film, which is above its ceiling: empty lists and `404 ITEM.NOT_FOUND`. Tests change this through `sim.api`:

- `set_catalogue(profile_id, key, Some(body) | None)` sets what a profile gets for one answer, or `404`. The key is the path plus the one query value that picks the answer, from `catalogue_key`: `/api/v1/home`, `/api/v1/libraries/{id}/items?parent_id=…`, `/api/v1/search?q=…`. The body is checked against the spec like every answer.
- `catalogue_requests()` lists each catalogue request answered, as profile and key.
- `hold_next(key)` holds the next request for a key until the test calls `release()` on the handle (or drops it), and `wait_arrived()` waits for it to come. The answer is made at release, from the server as it is then, so a profile switched meanwhile changes it, as on the real server.
- `profile_of(token)` says which profile a token's session is on.

## What it doesn't do yet

- Only the 23 calls the client covers. Media routes, devices and admin calls get `404`; approving or denying a code is a test call, not a route.
- Plain HTTP only, like the client. No TLS.
- Library lists are one page. `limit` and `cursor` are accepted and ignored there.
- No 50k-item library (CORE-091), server restart or clock skew yet.
