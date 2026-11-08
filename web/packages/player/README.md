# @web/player

One interface for every web player engine (WEB-013). It's the TypeScript form of `PlayerEngine` in [engineering/core/05](../../../engineering/core/05-surface-adapter-contract.md) section 3.1.

Adapters:

- **`HlsAdapter`** ([src/hls.ts](src/hls.ts), [WEB-051](../../../backlog/web.md)): HLS through hls.js over MSE, or native HLS where `chooseHlsMode()` picks it (Safari). A `file` source plays in the element. hls.js is loaded on first use, so it isn't in the app's first download. Its `id` is the capability report's engine name, `mse` or `native-hls`.
- **`FakeAdapter`**: timers and no media, for tests.
- Still to come, each its own ticket: webOS `<video>` (TVW-030), Tizen AVPlay (TVW-031) and the Tauri mpv bridge.

What `HlsAdapter` can't do in a browser:

- **Headers on native HLS or a file.** Only hls.js sends `source.headers`. The element can't, so those URLs must work without them, as signed links will (SRV-223).
- **`setAudioDelay` and `setSubtitleOffset`.** A non-zero value sends a non-fatal `PLAYER.UNSUPPORTED` error. The subtitle offset belongs to WEB-055's renderer.
- **The decoder in stats.** It's always `null`, because browsers don't say which decoder runs.

Its error codes are `HLS.<TYPE>.<DETAILS>` from hls.js, such as `HLS.NETWORKERROR.MANIFESTLOADERROR`, and `MEDIA.ERROR` from the element.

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

   The harness gives a clip of at least 6 seconds, and a `wait` that lets playback time pass. The fake adapter runs it on fake timers in [src/fake.test.ts](src/fake.test.ts). `HlsAdapter` runs it in headless Chromium, in real time, in [browser-test/hls.browser.test.ts](browser-test/hls.browser.test.ts). That test plays a synthetic 8 s clip, checked in under `browser-test/fixtures/clip` and made by `browser-test/make-clip.sh`.

`FakeAdapter` is a timer-driven engine with no media, for testing anything that drives a player.
