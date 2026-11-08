// Runs inside headless Chromium. The Node test drives HlsAdapters here through window.P, and gets their
// events back through window.__playerEvent, which Playwright exposes.
import type { PlayerEvent } from '../src/adapter';
import { chooseHlsMode, HlsAdapter } from '../src/hls';

declare global {
  interface Window {
    __playerEvent(id: number, event: PlayerEvent): void;
    P: typeof P;
  }
}

const adapters = new Map<number, { adapter: HlsAdapter; video: HTMLVideoElement }>();
let next = 0;

const P = {
  create(preferNative: boolean) {
    const video = document.createElement('video');
    document.body.append(video);
    const mode = chooseHlsMode(video, 'MediaSource' in window, preferNative);
    if (!mode) throw new Error('no HLS in this browser');
    const adapter = new HlsAdapter({ video, mode });
    const id = ++next;
    adapters.set(id, { adapter, video });
    adapter.subscribe((event) => window.__playerEvent(id, event));
    return { id, mode };
  },
  async call(id: number, method: string, args: unknown[]) {
    const entry = adapters.get(id);
    if (!entry) throw new Error(`no adapter ${id}`);
    const fn = (entry.adapter as unknown as Record<string, (...a: unknown[]) => unknown>)[method];
    if (typeof fn !== 'function') throw new Error(`no method ${method}`);
    await fn.apply(entry.adapter, args);
  },
  video(id: number) {
    const v = adapters.get(id)!.video;
    return { width: v.videoWidth, height: v.videoHeight, time: v.currentTime, paused: v.paused, decoded: v.getVideoPlaybackQuality().totalVideoFrames };
  },
  dispose(id: number) {
    const entry = adapters.get(id);
    entry?.adapter.stop();
    entry?.video.remove();
    adapters.delete(id);
  },
};

window.P = P;
