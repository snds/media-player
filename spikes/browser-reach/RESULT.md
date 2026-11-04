# WEB-003 spike (partial): browser direct-play reach

_Status: **gate stays open.** The share can't be computed, because no reference library exists. Only one of the three browser engines could be tested here. Throwaway code, not product code._
_Run 2026-11-04 on this Mac. Test files made with Homebrew FFmpeg 9.0.2, for testing only. Playwright 1.64.1. Raw output: [results/](results/)._

## Answer

**No share is reported, because none can be calculated yet.** The ticket asks for the share of real files that need no video transcode. That needs a real library.

**The per-format test works, but it ran in one browser only.** Playwright's Chromium, Firefox and WebKit all failed to start inside the command sandbox. Running without the sandbox was refused by the permission system, and I didn't try to get around that.

**The one browser that ran is the Claude desktop Browser pane.** It's Chromium 152 inside the Claude app, and it isn't Chrome. Treat the results as a Chromium indication and nothing more. The picture is unknown for Firefox, Safari and Edge, and that's where the risk is.

## Formula, once a library exists

For each browser *b* and reference library *L*:

```
V(b) = video formats that play in b when remuxed to fragmented MP4 (MSE path), or as-is
       A video format here means codec + profile + bit depth + HDR type.

No-transcode share(b) = files in L whose video format is in V(b)  ÷  files in L

Direct-play share(b)  = files in L whose container + video + audio all play as-is in b  ÷  files in L
```

Use the first number for the ticket and for the [S-WEB-2 target of 70%](../../plans/03-web-and-tv-web.md). The second one shows how often the server has nothing to do. Audio doesn't count against the first number, because the server can convert audio alone.

## Results in Chromium 152 (Browser pane)

38 clips: 3 seconds, 1280x720, 24 fps, moving test pattern, 1 kHz tone. **Plays** needs changing pictures across at least 3 samples and real audio measured from the element. Full table: [results/matrix.md](results/matrix.md).

**Video formats, in MP4 with AAC audio.**

| Video | As-is | Through MSE | Reports as power efficient |
|---|---|---|---|
| H.264 8-bit | Plays | Plays | Yes |
| H.264 10-bit | Plays | Not tested | **No** |
| HEVC 8-bit | Plays | Not tested | Yes |
| HEVC 10-bit | Plays | Plays | Yes |
| HEVC 10-bit HDR10 | Plays, with fewer colours in the sampled picture (see below) | Plays | Yes |
| VP9 8-bit | Plays | Plays | Yes |
| VP9 10-bit | Plays | Not tested | Yes |
| AV1 8-bit | Plays | Plays | Yes |
| AV1 10-bit | Plays | Plays | Yes |
| MPEG-2 | **Sound only, no error** | Not tested | No |
| MPEG-4 Part 2 | **Sound only, no error** | Not tested | No |

**Audio formats, with H.264.**

| Audio | In MP4 | In MKV |
|---|---|---|
| AAC stereo | Plays | Plays |
| AAC 5.1 | Plays | Not tested |
| MP3 | Plays | Not tested |
| Opus | Plays | With VP9 or AV1, plays |
| FLAC | Plays | Plays |
| AC-3 | **Picture only, no error** | **Picture only, no error** |
| E-AC-3 | **Picture only, no error** | With HEVC, **picture only, no error** |
| DTS | Not tested | **Picture only, no error** |
| TrueHD | Not tested | With HEVC, **picture only, no error** |

**Containers.**

| Container | Result |
|---|---|
| MP4 | Plays |
| WebM, with VP8, VP9 or AV1 | Plays |
| MKV | Plays as-is. MSE says no |
| MPEG-TS, with H.264 or MPEG-2 | **Fails with an error** |
| AVI | **Fails with an error** |

27 of 38 clips played fully. 6 had picture with no sound, 2 had sound with no picture, and 3 failed with an error.

## What surprised me

- **Unsupported tracks fail silently.** With AC-3, DTS or TrueHD, the video plays with no sound and no error. With MPEG-2 video, the sound plays over nothing. The player can't rely on an error event, so it must check first.
- **MediaCapabilities matched real playback on all 38.** So the check-first approach looks workable in Chromium. It says nothing about the other browsers.
- **MKV plays in this build as-is.** It's still wrong to depend on that, because MSE rejects it and I can't say whether Chrome, Firefox or Safari do the same.
- **Codec strings are case-sensitive.** `mp4a.6b` returned "not supported" and `mp4a.6B` returned "probably", for the same MP3 track. The first run used the wrong one, so I corrected it and ran again. Our server's strings need tests.
- **HDR is not really HDR here.** `video-dynamic-range: high` is false in the pane, though the screen supports it. HDR10 plays, and the sampled picture had about half the colours of the same clip without HDR, which fits tone mapping. I saw no evidence of HDR output, and I didn't look at the picture itself.

## Not tested

- **Real Chrome, Firefox, Safari and Edge.** None of them ran. Playwright's WebKit wouldn't be Safari anyway, because it's a separate build.
- **System WebKit through a small app.** I tried it in the sandbox, and it lost its system service connections before running a test. Log: [results/00-launch-probe.log](results/00-launch-probe.log).
- **Real files and a real library.** Synthetic clips can't show how common each format is, and they are clean in ways real files aren't.
- **4K, high bitrate, Dolby Vision or HDR display.** All clips are 720p.
- **Smooth playback.** The dropped-frame counts in the raw data look unreliable, because the pane may be hidden while it runs. "Plays" doesn't mean "smooth".
- **Seeking, long files, subtitles and HLS.** MSE tests appended one whole file.
- **Other computers.** HEVC and AV1 results depend on this Mac's hardware and OS decoders. Windows, Linux and older Macs will differ, and that's a main reason the share is per browser and device.

## Proposed tickets

- **WEB-new:** Run this matrix in real Chrome, Firefox, Safari and Edge, on macOS and Windows. Needs a person or an unsandboxed runner. Half of WEB-003.
- **PGM-new or WEB-new:** Build the reference library or a scan of its formats, then apply the formula. The other half of WEB-003. I saw `spikes/reference-media/` appear from other work, and it may help.
- **WEB-new:** The player checks MediaCapabilities before playing, and treats missing audio or video as a failure, because no error event comes.
- **SRV-new or CORE-new:** Test codec strings the server emits against real browser answers, including case.

## To finish this spike

This hasn't been run, because this session's sandbox blocks it. It should fill in the Playwright columns:

```sh
cd /Users/snds/Projects/media-player/spikes/browser-reach && npm install && PLAYWRIGHT_BROWSERS_PATH=/Users/snds/Projects/media-player/spikes/browser-reach/build/pw-browsers npx playwright install chromium firefox webkit && zsh scripts/01-make-media.sh && node scripts/02-run-playwright.mjs --headed && node scripts/04-report.mjs
```

To test real Safari, run `node scripts/server.mjs`, then open `http://127.0.0.1:8830/?label=safari`, press Start test, then run `node scripts/04-report.mjs`. The same works in Chrome, Firefox or Edge, with a different label.
