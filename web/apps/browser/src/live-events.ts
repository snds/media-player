// WEB-012: reading the server's event channel (SRV-022). Each text message is one `ServerEvent`. Events
// are hints, never the truth: the app fetches what it shows again when one arrives. So a message this
// code doesn't understand is dropped, never an error: an unknown `type`, a `version` newer than the one
// it was written for, a known type with its facts missing, and any field it doesn't know.
import type { components } from '@web/api';

/** The newest `version` of each type's `data` this code reads. A newer one would mean a change that breaks it. */
export const KNOWN_VERSION = 1;

/** Why the server closed a connection, as `connection.closing` says it. `unknown` for a reason added later. */
export type CloseReason = components['schemas']['CloseReasonView'] | 'unknown';
export type ScanState = components['schemas']['ScanStateView'];

export interface ChangedItem {
  id: string;
  /** What it is: `movie`, `show`, `season`, `episode`, or a kind added later. */
  kind: string;
  /** Its show or season, if it has one. */
  parentId: string | undefined;
  /** `added` or `updated`. A change added later counts as `updated`. */
  change: 'added' | 'updated';
}

export type LiveEvent =
  | { type: 'connection.ready'; deviceId: string; heartbeatSecs: number; idleTimeoutSecs: number }
  | { type: 'connection.closing'; reason: CloseReason }
  | {
      type: 'library.scan_progressed';
      libraryId: string;
      jobId: string | undefined;
      state: ScanState;
      filesSeen: number;
      filesDone: number;
      /** About how many files the scan covers, once the server has counted them (SRV-044). */
      filesExpected: number | undefined;
    }
  | { type: 'library.items_changed'; libraryId: string; items: ChangedItem[] }
  | { type: 'library.changed'; libraryId: string; change: LibraryChange }
  | { type: 'watch_state.changed'; profileId: string; byDeviceId: string }
  | { type: 'pairing.queue_changed'; requestId: string; change: PairingChange }
  | {
      type: 'playback.session_changed';
      sessionId: string;
      change: SessionChange;
      playState: PlayState;
      positionMs: number;
    }
  | { type: 'server.health_changed'; check: HealthCheck; status: string }
  | { type: 'profile.settings_changed'; profileId: string; byDeviceId: string };

/** Which health check changed (SRV-048). `other` for a check added later; the card reads them all again anyway. */
export type HealthCheck = components['schemas']['HealthCheckView'] | 'other';

/** What happened to a playback session (SRV-292). `changed` for a change added later. */
export type SessionChange = components['schemas']['SessionChangeView'] | 'changed';
/** What a player says it's doing. `not_reported` stands in for a state added later. */
export type PlayState = components['schemas']['PlayStateView'];

/** What happened to a library (SRV-040). `changed` for a change added later. */
export type LibraryChange = components['schemas']['LibraryChangeView'] | 'changed';

/** What happened to a request in the pairing queue (SRV-039). `changed` for a change added later. */
export type PairingChange = components['schemas']['PairingChangeView'] | 'changed';

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);
const str = (v: unknown): string | undefined => (typeof v === 'string' && v !== '' ? v : undefined);
const count = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) && v >= 0 ? v : undefined);

const CLOSE_REASONS: readonly string[] = ['signed_out', 'replaced', 'too_slow', 'idle', 'server_stopping'];
const SCAN_STATES: readonly string[] = ['running', 'finished', 'ended'];
const PAIRING_CHANGES: readonly string[] = ['requested', 'approved', 'denied'];
const SESSION_CHANGES: readonly string[] = ['started', 'state_changed', 'position', 'ended'];
const LIBRARY_CHANGES: readonly string[] = ['created', 'updated', 'folders_changed', 'deleted'];
const PLAY_STATES: readonly string[] = ['not_reported', 'playing', 'paused', 'buffering'];
const HEALTH_CHECKS: readonly string[] = ['file_watching'];

function changedItem(v: unknown): ChangedItem | undefined {
  if (!isObj(v)) return undefined;
  const id = str(v['id']);
  const kind = str(v['kind']);
  if (!id || !kind) return undefined;
  return { id, kind, parentId: str(v['parent_id']), change: v['change'] === 'added' ? 'added' : 'updated' };
}

/**
 * One message from the channel, or undefined for anything to ignore. Takes the raw message: text that
 * isn't JSON, a binary frame or anything else is ignored too.
 */
export function decodeEvent(raw: unknown): LiveEvent | undefined {
  if (typeof raw !== 'string' || raw.length > 1_000_000) return undefined;
  let message: unknown;
  try {
    message = JSON.parse(raw);
  } catch {
    return undefined;
  }
  if (!isObj(message) || !isObj(message['data'])) return undefined;
  const version = message['version'];
  if (typeof version !== 'number' || !Number.isInteger(version) || version > KNOWN_VERSION) return undefined;
  const data = message['data'];
  switch (message['type']) {
    case 'connection.ready': {
      const ready = data['ready'];
      if (!isObj(ready)) return undefined;
      const deviceId = str(ready['device_id']);
      const heartbeatSecs = count(ready['heartbeat_secs']);
      const idleTimeoutSecs = count(ready['idle_timeout_secs']);
      if (!deviceId || heartbeatSecs === undefined || idleTimeoutSecs === undefined) return undefined;
      return { type: 'connection.ready', deviceId, heartbeatSecs, idleTimeoutSecs };
    }
    case 'connection.closing': {
      const closing = data['closing'];
      if (!isObj(closing)) return undefined;
      const reason = closing['reason'];
      return { type: 'connection.closing', reason: typeof reason === 'string' && CLOSE_REASONS.includes(reason) ? (reason as CloseReason) : 'unknown' };
    }
    case 'library.scan_progressed': {
      const scan = data['scan'];
      if (!isObj(scan)) return undefined;
      const libraryId = str(scan['library_id']);
      const state = scan['state'];
      const filesSeen = count(scan['files_seen']);
      const filesDone = count(scan['files_done']);
      if (!libraryId || typeof state !== 'string' || !SCAN_STATES.includes(state) || filesSeen === undefined || filesDone === undefined) return undefined;
      return {
        type: 'library.scan_progressed',
        libraryId,
        jobId: str(scan['job_id']),
        state: state as ScanState,
        filesSeen,
        filesDone,
        filesExpected: count(scan['files_expected']),
      };
    }
    case 'library.items_changed': {
      const changed = data['items'];
      if (!isObj(changed)) return undefined;
      const libraryId = str(changed['library_id']);
      const list = changed['items'];
      if (!libraryId || !Array.isArray(list)) return undefined;
      const items = list.map(changedItem).filter((i): i is ChangedItem => i !== undefined);
      // The server never sends one with none; one that says nothing usable is nothing to act on.
      if (items.length === 0) return undefined;
      return { type: 'library.items_changed', libraryId, items };
    }
    case 'library.changed': {
      const library = data['library'];
      if (!isObj(library)) return undefined;
      const libraryId = str(library['library_id']);
      if (!libraryId) return undefined;
      const change = library['change'];
      return {
        type: 'library.changed',
        libraryId,
        change: typeof change === 'string' && LIBRARY_CHANGES.includes(change) ? (change as LibraryChange) : 'changed',
      };
    }
    case 'watch_state.changed': {
      const ws = data['watch_state'];
      if (!isObj(ws)) return undefined;
      const profileId = str(ws['profile_id']);
      const byDeviceId = str(ws['by_device_id']);
      if (!profileId || !byDeviceId) return undefined;
      return { type: 'watch_state.changed', profileId, byDeviceId };
    }
    case 'pairing.queue_changed': {
      const pairing = data['pairing'];
      if (!isObj(pairing)) return undefined;
      const requestId = str(pairing['request_id']);
      if (!requestId) return undefined;
      const change = pairing['change'];
      return {
        type: 'pairing.queue_changed',
        requestId,
        change: typeof change === 'string' && PAIRING_CHANGES.includes(change) ? (change as PairingChange) : 'changed',
      };
    }
    case 'playback.session_changed': {
      const session = data['playback_session'];
      if (!isObj(session)) return undefined;
      const sessionId = str(session['session_id']);
      const positionMs = count(session['position_ms']);
      if (!sessionId || positionMs === undefined) return undefined;
      const change = session['change'];
      const playState = session['play_state'];
      return {
        type: 'playback.session_changed',
        sessionId,
        change: typeof change === 'string' && SESSION_CHANGES.includes(change) ? (change as SessionChange) : 'changed',
        playState: typeof playState === 'string' && PLAY_STATES.includes(playState) ? (playState as PlayState) : 'not_reported',
        positionMs,
      };
    }
    case 'server.health_changed': {
      const health = data['health'];
      if (!isObj(health)) return undefined;
      const check = str(health['check']);
      const status = str(health['status']);
      if (!check || !status) return undefined;
      return { type: 'server.health_changed', check: HEALTH_CHECKS.includes(check) ? (check as HealthCheck) : 'other', status };
    }
    case 'profile.settings_changed': {
      // A profile's personal settings were saved on another device (SRV-294): read them again.
      const changed = data['profile_settings'];
      if (!isObj(changed)) return undefined;
      const profileId = str(changed['profile_id']);
      const byDeviceId = str(changed['by_device_id']);
      if (!profileId || !byDeviceId) return undefined;
      return { type: 'profile.settings_changed', profileId, byDeviceId };
    }
    default:
      return undefined;
  }
}

/**
 * What a screen says about a scan, for admins (the server sends scans only to accounts that may see them).
 * `adding` is for a library new to this browser, whose first scan fills it ("Adding Films: 120 of about
 * 4,000 files"); a library already known is being checked again. The total is the server's estimate,
 * counted by name ahead of the scan, so it says "about", and "so far" until it's known.
 */
export function scanLine(
  libraryName: string | undefined,
  scan: Pick<Extract<LiveEvent, { type: 'library.scan_progressed' }>, 'state' | 'filesDone'> & { filesExpected?: number | undefined },
  adding = true,
): string {
  const name = libraryName ?? 'a library';
  const verb = adding ? 'adding' : 'checking';
  const Verb = adding ? 'Adding' : 'Checking';
  if (scan.state === 'finished') return `Finished ${verb} ${name}.`;
  if (scan.state === 'ended') return `${Verb} ${name} stopped early.`;
  const done = scan.filesDone.toLocaleString('en');
  if (scan.filesExpected === undefined) return `${Verb} ${name}: ${done} ${scan.filesDone === 1 ? 'file' : 'files'} so far`;
  // An estimate: files added during the scan can take it past the count.
  const about = Math.max(scan.filesExpected, scan.filesDone);
  return `${Verb} ${name}: ${done} of about ${about.toLocaleString('en')} ${about === 1 ? 'file' : 'files'}`;
}
