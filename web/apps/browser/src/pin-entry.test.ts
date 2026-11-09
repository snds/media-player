import { describe, expect, it } from 'vitest';
import { createApiClient } from '@web/api';
import { fakeFetch, json, problem, profile, session } from './fake-server';
import { busyMessage, checkPin, cleanPin, clockTime, digitsEntered, lockedMessage, pinWords, WRONG_PIN } from './pin-entry';
import { isOutsideHours, switchProfile } from './server';
import { ApiProblem } from '@web/api';

describe('the PIN field keeps digits only', () => {
  it('drops letters, spaces and anything else, and stops at eight digits', () => {
    expect(cleanPin('4a0 7-1')).toBe('4071');
    expect(cleanPin('١٢٣')).toBe('');
    expect(cleanPin('123456789012')).toBe('12345678');
  });

  it('checks the length before sending, so a short PIN never counts toward the lockout', () => {
    expect(checkPin('')).toBe('Enter the PIN.');
    expect(checkPin('123')).toBe('A PIN is 4 to 8 digits.');
    expect(checkPin('123456789')).toBe('A PIN is 4 to 8 digits.');
    expect(checkPin('12ab')).toBe('A PIN is 4 to 8 digits.');
    expect(checkPin('4071')).toBeUndefined();
    expect(checkPin('12345678')).toBeUndefined();
  });
});

describe('what a screen reader hears', () => {
  it('counts digits and never says them (GP-3)', () => {
    expect(digitsEntered(0)).toBe('No digits entered');
    expect(digitsEntered(1)).toBe('1 digit entered');
    expect(digitsEntered(4)).toBe('4 digits entered');
    for (let n = 0; n <= 8; n++) expect(digitsEntered(n)).not.toMatch(/[0-9]{2,}|digit [0-9]/);
  });

  it("names whose PIN it is and why: a child's to leave, a grown-up's to go in", () => {
    expect(pinWords('leave', 'Mia')).toEqual({ title: "Enter Mia's PIN", body: "Leaving Mia's profile needs its PIN. Ask a grown-up if you don't know it." });
    expect(pinWords('enter', 'Ben').title).toBe("Enter Ben's PIN");
    expect(WRONG_PIN).toBe("That PIN didn't match. Try again.");
  });
});

describe('the lockout in plain words', () => {
  const now = Date.UTC(2026, 10, 8, 12, 0, 0);
  const utc = (ms: number) => clockTime(ms, 'en-GB', 'UTC');

  it('says why, that even the right PIN waits, and when the lock ends, from Retry-After', () => {
    expect(lockedMessage('Mia', now + 900_000, now, utc)).toBe(
      "Too many wrong PINs, so Mia's PIN is locked for now. Even the right PIN won't work until the lock ends. Try again in 15 minutes, at 12:15.",
    );
    expect(lockedMessage('Mia', now + 30_000, now, utc)).toMatch(/Try again in 1 minute, at 12:00\.$/);
  });

  it("says so when the server doesn't say when", () => {
    expect(lockedMessage('Mia', undefined, now)).toMatch(/Try again later\.$/);
  });

  it("tells the server's own rate limit apart", () => {
    expect(busyMessage(now + 5_000, now)).toBe('Too many tries from here just now. Try again in 5 seconds.');
    expect(busyMessage(now + 120_000, now)).toBe('Too many tries from here just now. Try again in 2 minutes.');
    expect(busyMessage(undefined, now)).toMatch(/Wait a little/);
  });
});

describe('switchProfile: the server rules as outcomes (SRV-037)', () => {
  const client = (response: () => Response) =>
    createApiClient({ baseUrl: 'http://127.0.0.1:8096', fetch: fakeFetch({ 'PUT /api/v1/auth/session/profile': response }).fetch });

  it('a right PIN moves the device and answers with the new profile', async () => {
    const mia = profile('prf_kids', 'Mia', true);
    expect(await switchProfile(client(() => json(200, session('prf_kids', 'usr_1', mia))), 'prf_kids')).toEqual({ ok: true, profile: mia });
  });

  it('403 AUTH.BAD_CREDENTIALS is a wrong PIN; 403 AUTH.FORBIDDEN a child profile with no PIN; 404 a profile gone', async () => {
    expect(await switchProfile(client(() => problem(403, 'AUTH.BAD_CREDENTIALS', 'Wrong')), 'prf_1', '1111')).toEqual({ ok: false, why: 'wrong' });
    expect(await switchProfile(client(() => problem(403, 'AUTH.FORBIDDEN', 'No')), 'prf_1')).toEqual({ ok: false, why: 'blocked' });
    expect(await switchProfile(client(() => problem(404, 'NOT_FOUND', 'Gone')), 'prf_1')).toEqual({ ok: false, why: 'gone' });
  });

  it("429 AUTH.LOCKED is the lock, with Retry-After when it's sent; REQUEST.RATE_LIMITED is the server being busy", async () => {
    const locked = () => {
      const r = problem(429, 'AUTH.LOCKED', 'Locked');
      r.headers.set('retry-after', '900');
      return r;
    };
    expect(await switchProfile(client(locked), 'prf_1', '4071')).toEqual({ ok: false, why: 'locked', retryAfterSecs: 900 });
    expect(await switchProfile(client(() => problem(429, 'AUTH.LOCKED', 'Locked')), 'prf_1', '4071')).toEqual({ ok: false, why: 'locked', retryAfterSecs: undefined });
    expect(await switchProfile(client(() => problem(429, 'REQUEST.RATE_LIMITED', 'Slow')), 'prf_1')).toEqual({ ok: false, why: 'busy', retryAfterSecs: undefined });
  });

  it('sends the PIN only when there is one, and throws anything else', async () => {
    const f = fakeFetch({ 'PUT /api/v1/auth/session/profile': () => problem(500, 'INTERNAL', 'Broken') });
    const c = createApiClient({ baseUrl: 'http://127.0.0.1:8096', fetch: f.fetch });
    await expect(switchProfile(c, 'prf_1')).rejects.toBeInstanceOf(ApiProblem);
    await expect(switchProfile(c, 'prf_1', '4071')).rejects.toBeInstanceOf(ApiProblem);
    expect(f.calls.map((call) => call.body)).toEqual([{ profile_id: 'prf_1' }, { profile_id: 'prf_1', pin: '4071' }]);
  });

  it('knows POLICY.OUTSIDE_TIME_WINDOW from any other refusal', () => {
    expect(isOutsideHours(new ApiProblem(403, { code: 'POLICY.OUTSIDE_TIME_WINDOW' } as never))).toBe(true);
    expect(isOutsideHours(new ApiProblem(403, { code: 'AUTH.FORBIDDEN' } as never))).toBe(false);
    expect(isOutsideHours(new Error('x'))).toBe(false);
  });
});
