// Runs inside headless Chromium, on the same origin as the server's routes. The packages alone, with no
// app: the real probe, the typed client and HlsAdapter. The Node test drives it through window.H.
import { createApiClient, startPlayback, type PlaybackAnswer } from '@web/api';
import { browserEnv, probeBrowser, type DeviceCaps } from '@web/capabilities';
import { chooseHlsMode, HlsAdapter, type MediaRef } from '@web/player';

declare global {
  interface Window {
    H: typeof H;
  }
}

export interface Played {
  mode: string;
  width: number;
  height: number;
  time: number;
  decoded: number;
  paused: boolean;
}

const H = {
  /** This browser's report, as the app sends it. */
  async probe(): Promise<DeviceCaps> {
    return probeBrowser(await browserEnv());
  },

  /** Starts a session for `fileId` as `token`'s device, and returns the answer. */
  async start(fileId: string, token: string): Promise<{ started: boolean; answer: PlaybackAnswer }> {
    const client = createApiClient({ baseUrl: location.origin, accessToken: () => token });
    const caps = await H.probe();
    const result = await startPlayback(client, { file_id: fileId, capabilities: caps as unknown as Record<string, never> });
    return { started: result.started, answer: result.answer };
  },

  /** Plays `url` (relative to this origin) in a new element with HlsAdapter for `ms`, then reports. */
  async play(url: string, headers: Record<string, string> | null, ms: number): Promise<Played> {
    const video = document.createElement('video');
    video.muted = true;
    document.body.append(video);
    const mode = chooseHlsMode(video, 'MediaSource' in window, false);
    if (!mode) throw new Error('no HLS in this browser');
    const adapter = new HlsAdapter({ video, mode });
    const source: MediaRef = { url: new URL(url, location.origin).toString(), kind: 'hls', ...(headers ? { headers } : {}) };
    try {
      await adapter.load(source, 0, undefined, { muted: true });
      await adapter.play();
      await new Promise((resolve) => setTimeout(resolve, ms));
      return {
        mode,
        width: video.videoWidth,
        height: video.videoHeight,
        time: video.currentTime,
        decoded: video.getVideoPlaybackQuality().totalVideoFrames,
        paused: video.paused,
      };
    } finally {
      adapter.stop();
      video.remove();
    }
  },
};

window.H = H;
