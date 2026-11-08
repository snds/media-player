# @web/player

One interface for every web player engine (WEB-013). It's the TypeScript form of `PlayerEngine` in [engineering/core/05](../../../engineering/core/05-surface-adapter-contract.md) section 3.1.

Planned adapters, each its own ticket: hls.js over MSE and native HLS ([WEB-051](../../../backlog/web.md)), webOS `<video>` (TVW-030), Tizen AVPlay (TVW-031) and the Tauri mpv bridge. Only the fake adapter exists today.

## The interface

`PlayerAdapter` in [src/adapter.ts](src/adapter.ts):

| Call | What it does |
|---|---|
| `capabilities()` | This engine's part of the capability report (`EngineCaps` from `@web/capabilities`). |
| `load(source, startMs, tracks?, options?)` | Replaces what's loaded. Resolves once `ready` at `startMs`. Rejects on a fatal error. |
| `play()` | Resolves when playing starts. Rejects if the browser blocks it. |
| `pause()`, `seek(toMs, mode?)` | `mode` is `exact` (the default) or `keyframe`. |
| `selectAudio(id)`, `selectSubtitle(id \| null)` | `null` turns subtitles off. |
| `setSubtitleOffset(ms)`, `setAudioDelay(ms)`, `setRate(rate)` | Positive offsets mean later. |
| `stop()` | Unloads and goes `idle`. Safe at any time, and more than once. |
| `subscribe(listener)` | Returns a function that removes the listener. |

Times are milliseconds on the film's own clock, the same as the server's `start_ms`. `source` is the server's `urls.play`, made absolute, with `kind` set to `hls` or `file`.

## Events

| Event | When |
|---|---|
| `state` | The state changed. Never the same state twice in a row. |
| `position` | 1 to 4 times a second while playing, and once straight after `load` and `seek`. |
| `buffered` | The buffered ranges changed. |
| `stats` | About every 2 seconds while playing: decoder, dropped frames, buffer ahead, throughput, size. Unknown values are `null`. |
| `tracks` | The track list or the selection changed. |
| `error` | Something failed. `fatal: true` also moves the state to `error`. Branch on `code`, never on `message`. |
| `ended` | Exactly once per load, when playback reaches the end. |

States: `idle`, `loading`, `ready`, `playing`, `paused`, `buffering`, `ended`, `error`.

## Writing an adapter

1. Send every event through `createEventChannel()` from [src/events.ts](src/events.ts). It drops positions faster than 4 Hz, a second `ended`, and a repeated state. A listener that throws doesn't stop the others. Call `reset()` at each load, and `emitPositionNow()` after a seek.
2. Run the contract suite from your adapter's test file:

   ```ts
   import { adapterContract } from '@web/player/contract';
   adapterContract('mse', async () => ({ adapter, source, durationMs, wait, now }));
   ```

   The harness gives a clip of at least 6 seconds, and a `wait` that lets playback time pass. The fake adapter runs it on fake timers in [src/fake.test.ts](src/fake.test.ts). A real engine runs it in a browser, in real time.

`FakeAdapter` is a timer-driven engine with no media, for testing anything that drives a player.
