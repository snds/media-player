// SRV-048 on the web: the rules of the server health card on the admin overview, kept apart from the screen
// so they test without a DOM. The card shows `GET /api/v1/admin/health`, which only an account that manages
// the server may read, and reads it again when `server.health_changed` says a check's status changed. The
// first check is file watching: whether Linux lets the server watch every library folder. The server writes
// the summary and the fix; this only says how loud the card is and lays the fix out to copy.
import type { ApiClient, components } from '@web/api';
import { fail } from './server';

export type ServerHealth = components['schemas']['ServerHealth'];
export type FileWatching = components['schemas']['FileWatchingHealth'];
export type WatchStatus = components['schemas']['FileWatchingStatus'];

/** The permission the server lists for a sign-in that may read the health checks. */
export const HEALTH_PERMISSION = 'manage_server';

/**
 * How loud the card is. `calm`: nothing to do. `attention`: worth fixing, nothing is broken yet (`low`).
 * `urgent`: the system refused, and some folders aren't watched (`refused`).
 */
export type Tone = 'calm' | 'attention' | 'urgent';

export interface FixView {
  /** The steps are for the machine that runs the container, not inside it. */
  onHost: boolean;
  /** The file to create, so the limit stays after a restart. */
  filePath: string;
  /** What goes in the file, one setting a line, ready to copy. */
  fileText: string;
  /** Applies the file now, with no restart, ready to copy. */
  applyCommand: string;
  /** Every step in plain words, in order, as the server wrote them. */
  steps: string[];
}

export interface WatchingView {
  tone: Tone;
  /** A few words for where it stands, shown above the summary. */
  state: string;
  /** The server's own sentence. */
  summary: string;
  /** The numbers behind it, where the server has them. */
  numbers: string | undefined;
  fix: FixView | undefined;
}

const STATE: Record<WatchStatus, { tone: Tone; state: string }> = {
  ok: { tone: 'calm', state: 'Working' },
  not_applicable: { tone: 'calm', state: 'Nothing to check on this system' },
  off: { tone: 'calm', state: 'Turned off' },
  not_checked: { tone: 'calm', state: 'Not checked yet' },
  low: { tone: 'attention', state: 'Worth fixing: the limit is low' },
  refused: { tone: 'urgent', state: 'Needs a fix: some folders aren’t watched' },
};

const n = (v: number) => v.toLocaleString('en');

/** The numbers behind the summary, for Linux's limits only. */
function numbersLine(w: FileWatching): string | undefined {
  const parts: string[] = [];
  if (typeof w.max_user_watches === 'number') parts.push(`Limit: ${n(w.max_user_watches)} watches.`);
  if (typeof w.watches_needed === 'number') {
    const folders = typeof w.folders === 'number' ? ` for ${n(w.folders)} ${w.folders === 1 ? 'folder' : 'folders'}` : '';
    parts.push(`Needed: about ${n(w.watches_needed)}${folders}.`);
  }
  if (w.refused_folders > 0) parts.push(`Not watched: ${n(w.refused_folders)} ${w.refused_folders === 1 ? 'library folder' : 'library folders'}.`);
  return parts.length > 0 ? parts.join(' ') : undefined;
}

/** What the card shows for the file watching check. */
export function watchingView(w: FileWatching): WatchingView {
  // A status added later than this code: shown calmly, in the server's own words.
  const known = (STATE as Partial<Record<string, { tone: Tone; state: string }>>)[w.status];
  const { tone, state } = known ?? { tone: 'calm' as const, state: 'See below' };
  const fix = w.fix
    ? {
        onHost: w.fix.on_host,
        filePath: w.fix.file_path,
        fileText: w.fix.file_lines.join('\n'),
        applyCommand: w.fix.apply_command,
        steps: w.fix.steps,
      }
    : undefined;
  return { tone, state, summary: w.summary, numbers: numbersLine(w), fix };
}

/** Every health check, as the server has them now. */
export async function readHealth(client: ApiClient): Promise<ServerHealth> {
  const { data, error, response } = await client.GET('/api/v1/admin/health');
  if (!data) return fail(response, error);
  return data;
}
