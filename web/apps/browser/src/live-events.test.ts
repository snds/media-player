import { describe, expect, it } from 'vitest';
import { decodeEvent, KNOWN_VERSION, scanLine } from './live-events';

/** A message as the server sends it (SRV-022's ServerEvent), with `data` holding one member. */
const message = (type: string, data: Record<string, unknown>, extra: Record<string, unknown> = {}) =>
  JSON.stringify({ type, version: 1, id: 'evt_1', occurred_at_ms: 1_800_000_000_000, data, ...extra });

describe('decodeEvent: reads the nine event types', () => {
  it('connection.ready', () => {
    expect(decodeEvent(message('connection.ready', { ready: { device_id: 'dev_1', heartbeat_secs: 30, idle_timeout_secs: 75 } }))).toEqual({
      type: 'connection.ready',
      deviceId: 'dev_1',
      heartbeatSecs: 30,
      idleTimeoutSecs: 75,
    });
  });

  it('connection.closing, with a reason added later read as unknown', () => {
    expect(decodeEvent(message('connection.closing', { closing: { reason: 'signed_out' } }))).toEqual({ type: 'connection.closing', reason: 'signed_out' });
    expect(decodeEvent(message('connection.closing', { closing: { reason: 'moon_phase' } }))).toEqual({ type: 'connection.closing', reason: 'unknown' });
  });

  it('library.scan_progressed', () => {
    const scan = { library_id: 'lib_1', job_id: 'job_1', state: 'running', files_seen: 1200, files_done: 300 };
    expect(decodeEvent(message('library.scan_progressed', { scan }))).toEqual({
      type: 'library.scan_progressed',
      libraryId: 'lib_1',
      jobId: 'job_1',
      state: 'running',
      filesSeen: 1200,
      filesDone: 300,
      filesExpected: undefined,
    });
    expect(decodeEvent(message('library.scan_progressed', { scan: { ...scan, job_id: null } }))).toMatchObject({ jobId: undefined });
    // The server's count of the whole folder, once it has one (SRV-044).
    expect(decodeEvent(message('library.scan_progressed', { scan: { ...scan, files_expected: 4000 } }))).toMatchObject({ filesExpected: 4000 });
    expect(decodeEvent(message('library.scan_progressed', { scan: { ...scan, files_expected: null } }))).toMatchObject({ filesExpected: undefined });
    expect(decodeEvent(message('library.scan_progressed', { scan: { ...scan, files_expected: -3 } }))).toMatchObject({ filesExpected: undefined });
  });

  it('playback.session_changed, with a change or state added later read safely', () => {
    const session = { session_id: 'ses_1', user_id: 'usr_1', profile_id: 'prf_1', device_id: 'dev_1', change: 'position', play_state: 'playing', position_ms: 754000 };
    expect(decodeEvent(message('playback.session_changed', { playback_session: session }))).toEqual({
      type: 'playback.session_changed',
      sessionId: 'ses_1',
      change: 'position',
      playState: 'playing',
      positionMs: 754000,
    });
    expect(decodeEvent(message('playback.session_changed', { playback_session: { ...session, change: 'teleported', play_state: 'dreaming' } }))).toMatchObject({
      change: 'changed',
      playState: 'not_reported',
    });
    expect(decodeEvent(message('playback.session_changed', { playback_session: { ...session, session_id: '' } }))).toBeUndefined();
    expect(decodeEvent(message('playback.session_changed', { playback_session: { ...session, position_ms: -1 } }))).toBeUndefined();
    expect(decodeEvent(message('playback.session_changed', {}))).toBeUndefined();
  });

  it('library.items_changed, with a parent, and a change added later read as updated', () => {
    const items = [
      { id: 'itm_1', kind: 'movie', parent_id: null, change: 'added' },
      { id: 'itm_2', kind: 'episode', parent_id: 'itm_9', change: 'updated' },
      { id: 'itm_3', kind: 'hologram', parent_id: null, change: 'teleported' },
    ];
    expect(decodeEvent(message('library.items_changed', { items: { library_id: 'lib_1', items } }))).toEqual({
      type: 'library.items_changed',
      libraryId: 'lib_1',
      items: [
        { id: 'itm_1', kind: 'movie', parentId: undefined, change: 'added' },
        { id: 'itm_2', kind: 'episode', parentId: 'itm_9', change: 'updated' },
        { id: 'itm_3', kind: 'hologram', parentId: undefined, change: 'updated' },
      ],
    });
  });

  it('library.changed, with a change added later read as changed, and one without a library ignored', () => {
    expect(decodeEvent(message('library.changed', { library: { library_id: 'lib_1', change: 'deleted' } }))).toEqual({
      type: 'library.changed',
      libraryId: 'lib_1',
      change: 'deleted',
    });
    expect(decodeEvent(message('library.changed', { library: { library_id: 'lib_1', change: 'repainted' } }))).toMatchObject({ change: 'changed' });
    expect(decodeEvent(message('library.changed', { library: { change: 'updated' } }))).toBeUndefined();
    expect(decodeEvent(message('library.changed', {}))).toBeUndefined();
  });

  it('server.health_changed, with a check added later read as other, and one without a check or status ignored', () => {
    expect(decodeEvent(message('server.health_changed', { health: { check: 'file_watching', status: 'refused' } }))).toEqual({
      type: 'server.health_changed',
      check: 'file_watching',
      status: 'refused',
    });
    expect(decodeEvent(message('server.health_changed', { health: { check: 'disk_space', status: 'low' } }))).toEqual({
      type: 'server.health_changed',
      check: 'other',
      status: 'low',
    });
    expect(decodeEvent(message('server.health_changed', { health: { status: 'ok' } }))).toBeUndefined();
    expect(decodeEvent(message('server.health_changed', { health: { check: 'file_watching' } }))).toBeUndefined();
    expect(decodeEvent(message('server.health_changed', { library: { library_id: 'lib_1' } }))).toBeUndefined();
  });

  it('profile.settings_changed, and nothing without a profile or device', () => {
    expect(decodeEvent(message('profile.settings_changed', { profile_settings: { profile_id: 'prf_1', by_device_id: 'dev_2' } }))).toEqual({
      type: 'profile.settings_changed',
      profileId: 'prf_1',
      byDeviceId: 'dev_2',
    });
    expect(decodeEvent(message('profile.settings_changed', { profile_settings: { profile_id: 'prf_1' } }))).toBeUndefined();
    expect(decodeEvent(message('profile.settings_changed', { watch_state: { profile_id: 'prf_1', by_device_id: 'dev_2' } }))).toBeUndefined();
  });

  it('watch_state.changed', () => {
    expect(decodeEvent(message('watch_state.changed', { watch_state: { profile_id: 'prf_1', by_device_id: 'dev_2' } }))).toEqual({
      type: 'watch_state.changed',
      profileId: 'prf_1',
      byDeviceId: 'dev_2',
    });
  });

  it('pairing.queue_changed, with a change added later read as changed, and nothing without a request', () => {
    expect(decodeEvent(message('pairing.queue_changed', { pairing: { request_id: 'pair_1', change: 'requested' } }))).toEqual({
      type: 'pairing.queue_changed',
      requestId: 'pair_1',
      change: 'requested',
    });
    expect(decodeEvent(message('pairing.queue_changed', { pairing: { request_id: 'pair_1', change: 'teleported' } }))).toMatchObject({ change: 'changed' });
    expect(decodeEvent(message('pairing.queue_changed', { pairing: { change: 'denied' } }))).toBeUndefined();
    expect(decodeEvent(message('pairing.queue_changed', { other: {} }))).toBeUndefined();
  });

  it('ignores fields it does not know, at every level', () => {
    const raw = message(
      'watch_state.changed',
      { watch_state: { profile_id: 'prf_1', by_device_id: 'dev_2', mood: 'happy' }, other: { x: 1 } },
      { trace: 'abc', priority: 9 },
    );
    expect(decodeEvent(raw)).toEqual({ type: 'watch_state.changed', profileId: 'prf_1', byDeviceId: 'dev_2' });
  });
});

describe('decodeEvent: drops what it cannot read, never throws', () => {
  it('an unknown type', () => {
    expect(decodeEvent(message('library.renamed', { renamed: { library_id: 'lib_1' } }))).toBeUndefined();
  });

  it('a version newer than the one it was written for, but reads older ones', () => {
    const data = { watch_state: { profile_id: 'prf_1', by_device_id: 'dev_2' } };
    expect(decodeEvent(message('watch_state.changed', data, { version: KNOWN_VERSION + 1 }))).toBeUndefined();
    expect(decodeEvent(message('watch_state.changed', data, { version: 0 }))).toBeDefined();
    expect(decodeEvent(message('watch_state.changed', data, { version: '1' }))).toBeUndefined();
  });

  it('a known type with its facts missing or the wrong shape', () => {
    expect(decodeEvent(message('watch_state.changed', {}))).toBeUndefined();
    expect(decodeEvent(message('watch_state.changed', { watch_state: { profile_id: 'prf_1' } }))).toBeUndefined();
    expect(decodeEvent(message('library.items_changed', { items: { library_id: 'lib_1', items: 'lots' } }))).toBeUndefined();
    expect(decodeEvent(message('library.items_changed', { items: { library_id: 'lib_1', items: [{ kind: 'movie' }] } }))).toBeUndefined();
    expect(decodeEvent(message('library.scan_progressed', { scan: { library_id: 'lib_1', state: 'paused', files_seen: 1, files_done: 0 } }))).toBeUndefined();
    expect(decodeEvent(message('library.scan_progressed', { scan: { library_id: 'lib_1', state: 'running', files_seen: -1, files_done: 0 } }))).toBeUndefined();
    expect(decodeEvent(message('connection.ready', { ready: { device_id: 'dev_1' } }))).toBeUndefined();
  });

  it('text that is not a JSON object, binary frames and nothing at all', () => {
    for (const raw of ['', 'not json', '[1,2]', 'null', '"text"', JSON.stringify({ type: 'watch_state.changed', version: 1 }), new ArrayBuffer(4), undefined, 42]) {
      expect(decodeEvent(raw)).toBeUndefined();
    }
  });
});

describe('scanLine', () => {
  it('says how far a new library has got against the server\'s count, and "so far" until it has one', () => {
    expect(scanLine('Films', { state: 'running', filesDone: 120, filesExpected: 4000 })).toBe('Adding Films: 120 of about 4,000 files');
    expect(scanLine('Films', { state: 'running', filesDone: 120, filesExpected: undefined })).toBe('Adding Films: 120 files so far');
    expect(scanLine('Films', { state: 'running', filesDone: 1, filesExpected: undefined })).toBe('Adding Films: 1 file so far');
    expect(scanLine('Films', { state: 'running', filesDone: 0, filesExpected: 1 })).toBe('Adding Films: 0 of about 1 file');
    // The count is an estimate: files added during the scan never make it say "4,010 of about 4,000".
    expect(scanLine('Films', { state: 'running', filesDone: 4010, filesExpected: 4000 })).toBe('Adding Films: 4,010 of about 4,010 files');
    expect(scanLine('Films', { state: 'finished', filesDone: 2 })).toBe('Finished adding Films.');
    expect(scanLine(undefined, { state: 'ended', filesDone: 1 })).toBe('Adding a library stopped early.');
  });

  it('says a library already known is being checked, not added', () => {
    expect(scanLine('Films', { state: 'running', filesDone: 120, filesExpected: 4000 }, false)).toBe('Checking Films: 120 of about 4,000 files');
    expect(scanLine('Films', { state: 'finished', filesDone: 2 }, false)).toBe('Finished checking Films.');
  });
});
