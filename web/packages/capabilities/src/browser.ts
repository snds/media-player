// The real browser behind ProbeEnv. Kept apart from the probe so the probe's rules test without a browser.
import type { ProbeEnv } from './probe';

type MediaSourceLike = { isTypeSupported(type: string): boolean };

/** The median frame interval over a few animation frames. Undefined if frames don't come (a hidden tab). */
export function measureRefreshHz(win: Window, frames = 12, timeoutMs = 500): Promise<number | undefined> {
  return new Promise((resolve) => {
    const stamps: number[] = [];
    const timer = win.setTimeout(() => resolve(undefined), timeoutMs);
    const step = (t: number) => {
      stamps.push(t);
      if (stamps.length <= frames) {
        win.requestAnimationFrame(step);
        return;
      }
      win.clearTimeout(timer);
      const gaps = stamps.slice(1).map((s, i) => s - stamps[i]!).sort((a, b) => a - b);
      const median = gaps[Math.floor(gaps.length / 2)] ?? 0;
      resolve(median > 0 ? 1000 / median : undefined);
    };
    win.requestAnimationFrame(step);
  });
}

function audioFacts(win: Window): { maxChannelCount?: number; outputLatencyMs?: number } {
  const Ctx = (win as unknown as { AudioContext?: typeof AudioContext }).AudioContext;
  if (!Ctx) return {};
  try {
    // Reading these needs no sound and no user gesture. The context is closed straight away.
    const context = new Ctx();
    const out = {
      maxChannelCount: context.destination.maxChannelCount,
      ...(Number.isFinite(context.outputLatency) ? { outputLatencyMs: context.outputLatency * 1000 } : {}),
    };
    void context.close();
    return out;
  } catch {
    return {};
  }
}

/** A ProbeEnv for this window. */
export async function browserEnv(win: Window = window): Promise<ProbeEnv> {
  const video = win.document.createElement('video');
  const sources = win as unknown as { MediaSource?: MediaSourceLike; ManagedMediaSource?: MediaSourceLike };
  const mse = sources.MediaSource ?? sources.ManagedMediaSource;
  const capabilities = win.navigator.mediaCapabilities as MediaCapabilities | undefined;
  return {
    canPlayType: (type) => video.canPlayType(type) as '' | 'maybe' | 'probably',
    isTypeSupported: mse ? (type) => mse.isTypeSupported(type) : undefined,
    decodingInfo: capabilities ? (config) => capabilities.decodingInfo(config) : undefined,
    matchMedia: typeof win.matchMedia === 'function' ? (q) => win.matchMedia(q) : undefined,
    screen: { width: win.screen.width, height: win.screen.height, devicePixelRatio: win.devicePixelRatio },
    refreshHz: await measureRefreshHz(win),
    // Only WebKit with AirPlay has this event, which is Safari on Apple devices.
    preferNativeHls: 'WebKitPlaybackTargetAvailabilityEvent' in win,
    ...audioFacts(win),
    now: () => Date.now(),
  };
}
