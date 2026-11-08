// HlsAdapter's rules with a stand-in element and a stand-in hls.js. The real browser run is in
// browser-test/hls.browser.test.ts.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerEvent } from './adapter';
import { chooseHlsMode, HlsAdapter, type HlsClass, type HlsConfig, type HlsLike } from './hls';

class FakeVideo extends EventTarget {
  src = '';
  currentTime = 0;
  duration = 8;
  paused = true;
  ended = false;
  muted = false;
  playbackRate = 1;
  videoWidth = 192;
  videoHeight = 108;
  error: { code: number; message: string } | null = null;
  buffered = { length: 1, start: () => 0, end: () => 4 };
  textTracks = Object.assign([] as { mode: string; language: string; label: string; kind: string }[], {});
  answer = '';
  canPlayType() {
    return this.answer;
  }
  hasAttribute(name: string) {
    return name === 'src' && this.src !== '';
  }
  get currentSrc() {
    return this.src;
  }
  removeAttribute() {
    this.src = '';
  }
  load() {}
  async play() {
    this.paused = false;
    this.fire('playing');
  }
  pause() {
    this.paused = true;
    this.fire('pause');
  }
  getVideoPlaybackQuality() {
    return { droppedVideoFrames: 3, totalVideoFrames: 100 };
  }
  fire(name: string) {
    this.dispatchEvent(new Event(name));
  }
}

const EVENTS = {
  ERROR: 'hlsError',
  MANIFEST_PARSED: 'hlsManifestParsed',
  AUDIO_TRACKS_UPDATED: 'hlsAudioTracksUpdated',
  SUBTITLE_TRACKS_UPDATED: 'hlsSubtitleTracksUpdated',
  AUDIO_TRACK_SWITCHED: 'hlsAudioTrackSwitched',
  SUBTITLE_TRACK_SWITCH: 'hlsSubtitleTrackSwitch',
};

class FakeHls implements HlsLike {
  static made: FakeHls[] = [];
  static Events = EVENTS;
  static isSupported = () => true;
  handlers = new Map<string, ((e: string, d: never) => void)[]>();
  media: unknown;
  url = '';
  destroyed = false;
  audioTracks = [
    { name: 'English', lang: 'en', audioCodec: 'mp4a.40.2', channels: '2', default: true },
    { name: 'Français', lang: 'fr', audioCodec: 'ec-3', channels: '6' },
  ];
  subtitleTracks = [{ name: 'English', lang: 'en', forced: true }];
  audioTrack = 0;
  subtitleTrack = -1;
  bandwidthEstimate = 5_000_000;
  constructor(readonly config: Partial<HlsConfig>) {
    FakeHls.made.push(this);
  }
  attachMedia(media: HTMLMediaElement) {
    this.media = media;
  }
  loadSource(url: string) {
    this.url = url;
  }
  destroy() {
    this.destroyed = true;
  }
  on(event: string, handler: (e: string, d: never) => void) {
    this.handlers.set(event, [...(this.handlers.get(event) ?? []), handler]);
  }
  emit(event: string, data: unknown = {}) {
    for (const h of this.handlers.get(event) ?? []) h(event, data as never);
  }
}

const fakeHls = FakeHls as unknown as HlsClass;
const source = { url: 'http://127.0.0.1:1/media/sessions/s1/master.m3u8', kind: 'hls' as const };

function setup(mode: 'mse' | 'native-hls' = 'mse') {
  const video = new FakeVideo();
  const adapter = new HlsAdapter({ video: video as unknown as HTMLVideoElement, mode, loadHls: async () => fakeHls });
  const events: PlayerEvent[] = [];
  adapter.subscribe((e) => events.push(e));
  const states = () => events.filter((e) => e.type === 'state').map((e) => (e.type === 'state' ? e.state : ''));
  return { video, adapter, events, states };
}

/** Lets the adapter's awaits run. */
const flush = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  FakeHls.made = [];
});
afterEach(() => {
  vi.useRealTimers();
});

describe('chooseHlsMode', () => {
  const v = (answer: string) => ({ canPlayType: () => answer as CanPlayTypeResult });
  it('takes native HLS only when asked to prefer it, or when there is no MSE', () => {
    expect(chooseHlsMode(v('maybe'), true, true)).toBe('native-hls');
    expect(chooseHlsMode(v('probably'), true, false)).toBe('mse');
    expect(chooseHlsMode(v(''), true, true)).toBe('mse');
    expect(chooseHlsMode(v('maybe'), false, false)).toBe('native-hls');
    expect(chooseHlsMode(v(''), false, false)).toBeNull();
  });
});

describe('HlsAdapter over hls.js', () => {
  it('starts hls.js at the start position, and is ready on canplay', async () => {
    const { video, adapter, events, states } = setup();
    const loading = adapter.load(source, 2500);
    await flush();
    const hls = FakeHls.made[0]!;
    expect(hls.config.startPosition).toBe(2.5);
    expect(hls.media).toBe(video);
    expect(hls.url).toBe(source.url);
    expect(states()).toEqual(['loading']);
    video.currentTime = 2.5;
    video.fire('canplay');
    await loading;
    expect(states()).toEqual(['loading', 'ready']);
    expect(events).toContainEqual({ type: 'position', positionMs: 2500, durationMs: 8000 });
  });

  it('sends the source headers on every hls.js request', async () => {
    const { adapter } = setup();
    void adapter.load({ ...source, headers: { authorization: 'Bearer t' } }, 0);
    await flush();
    const set: [string, string][] = [];
    FakeHls.made[0]!.config.xhrSetup!({ setRequestHeader: (n: string, v: string) => set.push([n, v]) } as unknown as XMLHttpRequest, 'x');
    expect(set).toEqual([['authorization', 'Bearer t']]);
  });

  it('adds no xhrSetup when there are no headers', async () => {
    const { adapter } = setup();
    void adapter.load(source, 0);
    await flush();
    expect(FakeHls.made[0]!.config.xhrSetup).toBeUndefined();
  });

  it('lists hls.js tracks with stable ids, and maps a selection to its index', async () => {
    const { video, adapter, events } = setup();
    const loading = adapter.load(source, 0, { audio: 'a1', subtitle: 's0' });
    await flush();
    const hls = FakeHls.made[0]!;
    hls.emit(EVENTS.MANIFEST_PARSED);
    expect([hls.audioTrack, hls.subtitleTrack]).toEqual([1, 0]);
    video.fire('canplay');
    await loading;
    const tracks = events.filter((e) => e.type === 'tracks').at(-1);
    expect(tracks?.type === 'tracks' && tracks.tracks).toEqual([
      { id: 'a0', kind: 'audio', language: 'en', label: 'English', codec: 'mp4a.40.2', channels: 2, isDefault: true, isForced: false, selected: false },
      { id: 'a1', kind: 'audio', language: 'fr', label: 'Français', codec: 'ec-3', channels: 6, isDefault: false, isForced: false, selected: true },
      { id: 's0', kind: 'subtitle', language: 'en', label: 'English', codec: null, channels: null, isDefault: false, isForced: true, selected: true },
    ]);
    adapter.selectSubtitle(null);
    expect(hls.subtitleTrack).toBe(-1);
    adapter.selectAudio('s0');
    adapter.selectAudio('a9x');
    expect(hls.audioTrack).toBe(1);
  });

  it('rejects the load on a fatal hls.js error, with the error event and state', async () => {
    const { adapter, events, states } = setup();
    const loading = adapter.load(source, 0);
    await flush();
    FakeHls.made[0]!.emit(EVENTS.ERROR, { fatal: true, type: 'networkError', details: 'manifestLoadError' });
    await expect(loading).rejects.toThrow('HLS.NETWORKERROR.MANIFESTLOADERROR');
    expect(events).toContainEqual({
      type: 'error',
      error: { code: 'HLS.NETWORKERROR.MANIFESTLOADERROR', message: 'manifestLoadError', fatal: true },
    });
    expect(states().at(-1)).toBe('error');
  });

  it('reports a non-fatal error and carries on', async () => {
    const { video, adapter, events, states } = setup();
    const loading = adapter.load(source, 0);
    await flush();
    FakeHls.made[0]!.emit(EVENTS.ERROR, { fatal: false, type: 'mediaError', details: 'bufferStalledError' });
    video.fire('canplay');
    await loading;
    expect(events).toContainEqual(expect.objectContaining({ type: 'error', error: expect.objectContaining({ fatal: false }) }));
    expect(states().at(-1)).toBe('ready');
  });

  it('a second load replaces the first: the first rejects with no error state, and its events are ignored', async () => {
    const { video, adapter, states } = setup();
    const first = adapter.load(source, 0);
    await flush();
    const second = adapter.load({ ...source, url: 'http://127.0.0.1:1/other.m3u8' }, 0);
    await expect(first).rejects.toThrow('PLAYER.REPLACED');
    await flush();
    expect(FakeHls.made[0]!.destroyed).toBe(true);
    FakeHls.made[0]!.emit(EVENTS.ERROR, { fatal: true, type: 'networkError', details: 'late' });
    video.fire('canplay');
    await second;
    expect(states()).toEqual(['loading', 'ready']);
  });

  it('turns element events into states, positions at 2 Hz, and one ended', async () => {
    const { video, adapter, events, states } = setup();
    const loading = adapter.load(source, 0);
    await flush();
    video.fire('canplay');
    await loading;
    await adapter.play();
    const from = events.length;
    video.currentTime = 1;
    await vi.advanceTimersByTimeAsync(2000);
    const positions = events.slice(from).filter((e) => e.type === 'position');
    expect(positions).toHaveLength(4);
    expect(events.slice(from).filter((e) => e.type === 'stats')).toEqual([
      { type: 'stats', stats: { decoder: null, droppedFrames: 3, bufferAheadMs: 3000, throughputKbps: 5000, width: 192, height: 108 } },
    ]);
    video.fire('waiting');
    expect(states().at(-1)).toBe('buffering');
    video.fire('playing');
    video.ended = true;
    video.fire('pause');
    video.fire('ended');
    video.fire('ended');
    expect(states().slice(-2)).toEqual(['playing', 'ended']);
    expect(events.filter((e) => e.type === 'ended')).toHaveLength(1);
    const after = events.length;
    await vi.advanceTimersByTimeAsync(2000);
    expect(events.length).toBe(after);
  });

  async function loaded() {
    const s = setup();
    const loading = s.adapter.load(source, 0);
    await flush();
    s.video.fire('canplay');
    await loading;
    return s;
  }

  it('sends ended once more after a new load', async () => {
    const { video, adapter, events } = await loaded();
    video.fire('ended');
    const again = adapter.load(source, 0);
    await flush();
    video.fire('canplay');
    await again;
    video.fire('ended');
    expect(events.filter((e) => e.type === 'ended')).toHaveLength(2);
  });

  it('sends a position at the target straight after a seek', async () => {
    const { adapter, events } = await loaded();
    adapter.seek(5250);
    expect(events.at(-1)).toEqual({ type: 'position', positionMs: 5250, durationMs: 8000 });
  });

  it('stops sending position once paused', async () => {
    const { video, adapter, events } = await loaded();
    await adapter.play();
    await vi.advanceTimersByTimeAsync(1000);
    adapter.pause();
    const from = events.length;
    video.currentTime = 3;
    await vi.advanceTimersByTimeAsync(3000);
    expect(events.slice(from).filter((e) => e.type === 'position' || e.type === 'stats')).toEqual([]);
  });

  it('ignores element events before anything is loaded', () => {
    const { video, events } = setup();
    video.fire('playing');
    video.fire('ended');
    expect(events).toEqual([]);
  });

  it("won't play before a load", async () => {
    const { adapter } = setup();
    await expect(adapter.play()).rejects.toThrow("can't play while idle");
  });

  it('stop destroys hls.js, empties the element and goes idle', async () => {
    const { video, adapter, states } = setup();
    const loading = adapter.load(source, 0);
    await flush();
    video.fire('canplay');
    await loading;
    adapter.stop();
    expect(FakeHls.made[0]!.destroyed).toBe(true);
    expect(states().at(-1)).toBe('idle');
    adapter.stop();
    expect(states().filter((s) => s === 'idle')).toHaveLength(1);
  });

  it('says plainly that audio delay and subtitle offset are not possible here', async () => {
    const { adapter, events } = setup();
    adapter.setAudioDelay(0);
    adapter.setAudioDelay(120);
    adapter.setSubtitleOffset(-500);
    expect(events.filter((e) => e.type === 'error')).toEqual([
      { type: 'error', error: { code: 'PLAYER.UNSUPPORTED', message: "audio delay isn't possible in a browser", fatal: false } },
      { type: 'error', error: { code: 'PLAYER.UNSUPPORTED', message: "subtitle offset isn't possible in a browser", fatal: false } },
    ]);
  });

  it('rejects the load when the element reports a media error', async () => {
    const { video, adapter } = setup();
    const loading = adapter.load(source, 0);
    await flush();
    video.error = { code: 4, message: 'unsupported' };
    video.fire('error');
    await expect(loading).rejects.toThrow('MEDIA.ERROR: unsupported');
  });
});

describe('HlsAdapter with native HLS', () => {
  it('gives the element the URL and seeks to the start once metadata arrives', async () => {
    const { video, adapter } = setup('native-hls');
    expect(adapter.id).toBe('native-hls');
    const loading = adapter.load(source, 3000);
    await flush();
    expect(FakeHls.made).toEqual([]);
    expect(video.src).toBe(source.url);
    video.fire('loadedmetadata');
    expect(video.currentTime).toBe(3);
    video.fire('canplay');
    await loading;
  });

  it('plays a plain file in the element even in MSE mode', async () => {
    const { video, adapter } = setup('mse');
    const loading = adapter.load({ url: 'http://127.0.0.1:1/media/files/f1', kind: 'file' }, 0);
    await flush();
    expect(FakeHls.made).toEqual([]);
    expect(video.src).toBe('http://127.0.0.1:1/media/files/f1');
    video.fire('canplay');
    await loading;
  });
});
