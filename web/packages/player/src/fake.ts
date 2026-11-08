// A simulated engine on timers, for tests of anything that drives a PlayerAdapter. It has no media and
// no element. It's also the reference the contract suite is proven against.
import type { EngineCaps } from '@web/capabilities';
import type {
  LoadOptions,
  MediaRef,
  Millis,
  PlayerAdapter,
  PlayerError,
  PlayerListener,
  SeekMode,
  Track,
  TrackId,
  TrackSelection,
} from './adapter';
import { createEventChannel } from './events';

export interface FakeAdapterOptions {
  /** How long every loaded film is. */
  durationMs?: Millis;
  /** How often position is sent while playing. 500 ms is 2 Hz. */
  tickMs?: Millis;
  tracks?: Track[];
  caps?: EngineCaps;
  now?: () => number;
}

const defaultTracks: Track[] = [
  { id: 'a1', kind: 'audio', language: 'en', label: 'English', codec: 'aac', channels: 2, isDefault: true, isForced: false, selected: true },
  { id: 'a2', kind: 'audio', language: 'fr', label: 'Français', codec: 'aac', channels: 6, isDefault: false, isForced: false, selected: false },
  { id: 's1', kind: 'subtitle', language: 'en', label: 'English', codec: 'webvtt', channels: null, isDefault: false, isForced: false, selected: false },
];

export class FakeAdapter implements PlayerAdapter {
  readonly id = 'fake';
  readonly loaded: { source: MediaRef; startMs: Millis; tracks?: TrackSelection; options?: LoadOptions }[] = [];
  rate = 1;
  subtitleOffsetMs = 0;
  audioDelayMs = 0;

  private readonly channel;
  private readonly durationMs: Millis;
  private readonly tickMs: Millis;
  private readonly caps: EngineCaps | undefined;
  private tracks: Track[];
  private positionMs: Millis = 0;
  private timer: ReturnType<typeof setInterval> | undefined;
  private ticks = 0;
  private nextLoadError: PlayerError | undefined;

  constructor(options: FakeAdapterOptions = {}) {
    this.durationMs = options.durationMs ?? 10_000;
    this.tickMs = options.tickMs ?? 500;
    this.tracks = (options.tracks ?? defaultTracks).map((t) => ({ ...t }));
    this.caps = options.caps;
    this.channel = createEventChannel(options.now ?? (() => Date.now()));
  }

  /** The next load fails with this error. */
  failNextLoad(error: PlayerError): void {
    this.nextLoadError = error;
  }

  get state() {
    return this.channel.state;
  }

  async capabilities(): Promise<EngineCaps> {
    if (!this.caps) throw new Error('FakeAdapter was made without caps');
    return this.caps;
  }

  async load(source: MediaRef, startMs: Millis, tracks?: TrackSelection, options?: LoadOptions): Promise<void> {
    this.halt();
    this.channel.reset();
    this.loaded.push({ source, startMs, ...(tracks ? { tracks } : {}), ...(options ? { options } : {}) });
    this.channel.emit({ type: 'state', state: 'loading' });
    await Promise.resolve();
    const error = this.nextLoadError;
    if (error) {
      this.nextLoadError = undefined;
      this.channel.emit({ type: 'error', error });
      this.channel.emit({ type: 'state', state: 'error' });
      throw new Error(error.message);
    }
    if (tracks?.audio) this.pick('audio', tracks.audio);
    if (tracks?.subtitle !== undefined) this.pick('subtitle', tracks.subtitle);
    this.positionMs = Math.min(Math.max(0, startMs), this.durationMs);
    this.channel.emit({ type: 'tracks', tracks: this.tracks.map((t) => ({ ...t })) });
    this.channel.emit({ type: 'state', state: 'ready' });
    this.channel.emitPositionNow(this.positionMs, this.durationMs);
  }

  async play(): Promise<void> {
    const state = this.channel.state;
    if (state === 'idle' || state === 'loading' || state === 'error') {
      throw new Error(`can't play while ${state}`);
    }
    if (state === 'ended') {
      this.positionMs = 0;
      this.channel.reset();
    }
    this.channel.emit({ type: 'state', state: 'playing' });
    this.timer ??= setInterval(() => this.tick(), this.tickMs);
  }

  pause(): void {
    if (this.channel.state !== 'playing') return;
    this.halt();
    this.channel.emit({ type: 'state', state: 'paused' });
  }

  seek(toMs: Millis, _mode: SeekMode = 'exact'): void {
    void _mode;
    this.positionMs = Math.min(Math.max(0, toMs), this.durationMs);
    this.channel.emitPositionNow(this.positionMs, this.durationMs);
  }

  selectAudio(track: TrackId): void {
    this.pick('audio', track);
    this.channel.emit({ type: 'tracks', tracks: this.tracks.map((t) => ({ ...t })) });
  }

  selectSubtitle(track: TrackId | null): void {
    this.pick('subtitle', track);
    this.channel.emit({ type: 'tracks', tracks: this.tracks.map((t) => ({ ...t })) });
  }

  setSubtitleOffset(ms: Millis): void {
    this.subtitleOffsetMs = ms;
  }

  setRate(rate: number): void {
    this.rate = rate;
  }

  setAudioDelay(ms: Millis): void {
    this.audioDelayMs = ms;
  }

  stop(): void {
    this.halt();
    this.channel.emit({ type: 'state', state: 'idle' });
  }

  subscribe(listener: PlayerListener): () => void {
    return this.channel.subscribe(listener);
  }

  private pick(kind: Track['kind'], id: TrackId | null) {
    for (const t of this.tracks) if (t.kind === kind) t.selected = t.id === id;
  }

  private halt() {
    if (this.timer !== undefined) clearInterval(this.timer);
    this.timer = undefined;
  }

  private tick() {
    this.positionMs = Math.min(this.positionMs + this.tickMs * this.rate, this.durationMs);
    this.ticks += 1;
    this.channel.emit({ type: 'position', positionMs: this.positionMs, durationMs: this.durationMs });
    if (this.ticks % Math.max(1, Math.round(2000 / this.tickMs)) === 0) {
      this.channel.emit({
        type: 'stats',
        stats: { decoder: null, droppedFrames: 0, bufferAheadMs: 0, throughputKbps: null, width: null, height: null },
      });
    }
    if (this.positionMs >= this.durationMs) {
      this.halt();
      this.channel.emit({ type: 'state', state: 'ended' });
      this.channel.emit({ type: 'ended' });
    }
  }
}
