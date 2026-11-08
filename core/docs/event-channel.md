# The event channel client (CORE-022)

_Written 2026-11-08. Code: [`core/crates/api-client/src/events`](../crates/api-client/src/events), [`core/crates/websocket`](../crates/websocket), [`core/bindings/api/src/live.rs`](../bindings/api/src/live.rs). Server side: SRV-022, `server/crates/api/src/events.rs`._

## Short answer

**The core keeps the server's WebSocket event channel open and turns what arrives into screen state.** Native apps let the core hold the connection. A browser holds its own WebSocket and passes each message to the core. Both end in the same place: the `LiveEvents` screen, and a sync pull when another device changed this profile's watch state.

**It reconnects after drops, but never after a sign-out.** Waits double from 1 s to a 60 s ceiling, with jitter. A close that means "signed out" or "replaced" stops it for good, and so does a refused token.

## Signing in

- **Native apps** send their access token as `Authorization: Bearer` on the upgrade (`ChannelAuth::Bearer`).
- **Ticket** (`ChannelAuth::Ticket`): the core calls `POST /api/v1/events/tickets` before every attempt and opens `GET /api/v1/events?ticket=…`. A ticket works once, for 30 seconds, so each attempt gets a fresh one. A token never goes in a URL.
- The core checks the server's `Sec-WebSocket-Accept` against the key it sent. An answer that isn't a real upgrade is refused.

## What each event does

| Event | In the core |
|---|---|
| `connection.ready` | The channel is open. Its `idle_timeout_secs` sets how long silence means the connection is dead. |
| `connection.closing` | Remembered, so a `signed_out` or `replaced` reason stops the channel even if the close frame is lost. |
| `library.scan_progressed` | The latest progress per library, on `LiveEvents`. |
| `library.items_changed` | The items join a list of the newest 100, on `LiveEvents`. Screens fetch them again to show them. |
| `watch_state.changed` | A sync pull. `PullOnWatchState` calls `pull_sync_events`; the facade counts `sync_pulls_wanted` and changes the sync status screen. |
| Any other type, or a newer `version` | Counted as ignored and skipped. |
| Not a valid event | Counted as rejected and logged, with none of its text. The connection carries on. |

The decoder reads only the `data` member a known type names, and ignores fields it doesn't know, so a newer server can add types, members and fields without breaking older apps.

## When it reconnects

| What happened | What the core does |
|---|---|
| The connection dropped, or a frame broke the protocol | Reconnect |
| Close 4003 `too_slow`, 4004 `idle`, 1001 `server_stopping`, or any other code | Reconnect |
| A message over the size limit (1 MiB by default) | Close with 1009, then reconnect |
| Nothing heard for `idle_timeout_secs`, not even a ping | Drop it and reconnect |
| Close 4001 `signed_out`, or `connection.closing` saying so | Stop for good |
| Close 4002 `replaced`, or `connection.closing` saying so | Stop for good |
| Upgrade refused with `401` | Refresh the access token once and try once more (CORE-024). Refused again, or nothing to refresh with: stop; sign in, then open it again |
| Upgrade refused with `403`, or an address this transport can't reach (`https://`) | Stop |

- **The wait** before attempt `n` is half of `min(60 s, 1 s × 2^(n-1))`, plus a random part of the other half. It never drops below half, so a server that keeps refusing isn't hammered, and the random part spreads devices out.
- **The count starts again** after a connection that got as far as `connection.ready`.
- **After a reconnect** the state says `resumed`, and the core asks for a sync pull, because the server keeps no events for a closed connection.
- **Closing** the channel from the app sends a normal close (1000) and ends any wait at once.

## Keeping alive

- Every ping gets a pong with the same payload, straight away. The server pings every 30 s and closes a connection it hears nothing from for 75 s, so pongs keep it open.
- Everything the core sends is a control frame of 125 bytes or less, under the server's 4 KiB limit on client messages.

## How events reach screens

- **Browser:** the host opens the WebSocket, then calls `dispatch(Action::ServerEvent { text })` for each message and `dispatch(Action::EventChannel { state })` when the connection changes.
- **Native:** `core_api_client::events::EventChannel` runs on its own thread, and `Core` implements its `EventSink`. Since CORE-159, `core_api::open_event_channel` opens it to the server `Action::UseServer` named, and the Swift and Kotlin handle starts it with `startEventChannel()` and stops it with `stopEventChannel()`. Listeners hear of every screen it changes, from the channel's thread. A watch-state event, or a reconnect, makes the channel run `Action::SyncNow` itself, which pushes, pulls and applies (sync rules section 11). The host keeps the channel; it holds the core, never the other way round.
- `snapshot(ScreenId::LiveEvents)` shows the channel state, scans, changed items, and the counts. `CORE_ABI` went to 2.1 for these additions; every new enum case is at the end of its enum.

## The WebSocket code

`core/crates/websocket` is the small part of RFC 6455 the channel needs, with no dependencies: the handshake key (SHA-1 and base64, checked against the published test vectors), frames and messages, masking, fragments, and close frames. It refuses what the RFC says an endpoint must refuse, and a message over its limit before reading the body. The fake server uses the same code for its side.

## Tests

- `core/crates/websocket`: frame forms, masking direction, fragments with a ping between, broken frames, a timeout mid-frame.
- `core/crates/api-client/src/events/decode.rs`: every type, unknown types and versions, malformed messages.
- `core/crates/api-client/tests/events.rs`: against the fake's WebSocket. Bearer and ticket sign-in, every event type plus an unknown one and a malformed one, waits of 1, 2, 4, 4 s and the reset after ready, closes that reconnect, closes that don't, pings, the idle rule, the size limit, a watch-state event pulling sync events, and closing during a long wait.
- `core/bindings/api/tests/live_events.rs`: the `LiveEvents` screen from host messages and from the core's own channel.
- `core/bindings/api/tests/sync_now.rs` and `sync_real_server.rs`: another device's push reaching a device through its own channel, which syncs by itself.

## Not done yet

- **TLS.** Like the HTTP transport, the channel speaks plain `ws://` only.
- **A sync round runs on the channel's thread**, so pings wait while it pulls. A long catch-up could take the connection past the server's idle limit, and the channel would then reconnect.
- **A browser host** still holds its own WebSocket, and `SyncNow` needs a native transport (sync rules section 11).
