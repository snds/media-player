// WEB-036 in the app: who's watching after sign-in, remembering the choice, switching from inside the app,
// and keeping each profile's saved answers away from the others. The server here is a stand-in shaped by
// the generated types; the real server is in web/e2e.
import { cleanup, fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { IDBFactory } from 'fake-indexeddb';
import type { DeviceCaps } from '@web/capabilities';
import { openCache, scopeKey, type CacheStore } from '@web/data';
import { FakeAdapter, type PlayerAdapter } from '@web/player';
import { App, type AppDeps } from './App';
import { accessOnly, discovery, fakeFetch, films, item, json, problem, profile, rails, session } from './fake-server';
import { memoryStorage } from './fake-session';
import { LAST_PROFILE_KEY } from './profiles';

afterEach(cleanup);

const ORIGIN = 'http://127.0.0.1:8096';
const PASSWORD = 'a passphrase';
const sam = profile('prf_1', 'Sam');
const mia = profile('prf_kids', 'Mia', true);
const scopeOf = (profileId: string) => scopeKey({ serverId: 'srv_1', userId: 'usr_1', profileId });

type Handler = (request: Request, body: unknown) => Response | Promise<Response>;

/** Synthetic films: one under Mia's ceiling, in her library, and one only Sam's sign-in is shown. */
const kidsFilm = item({ id: 'itm_kids', library_id: 'lib_kids', title: 'Kids film', sort_title: 'kids film' });
const grownFilm = item({ id: 'itm_grown', title: 'Grown film', sort_title: 'grown film', content_rating: 'US:R', rating_min_age: 17 });

/**
 * One account with two profiles, Sam (main) and Mia (a child). The server binds the profile a sign-in
 * names, or Sam; a token answers for the profile it was signed in as. Mia's sign-in sees only Mia, as
 * the server does for a child. Sam has Films; Mia has Kids. `jar` is the browser's cookie, shared
 * between "reloads".
 */
function family(routes: Record<string, Handler> = {}, jar: { value?: string | undefined; profileId?: string | undefined } = {}) {
  let next = 1;
  const boundTo = new Map<string, string>();
  const issue = (profileId: string) => {
    const n = next++;
    boundTo.set(`tok-${n}`, profileId);
    jar.value = `mpr_${n}`;
    jar.profileId = profileId;
    return json(200, { ...accessOnly(n), profile_id: profileId });
  };
  const who = (request: Request) => boundTo.get((request.headers.get('authorization') ?? '').replace('Bearer ', '')) ?? 'nobody';
  const server = fakeFetch({
    'POST /api/v1/auth/password': (_request, body) => {
      const { password, profile_id } = body as { password: string; profile_id?: string };
      if (password !== PASSWORD) return problem(401, 'AUTH.BAD_CREDENTIALS', 'Wrong username or password');
      if (profile_id && ![sam.id, mia.id].includes(profile_id)) return problem(404, 'NOT_FOUND', 'Not found');
      return issue(profile_id ?? sam.id);
    },
    'POST /api/v1/auth/refresh': () => {
      if (!jar.value || !jar.profileId) return problem(401, 'AUTH.TOKEN_INVALID', 'Not signed in');
      return issue(jar.profileId);
    },
    'POST /api/v1/auth/sign-out': (request) => {
      if (request.headers.get('x-token-transport') && !request.headers.get('authorization')) jar.value = undefined;
      return new Response(null, { status: 204 });
    },
    'GET /.well-known/server': () => json(200, discovery),
    'GET /api/v1/auth/session': (request) => json(200, session(who(request), 'usr_1', who(request) === mia.id ? mia : sam)),
    'GET /api/v1/users/usr_1/profiles': (request) => json(200, { items: who(request) === mia.id ? [mia] : [sam, mia], next_cursor: null }),
    'GET /api/v1/libraries': (request) =>
      json(200, { items: [who(request) === mia.id ? { ...films, id: 'lib_kids', name: 'Kids' } : films], next_cursor: null }),
    'GET /api/v1/home': (request) => json(200, rails({ recently_added: [who(request) === mia.id ? kidsFilm : grownFilm] })),
    ...routes,
  });
  return { ...server, jar };
}

function setup(options: { routes?: Record<string, Handler>; memory?: ReturnType<typeof memoryStorage>; cache?: Promise<CacheStore>; jar?: { value?: string | undefined } } = {}) {
  const server = family(options.routes, options.jar);
  const memory = options.memory ?? memoryStorage();
  const deps: AppDeps = {
    origin: ORIGIN,
    fetch: server.fetch,
    probe: async () => ({ schema_version: 1 }) as unknown as DeviceCaps,
    createPlayer: () => new FakeAdapter({ durationMs: 6000 }) as PlayerAdapter,
    sleep: async () => {},
    memory,
    setTimer: () => () => {},
    ...(options.cache ? { cache: options.cache } : {}),
  };
  render(() => <App mode={{ form: 'desktop', theme: 'dark', motion: 'full' }} deps={deps} />);
  return { calls: server.calls, memory, jar: server.jar };
}

async function signIn(options: { shared?: boolean; password?: string } = {}) {
  fireEvent.input(await screen.findByLabelText('Username'), { target: { value: 'Owner' } });
  fireEvent.input(screen.getByLabelText('Password'), { target: { value: options.password ?? PASSWORD } });
  if (options.shared) fireEvent.click(screen.getByLabelText('This is a shared computer'));
  fireEvent.click(screen.getByRole('button', { name: 'Sign in' }));
}

const profileButton = (name: RegExp) => screen.getByRole('button', { name });
const passwordCalls = (calls: ReturnType<typeof setup>['calls']) => calls.filter((c) => c.path === '/api/v1/auth/password');
const idle = () => waitFor(() => expect(screen.queryByRole('status')).toBeNull());

describe("who's watching after sign-in", () => {
  it('asks once on an account with two profiles: one row, a Kids tag, focus on the first, one tab stop', async () => {
    setup();
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    const samButton = profileButton(/^Sam, profile, 1 of 2$/);
    const miaButton = profileButton(/^Mia, kids profile, 2 of 2$/);
    expect(miaButton.textContent).toContain('Kids');
    expect(document.activeElement).toBe(samButton);
    expect([samButton.tabIndex, miaButton.tabIndex]).toEqual([0, -1]);
    // The account bar doesn't offer a switch while the picker is the switch.
    expect(screen.queryByRole('button', { name: 'Switch profile' })).toBeNull();
  });

  it('arrows, Home and End move along the row, for a keyboard or a TV remote', async () => {
    setup();
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    const samButton = profileButton(/^Sam/);
    const miaButton = profileButton(/^Mia/);
    fireEvent.keyDown(samButton, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(miaButton);
    expect([samButton.tabIndex, miaButton.tabIndex]).toEqual([-1, 0]);
    fireEvent.keyDown(miaButton, { key: 'ArrowRight' });
    expect(document.activeElement).toBe(miaButton);
    fireEvent.keyDown(miaButton, { key: 'Home' });
    expect(document.activeElement).toBe(samButton);
    fireEvent.keyDown(samButton, { key: 'End' });
    expect(document.activeElement).toBe(miaButton);
  });

  it("picking the profile the server bound needs no second sign-in", async () => {
    const { calls } = setup();
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    fireEvent.click(profileButton(/^Sam/));
    await screen.findByRole('button', { name: 'Films' });
    expect(passwordCalls(calls)).toHaveLength(1);
    expect(screen.getByText('Watching as Sam')).toBeTruthy();
  });

  it('picking another profile signs in as that one, then signs the first device out with its own token', async () => {
    const { calls } = setup();
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    fireEvent.click(profileButton(/^Mia/));
    await screen.findByRole('button', { name: 'Kids' });
    expect(screen.getByText('Watching as Mia')).toBeTruthy();
    const signIns = passwordCalls(calls);
    expect(signIns).toHaveLength(2);
    expect(signIns[0]!.body).not.toHaveProperty('profile_id');
    expect(signIns[1]!.body).toMatchObject({ profile_id: 'prf_kids', password: PASSWORD });
    expect(calls.find((c) => c.path === '/api/v1/auth/sign-out')).toMatchObject({ authorization: 'Bearer tok-1', transport: null });
  });

  it('remembers the choice, so the next sign-in goes straight to it with no picker', async () => {
    const memory = memoryStorage();
    setup({ memory });
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    fireEvent.click(profileButton(/^Mia/));
    await screen.findByRole('button', { name: 'Kids' });
    expect(JSON.parse(memory.getItem(LAST_PROFILE_KEY)!)).toEqual({ username: 'owner', userId: 'usr_1', profileId: 'prf_kids' });

    // A later visit whose cookie has gone, as after it ran out: sign in again, and straight to Mia.
    cleanup();
    const { calls } = setup({ memory });
    await signIn();
    await screen.findByRole('button', { name: 'Kids' });
    expect(screen.queryByRole('heading', { name: "Who's watching?" })).toBeNull();
    expect(passwordCalls(calls).map((c) => c.body)).toEqual([expect.objectContaining({ profile_id: 'prf_kids' })]);
  });

  it('a remembered profile the server no longer has is forgotten, and the picker asks again', async () => {
    const memory = memoryStorage();
    memory.setItem(LAST_PROFILE_KEY, JSON.stringify({ username: 'owner', userId: 'usr_1', profileId: 'prf_gone' }));
    const { calls } = setup({ memory });
    await signIn();
    await screen.findByRole('heading', { name: "Who's watching?" });
    expect(passwordCalls(calls).map((c) => (c.body as { profile_id?: string }).profile_id)).toEqual(['prf_gone', undefined]);
    expect(memory.getItem(LAST_PROFILE_KEY)).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('a shared computer asks every time and remembers nobody', async () => {
    const memory = memoryStorage();
    memory.setItem(LAST_PROFILE_KEY, JSON.stringify({ username: 'owner', userId: 'usr_1', profileId: 'prf_kids' }));
    const { calls } = setup({ memory });
    await signIn({ shared: true });
    await screen.findByRole('heading', { name: "Who's watching?" });
    expect(passwordCalls(calls)[0]!.body).not.toHaveProperty('profile_id');
    fireEvent.click(profileButton(/^Sam/));
    await screen.findByRole('button', { name: 'Films' });
    expect(memory.map.size).toBe(0);
  });

  it('signing out forgets the remembered profile', async () => {
    const memory = memoryStorage();
    setup({ memory });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    expect(memory.map.size).toBe(1);
    await idle();
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    expect(memory.map.size).toBe(0);
  });
});

describe('switching profile from inside the app', () => {
  /** Signs in and picks Mia, so the browser is on the child profile. */
  async function onMia(options: Parameters<typeof setup>[0] = {}) {
    const result = setup(options);
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    await screen.findByRole('button', { name: 'Kids' });
    await idle();
    return result;
  }

  it("from a kids profile asks for the account password first, and shows no other profile's name", async () => {
    await onMia();
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    await screen.findByRole('heading', { name: 'Switch profile' });
    expect(screen.getByText(/Leaving a kids profile needs the account password/)).toBeTruthy();
    expect(screen.queryByText('Sam')).toBeNull();
    expect(screen.queryByRole('button', { name: /^Sam/ })).toBeNull();
    expect((screen.getByLabelText('Username') as HTMLInputElement).value).toBe('owner');
  });

  it('a wrong password stays on the kids profile, with nothing changed', async () => {
    const { calls } = await onMia();
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.input(await screen.findByLabelText('Password'), { target: { value: 'guessing' } });
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    expect((await screen.findByRole('alert')).textContent).toBe('Wrong username or password');
    expect(screen.queryByRole('heading', { name: "Who's watching?" })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    await screen.findByRole('button', { name: 'Kids' });
    expect(calls.filter((c) => c.path === '/api/v1/auth/sign-out')).toHaveLength(1);
  });

  it('the right password opens the picker on the profile being left, then switches', async () => {
    const { calls } = await onMia();
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.input(await screen.findByLabelText('Password'), { target: { value: PASSWORD } });
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    await screen.findByRole('heading', { name: "Who's watching?" });
    const miaButton = profileButton(/^Mia, kids profile, 2 of 2, used last time$/);
    expect(document.activeElement).toBe(miaButton);
    fireEvent.click(profileButton(/^Sam/));
    await screen.findByRole('button', { name: 'Films' });
    expect(screen.getByText('Watching as Sam')).toBeTruthy();
    // The switch signed in as the main profile (to see every profile), and Sam is it: no third sign-in.
    // Mia's device was signed out with its own token.
    const signIns = passwordCalls(calls);
    expect(signIns).toHaveLength(3);
    expect(signIns[2]!.body).not.toHaveProperty('profile_id');
    expect(calls.filter((c) => c.path === '/api/v1/auth/sign-out').map((c) => c.authorization)).toEqual(['Bearer tok-1', 'Bearer tok-2']);
  });

  it("deletes the saved answers of the profile left, and the next profile never sees them", async () => {
    const idb = new IDBFactory();
    const cache = openCache({ indexedDB: idb });
    const store = await cache;
    // Sam's libraries answer is held back, so anything on screen before it lands came from the cache.
    let release!: () => void;
    const gate = new Promise<void>((resolve) => (release = resolve));
    let holdSam = false;
    await onMia({
      cache,
      routes: {
        'GET /api/v1/libraries': async (request) => {
          const kids = request.headers.get('authorization') === 'Bearer tok-2';
          if (!kids && holdSam) await gate;
          return json(200, { items: [kids ? { ...films, id: 'lib_kids', name: 'Kids' } : films], next_cursor: null });
        },
      },
    });
    expect(await store.get(scopeOf('prf_kids'), 'libraries')).toBeDefined();
    holdSam = true;
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.input(await screen.findByLabelText('Password'), { target: { value: PASSWORD } });
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await waitFor(async () => expect(await store.get(scopeOf('prf_kids'), 'libraries')).toBeUndefined());
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByRole('button', { name: 'Kids' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Films' })).toBeNull();
    release();
    await screen.findByRole('button', { name: 'Films' });
    await idle();
    expect(await store.get(scopeOf('prf_1'), 'libraries')).toBeDefined();
  });

  it('a grown-up switching to a kids profile never sees the grown-up list saved, while the server is still answering', async () => {
    const cache = openCache({ indexedDB: new IDBFactory() });
    let release!: () => void;
    const gate = new Promise<void>((resolve) => (release = resolve));
    let holdKids = false;
    const { calls } = setup({
      cache,
      routes: {
        'GET /api/v1/libraries': async (request) => {
          const kids = request.headers.get('authorization') === 'Bearer tok-3';
          if (kids && holdKids) await gate;
          return json(200, { items: [kids ? { ...films, id: 'lib_kids', name: 'Kids' } : films], next_cursor: null });
        },
      },
    });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    await idle();
    holdKids = true;
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    expect(screen.getByText('Enter the account password to switch profiles.')).toBeTruthy();
    fireEvent.input(await screen.findByLabelText('Password'), { target: { value: PASSWORD } });
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    // Mia's libraries are asked for (sign-ins 1 and 2 were Sam's; 3 is Mia's), and held back.
    await waitFor(() => expect(calls.some((c) => c.path === '/api/v1/libraries' && c.authorization === 'Bearer tok-3')).toBe(true));
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByRole('button', { name: 'Films' })).toBeNull();
    release();
    await screen.findByRole('button', { name: 'Kids' });
  });

  it("Home's rails asked for as Sam never land on Mia's Home, even when they answer late (WEB-032)", async () => {
    let release!: () => void;
    const gate = new Promise<void>((resolve) => (release = resolve));
    setup({
      routes: {
        'GET /api/v1/home': async (request) => {
          // Sam's first sign-in is tok-1; after signing out, the picker's sign-ins are tok-2 (Sam) and tok-3 (Mia).
          const kids = request.headers.get('authorization') === 'Bearer tok-3';
          if (!kids) await gate;
          return json(200, rails({ recently_added: [kids ? kidsFilm : grownFilm] }));
        },
      },
    });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    // Sam's rails are still on their way when Sam signs out, and the next sign-in picks Mia.
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    await idle();
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    await screen.findByRole('button', { name: /^Kids film/ });
    release();
    await idle();
    await new Promise((resolve) => setTimeout(resolve, 30));
    expect(screen.queryByText(/Grown film/)).toBeNull();
    expect(screen.getByRole('button', { name: /^Kids film/ })).toBeTruthy();
  });

  it("a profile's rails never show for the next profile while its own are on their way: not after a switch, nor after signing out", async () => {
    // Each Home answer can be held back by whose it is.
    const holds = { kids: false, sam: false };
    const gates: (() => void)[] = [];
    setup({
      routes: {
        'GET /api/v1/home': async (request) => {
          const token = (request.headers.get('authorization') ?? '').replace('Bearer ', '');
          const kids = token === 'tok-3';
          if ((kids && holds.kids) || (!kids && token !== 'tok-1' && holds.sam)) await new Promise<void>((resolve) => gates.push(resolve));
          return json(200, rails({ recently_added: [kids ? kidsFilm : grownFilm] }));
        },
      },
    });
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: /^Grown film/ });
    await idle();

    // Switch to Mia with her rails held: Sam's are gone at once.
    holds.kids = true;
    fireEvent.click(screen.getByRole('button', { name: 'Switch profile' }));
    fireEvent.input(await screen.findByLabelText('Password'), { target: { value: PASSWORD } });
    fireEvent.click(screen.getByRole('button', { name: 'Continue' }));
    fireEvent.click(await screen.findByRole('button', { name: /^Mia/ }));
    await screen.findByRole('button', { name: 'Kids' });
    expect(screen.queryByText(/Grown film/)).toBeNull();
    gates.shift()!();
    await screen.findByRole('button', { name: /^Kids film/ });
    await idle();

    // Sign out, then Sam signs in with his rails held: Mia's are gone.
    fireEvent.click(screen.getByRole('button', { name: 'Sign out' }));
    await screen.findByRole('heading', { name: 'Sign in' });
    await idle();
    holds.sam = true;
    await signIn();
    fireEvent.click(await screen.findByRole('button', { name: /^Sam/ }));
    await screen.findByRole('button', { name: 'Films' });
    expect(screen.queryByText(/Kids film/)).toBeNull();
    await waitFor(() => expect(gates.length).toBeGreaterThan(0));
    for (const open of gates) open();
    await screen.findByRole('button', { name: /^Grown film/ });
  });

  it('a reload stays on the kids profile, with no picker', async () => {
    const jar: { value?: string | undefined } = {};
    const memory = memoryStorage();
    await onMia({ jar, memory });
    cleanup();
    const { calls } = setup({ jar, memory });
    await screen.findByRole('button', { name: 'Kids' });
    expect(screen.queryByRole('heading', { name: "Who's watching?" })).toBeNull();
    expect(passwordCalls(calls)).toHaveLength(0);
  });
});
