# API style guide (SRV-007)

_Status: **Provisional: Claude's first stab on 2026-11-09, at Sean's request; Sean may refine.** Written 2026-11-04, before any API existed. Each style choice below is the working rule until Sean changes it._
_Ticket: [SRV-007](../backlog/server.md). It feeds [SRV-020](../backlog/server.md), [SRV-021](../backlog/server.md) and [SRV-025](../backlog/server.md). Inputs: [plan 01 §5.3](../plans/01-server.md#53-api-surface-outline-rest--openapi-31-events-over-websocket), [core/01 §8](core/01-app-core.md#8-error-model-and-abi-versioning), [core/04](core/04-identity-pairing-networking.md)._

## 1. The answer first

Use one JSON API, described by OpenAPI 3.1, under `/api/v1/`:

- **Names:** `snake_case` fields, plural nouns in paths.
- **Paging:** opaque cursors, computed in SQL, never offsets.
- **Errors:** RFC 9457 problem documents, carrying a stable `code` from our shared catalogue.
- **Versioning:** a version in the path, add fields freely, and support the current and previous versions.

Four generated clients (Rust, TypeScript, Swift and Kotlin) must compile from this spec. So the guide prefers what generates cleanly over what looks elegant.

## 2. Paths and resources

| Rule | Example |
|---|---|
| API lives under `/api/v1/` | `/api/v1/playback/sessions` |
| Plural nouns for collections | `/api/v1/libraries`, `/api/v1/items/{item_id}` |
| Lowercase, `-` between words in paths | `/api/v1/device-codes` |
| Nest one level, only for real ownership | `/api/v1/shows/{show_id}/seasons` |
| Actions that aren't plain writes: `POST` to a verb at the end | `POST /api/v1/invites/{invite_id}/revoke` |
| Use the standard methods as HTTP defines them | `GET` changes nothing. `PUT` replaces. `PATCH` changes part. `DELETE` removes |

**Why the prefix.** The server also serves the web app, `/manage`, `/i/<code>` and `/.well-known/server` on [one origin](core/04-identity-pairing-networking.md#43-what-each-surface-needs). A prefix keeps them from colliding. Plan 01 §5.3 shows `/playback/sessions` without a prefix, and I read that as an outline.

**Outside the prefix on purpose:**

- `/.well-known/server`, the discovery endpoint from [SRV-024](../backlog/server.md).
- Media routes, because they need range requests and short signed URLs: `/media/...`. §10 covers them.
- `/i/<code>`, the invite landing page.

## 3. Naming and data types

| Topic | Rule | Example |
|---|---|---|
| Field names | `snake_case` | `resume_position_ms` |
| Booleans | Reads as a fact, with `is_`, `has_` or `can_` | `is_locked`, `can_download` |
| IDs | Opaque strings, with a type prefix | `item_01J...`. Clients never parse them |
| Stable IDs | Never reuse. They survive rescans and file moves ([core/03](core/03-data-sync-offline.md)) | |
| Times | RFC 3339 in UTC, suffix `_at` | `"created_at": "2026-11-04T12:00:00Z"` |
| Durations | Integer with its unit in the name | `duration_ms`, `max_bitrate_kbps` |
| Sizes | Integer bytes, suffix `_bytes` | `size_bytes` |
| Enums | `snake_case` strings | `"direct_play"` |
| Absent values | Leave the field out if it doesn't apply. `null` means known to be empty | |
| Languages | BCP 47 tags | `pt-BR` |
| Numbers above 2^53 | Send as strings, because JavaScript can't hold them | |

**Clients must accept the unknown.** New fields and new enum values can appear in the same API version. Generated Swift and Kotlin enums need an `unknown` case, or an older TV app will crash on a new value.

**Don't expose implementation.** No database column names, FFmpeg flags or file paths in non-admin responses. Paths may reach admins only.

## 4. Requests and responses

- **Format.** `application/json` in UTF-8, unless the route serves media.
- **Top level.** Always an object, never a bare array. That leaves room to add fields.
- **Single resource.** The object itself, without an envelope.
- **Lists.** Use the shape in §5.
- **Language.** Clients send `Accept-Language`. Server text honours it, but clients format most strings themselves from codes ([core/01 §7](core/01-app-core.md)).
- **Creating.** Return `201` with the new resource and a `Location` header.
- **Long work.** Return `202` with a job resource, and report progress over events (§9). Scans, imports and backups work this way.

### Safe retries

- `POST` routes that create something accept an `Idempotency-Key` header. Clients on poor networks retry, and this stops duplicates. Progress reports, invites and download jobs must support it.
- Keep keys for 24 hours (my proposed figure).

### Concurrent edits

- Admin writes that replace fields send `If-Match` with an `ETag`. A mismatch returns `412`.
- Field locks ([SRV-054](../backlog/server.md)) are data on the field and don't replace this.

### Caching

- Send `ETag` and `Cache-Control` on read routes where it helps. Home rails have a [strict budget](../plans/01-server.md#515-performance-budgets-reference-hardware-intel-n100-mini-pc-16-gb-ssd-for-db).
- Artwork URLs include a content hash and can be cached for good.
- Responses that vary by profile must say so, and they must never sit in a shared cache.

## 5. Paging

**Use cursors for every list.** [Plan 01 §5.2](../plans/01-server.md#52-data-model-outline) requires paging in SQL, on libraries of 100k items and more. Offsets get slower with depth, and they shift when a scan adds items.

Request:

```
GET /api/v1/libraries/{id}/items?limit=100&sort=title&cursor=abc
```

Response:

```json
{
  "items": [],
  "next_cursor": "abc",
  "total_estimate": 48211
}
```

| Rule | Detail |
|---|---|
| `limit` | Default 50, maximum 200. The 100-item page in plan 01 fits this. Asking for more returns `400`, so nothing is silently cut |
| `cursor` | Opaque to the client. It encodes the sort position, and it's tied to the sort and filters that made it |
| End of the list | `next_cursor` is left out |
| A changed sort or filter | Starts from no cursor. Reusing a cursor returns `400` with `PAGE.CURSOR_INVALID` |
| An expired or bad cursor | Same error. Clients restart the list |
| Totals | Only `total_estimate`, and only where it's cheap. Exact counts on large filtered sets cost too much |
| Sort | `sort=title` or `sort=-added_at`, from a list set per route. Always add the ID as a tiebreaker, or paging can skip items |
| Filters | Named query parameters, repeated for many: `genre=drama&genre=comedy` |
| Policy | Limits apply in SQL through the policy module ([SRV-036](../backlog/server.md)). Paging can't leak hidden items |

**Jumping on a TV.** People scroll to a letter on TV. Use `seek=m` where the sort allows it, which returns a cursor at that position. It keeps cursors and needs no offset.

**Sync is separate.** [SRV-091](../backlog/server.md) uses its own durable cursor over the event log. Those cursors stay valid across restarts, which list cursors need not do.

## 6. Errors

Use [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457.html) problem documents, with `Content-Type: application/problem+json`:

```json
{
  "type": "https://<docs-domain>/errors/auth-token-revoked",
  "title": "This device was signed out.",
  "status": 401,
  "code": "AUTH.TOKEN_REVOKED",
  "retryable": false,
  "fix": "sign_in",
  "correlation_id": "01J...",
  "params": { "device_name": "Living Room TV" }
}
```

| Field | Rule |
|---|---|
| `code` | **The contract.** Stable, and from the shared catalogue ([CORE-080](../backlog/core.md)), in the form used by [`CoreError`](core/01-app-core.md#81-errors), such as `NET.SERVER_UNREACHABLE` |
| `title` | Plain English fallback. Clients show their own translated copy from `code` and `params` |
| `retryable` | Whether trying again might work |
| `fix` | Optional next action, matching `FixAction`. Needed when the error blocks the viewer |
| `correlation_id` | Links client log, server log and [session timeline](../backlog/server.md) |
| `params` | Values for the message. Never tokens, passwords or anything [SRV-014](../backlog/server.md) would filter |
| `errors` | For validation only: a list of `{ "field", "code" }` |
| `detail` | Admin-only explanation, role-gated |

**Clients branch on `code`, never on text.**

| Status | Use |
|---|---|
| 400 | The request is malformed or breaks a rule |
| 401 | Not signed in, or the token is no longer valid |
| 403 | Signed in and allowed to know it exists, but not allowed to do it |
| 404 | Doesn't exist, **or the caller may not know it exists** |
| 409 | Conflicts with current state, such as an invite already used |
| 410 | An API version that's been retired (§7) |
| 412 | `If-Match` failed |
| 413 | Body too large ([SRV-026](../backlog/server.md)) |
| 422 | Not used. Validation errors are 400, to keep one rule |
| 429 | Too many requests. Always sends `Retry-After`. A rate limit's code is `REQUEST.RATE_LIMITED` (SRV-026) |
| 500 | Our bug. The client gets a `code` and `correlation_id` only, and no stack trace |
| 503 | Temporarily unable, such as during a migration. Sends `Retry-After` where known |

**The 404 rule protects children and guests.** An item above a child's rating ceiling returns `404`, not `403`. Otherwise, the difference reveals that it exists ([J10](../docs/02-user-journeys.md)).

**Reason codes are separate.** A playback downgrade isn't an error. Plain [`reasons`](core/02-playback-core.md#33-reason-codes) in a `200` response carry codes such as `DV.PROFILE7_CONVERTED`. They share the naming style, and they live under their own catalogue.

## 7. Versioning

| Rule | Detail |
|---|---|
| Version in the path | `/api/v1/`. Only the major version appears |
| Supported | Current and previous, per [E14](../product/00-product-plan.md#123-engineering-decisions-e1e16) and [SRV-025](../backlog/server.md) |
| Discovery | `/.well-known/server` lists `api_versions`. It also holds the spec's exact version |
| Feature differences | Server-feature flags ([core/01](core/01-app-core.md)), so that newer features can stay hidden on older servers |
| Spec version | OpenAPI `info.version` uses semver, such as `1.4.0` |

**These don't need a new major version:**

- Adding a field to a response.
- Adding an optional request parameter or new route.
- Adding an enum value. This is safe only because clients must handle `unknown` (§3).

**These do:**

- Removing or renaming a field, route or enum value.
- Changing a type, unit or meaning.
- Making an optional request field required.
- Tightening a limit in a way that rejects requests that used to work.
- Changing a `code`.

**Retiring a version:**

1. Send `Deprecation` ([RFC 9745](https://www.rfc-editor.org/rfc/rfc9745.html)) and `Sunset` ([RFC 8594](https://www.rfc-editor.org/rfc/rfc8594.html)) on the old version.
2. Stop serving it only when a release moves two majors ahead.
3. After that, return `410` with `API.VERSION_RETIRED`. Clients then show the [specific screen](../experience/05-roles-and-server-journeys.md) that [SRV-235](../backlog/server.md) needs, and never a generic error.

**A client too new for a server** finds this out from `/.well-known/server`, before calling anything else.

TVs update slowly and can be stuck on old apps. **Draft, awaits Sean:** is one previous version enough? E14 says yes, and it's cheap. If many TV apps lag by more than one major, we can slow major releases rather than support more versions. I recommend keeping E14 and rarely bumping the major.

## 8. Auth

- **API calls:** `Authorization: Bearer <token>`. **Tokens never go in URLs** ([core/04 §3.2](core/04-identity-pairing-networking.md#32-tokens)).
- **Web app:** cookies, if the threat model's [proposal](server-threat-model.md#7-tokens-and-sign-in) is accepted. Writes then need CSRF protection.
- **Signed media URLs:** an exception, limited to `/media/`.
- **Event channel tickets:** the other exception, limited to `GET /api/v1/events` ([SRV-022](../backlog/server.md)). A browser can't set headers on a WebSocket, so it asks `POST /api/v1/events/tickets` for a one-time ticket and opens the channel with it in `?ticket=`. A ticket works once, for its device, for 30 seconds, and the server keeps only its hash. Native apps may send the bearer token on the upgrade instead.
- **Scoped tokens** for scripts, tools and plugins ([SRV-221](../backlog/server.md)): also `Authorization: Bearer`, starting `mps_`, made with `POST /api/v1/scoped-tokens`. A route a token may call lists the `scoped_token` scheme, and names the scope that opens it in `x-token-scope`. Every other route answers `403` `AUTH.FORBIDDEN`. The list is `server/crates/api/src/scoped_tokens.rs`.
- **Every route declares its security** in the spec. A route with no auth has to be listed as public on purpose (see [RA-1](server-threat-model.md#4-remote-access)). A lint rule enforces this.

## 9. Events over WebSocket

Events use one envelope:

```json
{
  "type": "library.item_added",
  "version": 1,
  "id": "evt_01J...",
  "occurred_at": "2026-11-04T12:00:00Z",
  "data": {}
}
```

- **Type names** are `area.past_tense_fact` for things that happened, such as `session.ended`.
- **Commands** for [remote control](core/04-identity-pairing-networking.md#71-between-our-own-apps-preferred) are `area.imperative`, such as `remote.pause`. They use the same envelope.
- **Unknown types** are ignored by clients.
- **Schemas** live in the spec, using `components` and an AsyncAPI document or an OpenAPI 3.1 webhook-style entry. The tool choice is open.
- **Missed events.** After reconnecting, clients refetch state. Events are hints, and the REST API stays the source of truth.
- **As built ([SRV-022](../backlog/server.md)).** The channel is `GET /api/v1/events`. The envelope is `type`, `version`, `id`, `occurred_at_ms` (milliseconds, as everywhere else in the API) and `data`. `data` is an object with one optional member per type, and only the one its `type` names is set, because generated clients handle that better than a `oneOf`. The schema is `ServerEvent` in the spec, on the route's `101` answer. The first types are `connection.ready`, `connection.closing`, `library.scan_progressed`, `library.items_changed` and `watch_state.changed`. `pairing.queue_changed` came with SRV-039 (section 17), for owners and admins only. Remote-control commands came with [SRV-023](../backlog/server.md): `remote.play`, `remote.pause`, `remote.seek`, `remote.stop` and `remote.handoff`, each only to the device it's for, with its fields in `data.remote`. The target answers over HTTP, `POST /api/v1/remote/commands/{command_id}/answer`, and the sender's own request (`POST /api/v1/playback/sessions/{session_id}/commands` or `.../handoff`) waits for that answer, so the sender gets one plain result.

## 10. Media routes

These break the JSON rules on purpose, and they follow these rules instead:

- Support HTTP range requests on direct play ([SRV-076](../backlog/server.md)).
- Use standard HLS and DASH file types.
- Use signed URLs ([SRV-223](../backlog/server.md)), with CORS for the registered receiver only ([SRV-227](../backlog/server.md)).
- Errors use plain status codes, because players can't read problem documents. The session timeline records the detail. A refused sign-in is still a problem document, because the app's own network layer needs its `fix`.
- Each `GET` takes the same bearer token as the API, or a signed media link in `?sig=` ([SRV-223](../backlog/server.md)). The link and the event channel's one-time ticket (§8) are the only secrets allowed in any URL, each only on its own routes. A bearer token in a URL never works ([SRV-273](../backlog/server.md)). A playlist fetched with a link lists everything with the same link. Stopping a session is an ordinary API call, and it takes only the bearer token: `DELETE /api/v1/playback/sessions/{session_id}`.
- Direct play reads the original file through its session: `GET /media/sessions/{session_id}/file` ([SRV-076](../backlog/server.md), [SRV-290](../backlog/server.md)). Downloading it is `GET /media/files/{file_id}`, only for a profile allowed to download, and only with the bearer token. Starting a session is an ordinary API call too: `POST /api/v1/playback/sessions` ([SRV-060](../backlog/server.md)). It answers `200` when nothing can play, because that's an answer about the film and not an error, as §6 says of reasons. `201` means a session was set up.

## 11. OpenAPI rules for generated clients

| Rule | Reason |
|---|---|
| Every operation has a unique `operationId`, as `verb_noun`, such as `list_library_items` | It becomes the method name in four languages |
| Every schema is named in `components`. No big inline objects | Inline shapes get ugly generated names |
| `oneOf` always has a `discriminator` | Otherwise, Swift and Kotlin generators often produce unusable types |
| No field names that are reserved words in a target language, such as `default`, `class` or `in` | Generators rename them in different ways |
| Each operation lists its success and error responses | Clients get typed errors |
| Include an example for each schema | Docs and contract tests use them |

SRV-021's smoke test is the real check. If a rule here fails against a generator, change the rule.

## 12. CI lint

[SRV-007](../backlog/server.md) requires the guide to be linted in CI against the OpenAPI spec. I recommend [Spectral](https://github.com/stoplightio/spectral) (Apache-2.0, supports OpenAPI 3.1). Draft, awaits Sean.

The spec doesn't exist until [SRV-020](../backlog/server.md) in Phase 1, so **this acceptance can't be met in Phase 0**. See §14.

| Rule | Check |
|---|---|
| `paths-prefix` | Every path starts with `/api/v1/`, unless listed in an allow-list |
| `paths-kebab` | Path segments are lowercase kebab-case |
| `fields-snake` | Schema properties are `snake_case` |
| `time-suffix` | `format: date-time` fields end in `_at` |
| `operation-id` | Present, unique, `verb_noun` |
| `no-offset` | No parameter named `offset` or `page` |
| `list-shape` | Lists return `items`, plus optional `next_cursor` |
| `limit-bounded` | `limit` has a `maximum` |
| `problem-errors` | Each 4xx and 5xx uses `application/problem+json`, and its schema requires `code` |
| `security-declared` | Each route has `security`, or is in the public allow-list |
| `no-token-query` | No query parameter named like a token, outside `/media/` |
| `discriminated` | `oneOf` has a `discriminator` |

A second check compares the spec with the last release, and fails on any change in §7's breaking list. This needs a diff tool, not yet chosen.

## 13. Decisions

Each is **Draft, awaits Sean**, and the recommendation is the one written above.

| Question | Recommendation | Main alternative |
|---|---|---|
| Field case | `snake_case` | `camelCase`, more natural in TypeScript. Generators can convert either way |
| Version location | Path | A header, which is harder for humans and for `curl` |
| Paging | Cursor only | Offset for admin tables, which is simpler but slow at depth |
| Errors | RFC 9457 + `code` | A custom envelope, with no standard to lean on |
| Validation status | 400 | 422, which some prefer. One rule matters more than which |
| Events schema | Decide when SRV-022 starts | AsyncAPI vs OpenAPI webhooks |

## 14. Conflicts and proposed tickets

**Conflicts:**

- **SRV-007 acceptance vs phase.** Linting needs the spec from SRV-020, a Phase 1 ticket that depends on SRV-007. The guide can merge in Phase 0, and the lint can't run until then.
- **[Plan 01 §5.3](../plans/01-server.md#53-api-surface-outline-rest--openapi-31-events-over-websocket)** shows paths with no version prefix, and this guide adds one.
- **Core/01 `CoreError`** includes `user` and `admin` messages. This guide sends `code` and `params`, and the core formats them. These should be consistent: the core builds its `Msg` from the problem document, and it doesn't receive one.

**Proposed tickets.** Not added to the backlog. IDs get assigned on import.

| Title | Type | Priority, phase | Depends on | Acceptance |
|---|---|---|---|---|
| Spectral rule set for this guide in CI | infra | P0, 1 | SRV-020 | Each §12 rule has a failing fixture and runs on every PR |
| Breaking-change check against the last released spec | infra | P1, 2 | SRV-025 | A renamed field fails the build |
| Unknown enum handling in all four generated clients | test | P0, 1 | SRV-021 | A test server returns a new enum value and every client survives |
| Idempotency keys on create routes | feature | P1, 1 | SRV-020 | A repeated `POST` with one key creates one resource (test) |

## 15. Not verified

- **Generator behaviour.** The claims in §11 come from general experience. SRV-021 should confirm them on the actual generator.
- **RFC 8594 and RFC 9457.** Cited from general knowledge. I read RFC 9745 and Spectral's page for this draft.
- **24-hour key lifetime, limit figures.** Proposals, and not measured.

## 16. Finding the server on the local network (mDNS)

_Added 2026-11-08 with [SRV-024](../backlog/server.md). Code: `server/crates/net` (`mp-net`)._

**The server can announce itself with mDNS and DNS-SD** ([RFC 6762](https://www.rfc-editor.org/rfc/rfc6762), [RFC 6763](https://www.rfc-editor.org/rfc/rfc6763)), so an app on the same network finds it without an address. The announcement tells the network only what `GET /.well-known/server` already tells anyone.

**It's off by default.** The admin setting `discovery.advertise` (true or false) turns it on, and takes effect within about five seconds. It also needs `server.bind` beyond this computer. This version only allows loopback, so nothing is announced yet, and the port 5353 socket is never opened.

| What | Value |
|---|---|
| Service type | `_mp-server._tcp.local.` A neutral code name ([legal check list](../docs/legal-check-list.md) row 12). It may change with the product name (PGM-002). Apple apps list it in `NSBonjourServices` |
| Instance name | The server's name, then the last 4 letters of its ID, as in `Den (2r9w)`. Cut to 63 bytes |
| Host name | `mp-` and the last 12 letters of the ID, as in `mp-6b0c5z7t2r9w.local` |
| Port (SRV) | The API's TCP port |
| Addresses | IPv4 only. The bound address, or the computer's local network address when bound to every interface |

**TXT keys.** Exactly these five, in this order. A test fails if one is added, so a new key needs a look at threat model TOK-14 first.

| Key | Value | Same as in `/.well-known/server` |
|---|---|---|
| `txtvers` | `1`. Raised only for a change apps can't ignore | — |
| `id` | The server ID | `server_id` |
| `api` | The current API major version, `v1` | first of `api_versions` |
| `tls` | `1` if the port speaks TLS, `0` if not. An app needs this before it connects. Always `0` until SRV-180 | the scheme the app reached |
| `name` | The owner's name for the server. Untrusted text, control characters removed, cut to 250 bytes | `name` |

**Never in the advert:** tokens, account or device names, paths, the exact build, sign-in methods, or anything else. Apps check what they found with `GET /.well-known/server`, then pair as usual. A device on the network can pretend to be a server, so the first pairing shows the name and key (threat model INV-10).

**Lifecycle:**
- When it starts, or when the name, an address or the setting changes, the server sends the records twice, a second apart (RFC 6762 §8.3).
- Records that went away get a goodbye first: the same record with a TTL of zero (§10.1).
- Turning it off, or stopping the server, sends a goodbye for everything.
- A query from port 5353 is answered to the group. One from another port is a one-shot query, answered straight back with its ID, the question and TTLs of at most 10 seconds (§6.7).

**Shortcuts from the RFCs.** No probing (§8), because both names end in part of the ID, so two servers can't collide. No random answer delay or known-answer suppression (§6, §7.1), which only save traffic on a busy network. No IPv6.

**Not verified:** a real network. Every test runs over loopback, with a plain socket standing in for the multicast group. `the_real_multicast_socket_opens` opens the real socket and is ignored by default. No app browses for it yet (CORE-025, APL-139).

## 17. Asking to pair from the local network

_Added 2026-11-08 with [SRV-039](../backlog/server.md). Code: `server/crates/api/src/routes/pairing_requests.rs`._

**A TV that found the server with mDNS can ask to pair with no code typed.** It is the device code flow underneath ([SRV-033](../backlog/server.md)), with an admin queue in front.

| Step | Route | Who |
|---|---|---|
| The device asks | `POST /api/v1/device-codes/local-requests` with `device_name`, `platform` and an optional `model` | Anyone on the local network, with no token |
| It shows its short code and polls | `POST /api/v1/device-codes/token`, exactly as in the code flow | The device |
| Admins see the queue | `GET /api/v1/pairing-requests`, paged like every list | Accounts that manage every device (owner and admins) |
| An admin answers | `POST /api/v1/pairing-requests/{request_id}/approve` with `profile_id` and `is_unattended`, or `.../deny` | The same |
| Admin screens update | `pairing.queue_changed` on the event channel, with `request_id` and `change` (`requested`, `approved` or `denied`) | The same |

**Rules (threat model INV-9):**
- Only loopback, private and link-local addresses may ask, and only while `discovery.advertise` is on. Anything else gets `403` with `DEVICE.LAN_PAIRING_UNAVAILABLE`, and the device should offer the code flow.
- Each address has `limits.pairing_requests_per_address` tries a window, on top of `limits.device_codes_per_address`. The queue holds 3 requests per address and 20 in all (an IPv6 address counts as its /64 for both, SRV-262), and past that answers `429` with `DEVICE.TOO_MANY_PENDING`.
- The queue shows the device's claims, its address, its short code and `same_name_count`. It never shows the device's secret. An admin screen should show the code and ask the person to check it matches the TV, and warn when `same_name_count` is above 0.
- Approving binds one profile and gives the device none of the approver's rights, through the same code as approving a typed code. A queued request can also be answered by its typed code, and it leaves the queue then.
- Requests last 10 minutes. Running out sends no event, so a screen drops a row at its `expires_at`.
