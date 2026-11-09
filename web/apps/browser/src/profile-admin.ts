// Profiles and PINs (WEB-036, SRV-037): the server calls behind the screen where a grown-up sets a profile's
// PIN and a child's viewing hours. Loaded with that screen only.
import type { ApiClient } from '@web/api';
import { fail, listProfiles, type Profile } from './server';
import type { TimeWindow } from './viewing-hours';

/** The permission to manage one's own account's profiles (and a child account's, for its parent). */
export const MANAGE_OWN_PROFILES = 'manage_own_profiles';
/** The permission to manage other accounts, whose profiles an admin may then set PINs and hours on. */
export const MANAGE_USERS = 'manage_users';

/** One account and the profiles this sign-in may manage on it. */
export interface ManagedAccount {
  userId: string;
  /** The account's name to show, or undefined for one's own. */
  name: string | undefined;
  profiles: Profile[];
}

/**
 * The profiles this sign-in may set PINs and hours on: its own account's first, then, for an admin, every
 * other account's. An account whose profiles can't be read is left out: the server decides.
 */
export async function managedAccounts(client: ApiClient, userId: string, permissions: readonly string[]): Promise<ManagedAccount[]> {
  const accounts: ManagedAccount[] = [{ userId, name: undefined, profiles: await listProfiles(client, userId) }];
  if (!permissions.includes(MANAGE_USERS)) return accounts;
  let cursor: string | undefined;
  for (;;) {
    const { data, error, response } = await client.GET('/api/v1/users', { params: { query: { limit: 200, ...(cursor ? { cursor } : {}) } } });
    if (!data) return fail(response, error);
    for (const user of data.items) {
      if (user.id === userId) continue;
      try {
        accounts.push({ userId: user.id, name: user.display_name || user.username, profiles: await listProfiles(client, user.id) });
      } catch {
        // Not this sign-in's to manage after all.
      }
    }
    if (!data.next_cursor) return accounts;
    cursor = data.next_cursor;
  }
}

/**
 * `server.time_zone`, the zone viewing hours are read in: an IANA name, or `''` for the server computer's
 * own. Undefined when this sign-in can't read the server's settings (a parent who isn't an admin).
 */
export async function serverTimeZone(client: ApiClient): Promise<string | undefined> {
  try {
    const { data } = await client.GET('/api/v1/admin/config');
    const value = data?.items.find((s) => s.key === 'server.time_zone')?.value;
    return typeof value === 'string' ? value : undefined;
  } catch {
    return undefined;
  }
}

/** Sets a profile's PIN, or takes it away with `null`. The server keeps only a hash. */
export async function setPin(client: ApiClient, profileId: string, pin: string | null): Promise<Profile> {
  const { data, error, response } = await client.PUT('/api/v1/profiles/{profile_id}/pin', {
    params: { path: { profile_id: profileId } },
    body: { pin },
  });
  if (data) return data;
  return fail(response, error);
}

/** Sets a child's profile's viewing hours: `null` is no limit, `[]` is never. */
export async function setHours(client: ApiClient, profileId: string, windows: TimeWindow[] | null): Promise<Profile> {
  const { data, error, response } = await client.PUT('/api/v1/profiles/{profile_id}/time-windows', {
    params: { path: { profile_id: profileId } },
    body: { time_windows: windows },
  });
  if (data) return data;
  return fail(response, error);
}
