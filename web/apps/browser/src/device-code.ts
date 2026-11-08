// WEB-039 (code part): the rules of the "Pair a device" page, kept apart from the page so they test without a
// DOM. A TV that can't find the server on its own starts the device code flow (SRV-033, RFC 8628): it shows a
// short code and a web address. The person opens that address on a phone or computer, signs in, types the code,
// sees what is asking, and approves it on one of their profiles or turns it away. The address the server gives
// the TV is `/link`, and the QR code adds `?code=`. A code from the address only fills the field: nothing is
// approved until the person presses Approve (threat model TOK-5).
import { ApiProblem, type ApiClient, type components } from '@web/api';
import { fail } from './server';

export type DeviceCodeDetails = components['schemas']['DeviceCodeDetails'];

/** The permission the server lists for a sign-in that may approve devices for its own profiles (`ApproveDevices`). */
export const APPROVE_PERMISSION = 'approve_devices';
/** The path the server tells a TV to show (`verification_uri`). The web host serves the app's page there. */
export const LINK_PATH = '/link';
/** The letters the server makes codes from: no vowels and no digits, so no words and no 0/O or 1/I mix-ups. */
export const CODE_ALPHABET = 'BCDFGHJKLMNPQRSTVWXZ';
/** How many letters a code has. The TV shows them in two groups of four, as BCDF-GHJK. */
export const CODE_LENGTH = 8;

/** Spaces and every kind of dash a phone keyboard or a paste might put in. None of them are part of a code. */
const SEPARATORS = /[\s\-‐‑‒–—―−_.]/g;

/** A code as typed, in capitals and with the spaces and dashes taken out. It may still be wrong. */
export function normaliseCode(typed: string): string {
  return typed.replace(SEPARATORS, '').toUpperCase();
}

/** A code shown the way the TV shows it, as two groups of four. Anything that isn't a whole code is left as it is. */
export function showCode(code: string): string {
  return code.length === CODE_LENGTH ? `${code.slice(0, CODE_LENGTH / 2)}-${code.slice(CODE_LENGTH / 2)}` : code;
}

export type CodeCheck = { ok: true; code: string } | { ok: false; problem: 'empty' | 'short' | 'long' | 'letters'; wrong: string[] };

/**
 * Whether what was typed can be a code, before asking the server. A wrong code counts against the account and
 * the address (ten and they're locked out for a while), so a typo the page can see is never sent.
 */
export function checkCode(typed: string): CodeCheck {
  const code = normaliseCode(typed);
  if (!code) return { ok: false, problem: 'empty', wrong: [] };
  const wrong = [...new Set([...code].filter((c) => !CODE_ALPHABET.includes(c)))];
  if (wrong.length) return { ok: false, problem: 'letters', wrong };
  if (code.length < CODE_LENGTH) return { ok: false, problem: 'short', wrong: [] };
  if (code.length > CODE_LENGTH) return { ok: false, problem: 'long', wrong: [] };
  return { ok: true, code };
}

/** What the field says when what was typed can't be a code. */
export function sayCodeCheck(check: Extract<CodeCheck, { ok: false }>): string {
  switch (check.problem) {
    case 'empty':
      return 'Type the code shown on the TV.';
    case 'short':
      return `That code is too short. Codes have ${CODE_LENGTH} letters, like BCDF-GHJK.`;
    case 'long':
      return `That code is too long. Codes have ${CODE_LENGTH} letters, like BCDF-GHJK.`;
    case 'letters': {
      const list = check.wrong.map((c) => (/\d/.test(c) ? `the number ${c}` : `“${c}”`)).join(', ');
      return `Codes never use ${list}. They use only these letters: ${CODE_ALPHABET.split('').join(' ')}. Check the code on the TV.`;
    }
  }
}

/** Where the app was opened, as far as this page cares. */
export interface LinkLanding {
  /** The code from `?code=`, normalised, when the address had one. Only fills the field. */
  code: string | undefined;
}

/**
 * Whether the app was opened at the address the TV shows. `/link` with or without a trailing slash; any case
 * for the code. Anything else is the app's normal start.
 */
export function linkLanding(pathname: string, search: string): LinkLanding | undefined {
  if (pathname.replace(/\/+$/, '') !== LINK_PATH) return undefined;
  const raw = new URLSearchParams(search).get('code');
  const code = raw ? normaliseCode(raw) : '';
  return { code: code || undefined };
}

/** What is asking to pair with this code. Counts as a try against the lockout when the code is wrong. */
export async function lookUpCode(client: ApiClient, code: string): Promise<DeviceCodeDetails> {
  const { data, error, response } = await client.POST('/api/v1/device-codes/lookup', { body: { user_code: code } });
  if (!data) return fail(response, error);
  return data;
}

/** Lets the device in, on one profile. It gets its tokens at its next poll. */
export async function approveCode(client: ApiClient, code: string, profileId: string, unattended: boolean): Promise<void> {
  const { error, response } = await client.POST('/api/v1/device-codes/approve', {
    body: { user_code: code, profile_id: profileId, is_unattended: unattended },
  });
  if (!response.ok) fail(response, error);
}

/** Turns the device away. Its polls say so, and it can start again with a new code. */
export async function denyCode(client: ApiClient, code: string): Promise<void> {
  const { error, response } = await client.POST('/api/v1/device-codes/deny', { body: { user_code: code } });
  if (!response.ok) fail(response, error);
}

/**
 * Why a code got no further, as far as the page knows. The server answers 404 for a wrong code, one that ran
 * out and one already used alike, on purpose, so a guesser learns nothing. The page tells them apart only
 * from what it saw itself: `expired` once a looked-up code's time has passed, `used` when a code that looked up
 * fine is gone before its time.
 */
export type CodeTrouble = 'wrong' | 'expired' | 'used' | 'locked' | 'rate-limited' | 'not-allowed' | 'profile' | 'offline' | 'other';

/** Sorts a failed call. `seenUntil` is the looked-up code's `expires_at` in ms, when it had been looked up. */
export function codeTrouble(error: unknown, seenUntil: number | undefined, nowMs: number): CodeTrouble {
  if (!(error instanceof ApiProblem)) return 'offline';
  const code = error.problem?.code;
  if (code === 'REQUEST.RATE_LIMITED') return 'rate-limited';
  if (code === 'AUTH.LOCKED') return 'locked';
  if (code === 'DEVICE.CODE_EXPIRED') return 'expired';
  if (code === 'DEVICE.ACCESS_DENIED') return 'used';
  if (error.status === 429) return 'rate-limited';
  if (error.status === 403) return 'not-allowed';
  if (error.status === 404 || error.status === 400) {
    if (seenUntil === undefined) return 'wrong';
    return nowMs >= seenUntil ? 'expired' : 'used';
  }
  return 'other';
}

/** Plain words for each kind of trouble. `other` says the server's own title. */
export function sayCodeTrouble(trouble: CodeTrouble, error?: unknown): string {
  switch (trouble) {
    case 'wrong':
      return 'No device is waiting with that code. Check it against the TV. If the TV shows a different code now, type that one: codes last 10 minutes and work once.';
    case 'expired':
      return 'That code ran out before it was approved. Ask the TV for a new code, then type that one.';
    case 'used':
      return 'That code was already used: someone approved the device or turned it away. If the TV still asks, ask it for a new code.';
    case 'locked':
      return 'Too many wrong codes were typed. Wait 15 minutes, then try again.';
    case 'rate-limited':
      return 'Too many tries in a short time. Wait a minute, then try again.';
    case 'not-allowed':
      return "This account can't approve devices. Ask the person who runs this server.";
    case 'profile':
      return "The server wouldn't give the device that profile. Choose another one.";
    case 'offline':
      return "Couldn't reach the server. Nothing was changed. Try again.";
    case 'other':
      return error instanceof Error ? error.message : 'Something went wrong. Try again.';
  }
}

/** A profile as the approve form offers it, under its account's name. */
export interface ProfileChoice {
  id: string;
  label: string;
}

/** The approve form's choices: one group per account, and the profile to pick for the person when there's only one. */
export function profileChoices(groups: readonly { account: string; profiles: readonly { id: string; name: string; is_child: boolean }[] }[]): {
  groups: { account: string; choices: ProfileChoice[] }[];
  only: string | undefined;
} {
  const shaped = groups
    .filter((g) => g.profiles.length > 0)
    .map((g) => ({ account: g.account, choices: g.profiles.map((p) => ({ id: p.id, label: p.is_child ? `${p.name} (kids)` : p.name })) }));
  const all = shaped.flatMap((g) => g.choices);
  return { groups: shaped, only: all.length === 1 ? all[0]!.id : undefined };
}
