// WEB-076 in the app: the admin overview. Only a sign-in the server lets manage playback sees it; the list
// is read again every 2 seconds, on the test's clock; a refusal shows the not-allowed screen and stops.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createApiClient, type components } from '@web/api';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { OVERVIEW_POLL_MS } from './admin';
import { OverviewScreen } from './OverviewScreen';
import { clip, cookieServer, discovery, fakeFetch, films, item, json, problem, profile, rails, session, sessionSummary } from './fake-server';
import { manualTime } from './fake-session';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const START = Date.parse('2026-11-08T10:12:00Z');
type Sessions = components['schemas']['PlaybackSessionList'];
const ADMIN = ['browse_libraries', 'manage_users', 'manage_playback'];

const user = (id: string, display_name: string) => ({
  id,
  username: display_name.toLowerCase(),
  display_name,
  role: 'member',
  is_disabled: false,
  has_password: true,
  created_at: '2026-11-07T00:00:00Z',
});
const device = (id: string, name: string) => ({
  id,
  user_id: 'usr_2',
  profile_id: 'prf_2',
  name,
  platform: 'tvos',
  device_access: 'full',
  last_seen_at: '2026-11-08T10:00:00Z',
  is_revoked: false,
  created_at: '2026-11-07T00:00:00Z',
});

function setup(permissions: string[] = ADMIN) {
  const time = manualTime();
  let clock = START;
  const state: { list: Sessions | (() => Response) } = {
    list: {
      items: [sessionSummary({ user_id: 'usr_2', started_at: '2026-11-08T10:00:00Z' })],
      next_cursor: null,
      segment_cache: { used_bytes: 734_003_200, max_bytes: 17_179_869_184, evicted_segments: 12 },
    },
  };
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), permissions }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile()], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'GET /api/v1/libraries/lib_1/files': () => json(200, { items: [clip], next_cursor: null }),
    'GET /api/v1/users': () => json(200, { items: [user('usr_2', 'Alex')], next_cursor: null }),
    'GET /api/v1/devices': () => json(200, { items: [device('dev_2', 'Living Room TV'), device('dev_3', 'Phone')], next_cursor: null }),
    'GET /api/v1/admin/playback-sessions': () => (typeof state.list === 'function' ? state.list() : json(200, state.list)),
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    now: () => clock,
    setTimer: time.setTimer,
  };
  render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} deps={deps} />);
  const reads = () => server.calls.filter((c) => c.path.startsWith('/api/v1/admin/playback-sessions')).length;
  const advance = (ms: number) => {
    clock += ms;
    time.advance(ms);
  };
  return { state, reads, advance, calls: server.calls };
}

async function signIn() {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  await screen.findByRole('list', { name: 'Recently added' });
}

const sessionsTable = () => screen.findByRole('table', { name: 'Playback sessions running now' });

describe('WEB-076: the admin overview', () => {
  it('is offered only to a sign-in the server lets manage playback', async () => {
    setup(['browse_libraries']);
    await signIn();
    expect(screen.queryByRole('button', { name: 'Server overview' })).toBeNull();
  });

  it('lists who plays what on which device, and how, with names, conversions and the segment space', async () => {
    const t = setup();
    t.state.list = {
      items: [
        sessionSummary({ user_id: 'usr_2', started_at: '2026-11-08T10:00:00Z' }),
        sessionSummary({ id: 'ses_2', user_id: 'usr_2', device_id: 'dev_3', runs_ffmpeg: true, started_at: '2026-11-08T10:11:30Z' }),
      ],
      next_cursor: null,
      segment_cache: { used_bytes: 734_003_200, max_bytes: 17_179_869_184, evicted_segments: 12 },
    };
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    expect(await screen.findByRole('heading', { level: 1, name: 'Server overview' })).toBeTruthy();
    const table = await sessionsTable();
    // Names come from the users, devices and files lists, so the rows say them, not IDs.
    await waitFor(() => expect(within(table).getAllByRole('rowheader').map((c) => c.textContent)).toEqual(['Alex', 'Alex']));
    const cells = within(table)
      .getAllByRole('row')
      .slice(1)
      .map((r) => within(r).getAllByRole('cell').map((c) => c.textContent));
    expect(cells).toEqual([
      ['clip.mkv', 'Living Room TV', 'Direct play', '12 min'],
      ['clip.mkv', 'Phone', 'Converting', 'under a minute'],
    ]);
    expect(within(table).getAllByRole('columnheader').map((c) => c.textContent)).toEqual(['Who', 'What', 'Device', 'How', 'Playing for']);
    expect(screen.getByText('2 playing now, 1 converting.').getAttribute('role')).toBe('status');
    const conversions = screen.getByRole('list', { name: 'Conversions' });
    expect(within(conversions).getAllByRole('listitem').map((li) => li.textContent)).toEqual(['clip.mkv for Alex on Phone, for under a minute']);
    expect(screen.getByRole('meter', { name: 'Segment space' }).getAttribute('value')).toBe('4');
    expect(screen.getByText(/700 MB of 16 GB used \(4%\)\. 12 segments deleted/)).toBeTruthy();
    // What the server doesn't report is said plainly, never made up.
    expect(screen.getByText("The server doesn't report processor or graphics use yet.")).toBeTruthy();
  });

  it('reads the list again every 2 seconds, so a new session appears and a stopped one goes', async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Server overview' }));
    const table = await sessionsTable();
    expect(t.reads()).toBe(1);
    expect(within(table).getAllByRole('row')).toHaveLength(2);

    t.state.list = { items: [sessionSummary({ id: 'ses_9', device_id: 'dev_3', runs_ffmpeg: true })], next_cursor: null, segment_cache: null };
    t.advance(OVERVIEW_POLL_MS - 1);
    expect(t.reads()).toBe(1);
    t.advance(1);
    await waitFor(() => expect(screen.getByText('1 playing now, 1 converting.')).toBeTruthy());
    expect(t.reads()).toBe(2);
    expect(screen.getByText("This server can't convert video, so it keeps no segments.")).toBeTruthy();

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

  it("shows the normal not-allowed screen when the server refuses, and stops asking", async () => {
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
    expect(back.className).toBe('app__back');
    // Every section has a heading a screen reader can jump by.
    expect(screen.getAllByRole('heading', { level: 2 }).map((h) => h.textContent)).toEqual([
      'Playing now',
      'Conversions',
      'Segment space',
      'Processor and graphics',
    ]);
    // The account bar doesn't offer the screen that is already open.
    expect(screen.queryByRole('button', { name: 'Server overview' })).toBeNull();
  });
});

describe('WEB-076: the overview reads at once when the event channel comes back', () => {
  it('reads again on a resync, without waiting for the 2 seconds', async () => {
    const time = manualTime();
    const server = fakeFetch({ 'GET /api/v1/admin/playback-sessions': () => json(200, { items: [], next_cursor: null }) });
    const client = createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok' });
    const [resync, setResync] = createSignal(0);
    render(() => <OverviewScreen client={client} setTimer={time.setTimer} now={() => START} resync={resync} onBack={() => {}} />);
    await screen.findByText('Nothing is playing.');
    expect(server.calls).toHaveLength(1);
    setResync(1);
    await waitFor(() => expect(server.calls).toHaveLength(2));
    // The waiting read was replaced, not added to: one read 2 seconds after this one.
    time.advance(OVERVIEW_POLL_MS);
    await waitFor(() => expect(server.calls).toHaveLength(3));
    await waitFor(() => expect(time.pending()).toEqual([OVERVIEW_POLL_MS]));
  });
});
