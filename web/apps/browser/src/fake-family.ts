// A stand-in for the server's profile rules (WEB-036, SRV-037), for tests of the app without a server: one
// account with Sam (main), Mia (a child) and, if asked for, Ben (a grown-up). It follows the server's rules
// as `server/crates/auth/src/pins.rs` writes them: leaving a child's profile takes its PIN, a child's
// profile with no PIN can't be left (403 AUTH.FORBIDDEN), entering a grown-up's profile with a PIN takes
// that PIN, wrong PINs answer 403 AUTH.BAD_CREDENTIALS, and five in a row lock it (429 AUTH.LOCKED, with
// Retry-After). Outside a child's hours its content routes answer 403 POLICY.OUTSIDE_TIME_WINDOW. The real
// server is in web/e2e.
import type { components } from '@web/api';
import { accessOnly, discovery, fakeFetch, films, item, json, problem, profile, rails, session } from './fake-server';
import { fakeSettings } from './fake-settings';

type Handler = (request: Request, body: unknown) => Response | Promise<Response>;
type Profile = components['schemas']['Profile'];

export const PASSWORD = 'a passphrase';
/** How long the fake locks a PIN after five wrong, as the server does. */
export const LOCK_SECS = 900;

export const sam = profile('prf_1', 'Sam');
export const mia = profile('prf_kids', 'Mia', true);
export const ben = profile('prf_ben', 'Ben');

/** Synthetic films: one under Mia's ceiling, in her library, and one only grown-ups are shown. */
export const kidsFilm = item({ id: 'itm_kids', library_id: 'lib_kids', title: 'Kids film', sort_title: 'kids film' });
export const grownFilm = item({ id: 'itm_grown', title: 'Grown film', sort_title: 'grown film', content_rating: 'US:R', rating_min_age: 17 });
export const kidsLibrary = { ...films, id: 'lib_kids', name: 'Kids' };

export interface FamilyOptions {
  routes?: Record<string, Handler>;
  /** The browser's cookie, shared between "reloads". */
  jar?: { value?: string | undefined; profileId?: string | undefined };
  /** Each profile's PIN, by profile ID. Changed by the PIN route. */
  pins?: Record<string, string>;
  /** Profiles outside their viewing hours now. */
  outside?: Set<string>;
  /** Mia's viewing hours. */
  windows?: components['schemas']['TimeWindowView'][] | null;
  /** Add Ben, a grown-up. */
  withBen?: boolean;
  /** `server.time_zone`, or undefined for a config this sign-in can't read. */
  timeZone?: string | undefined;
}

export function family(options: FamilyOptions = {}) {
  const jar = options.jar ?? {};
  const pins: Record<string, string> = { ...options.pins };
  const outside = options.outside ?? new Set<string>();
  let windows = options.windows;
  const all = () => [sam, mia, ...(options.withBen ? [ben] : [])].map(view);
  function view(p: Profile): Profile {
    return {
      ...p,
      has_pin: pins[p.id] !== undefined,
      ...(p.is_child && windows !== undefined ? { time_windows: windows } : {}),
    };
  }
  const byId = (id: string) => all().find((p) => p.id === id);
  let next = 1;
  const boundTo = new Map<string, string>();
  const wrong = new Map<string, number>();
  const switches: { from: string; to: string; pin: string | undefined }[] = [];
  const issue = (profileId: string) => {
    const n = next++;
    boundTo.set(`tok-${n}`, profileId);
    jar.value = `mpr_${n}`;
    jar.profileId = profileId;
    return json(200, { ...accessOnly(n), profile_id: profileId });
  };
  const tokenOf = (request: Request) => (request.headers.get('authorization') ?? '').replace('Bearer ', '');
  /** The profile a request's token is on now. */
  const who = (request: Request) => boundTo.get(tokenOf(request)) ?? 'nobody';
  const sessionFor = (id: string) => {
    const p = byId(id) ?? sam;
    return { ...session(id, 'usr_1', p), outside_time_window: outside.has(id), permissions: p.is_child ? ['use_own_session'] : ['use_own_session', 'manage_own_profiles'] };
  };
  const content = (handler: Handler): Handler => (request, body) =>
    outside.has(who(request)) ? problem(403, 'POLICY.OUTSIDE_TIME_WINDOW', 'The profile is outside its time windows') : handler(request, body);

  const server = fakeFetch({
    'POST /api/v1/auth/password': (_request, body) => {
      const { password, profile_id } = body as { password: string; profile_id?: string };
      if (password !== PASSWORD) return problem(401, 'AUTH.BAD_CREDENTIALS', 'Wrong username or password');
      if (profile_id && !byId(profile_id)) return problem(404, 'NOT_FOUND', 'Not found');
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
    'GET /api/v1/auth/session': (request) => json(200, sessionFor(who(request))),
    // A child's profile is shown only itself.
    'GET /api/v1/users/usr_1/profiles': (request) => json(200, { items: byId(who(request))?.is_child ? [byId(who(request))] : all(), next_cursor: null }),
    'GET /api/v1/libraries': content((request) => json(200, { items: [byId(who(request))?.is_child ? kidsLibrary : films], next_cursor: null })),
    'GET /api/v1/home': content((request) => json(200, rails({ recently_added: [byId(who(request))?.is_child ? kidsFilm : grownFilm] }))),
    'PUT /api/v1/auth/session/profile': (request, body) => {
      const token = tokenOf(request);
      const fromId = boundTo.get(token);
      const { profile_id, pin } = body as { profile_id: string; pin?: string };
      const target = byId(profile_id);
      const current = fromId ? byId(fromId) : undefined;
      if (!current) return problem(401, 'AUTH.TOKEN_INVALID', 'Not signed in');
      if (!target) return problem(404, 'NOT_FOUND', 'Not found');
      if (target.id !== current.id) {
        const guard = current.is_child ? current : !target.is_child && target.has_pin ? target : undefined;
        if (current.is_child && !current.has_pin) return problem(403, 'AUTH.FORBIDDEN', "This profile can't be left this way");
        if (guard) {
          const count = wrong.get(guard.id) ?? 0;
          if (count >= 5) {
            const locked = problem(429, 'AUTH.LOCKED', 'Too many wrong PINs');
            locked.headers.set('retry-after', String(LOCK_SECS));
            return locked;
          }
          if (pin !== pins[guard.id]) {
            wrong.set(guard.id, count + 1);
            return problem(403, 'AUTH.BAD_CREDENTIALS', 'Wrong PIN');
          }
        }
        switches.push({ from: current.id, to: target.id, pin });
        boundTo.set(token, target.id);
        jar.profileId = target.id;
      }
      return json(200, sessionFor(target.id));
    },
    'PUT /api/v1/profiles/prf_1/pin': (_r, body) => setPin(sam.id, body),
    'PUT /api/v1/profiles/prf_kids/pin': (_r, body) => setPin(mia.id, body),
    'PUT /api/v1/profiles/prf_kids/time-windows': (_r, body) => {
      windows = (body as { time_windows: typeof windows }).time_windows ?? null;
      return json(200, view(mia));
    },
    'PUT /api/v1/profiles/prf_1/time-windows': () => problem(400, 'REQUEST.INVALID', "Only a child's profile has viewing hours"),
    // Each profile's personal settings (SRV-294), with the child's locked as the server locks them.
    ...fakeSettings(sam.id).routes,
    ...fakeSettings(mia.id, { child: true }).routes,
    ...fakeSettings(ben.id).routes,
    'GET /api/v1/admin/config': () =>
      options.timeZone === undefined
        ? problem(403, 'AUTH.FORBIDDEN', "This account can't do that")
        : json(200, { items: [{ key: 'server.time_zone', value: options.timeZone, is_editable: true, is_secret: false, source: 'admin' }] }),
    ...options.routes,
  });
  function setPin(id: string, body: unknown) {
    const { pin } = body as { pin: string | null };
    if (pin === null) delete pins[id];
    else if (!/^\d{4,8}$/.test(pin)) return problem(400, 'REQUEST.OUT_OF_RANGE', 'A PIN is 4 to 8 digits, 0 to 9.');
    else pins[id] = pin;
    wrong.delete(id);
    return json(200, byId(id));
  }
  return { ...server, jar, who, pins, switches, outside, windows: () => windows };
}
