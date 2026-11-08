// WEB-039 (LAN part): the rules of "Devices asking to join", without a DOM.
import { describe, expect, it } from 'vitest';
import { ApiProblem, createApiClient } from '@web/api';
import { fakeFetch, json, pairingRequest as request, profile, session } from './fake-server';
import {
  adviceLine,
  ago,
  bindableProfiles,
  expiresIn,
  mayBindTo,
  nextExpiry,
  platformName,
  queueLine,
  readQueue,
  sameNameWarning,
  sayPairingError,
  stillWaiting,
} from './pairing';

const NOW = Date.parse('2026-11-08T12:00:00Z');

const problemOf = (status: number, code: string, title = 'A title') => new ApiProblem(status, { type: 'x', status, code, title } as ApiProblem['problem']);

describe('times', () => {
  it('says how long ago a device asked', () => {
    expect(ago('2026-11-08T11:59:30Z', NOW)).toBe('just now');
    expect(ago('2026-11-08T11:58:00Z', NOW)).toBe('2 min ago');
    expect(ago('2026-11-08T10:55:00Z', NOW)).toBe('1 h 5 min ago');
    expect(ago('2026-11-08T10:00:00Z', NOW)).toBe('2 h ago');
    expect(ago('not a time', NOW)).toBe('at an unknown time');
  });

  it('says when a request runs out, rounding up so it never says 0', () => {
    expect(expiresIn('2026-11-08T12:08:00Z', NOW)).toBe('in 8 min');
    expect(expiresIn('2026-11-08T12:07:30Z', NOW)).toBe('in 8 min');
    expect(expiresIn('2026-11-08T12:00:59Z', NOW)).toBe('in under a minute');
  });

  it('drops requests whose expires_at has come, and finds the next one to run out', () => {
    const a = request({ id: 'a', expires_at: '2026-11-08T12:00:00Z' });
    const b = request({ id: 'b', expires_at: '2026-11-08T12:05:00Z' });
    const c = request({ id: 'c', expires_at: '2026-11-08T12:00:00.001Z' });
    expect(stillWaiting([a, b, c], NOW).map((r) => r.id)).toEqual(['b', 'c']);
    expect(nextExpiry([b, c])).toBe(NOW + 1);
    expect(nextExpiry([])).toBeUndefined();
  });
});

describe('warnings', () => {
  it('warns when any other device or request uses the same name (the server counts the others)', () => {
    expect(sameNameWarning(request({ same_name_count: 0 }))).toBeUndefined();
    expect(sameNameWarning(request({ same_name_count: 1 }))).toBe(
      'Another device already uses the name “Living Room TV”. One of them may be pretending to be yours. Approve only if the code on the TV matches.',
    );
    expect(sameNameWarning(request({ same_name_count: 3 }))).toMatch(/^3 other devices already use the name “Living Room TV”\./);
  });

  it("words the server's advice plainly, and an advice code it doesn't know yet carefully", () => {
    expect(adviceLine('DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE')).toBe('Only approve a device you can see in front of you, showing this code.');
    expect(adviceLine('DEVICE.SOMETHING_NEW')).toMatch(/^Check the device in front of you before you approve it\./);
  });

  it('names platforms it knows, and shows any other as the device said it', () => {
    expect(platformName('tvos')).toBe('Apple TV');
    expect(platformName('TIZEN')).toBe('Samsung TV (Tizen)');
    expect(platformName('toaster')).toBe('toaster');
  });

  it('counts the queue in a sentence', () => {
    expect(queueLine(0)).toBe('No devices are asking to join.');
    expect(queueLine(1)).toBe('1 device is asking to join.');
    expect(queueLine(4)).toBe('4 devices are asking to join.');
  });
});

describe('errors in plain words', () => {
  it.each([
    ['DEVICE.CODE_EXPIRED', 'That request ran out before it was answered. The device can ask again.'],
    ['DEVICE.ACCESS_DENIED', 'That device was already turned away.'],
    ['DEVICE.TOO_MANY_PENDING', 'Too many devices are waiting already. Answer or wait for some of them, then ask the device to try again.'],
    ['DEVICE.LAN_PAIRING_UNAVAILABLE', "The server isn't taking requests from the local network now. Pair the device with a typed code instead."],
    ['DEVICE.AUTHORIZATION_PENDING', 'That request is still waiting. Try again in a moment.'],
    ['REQUEST.RATE_LIMITED', 'Too many answers in a short time. Wait a minute, then try again.'],
  ])('%s', (code, words) => {
    expect(sayPairingError(problemOf(400, code), 'approve')).toBe(words);
  });

  it('a 404 is a request no longer waiting, and anything else is the server’s own title', () => {
    expect(sayPairingError(problemOf(404, 'REQUEST.NOT_FOUND'), 'deny')).toBe('That request is no longer waiting. It may have run out, or someone else answered it.');
    expect(sayPairingError(problemOf(500, 'SERVER.INTERNAL', 'Something broke'), 'deny')).toBe('Something broke');
    expect(sayPairingError(new TypeError('fetch failed'), 'deny')).toBe("Couldn't reach the server. Nothing was changed. Try again.");
  });
});

describe('reading the queue', () => {
  it('reads every page, passing each next_cursor back', async () => {
    const server = fakeFetch({
      'GET /api/v1/pairing-requests': (r) =>
        new URL(r.url).searchParams.get('cursor') === 'c2'
          ? json(200, { items: [request({ id: 'pair_2' })], next_cursor: null })
          : json(200, { items: [request()], next_cursor: 'c2' }),
    });
    const client = createApiClient({ baseUrl: 'http://s', fetch: server.fetch, accessToken: () => 't' });
    expect((await readQueue(client)).map((r) => r.id)).toEqual(['pair_1', 'pair_2']);
    expect(server.calls.map((c) => c.path)).toEqual(['/api/v1/pairing-requests?limit=50', '/api/v1/pairing-requests?limit=50&cursor=c2']);
  });
});

describe('the profiles an approval may give', () => {
  it('follows the server: the owner may bind anyone but an owner, an admin anyone below admin, nobody an automation account', () => {
    expect(mayBindTo('owner', 'admin')).toBe(true);
    expect(mayBindTo('owner', 'owner')).toBe(false);
    expect(mayBindTo('owner', 'automation')).toBe(false);
    expect(mayBindTo('admin', 'member')).toBe(true);
    expect(mayBindTo('admin', 'child')).toBe(true);
    expect(mayBindTo('admin', 'admin')).toBe(false);
    expect(mayBindTo('member', 'member')).toBe(false);
  });

  it("without the right to list accounts: the admin's own profiles only, and no accounts read", async () => {
    const server = fakeFetch({
      'GET /api/v1/auth/session': () => json(200, { ...session(), permissions: ['manage_devices'] }),
      'GET /api/v1/users/usr_1/profiles': () => json(200, { items: [profile(), profile('prf_k', 'Kids', true)], next_cursor: null }),
    });
    const client = createApiClient({ baseUrl: 'http://s', fetch: server.fetch, accessToken: () => 't' });
    const groups = await bindableProfiles(client);
    expect(groups.map((g) => [g.account, g.profiles.map((p) => p.name)])).toEqual([['Your profiles', ['Sam', 'Kids']]]);
    expect(server.calls.some((c) => c.path.startsWith('/api/v1/users?'))).toBe(false);
  });
});
