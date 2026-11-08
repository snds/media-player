import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerEvent } from './adapter';
import { adapterContract } from './contract';
import { FakeAdapter } from './fake';

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

adapterContract('fake', () => ({
  adapter: new FakeAdapter({ durationMs: 8000 }),
  source: { url: 'http://127.0.0.1:1/media/sessions/s1/master.m3u8', kind: 'hls' },
  durationMs: 8000,
  wait: (ms) => vi.advanceTimersByTimeAsync(ms).then(() => undefined),
  now: () => Date.now(),
}));

// The same suite at the edges of the allowed rate: 1 Hz and 4 Hz both pass.
for (const tickMs of [1000, 250]) {
  adapterContract(`fake at ${1000 / tickMs} Hz`, () => ({
    adapter: new FakeAdapter({ durationMs: 8000, tickMs }),
    source: { url: 'http://127.0.0.1:1/f.mp4', kind: 'file' },
    durationMs: 8000,
    wait: (ms) => vi.advanceTimersByTimeAsync(ms).then(() => undefined),
    now: () => Date.now(),
  }));
}

describe('FakeAdapter', () => {
  const source = { url: 'http://127.0.0.1:1/f.mp4', kind: 'file' as const };

  it('applies the track selection given at load', async () => {
    const fake = new FakeAdapter();
    const tracks: PlayerEvent[] = [];
    fake.subscribe((e) => e.type === 'tracks' && tracks.push(e));
    await fake.load(source, 0, { audio: 'a2', subtitle: 's1' });
    const last = tracks.at(-1);
    expect(last?.type === 'tracks' && last.tracks.filter((t) => t.selected).map((t) => t.id)).toEqual(['a2', 's1']);
  });

  it('turns subtitles off with null', async () => {
    const fake = new FakeAdapter();
    await fake.load(source, 0, { subtitle: 's1' });
    const tracks: PlayerEvent[] = [];
    fake.subscribe((e) => e.type === 'tracks' && tracks.push(e));
    fake.selectSubtitle(null);
    const last = tracks.at(-1);
    expect(last?.type === 'tracks' && last.tracks.some((t) => t.kind === 'subtitle' && t.selected)).toBe(false);
  });

  it('reports a failed load as an error event, the error state and a rejection', async () => {
    const fake = new FakeAdapter();
    const seen: PlayerEvent[] = [];
    fake.subscribe((e) => seen.push(e));
    fake.failNextLoad({ code: 'MEDIA.DECODE', message: 'no decoder', fatal: true });
    await expect(fake.load(source, 0)).rejects.toThrow('no decoder');
    expect(seen).toContainEqual({ type: 'error', error: { code: 'MEDIA.DECODE', message: 'no decoder', fatal: true } });
    expect(fake.state).toBe('error');
    await expect(fake.play()).rejects.toThrow();
  });

  it('sends stats about every 2 seconds while playing', async () => {
    const fake = new FakeAdapter({ durationMs: 60_000 });
    let stats = 0;
    fake.subscribe((e) => {
      if (e.type === 'stats') stats += 1;
    });
    await fake.load(source, 0);
    await fake.play();
    await vi.advanceTimersByTimeAsync(6000);
    expect(stats).toBe(3);
  });

  it('plays faster at a higher rate', async () => {
    const fake = new FakeAdapter({ durationMs: 60_000 });
    let last = 0;
    fake.subscribe((e) => {
      if (e.type === 'position') last = e.positionMs;
    });
    await fake.load(source, 0);
    fake.setRate(2);
    await fake.play();
    await vi.advanceTimersByTimeAsync(2000);
    expect(last).toBe(4000);
  });
});
