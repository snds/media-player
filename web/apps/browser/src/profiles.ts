// Who's watching (WEB-036): the rules behind the profile picker, kept apart from the screen so they test
// without a DOM. The look waits for the visual direction (DS-005); the behaviour follows GP-3 in
// experience/01-golden-path-tv.md, adapted for a browser as experience/03-surface-variances.md says: the
// picker shows after sign-in on accounts with more than one profile, and on a shared computer.
import type { Profile } from './server';
import type { StorageLike } from './session';

/** Where the last profile used in this browser is remembered. One entry: the last person to sign in. */
export const LAST_PROFILE_KEY = 'mp-last-profile';

/**
 * The last profile chosen in this browser, so the next sign-in goes straight to it (GP-3: "profile pickers
 * that forget the last user" is what J3 says competitors get wrong). Only IDs and the sign-in name: no
 * token, no password. Nothing is remembered on a shared computer, and sign-out deletes it.
 */
export interface LastProfile {
  /** The sign-in name, lower-cased: the server ignores its case. */
  username: string;
  userId: string;
  profileId: string;
}

/** Sign-in names are compared as the server compares them. */
export function sameName(username: string): string {
  return username.trim().toLowerCase();
}

export class ProfileMemory {
  constructor(private readonly storage: StorageLike | undefined) {}

  private read(): LastProfile | undefined {
    try {
      const raw = this.storage?.getItem(LAST_PROFILE_KEY);
      if (!raw) return undefined;
      const value = JSON.parse(raw) as Partial<LastProfile>;
      if (typeof value.username !== 'string' || typeof value.userId !== 'string' || typeof value.profileId !== 'string') return undefined;
      return { username: value.username, userId: value.userId, profileId: value.profileId };
    } catch {
      // Storage refused, or something else wrote there: then there's nothing to recall.
      return undefined;
    }
  }

  /** The profile this sign-in name chose last time here, if any. */
  recall(username: string): string | undefined {
    const last = this.read();
    return last && last.username === sameName(username) ? last.profileId : undefined;
  }

  /** What's remembered for this account, if anything. */
  recallFor(userId: string): LastProfile | undefined {
    const last = this.read();
    return last?.userId === userId ? last : undefined;
  }

  remember(last: LastProfile): void {
    try {
      this.storage?.setItem(LAST_PROFILE_KEY, JSON.stringify({ ...last, username: sameName(last.username) }));
    } catch {
      // Storage refused: the picker shows again next time, which is safe.
    }
  }

  /**
   * Where leaving a child's profile goes back to (WEB-036): the grown-up profile the child's was entered
   * from. A child's profile is shown no other profile, so this browser keeps the way back: one profile ID
   * per account, never a name. Not written on a shared computer (`remember` isn't called there).
   */
  recallReturn(userId: string): string | undefined {
    try {
      const raw = this.storage?.getItem(RETURN_PROFILE_KEY);
      if (!raw) return undefined;
      const value = JSON.parse(raw) as { userId?: unknown; profileId?: unknown };
      return value.userId === userId && typeof value.profileId === 'string' ? value.profileId : undefined;
    } catch {
      return undefined;
    }
  }

  rememberReturn(userId: string, profileId: string): void {
    try {
      this.storage?.setItem(RETURN_PROFILE_KEY, JSON.stringify({ userId, profileId }));
    } catch {
      // Storage refused: the way back is kept in the tab only.
    }
  }

  forgetReturn(): void {
    try {
      this.storage?.removeItem(RETURN_PROFILE_KEY);
    } catch {
      // Storage refused: then nothing was saved either.
    }
  }

  forget(): void {
    try {
      this.storage?.removeItem(LAST_PROFILE_KEY);
      this.storage?.removeItem(RETURN_PROFILE_KEY);
    } catch {
      // Storage refused: then nothing was saved either.
    }
  }
}

/** Where the way back from a child's profile is remembered: `{ userId, profileId }`, IDs only. */
export const RETURN_PROFILE_KEY = 'mp-return-profile';

/**
 * What moving from `current` to `target` needs, by the server's rules (SRV-037):
 * - `none`: the same profile, a child's profile, or a grown-up's with no PIN.
 * - `enter`: a grown-up's profile with a PIN; that profile's PIN.
 * - `leave`: leaving a child's profile; the child's PIN, whatever the target.
 * - `blocked`: leaving a child's profile that has no PIN, which can't be done this way.
 */
export type PinNeed = 'none' | 'enter' | 'leave' | 'blocked';

export function pinNeeded(current: Pick<Profile, 'id' | 'is_child' | 'has_pin'> | undefined, target: Pick<Profile, 'id' | 'is_child' | 'has_pin'>): PinNeed {
  if (current?.id === target.id) return 'none';
  if (current?.is_child) return current.has_pin ? 'leave' : 'blocked';
  return !target.is_child && target.has_pin ? 'enter' : 'none';
}

/**
 * Whether to ask who's watching after a sign-in. Never with one profile to choose from: that includes a
 * child profile, which the server shows only itself. Always when switching, and on a shared computer,
 * which remembers nobody. Otherwise once, until a choice is remembered.
 */
export function shouldAsk(visible: number, options: { switching: boolean; shared: boolean; remembered: boolean }): boolean {
  if (visible < 2) return false;
  return options.switching || options.shared || !options.remembered;
}

/** Which profile the picker focuses first: the one asked for, if it's there, or else the first. */
export function focusFirst(profiles: readonly Profile[], wanted: readonly (string | undefined)[]): string | undefined {
  for (const id of wanted) if (id && profiles.some((p) => p.id === id)) return id;
  return profiles[0]?.id;
}

/**
 * What a screen reader says for one profile, as GP-3 asks: "Sam, profile, 1 of 4, used last time". A
 * child's says "kids profile", and one that will ask for a PIN says "needs a PIN".
 */
export function profileLabel(profile: Pick<Profile, 'name' | 'is_child'>, index: number, total: number, last: boolean, pin = false): string {
  const kind = profile.is_child ? 'kids profile' : 'profile';
  return [profile.name, kind, ...(pin ? ['needs a PIN'] : []), `${index + 1} of ${total}`, ...(last ? ['used last time'] : [])].join(', ');
}

/**
 * Where an arrow key moves focus in the picker's one row, for a keyboard or a TV remote's D-pad. Left and
 * Up go back, Right and Down go on, Home and End go to the ends. It stops at the ends rather than
 * wrapping, as rows do on TV. Any other key: undefined, so the browser keeps it.
 */
export function nextIndex(key: string, index: number, count: number): number | undefined {
  if (count === 0) return undefined;
  switch (key) {
    case 'ArrowLeft':
    case 'ArrowUp':
      return Math.max(0, index - 1);
    case 'ArrowRight':
    case 'ArrowDown':
      return Math.min(count - 1, index + 1);
    case 'Home':
      return 0;
    case 'End':
      return count - 1;
    default:
      return undefined;
  }
}
