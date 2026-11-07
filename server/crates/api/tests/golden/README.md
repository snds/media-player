# Golden answers for starting a playback session

`playback_sessions.json` holds what `POST /api/v1/playback/sessions` should answer for each server, device and film, one per line, for reading in a review. `tests/playback.rs` checks each one through the real route, on a server with no FFmpeg, with the abilities and the film's facts written by hand.

A key is `server / device / film`:

- `mac` has hardware H.264 and 10-bit HEVC. `software` is our own build on a machine with no GPU: OpenH264 only.
- The devices and the films are in `tests/common/playback.rs`.

Each answer holds the status code, the mode, the URL to play, the picture, the sound's action, and the reason codes. `{id}` is the session's ID and `{file}` the file's. Reason codes, not their words, so a copy edit doesn't break anything.

After a change that should move an answer, regenerate it and read the diff:

```
cd /Users/snds/Projects/media-player/server && UPDATE_GOLDEN=1 cargo test -p mp-api --test playback golden
```

These are stored answers, so they only show what changed. They don't prove that an answer is right. No real player has played any of these.
