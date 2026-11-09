// WEB-039 (code part) in the app: "Pair a device", the page at the address a TV shows. Any sign-in the server
// lets approve devices may use it, members too, for the profiles the server would let it bind. A code from the
// address only fills the field: nothing is sent until Find device is pressed, and nothing is approved until
// Approve is. Turning a device away asks first.
import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import type { DeviceCaps } from '@web/capabilities';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { cookieServer, discovery, films, item, json, problem, profile, rails, session } from './fake-server';
import { manualTime } from './fake-session';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const START = Date.parse('2026-11-08T12:00:00Z');
const MEMBER = ['browse_libraries', 'approve_devices'];
const OWNER = ['browse_libraries', 'manage_users', 'manage_devices', 'approve_devices'];
type Route = (request: Request, body: unknown) => Response | Promise<Response>;

const details = (over: Record<string, unknown> = {}) => ({
  device_name: 'Living Room TV',
  platform: 'tvos',
  requested_at: '2026-11-08T11:59:00Z',
  expires_at: '2026-11-08T12:09:00Z',
  advice_code: 'DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE',
  ...over,
});

const account = (id: string, display_name: string, role: string) => ({
  id,
  username: display_name.toLowerCase(),
  display_name,
  role,
  is_disabled: false,
  has_password: true,
  created_at: '2026-11-07T00:00:00Z',
});

interface Options {
  permissions?: string[];
  role?: string;
  link?: { code: string | undefined };
  routes?: Record<string, Route>;
}

function setup(options: Options = {}) {
  const permissions = options.permissions ?? MEMBER;
  const role = options.role ?? 'member';
  const time = manualTime();
  let clock = START;
  let left = 0;
  const server = cookieServer({
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': () => json(200, { ...session(), account_role: role, effective_role: role, permissions }),
    'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile(), profile('prf_k', 'Little one', true)], next_cursor: null }),
    'GET /api/v1/users/usr_2/profiles': () => json(200, { items: [profile('prf_2', 'Alex', false, 'usr_2')], next_cursor: null }),
    'GET /api/v1/users': () => json(200, { items: [account('usr_1', 'Owner', 'owner'), account('usr_2', 'Alex', 'member')], next_cursor: null }),
    'GET /api/v1/libraries': () => json(200, { items: [films], next_cursor: null }),
    'GET /api/v1/home': () => json(200, rails({ recently_added: [item()] })),
    'POST /api/v1/device-codes/lookup': () => json(200, details()),
    'POST /api/v1/device-codes/approve': () => new Response(null, { status: 204 }),
    'POST /api/v1/device-codes/deny': () => new Response(null, { status: 204 }),
    ...options.routes,
  });
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({}) as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    now: () => clock,
    setTimer: time.setTimer,
    link: options.link,
    leftLink: () => left++,
  };
  render(() => <App mode={{ form: 'desktop', theme: 'cinema', motion: 'full' }} deps={deps} />);
  const codeCalls = (what: 'lookup' | 'approve' | 'deny') => server.calls.filter((c) => c.method === 'POST' && c.path === `/api/v1/device-codes/${what}`);
  const anyCodeCall = () => server.calls.filter((c) => c.path.startsWith('/api/v1/device-codes'));
  const advance = (ms: number) => {
    clock += ms;
    time.advance(ms);
  };
  return { calls: server.calls, codeCalls, anyCodeCall, advance, left: () => left };
}

async function signIn(home = true) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'sam' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: 'a passphrase' } });
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
  // Two profiles: who's watching is asked first.
  fireEvent.click(await screen.findByRole('button', { name: /Sam/ }));
  if (home) await screen.findByRole('list', { name: 'Recently added' });
}

const codeField = () => screen.findByLabelText('Code on the device') as Promise<HTMLInputElement>;

async function typeCode(value: string) {
  const field = await codeField();
  fireEvent.input(field, { target: { value } });
  fireEvent.click(screen.getByRole('button', { name: 'Find device' }));
  return field;
}

describe('WEB-039: opening the page', () => {
  it('is offered to a member, who may approve devices for their own profiles', async () => {
    setup();
    await signIn();
    const bar = screen.getByRole('navigation', { name: 'Account' });
    expect(within(bar).queryByRole('button', { name: 'Devices asking to join' })).toBeNull();
    fireEvent.click(within(bar).getByRole('button', { name: 'Pair a device' }));
    await screen.findByRole('heading', { level: 1, name: 'Pair a device' });
    // Focus starts in the field, ready to type.
    await waitFor(async () => expect(document.activeElement).toBe(await codeField()));
    expect(within(bar).queryByRole('button', { name: 'Pair a device' })).toBeNull();
  });

  it('is not offered to an account the server lets approve nothing, and says so at the address', async () => {
    setup({ permissions: ['browse_libraries'], role: 'guest', link: { code: 'BCDFGHJK' } });
    await signIn(false);
    expect(await screen.findByRole('heading', { name: "You can't open this" })).toBeTruthy();
    expect(screen.getByText(/This account can't pair devices/)).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Pair a device' })).toBeNull();
  });

  it('opened at the address before signing in, asks to sign in, then lands on the page and not Home', async () => {
    const t = setup({ link: { code: undefined } });
    expect(await screen.findByText(/Sign in to pair your TV/)).toBeTruthy();
    await signIn(false);
    await screen.findByRole('heading', { level: 1, name: 'Pair a device' });
    expect(t.calls.some((c) => c.path.startsWith('/api/v1/home'))).toBe(false);
    // Leaving drops /link from the address, so a reload starts at Home.
    fireEvent.click(screen.getByRole('button', { name: 'Back to Home' }));
    await screen.findByRole('list', { name: 'Recently added' });
    expect(t.left()).toBe(1);
  });
});

/** Lets real time pass, so any call already started would have reached the fake server. */
const settle = () => new Promise((r) => setTimeout(r, 50));

describe('WEB-039: a code from the address', () => {
  it('only fills the field: no request reaches the device-code routes until Find device is pressed', async () => {
    const t = setup({ link: { code: 'BCDFGHJK' } });
    await signIn(false);
    const field = await codeField();
    expect(field.value).toBe('BCDF-GHJK');
    await waitFor(() => expect(document.activeElement).toBe(field));
    expect(screen.getByText(/The code from the link is filled in\. Check it matches/)).toBeTruthy();
    // However long the page sits open, a link spends none of the person's tries.
    t.advance(60_000);
    await settle();
    expect(t.anyCodeCall()).toHaveLength(0);

    fireEvent.click(screen.getByRole('button', { name: 'Find device' }));
    const heading = await screen.findByRole('heading', { level: 2, name: '“Living Room TV” wants to join' });
    expect(t.codeCalls('lookup').map((c) => c.body)).toEqual([{ user_code: 'BCDFGHJK' }]);
    await waitFor(() => expect(document.activeElement).toBe(heading));
    // Found, it's still not approved or turned away by itself.
    t.advance(60_000);
    await settle();
    expect(t.codeCalls('approve')).toHaveLength(0);
    expect(t.codeCalls('deny')).toHaveLength(0);
    // The person chooses: with two profiles nothing is chosen for them, and Approve without one says so.
    const select = screen.getByLabelText('Profile it will use') as HTMLSelectElement;
    expect(select.value).toBe('');
    fireEvent.submit(select.form!);
    expect(await screen.findByText('Choose the profile this device will use.')).toBeTruthy();
    expect(t.codeCalls('approve')).toHaveLength(0);
  });

  it("a code from the address with letters codes never use is caught at Find device, and still sends nothing", async () => {
    const t = setup({ link: { code: 'BCDFGH0K' } });
    await signIn(false);
    await codeField();
    fireEvent.click(screen.getByRole('button', { name: 'Find device' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/^Codes never use the number 0\./);
    await settle();
    expect(t.anyCodeCall()).toHaveLength(0);
  });
});

describe('WEB-039: typing a code', () => {
  it('sends it normalised, shows what asked, and approves it on the chosen profile only when Approve is pressed', async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    await typeCode('  bcdf ghjk ');
    await screen.findByRole('heading', { level: 2, name: '“Living Room TV” wants to join' });
    expect(t.codeCalls('lookup').map((c) => c.body)).toEqual([{ user_code: 'BCDFGHJK' }]);
    const facts = screen.getByText('Kind').closest('dl')!;
    expect(within(facts).getAllByRole('definition').map((d) => d.textContent)).toEqual(['Apple TV', '1 min ago', expect.stringMatching(/^in 9 min, at /)]);
    expect(screen.getByText(/Only approve a device you can see in front of you/)).toBeTruthy();

    // A member is offered only their own profiles: the accounts list isn't read.
    const select = screen.getByLabelText('Profile it will use') as HTMLSelectElement;
    expect([...select.querySelectorAll('optgroup')].map((g) => g.label)).toEqual(['Your profiles']);
    expect(t.calls.some((c) => c.path.startsWith('/api/v1/users?'))).toBe(false);
    fireEvent.change(select, { target: { value: 'prf_k' } });
    fireEvent.click(screen.getByRole('button', { name: 'Approve' }));
    const done = await screen.findByRole('heading', { level: 2, name: '“Living Room TV” is paired' });
    expect(t.codeCalls('approve').map((c) => c.body)).toEqual([{ user_code: 'BCDFGHJK', profile_id: 'prf_k', is_unattended: false }]);
    expect(screen.getByText('It signs in as Little one at its next check, within a few seconds.')).toBeTruthy();
    await waitFor(() => expect(document.activeElement).toBe(done));
  });

  it("offers an owner the profiles of accounts below them too, by the server's binding rule", async () => {
    setup({ permissions: OWNER, role: 'owner' });
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    await typeCode('BCDF-GHJK');
    const select = (await screen.findByLabelText('Profile it will use')) as HTMLSelectElement;
    expect([...select.querySelectorAll('optgroup')].map((g) => g.label)).toEqual(['Your profiles', 'Alex']);
  });

  it('asks before turning a device away, with Cancel focused, and turns it away only from the question', async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    await typeCode('BCDFGHJK');
    const ask = await screen.findByRole('button', { name: 'Turn away…' });
    fireEvent.click(ask);
    let dialog = await screen.findByRole('dialog', { name: 'Turn away “Living Room TV”?' });
    expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: 'Cancel' }));
    await settle();
    expect(t.codeCalls('deny')).toHaveLength(0);

    // Escape and Cancel both leave it, with focus back on the button that asked.
    fireEvent.keyDown(dialog, { key: 'Escape' });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(ask));
    fireEvent.click(ask);
    dialog = await screen.findByRole('dialog', { name: 'Turn away “Living Room TV”?' });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(t.codeCalls('deny')).toHaveLength(0);

    fireEvent.click(ask);
    dialog = await screen.findByRole('dialog', { name: 'Turn away “Living Room TV”?' });
    fireEvent.click(within(dialog).getByRole('button', { name: 'Turn away' }));
    await screen.findByRole('heading', { level: 2, name: 'Turned away “Living Room TV”' });
    expect(t.codeCalls('deny').map((c) => c.body)).toEqual([{ user_code: 'BCDFGHJK' }]);
    expect(t.codeCalls('approve')).toHaveLength(0);
  });

  it("never sends what can't be a code, and ties the problem to the field", async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    const field = await typeCode('BCDF-GH0K');
    const error = await screen.findByRole('alert');
    expect(error.textContent).toMatch(/^Codes never use the number 0\./);
    expect(field.getAttribute('aria-invalid')).toBe('true');
    expect(field.getAttribute('aria-describedby')?.split(' ')).toContain(error.id);
    expect(document.activeElement).toBe(field);
    expect(t.codeCalls('lookup')).toHaveLength(0);
  });

  it.each([
    [404, 'REQUEST.NOT_FOUND', /^No device is waiting with that code\./],
    [429, 'REQUEST.RATE_LIMITED', /^Too many tries in a short time\. Wait a minute/],
    [429, 'AUTH.LOCKED', /^Too many wrong codes were typed\. Wait 15 minutes/],
  ])('says a %i %s from the server in plain words, by the field', async (status, code, words) => {
    setup({ routes: { 'POST /api/v1/device-codes/lookup': () => problem(status, code, 'The server said no') } });
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    const field = await typeCode('BCDFGHJK');
    const error = await screen.findByRole('alert');
    expect(error.textContent).toMatch(words);
    expect(field.getAttribute('aria-describedby')?.split(' ')).toContain(error.id);
  });

  it('goes back to the field, saying it ran out, when the code runs out on screen', async () => {
    const t = setup();
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    await typeCode('BCDFGHJK');
    await screen.findByRole('heading', { level: 2, name: '“Living Room TV” wants to join' });
    t.advance(9 * 60_000);
    expect((await screen.findByRole('alert')).textContent).toBe('That code ran out before it was approved. Ask the TV for a new code, then type that one.');
    await waitFor(async () => expect(document.activeElement).toBe(await codeField()));
  });

  it('says a code was already used when it is gone before its time', async () => {
    let lookups = 0;
    setup({
      routes: {
        'POST /api/v1/device-codes/lookup': () => (lookups++ === 0 ? json(200, details()) : problem(404, 'REQUEST.NOT_FOUND', "That doesn't exist.")),
        'POST /api/v1/device-codes/approve': () => problem(404, 'REQUEST.NOT_FOUND', "That doesn't exist."),
      },
    });
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    await typeCode('BCDFGHJK');
    fireEvent.change(await screen.findByLabelText('Profile it will use'), { target: { value: 'prf_1' } });
    fireEvent.click(screen.getByRole('button', { name: 'Approve' }));
    expect((await screen.findByRole('alert')).textContent).toMatch(/^That code was already used/);
  });

  it("says the server wouldn't give that profile when the code is still waiting", async () => {
    setup({ routes: { 'POST /api/v1/device-codes/approve': () => problem(404, 'REQUEST.NOT_FOUND', "That doesn't exist.") } });
    await signIn();
    fireEvent.click(screen.getByRole('button', { name: 'Pair a device' }));
    await typeCode('BCDFGHJK');
    fireEvent.change(await screen.findByLabelText('Profile it will use'), { target: { value: 'prf_1' } });
    fireEvent.click(screen.getByRole('button', { name: 'Approve' }));
    expect((await screen.findByRole('alert')).textContent).toBe("The server wouldn't give the device that profile. Choose another one.");
    // Still on the device, to choose again.
    expect(screen.getByRole('heading', { level: 2, name: '“Living Room TV” wants to join' })).toBeTruthy();
  });
});
