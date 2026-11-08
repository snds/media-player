// WEB-013: the one interface every web player adapter implements: hls.js over MSE, native HLS, webOS
// <video>, Tizen AVPlay and the Tauri mpv bridge. It's the TypeScript form of `PlayerEngine` in
// engineering/core/05-surface-adapter-contract.md section 3.1, so its events match that list.
import type { EngineCaps } from '@web/capabilities';

/** The engine's name in the capability report, such as `mse` or `native-hls`. */
export type EngineId = string;
export type TrackId = string;

/** Times are milliseconds on the film's own clock, as the server's `start_ms` is. */
export type Millis = number;

export type PlayerState =
  /** Nothing loaded, or stopped. */
  | 'idle'
  /** Fetching the first data. */
  | 'loading'
  /** Loaded and paused at the start position. */
  | 'ready'
  | 'playing'
  | 'paused'
  /** Wants to play but is waiting for data. */
  | 'buffering'
  | 'ended'
  /** A fatal error. Load again to recover. */
  | 'error';

export interface MediaRef {
  /** The server's `urls.play`, made absolute. */
  url: string;
  /** What `url` is: an HLS playlist, or a file the engine opens as it is. */
  kind: 'hls' | 'file';
  /** Headers for each request, where the engine allows them (hls.js does; a plain element can't). */
  headers?: Record<string, string>;
}

export interface TrackSelection {
  audio?: TrackId;
  /** `null` means subtitles off. */
  subtitle?: TrackId | null;
}

/** Flags from the server's plan that change how the engine plays. */
export interface LoadOptions {
  /** Start muted, for autoplay rules. */
  muted?: boolean;
}

export type SeekMode = 'exact' | 'keyframe';

export interface Track {
  id: TrackId;
  kind: 'audio' | 'subtitle';
  language: string | null;
  label: string | null;
  codec: string | null;
  channels: number | null;
  isDefault: boolean;
  isForced: boolean;
  selected: boolean;
}

/** For the session timeline (core/02 section 9). Unknown values are null, never a guess. */
export interface PlaybackStats {
  decoder: 'hardware' | 'software' | null;
  droppedFrames: number | null;
  bufferAheadMs: Millis;
  throughputKbps: number | null;
  width: number | null;
  height: number | null;
}

export interface PlayerError {
  /** A stable code to branch on, such as `MEDIA.DECODE` or `NETWORK.SEGMENT`. */
  code: string;
  /** For logs and diagnostics, not for people. */
  message: string;
  /** A fatal error ends the load: state becomes `error`. */
  fatal: boolean;
}

/** Every event an adapter sends. The rules on each are in README.md and checked by contract.ts. */
export type PlayerEvent =
  | { type: 'state'; state: PlayerState }
  /** 1 to 4 times a second while playing, and once straight after a seek. */
  | { type: 'position'; positionMs: Millis; durationMs: Millis | null }
  | { type: 'buffered'; ranges: [Millis, Millis][] }
  /** About every 2 seconds while playing. */
  | { type: 'stats'; stats: PlaybackStats }
  | { type: 'tracks'; tracks: Track[] }
  | { type: 'error'; error: PlayerError }
  /** Exactly once per load, when playback reaches the end. */
  | { type: 'ended' };

export type PlayerEventType = PlayerEvent['type'];
export type PlayerListener = (event: PlayerEvent) => void;

export interface PlayerAdapter {
  readonly id: EngineId;
  /** What this engine can do, for the capability report. */
  capabilities(): Promise<EngineCaps>;
  /** Replaces whatever was loaded. Resolves once the engine is `ready` at `startMs`, and rejects on a fatal error. */
  load(source: MediaRef, startMs: Millis, tracks?: TrackSelection, options?: LoadOptions): Promise<void>;
  /** Resolves when playing starts. Rejects if the browser blocks it, such as autoplay with sound. */
  play(): Promise<void>;
  pause(): void;
  seek(toMs: Millis, mode?: SeekMode): void;
  selectAudio(track: TrackId): void;
  selectSubtitle(track: TrackId | null): void;
  /** Positive shows subtitles later. */
  setSubtitleOffset(ms: Millis): void;
  setRate(rate: number): void;
  /** Positive plays sound later. */
  setAudioDelay(ms: Millis): void;
  /** Unloads and goes `idle`. Safe to call at any time, more than once. */
  stop(): void;
  /** Returns a function that removes the listener. */
  subscribe(listener: PlayerListener): () => void;
}
