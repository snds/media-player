// WEB-039 (code part): the rules of "Pair a device", without a DOM.
import { describe, expect, it } from 'vitest';
import { ApiProblem } from '@web/api';
import {
  CODE_ALPHABET,
  CODE_LENGTH,
  checkCode,
  codeTrouble,
  linkLanding,
  normaliseCode,
  profileChoices,
  sayCodeCheck,
  sayCodeTrouble,
  showCode,
  type CodeCheck,
} from './device-code';
import { profile } from './fake-server';

const problem = (status: number, code?: string) => new ApiProblem(status, code ? { type: 'about:blank', title: 'The server said no.', status, code, correlation_id: 'req_1', retryable: false } : undefined);
const failed = (check: CodeCheck) => {
  if (check.ok) throw new Error('expected a problem');
  return check;
};

describe('the code alphabet', () => {
  it("is the server's own: 20 consonants, no vowels, no digits, 8 letters", () => {
    // server/crates/auth/src/secret.rs: USER_CODE_ALPHABET and USER_CODE_LENGTH.
    expect(CODE_ALPHABET).toBe('BCDFGHJKLMNPQRSTVWXZ');
    expect(CODE_LENGTH).toBe(8);
  });
});

describe('normalising a typed code', () => {
  it('ignores case, spaces and every kind of dash', () => {
    for (const typed of ['bcdf-ghjk', 'BCDF GHJK', ' bcdfghjk ', 'Bcdf–Ghjk', 'bcdf — ghjk', 'b c d f g h j k', 'BCDF‑GHJK', 'bcdf\tghjk', 'BCDF_GHJK']) {
      expect(normaliseCode(typed)).toBe('BCDFGHJK');
    }
  });

  it('keeps anything else, so the check can say what is wrong', () => {
    expect(normaliseCode('bcdf-ghj0')).toBe('BCDFGHJ0');
  });

  it('shows a whole code as the TV does, in two groups of four, and leaves anything else alone', () => {
    expect(showCode('BCDFGHJK')).toBe('BCDF-GHJK');
    expect(showCode('BCD')).toBe('BCD');
  });
});

describe('checking a code before it is sent', () => {
  it('passes a whole code typed any way', () => {
    expect(checkCode('mnpq rstv')).toEqual({ ok: true, code: 'MNPQRSTV' });
  });

  it('stops an empty, short or long code, and says how long codes are', () => {
    expect(sayCodeCheck(failed(checkCode('  - ')))).toBe('Type the code shown on the TV.');
    expect(sayCodeCheck(failed(checkCode('bcdf-ghj')))).toBe('That code is too short. Codes have 8 letters, like BCDF-GHJK.');
    expect(sayCodeCheck(failed(checkCode('bcdf-ghjkl')))).toBe('That code is too long. Codes have 8 letters, like BCDF-GHJK.');
  });

  it('names letters and numbers codes never use, once each, and lists the ones they do', () => {
    const check = failed(checkCode('B0DA-GHA1'));
    expect(check.problem).toBe('letters');
    expect(check.wrong).toEqual(['0', 'A', '1']);
    expect(sayCodeCheck(check)).toBe(
      'Codes never use the number 0, “A”, the number 1. They use only these letters: B C D F G H J K L M N P Q R S T V W X Z. Check the code on the TV.',
    );
  });
});

describe('the address a TV shows', () => {
  it('lands on the page at /link, with or without a slash, and with no code', () => {
    expect(linkLanding('/link', '')).toEqual({ code: undefined });
    expect(linkLanding('/link/', '?code=')).toEqual({ code: undefined });
  });

  it("takes the code from ?code=, normalised, as RFC 8628's verification_uri_complete gives it", () => {
    expect(linkLanding('/link', '?code=BCDF-GHJK')).toEqual({ code: 'BCDFGHJK' });
    expect(linkLanding('/link', '?code=bcdf%20ghjk')).toEqual({ code: 'BCDFGHJK' });
  });

  it('is not the page anywhere else', () => {
    expect(linkLanding('/', '?code=BCDF-GHJK')).toBeUndefined();
    expect(linkLanding('/linked', '')).toBeUndefined();
    expect(linkLanding('/api/link', '')).toBeUndefined();
  });
});

describe('what a failed call is said as', () => {
  const now = Date.parse('2026-11-08T12:00:00Z');
  const later = now + 60_000;

  it('a 404 for a code never seen is a wrong code', () => {
    expect(codeTrouble(problem(404, 'REQUEST.NOT_FOUND'), undefined, now)).toBe('wrong');
  });

  it('a 404 for a code seen, after its time, ran out; before its time, it was used', () => {
    expect(codeTrouble(problem(404, 'REQUEST.NOT_FOUND'), now, later)).toBe('expired');
    expect(codeTrouble(problem(404, 'REQUEST.NOT_FOUND'), later, now)).toBe('used');
  });

  it("the server's rate limit and lockout are told apart, by code first", () => {
    expect(codeTrouble(problem(429, 'REQUEST.RATE_LIMITED'), undefined, now)).toBe('rate-limited');
    expect(codeTrouble(problem(429, 'AUTH.LOCKED'), undefined, now)).toBe('locked');
    expect(codeTrouble(problem(429), undefined, now)).toBe('rate-limited');
  });

  it('a 403 is not allowed, and no answer at all is offline', () => {
    expect(codeTrouble(problem(403, 'AUTH.FORBIDDEN'), undefined, now)).toBe('not-allowed');
    expect(codeTrouble(new TypeError('fetch failed'), undefined, now)).toBe('offline');
  });

  it('says each in plain words', () => {
    expect(sayCodeTrouble('wrong')).toMatch(/^No device is waiting with that code\. Check it against the TV\./);
    expect(sayCodeTrouble('expired')).toBe('That code ran out before it was approved. Ask the TV for a new code, then type that one.');
    expect(sayCodeTrouble('used')).toMatch(/^That code was already used: someone approved the device or turned it away\./);
    expect(sayCodeTrouble('rate-limited')).toBe('Too many tries in a short time. Wait a minute, then try again.');
    expect(sayCodeTrouble('locked')).toBe('Too many wrong codes were typed. Wait 15 minutes, then try again.');
    expect(sayCodeTrouble('not-allowed')).toBe("This account can't approve devices. Ask the person who runs this server.");
    expect(sayCodeTrouble('offline')).toBe("Couldn't reach the server. Nothing was changed. Try again.");
    expect(sayCodeTrouble('other', problem(500, 'SERVER.INTERNAL'))).toBe('The server said no.');
  });
});

describe('the profiles offered', () => {
  it('groups them by account, marks kids profiles, and leaves out accounts with none', () => {
    const shaped = profileChoices([
      { account: 'Your profiles', profiles: [profile('prf_1', 'Sam'), profile('prf_k', 'Little one', true)] },
      { account: 'Alex', profiles: [] },
    ]);
    expect(shaped.groups).toEqual([
      {
        account: 'Your profiles',
        choices: [
          { id: 'prf_1', label: 'Sam' },
          { id: 'prf_k', label: 'Little one (kids)' },
        ],
      },
    ]);
    // More than one: the person chooses; nothing is picked for them.
    expect(shaped.only).toBeUndefined();
  });

  it('picks the only profile there is', () => {
    expect(profileChoices([{ account: 'Your profiles', profiles: [profile('prf_1', 'Sam')] }]).only).toBe('prf_1');
  });
});
