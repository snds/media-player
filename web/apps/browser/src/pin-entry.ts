// PIN entry (WEB-036, SRV-037): the rules behind the PIN dialog and the PIN field on Profiles and PINs,
// kept apart from the screens so they test without a DOM. Loaded with those screens, not in the first
// download. The words follow GP-3 (experience/01-golden-path-tv.md): "That PIN didn't match.", and digits
// are announced as a count, never the digits themselves.

/** The fewest and most digits in a PIN, as the server checks them (`server/crates/auth/src/pins.rs`). */
export const MIN_PIN_DIGITS = 4;
export const MAX_PIN_DIGITS = 8;

/** What the field keeps of what was typed or pasted: digits only, at most eight. */
export function cleanPin(raw: string): string {
  return raw.replace(/\D/g, '').slice(0, MAX_PIN_DIGITS);
}

/** What's wrong with a PIN before it's sent, or undefined. A short one never counts toward the lockout. */
export function checkPin(pin: string): string | undefined {
  if (pin.length === 0) return 'Enter the PIN.';
  if (!/^\d+$/.test(pin) || pin.length < MIN_PIN_DIGITS || pin.length > MAX_PIN_DIGITS) {
    return `A PIN is ${MIN_PIN_DIGITS} to ${MAX_PIN_DIGITS} digits.`;
  }
  return undefined;
}

/** What a screen reader hears as digits go in: how many, never which (GP-3). */
export function digitsEntered(count: number): string {
  if (count === 0) return 'No digits entered';
  return count === 1 ? '1 digit entered' : `${count} digits entered`;
}

/** The words for a PIN that didn't match. */
export const WRONG_PIN = "That PIN didn't match. Try again.";

/** A clock time in the person's own way of writing it, such as 12:15 or 12:15 PM. */
export function clockTime(ms: number, locale?: string, timeZone?: string): string {
  return new Intl.DateTimeFormat(locale, { hour: 'numeric', minute: '2-digit', ...(timeZone ? { timeZone } : {}) }).format(new Date(ms));
}

/**
 * The lockout in plain words (SRV-037: too many wrong PINs lock the profile's PIN for 15 minutes, even the
 * right one). `untilMs` is when it ends, from the server's `Retry-After`; without it the words say so.
 */
export function lockedMessage(name: string, untilMs: number | undefined, nowMs: number, time: (ms: number) => string = (ms) => clockTime(ms)): string {
  const start = `Too many wrong PINs, so ${name}'s PIN is locked for now. Even the right PIN won't work until the lock ends.`;
  if (untilMs === undefined) return `${start} Try again later.`;
  const minutes = Math.max(1, Math.ceil((untilMs - nowMs) / 60_000));
  return `${start} Try again in ${minutes === 1 ? '1 minute' : `${minutes} minutes`}, at ${time(untilMs)}.`;
}

/** The server's own rate limit, which isn't about this PIN. */
export function busyMessage(untilMs: number | undefined, nowMs: number): string {
  if (untilMs === undefined) return 'Too many tries from here just now. Wait a little, then try again.';
  const seconds = Math.max(1, Math.ceil((untilMs - nowMs) / 1000));
  return seconds < 60
    ? `Too many tries from here just now. Try again in ${seconds === 1 ? '1 second' : `${seconds} seconds`}.`
    : `Too many tries from here just now. Try again in ${Math.ceil(seconds / 60)} minutes.`;
}

/** Why the PIN is asked for, which sets the dialog's words. */
export type PinPurpose = 'leave' | 'enter';

/** The dialog's heading and the line under it. */
export function pinWords(purpose: PinPurpose, name: string): { title: string; body: string } {
  return purpose === 'leave'
    ? { title: `Enter ${name}'s PIN`, body: `Leaving ${name}'s profile needs its PIN. Ask a grown-up if you don't know it.` }
    : { title: `Enter ${name}'s PIN`, body: `${name}'s profile has a PIN. Enter it to watch as ${name}.` };
}
