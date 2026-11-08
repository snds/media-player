// WEB-051: the browser's PlayerAdapter. HLS plays through hls.js over MSE, or natively where the browser
// should (Safari, which plays Dolby Vision and AirPlay only that way). A plain file URL plays in the element.
// hls.js is loaded only when first needed, so it stays out of the app's first download (WEB-007).
import type { EngineCaps } from '@web/capabilities';
import type {
  LoadOptions,
  MediaRef,
  Millis,
  PlaybackStats,
  PlayerAdapter,
  PlayerListener,
  SeekMode,
  Track,
  TrackId,
  TrackSelection,
} from './adapter';
import { createEventChannel } from './events';

/** The engine names in the capability report. */
export type HlsMode = 'mse' | 'native-hls';

const HLS_TYPE = 'application/vnd.apple.mpegurl';

// The parts of hls.js this adapter uses, so tests can stand in for it.
interface HlsTrack {
  name?: string;
  lang?: string;
  audioCodec?: string;
  channels?: string;
  default?: boolean;
  forced?: boolean;
}
interface HlsErrorData {
  fatal: boolean;
  type: string;
  details: string;
}
export interface HlsLike {
  attachMedia(media: HTMLMediaElement): void;
  loadSource(url: string): void;
  destroy(): void;
  on(event: string, handler: (event: string, data: never) => void): void;
  audioTracks: HlsTrack[];
  subtitleTracks: HlsTrack[];
  audioTrack: number;
  subtitleTrack: number;
  bandwidthEstimate: number;
}
export interface HlsConfig {
  startPosition: number;
  xhrSetup?: (xhr: XMLHttpRequest, url: string) => void;
}
export interface HlsClass {
  new (config: Partial<HlsConfig>): HlsLike;
  isSupported(): boolean;
  Events: { ERROR: string; MANIFEST_PARSED: string; AUDIO_TRACKS_UPDATED: string; SUBTITLE_TRACKS_UPDATED: string; AUDIO_TRACK_SWITCHED: string; SUBTITLE_TRACK_SWITCH: string };
}

const loadRealHls = async (): Promise<HlsClass> =>
  (await import('hls.js')).default as unknown as HlsClass;

export interface HlsAdapterOptions {
  video: HTMLVideoElement;
  mode: HlsMode;
  /** Defaults to a dynamic import of hls.js. */
  loadHls?: () => Promise<HlsClass>;
  /** This engine's part of the capability report. */
  capabilities?: () => Promise<EngineCaps>;
  /** How often position is sent while playing. 500 ms is 2 Hz, inside the contract's 1 to 4. */
  positionEveryMs?: Millis;
  statsEveryMs?: Millis;
  now?: () => number;
}

/**
 * Which path a browser should take: native HLS when asked to prefer it and the element plays HLS, else
 * hls.js where MSE exists, else native HLS if the element plays it at all. Null means no HLS here.
 */
export function chooseHlsMode(
  video: Pick<HTMLVideoElement, 'canPlayType'>,
  hasMse: boolean,
  preferNative: boolean,
): HlsMode | null {
  const native = video.canPlayType(HLS_TYPE) !== '';
  if (preferNative && native) return 'native-hls';
  if (hasMse) return 'mse';
  return native ? 'native-hls' : null;
}

export class HlsAdapter implements PlayerAdapter {
  readonly id: HlsMode;

  private readonly video: HTMLVideoElement;
  private readonly channel;
  private readonly loadHls: () => Promise<HlsClass>;
  private readonly caps: (() => Promise<EngineCaps>) | undefined;
  private readonly positionEveryMs: Millis;
  private readonly statsEveryMs: Millis;
  private hls: HlsLike | undefined;
  private generation = 0;
  private loaded = false;
  private timers: ReturnType<typeof setInterval>[] = [];

  constructor(options: HlsAdapterOptions) {
    this.video = options.video;
    this.id = options.mode;
    this.loadHls = options.loadHls ?? loadRealHls;
    this.caps = options.capabilities;
    this.positionEveryMs = options.positionEveryMs ?? 500;
    this.statsEveryMs = options.statsEveryMs ?? 2000;
    this.channel = createEventChannel(options.now);
    this.listen();
  }

  async capabilities(): Promise<EngineCaps> {
    if (this.caps) return this.caps();
    const { browserEnv, probeBrowser } = await import('@web/capabilities');
    const report = await probeBrowser(await browserEnv());
    const engine = report.engines.find((e) => e.engine === this.id);
    if (!engine) throw new Error(`this browser has no ${this.id} engine`);
    return engine;
  }

  async load(source: MediaRef, startMs: Millis, tracks?: TrackSelection, options?: LoadOptions): Promise<void> {
    // Bump first, so a load this replaces sees it's stale when its promise rejects.
    const generation = ++this.generation;
    this.unload();
    this.channel.reset();
    this.channel.emit({ type: 'state', state: 'loading' });
    const video = this.video;
    video.muted = options?.muted ?? false;
    const start = Math.max(0, startMs) / 1000;

    const ready = new Promise<void>((resolve, reject) => {
      const fail = (code: string, message: string) => {
        cleanup();
        reject(new Error(`${code}: ${message}`));
      };
      const onReady = () => {
        cleanup();
        resolve();
      };
      const onError = () => fail('MEDIA.ERROR', mediaErrorText(video.error));
      const cleanup = () => {
        video.removeEventListener('canplay', onReady);
        video.removeEventListener('error', onError);
        this.failLoad = undefined;
      };
      video.addEventListener('canplay', onReady);
      video.addEventListener('error', onError);
      this.failLoad = fail;
    });

    if (source.kind === 'hls' && this.id === 'mse') {
      const Hls = await this.loadHls();
      if (generation !== this.generation) return;
      const headers = source.headers;
      const hls = new Hls({
        startPosition: start,
        ...(headers
          ? {
              xhrSetup: (xhr: XMLHttpRequest) => {
                for (const [name, value] of Object.entries(headers)) xhr.setRequestHeader(name, value);
              },
            }
          : {}),
      });
      this.hls = hls;
      hls.on(Hls.Events.ERROR, (_e, data: HlsErrorData) => {
        if (generation !== this.generation) return;
        this.onHlsError(data);
      });
      const onTracks = () => {
        if (generation === this.generation && this.loaded) this.sendTracks();
      };
      for (const ev of [Hls.Events.AUDIO_TRACKS_UPDATED, Hls.Events.SUBTITLE_TRACKS_UPDATED, Hls.Events.AUDIO_TRACK_SWITCHED, Hls.Events.SUBTITLE_TRACK_SWITCH]) {
        hls.on(ev, onTracks);
      }
      hls.on(Hls.Events.MANIFEST_PARSED, () => {
        if (generation !== this.generation) return;
        if (tracks?.audio !== undefined) this.selectAudio(tracks.audio);
        if (tracks?.subtitle !== undefined) this.selectSubtitle(tracks.subtitle);
      });
      hls.attachMedia(video);
      hls.loadSource(source.url);
    } else {
      // Native HLS or a file. The element can't send our headers, so a URL needing them won't load here.
      video.src = source.url;
      if (start > 0) {
        const seekOnce = () => {
          video.removeEventListener('loadedmetadata', seekOnce);
          video.currentTime = start;
        };
        video.addEventListener('loadedmetadata', seekOnce);
      }
      video.load();
    }

    try {
      await ready;
    } catch (error) {
      if (generation === this.generation) this.channel.emit({ type: 'state', state: 'error' });
      throw error;
    }
    if (generation !== this.generation) return;
    this.loaded = true;
    if (this.id === 'native-hls' && tracks) {
      if (tracks.audio !== undefined) this.selectAudio(tracks.audio);
      if (tracks.subtitle !== undefined) this.selectSubtitle(tracks.subtitle);
    }
    this.sendTracks();
    this.channel.emit({ type: 'state', state: 'ready' });
    this.channel.emitPositionNow(this.positionMs(), this.durationMs());
  }

  async play(): Promise<void> {
    if (!this.loaded) throw new Error(`can't play while ${this.channel.state}`);
    if (this.channel.state === 'ended') this.channel.reset();
    await this.video.play();
  }

  pause(): void {
    this.video.pause();
  }

  seek(toMs: Millis, mode: SeekMode = 'exact'): void {
    const to = Math.max(0, toMs) / 1000;
    const video = this.video as HTMLVideoElement & { fastSeek?: (t: number) => void };
    if (mode === 'keyframe' && typeof video.fastSeek === 'function') video.fastSeek(to);
    else video.currentTime = to;
    this.channel.emitPositionNow(Math.round(to * 1000), this.durationMs());
  }

  selectAudio(track: TrackId): void {
    const index = indexOf(track, 'a');
    if (index < 0) return;
    if (this.hls) {
      this.hls.audioTrack = index;
      return;
    }
    const list = (this.video as HTMLVideoElement & { audioTracks?: ArrayLike<{ enabled: boolean }> }).audioTracks;
    if (!list) return;
    for (let i = 0; i < list.length; i++) list[i]!.enabled = i === index;
    this.sendTracks();
  }

  selectSubtitle(track: TrackId | null): void {
    const index = track === null ? -1 : indexOf(track, 's');
    if (track !== null && index < 0) return;
    if (this.hls) {
      this.hls.subtitleTrack = index;
      return;
    }
    const list = this.video.textTracks;
    for (let i = 0; i < list.length; i++) list[i]!.mode = i === index ? 'showing' : 'disabled';
    this.sendTracks();
  }

  setSubtitleOffset(ms: Millis): void {
    // Subtitles are drawn by WEB-055's renderer, which applies the offset. The element has no such setting.
    if (ms !== 0) this.unsupported('subtitle offset');
  }

  setRate(rate: number): void {
    this.video.playbackRate = rate;
  }

  setAudioDelay(ms: Millis): void {
    // No browser lets a page delay one track against the other.
    if (ms !== 0) this.unsupported('audio delay');
  }

  stop(): void {
    this.generation += 1;
    this.unload();
    this.channel.emit({ type: 'state', state: 'idle' });
  }

  subscribe(listener: PlayerListener): () => void {
    return this.channel.subscribe(listener);
  }

  // Rejects a load in progress, for an hls.js fatal error before the element has anything.
  private failLoad: ((code: string, message: string) => void) | undefined;

  private unload() {
    this.failLoad?.('PLAYER.REPLACED', 'another load or a stop replaced this one');
    this.loaded = false;
    this.stopTimers();
    this.hls?.destroy();
    this.hls = undefined;
    if (this.video.hasAttribute('src') || this.video.currentSrc) {
      this.video.removeAttribute('src');
      this.video.load();
    }
  }

  private listen() {
    const v = this.video;
    const on = (name: string, fn: () => void) =>
      v.addEventListener(name, () => {
        if (this.loaded) fn();
      });
    on('playing', () => {
      this.channel.emit({ type: 'state', state: 'playing' });
      this.startTimers();
    });
    on('pause', () => {
      if (v.ended) return;
      this.stopTimers();
      this.channel.emit({ type: 'state', state: 'paused' });
    });
    on('waiting', () => {
      if (!v.paused) this.channel.emit({ type: 'state', state: 'buffering' });
    });
    on('ended', () => {
      this.stopTimers();
      this.channel.emit({ type: 'position', positionMs: this.positionMs(), durationMs: this.durationMs() });
      this.channel.emit({ type: 'state', state: 'ended' });
      this.channel.emit({ type: 'ended' });
    });
    on('progress', () => this.channel.emit({ type: 'buffered', ranges: ranges(v.buffered) }));
    on('error', () => {
      this.stopTimers();
      this.channel.emit({ type: 'error', error: { code: 'MEDIA.ERROR', message: mediaErrorText(v.error), fatal: true } });
      this.channel.emit({ type: 'state', state: 'error' });
    });
  }

  private onHlsError(data: HlsErrorData) {
    const code = `HLS.${data.type}.${data.details}`.toUpperCase().replace(/[^A-Z0-9.]+/g, '_');
    this.channel.emit({ type: 'error', error: { code, message: data.details, fatal: data.fatal } });
    if (!data.fatal) return;
    if (this.failLoad) {
      this.failLoad(code, data.details);
      return;
    }
    this.stopTimers();
    this.channel.emit({ type: 'state', state: 'error' });
  }

  private startTimers() {
    if (this.timers.length > 0) return;
    this.timers.push(
      setInterval(
        () => this.channel.emit({ type: 'position', positionMs: this.positionMs(), durationMs: this.durationMs() }),
        this.positionEveryMs,
      ),
      setInterval(() => this.channel.emit({ type: 'stats', stats: this.stats() }), this.statsEveryMs),
    );
  }

  private stopTimers() {
    for (const t of this.timers) clearInterval(t);
    this.timers = [];
  }

  private positionMs(): Millis {
    return Math.round(this.video.currentTime * 1000);
  }

  private durationMs(): Millis | null {
    const d = this.video.duration;
    return Number.isFinite(d) ? Math.round(d * 1000) : null;
  }

  private stats(): PlaybackStats {
    const v = this.video;
    const quality = typeof v.getVideoPlaybackQuality === 'function' ? v.getVideoPlaybackQuality() : null;
    const now = v.currentTime;
    let ahead = 0;
    for (const [start, end] of ranges(v.buffered)) if (start <= now * 1000 && end > now * 1000) ahead = end - now * 1000;
    const bw = this.hls?.bandwidthEstimate;
    return {
      // Browsers don't say which decoder runs. The probe's powerEfficient answer is the nearest thing.
      decoder: null,
      droppedFrames: quality ? quality.droppedVideoFrames : null,
      bufferAheadMs: Math.round(ahead),
      throughputKbps: bw && Number.isFinite(bw) ? Math.round(bw / 1000) : null,
      width: v.videoWidth || null,
      height: v.videoHeight || null,
    };
  }

  private sendTracks() {
    this.channel.emit({ type: 'tracks', tracks: this.tracks() });
  }

  private tracks(): Track[] {
    const out: Track[] = [];
    if (this.hls) {
      const hls = this.hls;
      hls.audioTracks.forEach((t, i) => out.push(fromHls(t, `a${i}`, 'audio', i === hls.audioTrack)));
      hls.subtitleTracks.forEach((t, i) => out.push(fromHls(t, `s${i}`, 'subtitle', i === hls.subtitleTrack)));
      return out;
    }
    type NativeAudio = { label: string; language: string; enabled: boolean; kind: string };
    const audio = (this.video as HTMLVideoElement & { audioTracks?: ArrayLike<NativeAudio> }).audioTracks;
    if (audio) {
      for (let i = 0; i < audio.length; i++) {
        const t = audio[i]!;
        out.push({ id: `a${i}`, kind: 'audio', language: t.language || null, label: t.label || null, codec: null, channels: null, isDefault: t.kind === 'main', isForced: false, selected: t.enabled });
      }
    }
    const text = this.video.textTracks;
    for (let i = 0; i < text.length; i++) {
      const t = text[i]!;
      out.push({ id: `s${i}`, kind: 'subtitle', language: t.language || null, label: t.label || null, codec: null, channels: null, isDefault: false, isForced: false, selected: t.mode === 'showing' });
    }
    return out;
  }

  private unsupported(what: string) {
    this.channel.emit({ type: 'error', error: { code: 'PLAYER.UNSUPPORTED', message: `${what} isn't possible in a browser`, fatal: false } });
  }
}

function fromHls(t: HlsTrack, id: string, kind: Track['kind'], selected: boolean): Track {
  const channels = t.channels ? Number.parseInt(t.channels, 10) : Number.NaN;
  return {
    id,
    kind,
    language: t.lang ?? null,
    label: t.name ?? null,
    codec: t.audioCodec ?? null,
    channels: Number.isFinite(channels) ? channels : null,
    isDefault: t.default ?? false,
    isForced: t.forced ?? false,
    selected,
  };
}

function indexOf(track: TrackId, prefix: 'a' | 's'): number {
  if (!track.startsWith(prefix)) return -1;
  const n = Number(track.slice(1));
  return Number.isInteger(n) && n >= 0 ? n : -1;
}

function ranges(buffered: TimeRanges): [Millis, Millis][] {
  const out: [Millis, Millis][] = [];
  for (let i = 0; i < buffered.length; i++) out.push([Math.round(buffered.start(i) * 1000), Math.round(buffered.end(i) * 1000)]);
  return out;
}

function mediaErrorText(error: MediaError | null): string {
  if (!error) return 'unknown media error';
  return error.message || `media error ${error.code}`;
}
