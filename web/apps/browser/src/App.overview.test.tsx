// WEB-076 in the app: the admin overview. Only a sign-in the server lets manage playback sees it. It names
// what the server names in the session list (SRV-292, SRV-293). While the event channel is open it reads
// the list when a session event says to; only while the channel is closed does it read every 2 seconds, on
// the test's clock. A refusal shows the not-allowed screen and stops.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createApiClient, type components } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { OVERVIEW_POLL_MS, POSITION_TICK_MS, SESSION_EVENT_DELAY_MS } from './admin';
import { fakeSockets, ready, sessionChanged } from './fake-live';
import { cookieServer, discovery, fakeFetch, films, item, json, problem, profile, rails, session, sessionSummary } from './fake-server';
import { manualTime } from './fake-session';
import { OverviewScreen, type SessionEvent } from './OverviewScreen';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
type Sessions = components['schemas']['PlaybackSessionList'];
const ADMIN = ['browse_libraries', 'manage_users', 'manage_playback'];

const RESOURCES: components['schemas']['ServerResources'] = {
  cpu_cores: 4,
  machine_cpu_percent: 61.5,
  server_cpu_percent: 2.1,
  ffmpeg_cpu_percent: 48,
  ffmpeg_processes: 1,
  gpus: [{ vendor: 'Intel' }],
  read_at: '2026-11-08T10:12:00Z',
};

/** A session as SRV-292 lists it: titled, named, with how far in it is and how it converts. */
const named = (over: Partial<components['schemas']['PlaybackSessionSummary']> = {}) =>
  sessionSummary({
    item_title: 'The Film',
    profile_name: 'Sam',
    device_name: 'Living Room TV',
    duration_ms: 7_200_000,
    position_ms: 754_000,
    play_state: 'paused',
    ...over,
  });

const converting = named({
  id: 'ses_2',
  item_title: 'Second Film',
  profile_name: 'Alex',
  device_name: 'Phone',
  runs_ffmpeg: true,
  play_state: 'not_reported',
  position_ms: 0,
  conversion: {
    container: 'hls',
    video: { work: 'encode', source_codec: 'hevc', target_codec: 'h264', width: 1920, height: 1080 },
    audio: { work: 'copy', source_codec: 'aac', target_codec: 'aac' },
    encoder: { name: 'h264_qsv', hardware: true, backend: 'quick_sync' },
    speed: 2.3,
  },
});

interface Options {
  permissions?: string[];
  /** With the event channel wired to FakeSockets; without, the app has no channel at all. */
  live?: boolean;
}

function setup(options: Options = {}) {
  const time = manualTime();
  const sockets = fakeSockets();
  let tickets = 0;
  const state: { list: Sessions | (() => Response) } = {
    list: {
      items: [named()],
      next_cursor: null,
      segment_cache: { used_bytes: 734_003_200, max_bytes: 17_179_869_184, evicted_segments: 12 },
      resources: RESOURCES,
    },
  };
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions: options.permissions ?? ADMIN }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'GET /api/v1/admin/playback-sessions': () => (typeof state.list === 'function' ? state.list() : json(200, state.list)),
    'POST /api/v1/events/tickets': () => {
      const n = ++tickets;
      return json(201, { ticket: `mpe_${n}`, expires_at_ms: 1, url: `/api/v1/events?ticket=mpe_${n}` });
    },
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    now: time.now,
    setTimer: time.setTimer,
    ...(options.live ? { live: { openSocket: sockets.open, random: () => 0 } } : {}),
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  const reads = () => server.calls.filter((c) => c.path.startsWith('/api/v1/admin/playback-sessions')).length;
  return { state, reads, advance: time.advance, calls: server.calls, sockets };
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

const sessionsTable = () => screen.findByRole('table', { name: 'Playback sessions running now' });
const bodyRows = (table: HTMLElement) =>
  within(table)
    .getAllByRole('row')
    .slice(1)
    .map((r) => [within(r).getByRole('rowheader').textContent, ...within(r).getAllByRole('cell').map((c) => c.textContent)]);

describe('WEB-076: the admin overview', () => {
  it('is offered only to a sign-in the server lets manage playback', async () => {
    setup({ permissions: ['browse_libraries'] });
    await signIn();
    expect(screen.queryByRole('button', { name: 'Server overview' })).toBeNull();
  });

  it('shows each session by its title, profile and device, how far in it is and how it converts, from the list alone', async () => {
    const t = setup();
    t.state.list = {
      items: [named(), converting],
      next_cursor: null,
      segment_cache: { used_bytes: 734_003_200, max_bytes: 17_179_869_184, evicted_segments: 12 },
      resources: RESOURCES,
    };
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Server overview' })).toBeTruthy();
    const table = await sessionsTable();
    expect(within(table).getAllByRole('columnheader').map((c) => c.textContent)).toEqual(['Who', 'What', 'Device', 'How far', 'How']);
    expect(bodyRows(table)).toEqual([
      ['Sam', 'The Film', 'Living Room TV', '12:34 of 2:00:00. Paused', 'Direct play'],
      ['Alex', 'Second Film', 'Phone', 'Position not reported yet', 'Converting video to H.264 on the graphics chip at 2.3× speed'],
    ]);
    // A bar for the one whose position is known; none for the one that hasn't said.
    const bar = screen.getByRole('progressbar', { name: 'How far into The Film' });
    expect([bar.getAttribute('value'), bar.getAttribute('max')]).toEqual(['754000', '7200000']);
    expect(screen.queryByRole('progressbar', { name: 'How far into Second Film' })).toBeNull();
    expect(screen.getByText('2 playing now, 1 converting.').getAttribute('role')).toBe('status');
    const conversions = screen.getByRole('list', { name: 'Conversions' });
    expect(within(conversions).getAllByRole('listitem').map((li) => li.textContent)).toEqual([
      'Second Film for Alex on Phone: Converting video to H.264 on the graphics chip at 2.3× speed',
    ]);
    // The machine: the processor, and graphics only where the server reports it.
    expect(screen.getByRole('meter', { name: 'Processor use' }).getAttribute('value')).toBe('61.5');
    expect(screen.getByText('Processor: 62% busy across 4 cores.')).toBeTruthy();
    expect(screen.getByText('This server itself: 2%. FFmpeg: 1 running, 48%.')).toBeTruthy();
    expect(within(screen.getByRole('list', { name: 'Graphics' })).getByRole('listitem').textContent).toBe('Intel graphics: use not reported on this server.');
    expect(screen.getByRole('meter', { name: 'Segment space' }).getAttribute('value')).toBe('4');
    expect(screen.getByText(/700 MB of 16 GB used \(4%\)\. 12 segments deleted/)).toBeTruthy();
    // The names came with the sessions: no lists of accounts, devices or files were read for them.
    expect(t.calls.filter((c) => /^\/api\/v1\/(users\?|devices|libraries\/[^/]+\/files)/.test(c.path))).toEqual([]);
  });

  it('counts a playing session on by itself between reads, and stops at the end', async () => {
    const t = setup();
    t.state.list = { items: [named({ play_state: 'playing', position_ms: 7_198_000 })], next_cursor: null };
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    const table = await sessionsTable();
    expect(bodyRows(table)[0]![3]).toBe('1:59:58 of 2:00:00. Playing');
    t.advance(POSITION_TICK_MS);
    await waitFor(() => expect(bodyRows(table)[0]![3]).toBe('1:59:59 of 2:00:00. Playing'));
    t.advance(POSITION_TICK_MS);
    t.advance(POSITION_TICK_MS);
    t.advance(POSITION_TICK_MS);
    await waitFor(() => expect(bodyRows(table)[0]![3]).toBe('2:00:00 of 2:00:00. Playing'));
  });

  it('without the event channel, reads the list every 2 seconds, so a new session appears and a stopped one goes', async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    const table = await sessionsTable();
    expect(t.reads()).toBe(1);
    expect(within(table).getAllByRole('row')).toHaveLength(2);
    expect(screen.getByText(/Live updates are off, so it reads again every 2 seconds\./)).toBeTruthy();

    t.state.list = { items: [converting], next_cursor: null, segment_cache: null };
    t.advance(OVERVIEW_POLL_MS - 1);
    expect(t.reads()).toBe(1);
    t.advance(1);
    await waitFor(() => expect(screen.getByText('1 playing now, 1 converting.')).toBeTruthy());
    expect(t.reads()).toBe(2);
    expect(screen.getByText("This server can't convert video, so it keeps no segments.")).toBeTruthy();
    expect(screen.getByText("The server couldn't read its processor or graphics use just now.")).toBeTruthy();

    t.state.list = { items: [], next_cursor: null };
    t.advance(OVERVIEW_POLL_MS);
    await waitFor(() => expect(screen.getByText('Nothing is playing.')).toBeTruthy());
    expect(screen.queryByRole('table')).toBeNull();
    expect(screen.getByText('The server is converting nothing.')).toBeTruthy();
    expect(t.reads()).toBe(3);

    // Leaving stops the reads.
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    t.advance(OVERVIEW_POLL_MS * 5);
    expect(t.reads()).toBe(3);
  });

  it('with the event channel open, reads only when a session event says to, and polls again only while it is closed', async () => {
    const t = setup({ live: true });
    await signIn();
    await waitFor(() => expect(t.sockets.opened).toHaveLength(1));
    const socket = t.sockets.last();
    socket.send(ready());
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    const table = await sessionsTable();
    expect(t.reads()).toBe(1);
    expect(screen.getByText(/Updates as sessions start, stop or move\./)).toBeTruthy();
    // Open: no read on a timer.
    t.advance(OVERVIEW_POLL_MS * 5);
    expect(t.reads()).toBe(1);

    // A start reads the list, a moment later, once for a burst.
    t.state.list = { items: [named(), converting], next_cursor: null };
    socket.send(sessionChanged('ses_2', 'started', 'not_reported'));
    socket.send(sessionChanged('ses_2', 'state_changed', 'buffering'));
    t.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(screen.getByText('2 playing now, 1 converting.')).toBeTruthy());
    expect(t.reads()).toBe(2);

    // A position for a session on screen moves it, with no read.
    socket.send(sessionChanged('ses_1', 'position', 'paused', 3_723_000));
    await waitFor(() => expect(bodyRows(table)[0]![3]).toBe('1:02:03 of 2:00:00. Paused'));
    t.advance(SESSION_EVENT_DELAY_MS * 4);
    expect(t.reads()).toBe(2);

    // An end reads the list.
    t.state.list = { items: [named()], next_cursor: null };
    socket.send(sessionChanged('ses_2', 'ended', 'not_reported'));
    t.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(screen.getByText('1 playing now, none converting.')).toBeTruthy());
    expect(t.reads()).toBe(3);

    // The channel drops: reads every 2 seconds until it's back.
    socket.drop();
    await waitFor(() => expect(screen.getByText(/Live updates are off/)).toBeTruthy());
    t.advance(OVERVIEW_POLL_MS);
    await waitFor(() => expect(t.reads()).toBe(4));
    // Back (the reconnect waits 500 ms with this random): one read for what was missed, then none on the timer.
    await waitFor(() => expect(t.sockets.opened).toHaveLength(2));
    t.sockets.last().send(ready());
    await waitFor(() => expect(screen.getByText(/Updates as sessions start/)).toBeTruthy());
    t.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(t.reads()).toBe(5));
    t.advance(OVERVIEW_POLL_MS * 5);
    expect(t.reads()).toBe(5);
  });

  it('keeps what it showed and keeps trying when a read fails', async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    await sessionsTable();
    t.state.list = () => problem(503, 'SERVER.BUSY', 'Busy');
    t.advance(OVERVIEW_POLL_MS);
    expect((await screen.findByRole('alert')).textContent).toContain("Couldn't read the sessions");
    expect(screen.getByRole('table')).toBeTruthy();
    t.state.list = { items: [], next_cursor: null };
    t.advance(OVERVIEW_POLL_MS);
    await waitFor(() => expect(screen.getByText('Nothing is playing.')).toBeTruthy());
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('shows the normal not-allowed screen when the server refuses, and stops asking', async () => {
    const t = setup();
    t.state.list = () => problem(403, 'AUTH.FORBIDDEN', "This account can't do that");
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    expect(await screen.findByRole('heading', { name: "You can't open this" })).toBeTruthy();
    expect(screen.queryByRole('table')).toBeNull();
    t.advance(OVERVIEW_POLL_MS * 5);
    expect(t.reads()).toBe(1);
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
  });

  it('is reached and left by keyboard: real buttons, in order, with focus rings from the shared styles', async () => {
    setup();
    await signIn();
    const open = screen.getByRole('button', { name: 'Server overview' });
    expect(open.tagName).toBe('BUTTON');
    expect(open.getAttribute('type')).toBe('button');
    fireEvent.click(open);
    await sessionsTable();
    const back = screen.getByRole('button', { name: 'Back to Home' });
    expect(back.className).toBe('ui-button');
    // Every section has a heading a screen reader can jump by.
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'Playing now',
      'Conversions',
      'Processor and graphics',
      'Segment space',
    ]);
    // The account bar doesn't offer the screen that is already open.
    expect(screen.queryByRole('button', { name: 'Server overview' })).toBeNull();
  });
});

describe('WEB-076: the overview screen and its events', () => {
  function screenSetup(initialLive = true) {
    const time = manualTime();
    const state = { items: [named({ play_state: 'playing' })] };
    const server = fakeFetch({ 'GET /api/v1/admin/playback-sessions': () => json(200, { items: state.items, next_cursor: null }) });
    const client = createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' });
    const [resync, setResync] = createSignal(0);
    const [live, setLive] = createSignal(initialLive);
    const listeners = new Set<(e: SessionEvent) => void>();
    const onSessionEvent = (fn: (e: SessionEvent) => void) => {
      listeners.add(fn);
      return () => void listeners.delete(fn);
    };
    const say = (e: Omit<SessionEvent, 'type'>) => listeners.forEach((fn) => fn({ type: 'playback.session_changed', ...e }));
    const view = render(() => (
      <OverviewScreen client={client} setTimer={time.setTimer} now={time.now} resync={resync} live={live} onSessionEvent={onSessionEvent} onBack={() => {}} />
    ));
    return { time, state, calls: server.calls, setResync, setLive, say, listeners, view };
  }

  it('reads again on a resync, after a moment, without waiting for 2 seconds', async () => {
    const t = screenSetup();
    await screen.findByText('1 playing now, none converting.');
    expect(t.calls).toHaveLength(1);
    t.setResync(1);
    t.time.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(t.calls).toHaveLength(2));
  });

  it('a position for a session not on screen reads the list; a state change for one on screen does not', async () => {
    const t = screenSetup();
    await screen.findByText('1 playing now, none converting.');
    t.say({ sessionId: 'ses_1', change: 'state_changed', playState: 'paused', positionMs: 60_000 });
    await screen.findByText('1:00 of 2:00:00. Paused');
    t.time.advance(SESSION_EVENT_DELAY_MS);
    expect(t.calls).toHaveLength(1);
    t.say({ sessionId: 'ses_9', change: 'position', playState: 'playing', positionMs: 1 });
    t.time.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(t.calls).toHaveLength(2));
  });

  it('a change added later reads the list, to be safe', async () => {
    const t = screenSetup();
    await screen.findByText('1 playing now, none converting.');
    t.say({ sessionId: 'ses_1', change: 'changed', playState: 'playing', positionMs: 1 });
    t.time.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(t.calls).toHaveLength(2));
  });

  it('starts reading on the timer when the channel closes, and stops when it opens', async () => {
    const t = screenSetup();
    await screen.findByText('1 playing now, none converting.');
    // Open: only the position tick is waiting.
    expect(t.time.pending()).toEqual([POSITION_TICK_MS]);
    t.setLive(false);
    expect(t.time.pending().sort((a, b) => a - b)).toEqual([POSITION_TICK_MS, OVERVIEW_POLL_MS]);
    t.time.advance(OVERVIEW_POLL_MS);
    await waitFor(() => expect(t.calls).toHaveLength(2));
    t.setLive(true);
    t.time.advance(SESSION_EVENT_DELAY_MS);
    await waitFor(() => expect(t.calls).toHaveLength(3));
    t.time.advance(OVERVIEW_POLL_MS * 3);
    expect(t.calls).toHaveLength(3);
  });

  it('stops listening when it closes', async () => {
    const t = screenSetup();
    await screen.findByText('1 playing now, none converting.');
    expect(t.listeners.size).toBe(1);
    t.view.unmount();
    expect(t.listeners.size).toBe(0);
  });
});
