// WEB-039 (LAN part): the rules of the "Devices asking to join" screen, kept apart from the screen so they test
// without a DOM. A TV on the local network asks to pair with no code typed (SRV-039, API style guide §17), and
// waits in a queue that only accounts managing every device may read and answer. Everything a request says
// about itself (its name, kind and model) is the device's own claim, so the screen shows it as text only, and
// shows the short code the TV shows, for the admin to check they match (threat model INV-9).
import { ApiProblem, type ApiClient, type components } from '@web/api';
import { fail, listProfiles, type Profile } from './server';

export type PairingRequest = components['schemas']['PairingRequest'];
type User = components['schemas']['User'];
type Role = components['schemas']['UserRole'];

/** The permission the server lists for a sign-in that may read and answer the queue (`ManageDevices`). */
export const PAIRING_PERMISSION = 'manage_devices';
/** The permission that lets a sign-in list other accounts, so their profiles can be offered too. */
const MANAGE_USERS = 'manage_users';
/** Items per page when reading the queue. The server holds at most 20, but the list is paged like any other. */
export const QUEUE_PAGE = 50;
/** How often "asked 3 min ago" and "runs out in 7 min" are worked out again while the screen is open. */
export const PAIRING_TICK_MS = 30_000;

/** Every request waiting now, page by page, oldest first. */
export async function readQueue(client: ApiClient): Promise<PairingRequest[]> {
  const all: PairingRequest[] = [];
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/pairing-requests', {
      params: { query: { limit: QUEUE_PAGE, ...(cursor ? { cursor } : {}) } },
    });
    if (!data) return fail(response, error);
    all.push(...data.items);
    if (!data.next_cursor) return all;
    cursor = data.next_cursor;
  }
}

/** Lets a waiting device in, on one profile. It gets its tokens at its next poll. */
export async function approveRequest(client: ApiClient, requestId: string, profileId: string, unattended: boolean): Promise<void> {
  const { error, response } = await client.POST('/api/v1/pairing-requests/{request_id}/approve', {
    params: { path: { request_id: requestId } },
    body: { profile_id: profileId, is_unattended: unattended },
  });
  if (!response.ok) fail(response, error);
}

/** Turns a waiting device away. It gets nothing, and can ask again. */
export async function denyRequest(client: ApiClient, requestId: string): Promise<void> {
  const { error, response } = await client.POST('/api/v1/pairing-requests/{request_id}/deny', {
    params: { path: { request_id: requestId } },
  });
  if (!response.ok) fail(response, error);
}

/** The requests that haven't run out at `nowMs`. Running out sends no event, so the screen drops them itself. */
export function stillWaiting(requests: readonly PairingRequest[], nowMs: number): PairingRequest[] {
  return requests.filter((r) => {
    const at = Date.parse(r.expires_at);
    return Number.isNaN(at) || at > nowMs;
  });
}

/** When the next of these runs out, or undefined when none has a time. */
export function nextExpiry(requests: readonly PairingRequest[]): number | undefined {
  const times = requests.map((r) => Date.parse(r.expires_at)).filter((t) => !Number.isNaN(t));
  return times.length ? Math.min(...times) : undefined;
}

/** "just now", "1 min ago", "12 min ago", "1 h 5 min ago". */
export function ago(atIso: string, nowMs: number): string {
  const at = Date.parse(atIso);
  if (Number.isNaN(at)) return 'at an unknown time';
  const minutes = Math.floor(Math.max(0, nowMs - at) / 60_000);
  if (minutes < 1) return 'just now';
  if (minutes < 60) return `${minutes} min ago`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? `${h} h ${m} min ago` : `${h} h ago`;
}

/** "in under a minute", "in 7 min". Requests last 10 minutes, so hours never come up, but they read right. */
export function expiresIn(atIso: string, nowMs: number): string {
  const at = Date.parse(atIso);
  if (Number.isNaN(at)) return 'at an unknown time';
  const minutes = Math.ceil(Math.max(0, at - nowMs) / 60_000);
  if (at - nowMs < 60_000) return 'in under a minute';
  if (minutes < 60) return `in ${minutes} min`;
  const h = Math.floor(minutes / 60);
  const m = minutes % 60;
  return m ? `in ${h} h ${m} min` : `in ${h} h`;
}

/** What the platform code a device sends means, in words. Anything else is shown as the device said it. */
const PLATFORMS: Record<string, string> = {
  tvos: 'Apple TV',
  androidtv: 'Android TV',
  webos: 'LG TV (webOS)',
  tizen: 'Samsung TV (Tizen)',
  vega: 'Fire TV (Vega OS)',
  ios: 'iPhone or iPad',
  android: 'Android phone or tablet',
  web: 'Web browser',
};

export function platformName(platform: string): string {
  return PLATFORMS[platform.toLowerCase()] ?? platform;
}

/**
 * What the screen says about a request beyond its facts, for the admin to read before approving. The advice
 * comes from the server's `advice_code`; a code this app doesn't know yet still gets a careful line.
 */
export function adviceLine(code: string): string {
  switch (code) {
    case 'DEVICE.ONLY_APPROVE_WHAT_YOU_CAN_SEE':
      return 'Only approve a device you can see in front of you, showing this code.';
    default:
      return "Check the device in front of you before you approve it. Anything on the local network can ask, and it can call itself anything.";
  }
}

/**
 * A warning when other devices or waiting requests use the same name (`same_name_count` counts the others,
 * so any number above 0). Undefined when there's nothing to warn about.
 */
export function sameNameWarning(request: Pick<PairingRequest, 'device_name' | 'same_name_count'>): string | undefined {
  const n = request.same_name_count;
  if (!(n > 0)) return undefined;
  const others = n === 1 ? 'Another device already uses' : `${n} other devices already use`;
  return `${others} the name “${request.device_name}”. One of them may be pretending to be yours. Approve only if the code on the TV matches.`;
}

/** Plain words for a problem the queue's routes answer with. Anything not listed says the server's own title. */
export function sayPairingError(error: unknown, action: 'read' | 'approve' | 'deny'): string {
  if (!(error instanceof ApiProblem)) {
    return action === 'read' ? "Couldn't reach the server to read the list." : "Couldn't reach the server. Nothing was changed. Try again.";
  }
  switch (error.problem?.code) {
    case 'DEVICE.CODE_EXPIRED':
      return 'That request ran out before it was answered. The device can ask again.';
    case 'DEVICE.ACCESS_DENIED':
      return 'That device was already turned away.';
    case 'DEVICE.TOO_MANY_PENDING':
      return 'Too many devices are waiting already. Answer or wait for some of them, then ask the device to try again.';
    case 'DEVICE.LAN_PAIRING_UNAVAILABLE':
      return "The server isn't taking requests from the local network now. Pair the device with a typed code instead.";
    case 'DEVICE.AUTHORIZATION_PENDING':
    case 'DEVICE.SLOW_DOWN':
      return 'That request is still waiting. Try again in a moment.';
    case 'REQUEST.RATE_LIMITED':
      return 'Too many answers in a short time. Wait a minute, then try again.';
  }
  if (error.status === 404) {
    return action === 'read'
      ? "The server doesn't have a pairing queue. It may be an older version."
      : 'That request is no longer waiting. It may have run out, or someone else answered it.';
  }
  if (error.status === 429) return 'Too many answers in a short time. Wait a minute, then try again.';
  return error.message;
}

/** The profiles an approval may bind, grouped by account, as the approve form lists them. */
export interface ProfileGroup {
  /** The account's name to show, such as "Your profiles" or "Alex". */
  account: string;
  userId: string;
  profiles: Profile[];
}

/**
 * Whether a caller with this role may bind a device to a profile of an account with that role: the server's
 * rule (`may_bind`), so the form doesn't offer what it would refuse. The owner may for anyone but another
 * owner; an admin for anyone below admin. Never an automation account.
 */
export function mayBindTo(callerRole: Role, target: Role): boolean {
  if (target === 'automation') return false;
  if (callerRole === 'owner') return target !== 'owner';
  if (callerRole === 'admin') return target !== 'owner' && target !== 'admin';
  return false;
}

/** Every page of the accounts list. */
async function allUsers(client: ApiClient): Promise<User[]> {
  const users: User[] = [];
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/users', { params: { query: { limit: 200, ...(cursor ? { cursor } : {}) } } });
    if (!data) return fail(response, error);
    users.push(...data.items);
    if (!data.next_cursor) return users;
    cursor = data.next_cursor;
  }
}

/**
 * The household profiles this admin may give a device: their own first, then, when the server lets them
 * list accounts, the profiles of each account they may bind to. An account whose profiles can't be read is
 * left out rather than failing the form.
 */
export async function bindableProfiles(client: ApiClient): Promise<ProfileGroup[]> {
  const session = await client.GET('/api/v1/auth/session');
  if (!session.data) return fail(session.response, session.error);
  const me = session.data;
  const groups: ProfileGroup[] = [{ account: 'Your profiles', userId: me.user_id, profiles: await listProfiles(client, me.user_id) }];
  if (!me.permissions.includes(MANAGE_USERS)) return groups;
  let users: User[];
  try {
    users = await allUsers(client);
  } catch {
    return groups;
  }
  const others = users.filter((u) => u.id !== me.user_id && !u.is_disabled && mayBindTo(me.effective_role, u.role));
  const read = await Promise.all(
    others.map(async (u): Promise<ProfileGroup | undefined> => {
      try {
        const profiles = await listProfiles(client, u.id);
        return profiles.length ? { account: u.display_name || u.username, userId: u.id, profiles } : undefined;
      } catch {
        return undefined;
      }
    }),
  );
  return [...groups, ...read.filter((g): g is ProfileGroup => g !== undefined)];
}

/** How the screen's polite status line counts the queue. */
export function queueLine(count: number): string {
  if (count === 0) return 'No devices are asking to join.';
  return count === 1 ? '1 device is asking to join.' : `${count} devices are asking to join.`;
}
