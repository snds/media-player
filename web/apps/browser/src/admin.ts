// WEB-076: the rules of the admin overview, kept apart from the screen so they test without a DOM. It reads
// what the server offers (SRV-292, SRV-293): the playback sessions running now, each with its title,
// profile, device, position and how it converts, how busy the machine is, and how full the segment space
// is (SRV-078). Nothing is made up: what the server doesn't report is said to be not reported.
import type { ApiClient, components } from '@web/api';
import { fail } from './server';

export type SessionSummary = components['schemas']['PlaybackSessionSummary'];
export type SegmentCache = components['schemas']['SegmentCacheUsage'];
export type Resources = components['schemas']['ServerResources'];

/** The permission the server lists for a sign-in that may see everyone's sessions (SRV-286). */
export const OVERVIEW_PERMISSION = 'manage_playback';
/** How often the session list is read again while the event channel is closed, and after a failed read. */
export const OVERVIEW_POLL_MS = 2_000;
/** How long the screen gathers session events before reading the list, so a burst costs one read. */
export const SESSION_EVENT_DELAY_MS = 250;
/** How often a playing session's position moves on screen between the server's reports. */
export const POSITION_TICK_MS = 1_000;

export interface SessionsNow {
  sessions: SessionSummary[];
  /** Undefined when the server has no FFmpeg, so it keeps no segments. */
  cache: SegmentCache | undefined;
  /** Undefined when the server couldn't read its machine's load this time. */
  resources: Resources | undefined;
}

/** Every session running now, page by page, with the segment space and the machine's load as the first page says them. */
export async function readSessions(client: ApiClient): Promise<SessionsNow> {
  const sessions: SessionSummary[] = [];
  let cache: SegmentCache | undefined;
  let resources: Resources | undefined;
  let first = true;
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/admin/playback-sessions', {
      params: { query: { limit: 200, ...(cursor ? { cursor } : {}) } },
    });
    if (!data) return fail(response, error);
    sessions.push(...data.items);
    if (first) {
      cache = data.segment_cache ?? undefined;
      resources = data.resources ?? undefined;
      first = false;
    }
    if (!data.next_cursor) return { sessions, cache, resources };
    cursor = data.next_cursor;
  }
}

/** The end of an ID, for a thing whose name isn't known: enough to tell two apart, and to search the logs. */
export function shortId(id: string): string {
  return id.length > 8 ? `…${id.slice(-6)}` : id;
}

/** A time in a film: "4:05", "1:02:03". */
export function filmTime(ms: number): string {
  const total = Math.floor(Math.max(0, ms) / 1000);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const sec = String(total % 60).padStart(2, '0');
  return h > 0 ? `${h}:${String(m).padStart(2, '0')}:${sec}` : `${m}:${sec}`;
}

type Position = Pick<SessionSummary, 'position_ms' | 'play_state' | 'duration_ms'>;

/**
 * Where a session is now: the server's position, counted on from the moment it was read (`sinceMs`) while
 * the player says it's playing, as the server asks (SRV-292), and never past the film's end.
 */
export function positionNow(s: Position, sinceMs: number, nowMs: number): number {
  const moved = s.play_state === 'playing' ? Math.max(0, nowMs - sinceMs) : 0;
  const at = s.position_ms + moved;
  return s.duration_ms != null && s.duration_ms > 0 ? Math.min(at, s.duration_ms) : at;
}

const STATE_WORDS: Record<string, string> = { playing: 'Playing', paused: 'Paused', buffering: 'Loading' };

export interface Progress {
  /** "12:34 of 2:00:00. Playing", or "Position not reported yet". */
  text: string;
  /** For a progress bar: where it is and the film's length, in ms. Undefined when either isn't known. */
  value: number | undefined;
  max: number | undefined;
}

/** How far into the film a session is, in words and for a bar. A player that hasn't said yet gets no guess. */
export function progress(s: Position, sinceMs: number, nowMs: number): Progress {
  if (s.play_state === 'not_reported') return { text: 'Position not reported yet', value: undefined, max: undefined };
  const at = positionNow(s, sinceMs, nowMs);
  const state = STATE_WORDS[s.play_state] ?? 'Playing';
  if (s.duration_ms == null || s.duration_ms <= 0) return { text: `${filmTime(at)} in, length unknown. ${state}`, value: undefined, max: undefined };
  return { text: `${filmTime(at)} of ${filmTime(s.duration_ms)}. ${state}`, value: at, max: s.duration_ms };
}

const CODECS: Record<string, string> = {
  h264: 'H.264',
  hevc: 'HEVC',
  h265: 'HEVC',
  av1: 'AV1',
  vp9: 'VP9',
  vp8: 'VP8',
  mpeg2video: 'MPEG-2',
  mpeg4: 'MPEG-4',
  aac: 'AAC',
  ac3: 'Dolby Digital',
  eac3: 'Dolby Digital Plus',
  truehd: 'Dolby TrueHD',
  dts: 'DTS',
  mp3: 'MP3',
  opus: 'Opus',
  flac: 'FLAC',
  vorbis: 'Vorbis',
};

/** A codec as people know it: `h264` is "H.264", `eac3` is "Dolby Digital Plus". One not listed is shown as the server named it. */
export function codecName(codec: string | null | undefined): string | undefined {
  if (!codec) return undefined;
  return CODECS[codec.toLowerCase()] ?? codec.toUpperCase();
}

const CHANNELS: Record<number, string> = { 1: 'mono', 2: 'stereo', 6: '5.1', 8: '7.1' };

/** Sound channels in plain words: "stereo", "5.1". */
export function channelsName(channels: number | null | undefined): string | undefined {
  if (channels == null || channels <= 0) return undefined;
  return CHANNELS[channels] ?? `${channels} channels`;
}

/**
 * How the server sends a session, in plain words: "Direct play", or "Converting video to H.264 on the
 * graphics chip at 2.3× speed", with the sound added when it's converted too. A speed under 1 can't keep up
 * with the player, so it says so. The speed is left out while FFmpeg rests ahead of the player.
 */
export function howLine(s: Pick<SessionSummary, 'runs_ffmpeg' | 'conversion'>): string {
  const c = s.conversion;
  if (!c) return s.runs_ffmpeg ? "Converting (the server didn't say how)" : 'Direct play';
  const target = codecName(c.video?.target_codec) ?? 'another format';
  let video: string | undefined;
  switch (c.video?.work) {
    case 'encode':
      video = `Converting video to ${target}`;
      break;
    case 'tone_map':
      video = `Converting HDR video to standard ${target}`;
      break;
    case 'dolby_vision_rewrite':
      video = 'Rewriting Dolby Vision video for this player';
      break;
    default:
      video = undefined;
  }
  const audio =
    c.audio?.work === 'encode'
      ? [codecName(c.audio.target_codec) ?? 'another format', channelsName(c.audio.channels)].filter(Boolean).join(' ')
      : undefined;
  if (!video) {
    if (audio) return `Converting sound to ${audio}; video sent as it is`;
    return c.container === 'hls' ? 'Repackaging for streaming; nothing converted' : 'Repackaging; nothing converted';
  }
  let line = video;
  if (c.encoder && c.video?.work !== 'dolby_vision_rewrite') line += c.encoder.hardware ? ' on the graphics chip' : ' on the processor';
  if (c.speed != null && Number.isFinite(c.speed)) {
    line += ` at ${c.speed.toFixed(1)}× speed`;
    if (c.speed < 1) line += ', too slow to keep up';
  }
  if (audio) line += `; sound to ${audio}`;
  return line;
}

export interface SessionRow {
  id: string;
  who: string;
  what: string;
  device: string;
  progress: Progress;
  /** Whether the server runs FFmpeg for it. */
  converting: boolean;
  how: string;
}

/** One session as the overview lists it, by the names the server gives with it (SRV-292). */
export function sessionRow(s: SessionSummary, sinceMs: number, nowMs: number): SessionRow {
  return {
    id: s.id,
    who: s.profile_name || `Profile ${shortId(s.profile_id)}`,
    what: s.item_title || (s.file_id ? `File ${shortId(s.file_id)}` : 'No file'),
    device: s.device_name || `Device ${shortId(s.device_id)}`,
    progress: progress(s, sinceMs, nowMs),
    converting: s.runs_ffmpeg,
    how: howLine(s),
  };
}

/** A share as a whole percentage: "62%". */
const pct = (n: number) => `${Math.round(Math.min(100, Math.max(0, n)))}%`;

export interface ResourceLines {
  /** The whole machine's processor use, for a meter. Undefined when not reported. */
  cpuPercent: number | undefined;
  cpu: string;
  /** This server and the programs it runs. */
  programs: string;
  /** One line per graphics chip, or one saying graphics use isn't reported. */
  gpus: string[];
}

/** What the machine is doing, in sentences (SRV-293). Only what the server reports: a missing figure is said to be missing. */
export function resourceLines(r: Resources | undefined): ResourceLines | undefined {
  if (!r) return undefined;
  const cores = `${r.cpu_cores} ${r.cpu_cores === 1 ? 'core' : 'cores'}`;
  const cpu =
    r.machine_cpu_percent != null ? `Processor: ${pct(r.machine_cpu_percent)} busy across ${cores}.` : `Processor (${cores}): use not reported on this server.`;
  const own = r.server_cpu_percent != null ? `This server itself: ${pct(r.server_cpu_percent)}.` : '';
  const ffmpeg =
    r.ffmpeg_processes === 0
      ? 'FFmpeg: not running.'
      : `FFmpeg: ${r.ffmpeg_processes} running${r.ffmpeg_cpu_percent != null ? `, ${pct(r.ffmpeg_cpu_percent)}` : ''}.`;
  const gpus =
    r.gpus.length === 0
      ? ['Graphics: not reported on this server.']
      : r.gpus.map((g) => {
          const name = g.model || (g.vendor ? `${g.vendor} graphics` : 'Graphics chip');
          return g.busy_percent != null ? `${name}: ${pct(g.busy_percent)} busy.` : `${name}: use not reported on this server.`;
        });
  return { cpuPercent: r.machine_cpu_percent ?? undefined, cpu, programs: [own, ffmpeg].filter(Boolean).join(' '), gpus };
}

/** One line for screen readers and a glance: how many play, and how many of those the server converts. */
export function summaryLine(sessions: readonly Pick<SessionSummary, 'runs_ffmpeg'>[]): string {
  if (sessions.length === 0) return 'Nothing is playing.';
  const converting = sessions.filter((s) => s.runs_ffmpeg).length;
  const playing = `${sessions.length} playing now`;
  return converting === 0 ? `${playing}, none converting.` : `${playing}, ${converting} converting.`;
}

/** A size in bytes in plain words, counted in 1024s: "700 MB", "16 GB". */
export function bytes(n: number): string {
  const units = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let value = n;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit++;
  }
  const shown = unit === 0 || value >= 10 ? Math.round(value).toString() : value.toFixed(1).replace(/\.0$/, '');
  return `${shown} ${units[unit]}`;
}

/** How full the segment space is, in a sentence, and as a whole percentage for a meter (0 when there's no limit). */
export function cacheUse(cache: SegmentCache): { line: string; percent: number } {
  const percent = cache.max_bytes > 0 ? Math.min(100, Math.round((cache.used_bytes / cache.max_bytes) * 100)) : 0;
  const evicted =
    cache.evicted_segments === 0
      ? 'None deleted to make room since the server started.'
      : `${cache.evicted_segments.toLocaleString('en')} ${cache.evicted_segments === 1 ? 'segment' : 'segments'} deleted to make room since the server started.`;
  return { line: `${bytes(cache.used_bytes)} of ${bytes(cache.max_bytes)} used (${percent}%). ${evicted}`, percent };
}
