// WEB-076: the rules of the admin overview, kept apart from the screen so they test without a DOM. It reads
// only what the server offers today: the playback sessions running now with how full the segment space is
// (SRV-078), and the names of accounts, devices and files to show them by. Nothing is made up: what the
// server doesn't report, such as how far into a film someone is or how busy the processor is, isn't shown.
import type { ApiClient, components } from '@web/api';
import { fail, fileName, listFiles, listLibraries } from './server';

export type SessionSummary = components['schemas']['PlaybackSessionSummary'];
export type SegmentCache = components['schemas']['SegmentCacheUsage'];

/** The permission the server lists for a sign-in that may see everyone's sessions (SRV-286). */
export const OVERVIEW_PERMISSION = 'manage_playback';
/** How often the session list is read again. The event channel says nothing about sessions yet. */
export const OVERVIEW_POLL_MS = 2_000;
/** The least time between two reads of one kind of name (accounts, devices or files) to find one not known yet. */
export const NAMES_RETRY_MS = 30_000;

export interface SessionsNow {
  sessions: SessionSummary[];
  /** Undefined when the server has no FFmpeg, so it keeps no segments. */
  cache: SegmentCache | undefined;
}

/** Every session running now, page by page, and the segment space as the first page says it. */
export async function readSessions(client: ApiClient): Promise<SessionsNow> {
  const sessions: SessionSummary[] = [];
  let cache: SegmentCache | undefined;
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/admin/playback-sessions', {
      params: { query: { limit: 200, ...(cursor ? { cursor } : {}) } },
    });
    if (!data) return fail(response, error);
    sessions.push(...data.items);
    cache ??= data.segment_cache ?? undefined;
    if (!data.next_cursor) return { sessions, cache };
    cursor = data.next_cursor;
  }
}

/** Every page of a list route, for the name lookups. */
async function allPages<T>(page: (cursor: string | undefined) => Promise<{ items: T[]; next_cursor?: string | null }>): Promise<T[]> {
  const all: T[] = [];
  let cursor: string | undefined;
  for (;;) {
    const data = await page(cursor);
    all.push(...data.items);
    if (!data.next_cursor) return all;
    cursor = data.next_cursor;
  }
}

type Kind = 'users' | 'devices' | 'files';

/**
 * Names for the IDs a session carries: an account's display name, a device's own name, a file's name.
 * Each kind is read whole, and only when a session names an ID not known yet, at most once every
 * NAMES_RETRY_MS, so a list read every 2 seconds doesn't read the whole library with it. A kind the server
 * refuses (an admin without the right to manage users, say) stays unknown, and the screen shows a short ID.
 */
export class NameBook {
  readonly users = new Map<string, string>();
  readonly devices = new Map<string, string>();
  readonly files = new Map<string, string>();
  private readonly lastRead = new Map<Kind, number>();
  private readonly reading = new Set<Kind>();

  constructor(
    private readonly client: ApiClient,
    private readonly now: () => number = Date.now,
  ) {}

  /** Reads the kinds of name these sessions need and don't have. Resolves true when any name was added. */
  async fill(sessions: readonly SessionSummary[]): Promise<boolean> {
    const missing = (kind: Kind, ids: (string | null | undefined)[]) => ids.some((id) => id && !this[kind].has(id));
    const wanted: Kind[] = [];
    if (missing('users', sessions.map((s) => s.user_id))) wanted.push('users');
    if (missing('devices', sessions.map((s) => s.device_id))) wanted.push('devices');
    if (missing('files', sessions.map((s) => s.file_id))) wanted.push('files');
    const due = wanted.filter((kind) => {
      const last = this.lastRead.get(kind);
      return !this.reading.has(kind) && (last === undefined || this.now() - last >= NAMES_RETRY_MS);
    });
    const added = await Promise.all(due.map((kind) => this.read(kind)));
    return added.some(Boolean);
  }

  private async read(kind: Kind): Promise<boolean> {
    this.reading.add(kind);
    this.lastRead.set(kind, this.now());
    try {
      const before = this[kind].size;
      if (kind === 'users') {
        const users = await allPages(async (cursor) => {
          const { data, error, response } = await this.client.GET('/api/v1/users', { params: { query: { limit: 200, ...(cursor ? { cursor } : {}) } } });
          return data ?? fail(response, error);
        });
        for (const u of users) this.users.set(u.id, u.display_name || u.username);
      } else if (kind === 'devices') {
        const devices = await allPages(async (cursor) => {
          const { data, error, response } = await this.client.GET('/api/v1/devices', {
            params: { query: { limit: 200, everyone: true, ...(cursor ? { cursor } : {}) } },
          });
          return data ?? fail(response, error);
        });
        for (const d of devices) this.devices.set(d.id, d.name);
      } else {
        for (const library of await listLibraries(this.client)) {
          for (const file of await listFiles(this.client, library.id)) this.files.set(file.id, fileName(file));
        }
      }
      return this[kind].size > before;
    } catch {
      // Names are a nicety: the list shows short IDs until a later read finds them.
      return false;
    } finally {
      this.reading.delete(kind);
    }
  }
}

/** The end of an ID, for a thing whose name isn't known: enough to tell two apart, and to search the logs. */
export function shortId(id: string): string {
  return id.length > 8 ? `…${id.slice(-6)}` : id;
}

/** How long a session has run, from when it started: "under a minute", "12 min", "1 h 5 min". */
export function playingFor(startedAt: string, nowMs: number): string {
  const started = Date.parse(startedAt);
  if (Number.isNaN(started)) return 'unknown';
  const minutes = Math.floor(Math.max(0, nowMs - started) / 60_000);
  if (minutes < 1) return 'under a minute';
  if (minutes < 60) return `${minutes} min`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? `${h} h ${m} min` : `${h} h`;
}

export interface SessionRow {
  id: string;
  who: string;
  what: string;
  device: string;
  /** Direct play sends the original file; converting means the server runs FFmpeg for it. */
  how: 'Direct play' | 'Converting';
  playingFor: string;
}

/** One session as the overview lists it, named from the book where it can be. */
export function sessionRow(s: SessionSummary, names: Pick<NameBook, 'users' | 'devices' | 'files'>, nowMs: number): SessionRow {
  return {
    id: s.id,
    who: names.users.get(s.user_id) ?? `Account ${shortId(s.user_id)}`,
    what: s.file_id ? (names.files.get(s.file_id) ?? `File ${shortId(s.file_id)}`) : 'No file',
    device: names.devices.get(s.device_id) ?? `Device ${shortId(s.device_id)}`,
    how: s.runs_ffmpeg ? 'Converting' : 'Direct play',
    playingFor: playingFor(s.started_at, nowMs),
  };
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
