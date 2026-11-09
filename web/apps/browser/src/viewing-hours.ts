// Viewing hours (WEB-036, SRV-037): a child's profile may be used only inside its time windows, on the
// server's clock in `server.time_zone`. These are the rules for saying them in words, and for the form on
// Profiles and PINs that sets them. Loaded with those screens, not in the first download.
import type { components } from '@web/api';

export type Weekday = components['schemas']['Weekday'];
export type TimeWindow = components['schemas']['TimeWindowView'];

/** The week as the form and the words order it, Monday first. */
export const WEEK: readonly Weekday[] = ['monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday', 'sunday'];

/** The server takes at most this many windows on a profile. */
export const MAX_WINDOWS = 28;

const DAY_NAMES: Record<Weekday, string> = {
  monday: 'Monday',
  tuesday: 'Tuesday',
  wednesday: 'Wednesday',
  thursday: 'Thursday',
  friday: 'Friday',
  saturday: 'Saturday',
  sunday: 'Sunday',
};

export const dayName = (day: Weekday): string => DAY_NAMES[day];

/** "A, B and C". */
function listed(parts: readonly string[]): string {
  if (parts.length <= 1) return parts[0] ?? '';
  return `${parts.slice(0, -1).join(', ')} and ${parts[parts.length - 1]}`;
}

/**
 * Days in words: "Every day", "Monday to Friday", "Saturday and Sunday", "Monday, Wednesday and Friday".
 * Three or more days in a row are a range. Days the app doesn't know are left out.
 */
export function describeDays(days: readonly Weekday[]): string {
  const on = WEEK.filter((d) => days.includes(d));
  if (on.length === 7) return 'Every day';
  const runs: Weekday[][] = [];
  for (const day of on) {
    const last = runs[runs.length - 1];
    const before = last?.[last.length - 1];
    if (last && before && WEEK.indexOf(day) === WEEK.indexOf(before) + 1) last.push(day);
    else runs.push([day]);
  }
  const parts = runs.flatMap((run) => (run.length >= 3 ? [`${dayName(run[0]!)} to ${dayName(run[run.length - 1]!)}`] : run.map(dayName)));
  return listed(parts);
}

/** A time as the words say it: `24:00` is the end of the day. */
const timeWords = (time: string) => (time === '24:00' ? 'midnight' : time);

/** One window in words: "Monday to Friday, 15:30 to 19:00". */
export function describeWindow(window: TimeWindow): string {
  return `${describeDays(window.days)}, ${timeWords(window.from)} to ${timeWords(window.until)}`;
}

/**
 * A profile's viewing hours in words, one line per window. `null` or left out: no limit. An empty list:
 * never, which the server allows.
 */
export function describeHours(windows: readonly TimeWindow[] | null | undefined): { kind: 'any' } | { kind: 'never' } | { kind: 'windows'; lines: string[] } {
  if (windows === null || windows === undefined) return { kind: 'any' };
  if (windows.length === 0) return { kind: 'never' };
  return { kind: 'windows', lines: windows.map(describeWindow) };
}

/**
 * Where the times are kept, in words. `zone` is `server.time_zone`: an IANA name, `''` for the server
 * computer's own zone, or undefined when this sign-in can't read the server's settings.
 */
export function zoneWords(zone: string | undefined): string {
  if (zone === undefined) return "Times are on the server's clock, in its time zone, never this device's.";
  if (zone === '') return "Times are on the server's clock, in the server computer's own time zone, never this device's.";
  return `Times are on the server's clock, in the ${zone} time zone, never this device's.`;
}

// ---- The form on Profiles and PINs ----

/** Whether a child's profile has no limit, set windows, or may never be used. */
export type HoursMode = 'any' | 'windows' | 'never';

/** One window as the form holds it. */
export interface WindowForm {
  days: Weekday[];
  from: string;
  until: string;
}

export interface WindowErrors {
  days?: string;
  from?: string;
  until?: string;
}

/** The form's starting values for a profile's windows. */
export function formFor(windows: readonly TimeWindow[] | null | undefined): { mode: HoursMode; rows: WindowForm[] } {
  if (windows === null || windows === undefined) return { mode: 'any', rows: [newWindow()] };
  if (windows.length === 0) return { mode: 'never', rows: [newWindow()] };
  return { mode: 'windows', rows: windows.map((w) => ({ days: WEEK.filter((d) => w.days.includes(d)), from: w.from, until: w.until })) };
}

/** A new row: every day, after school until bedtime, to be changed. */
export function newWindow(): WindowForm {
  return { days: [...WEEK], from: '15:00', until: '19:00' };
}

/** `HH:MM` on a 24-hour clock, as minutes from midnight, or undefined. `24:00` only when `endOfDay`. */
export function minutesOf(time: string, endOfDay: boolean): number | undefined {
  const t = time.trim();
  if (endOfDay && t === '24:00') return 24 * 60;
  const m = /^(\d{1,2}):(\d{2})$/.exec(t);
  if (!m) return undefined;
  const hours = Number(m[1]);
  const minutes = Number(m[2]);
  if (hours > 23 || minutes > 59) return undefined;
  return hours * 60 + minutes;
}

/** `9:05` as the server wants it: `09:05`. */
const tidy = (time: string) => {
  const t = time.trim();
  return t.length === 4 ? `0${t}` : t;
};

/**
 * Checks the form. `windows` is what to send: `null` for no limit, `[]` for never, or the rows, tidied.
 * Errors are per row, beside the field they're about; while there are any, `windows` is undefined.
 */
export function checkHours(mode: HoursMode, rows: readonly WindowForm[]): { windows: TimeWindow[] | null | undefined; errors: WindowErrors[]; tooMany?: string } {
  if (mode === 'any') return { windows: null, errors: [] };
  if (mode === 'never') return { windows: [], errors: [] };
  const errors = rows.map((row): WindowErrors => {
    const e: WindowErrors = {};
    if (row.days.length === 0) e.days = 'Choose at least one day.';
    const from = minutesOf(row.from, false);
    const until = minutesOf(row.until, true);
    if (from === undefined) e.from = 'Write the start as HH:MM on a 24-hour clock, such as 15:30.';
    if (until === undefined) e.until = 'Write the end as HH:MM on a 24-hour clock, such as 19:00, or 24:00 for midnight.';
    else if (from !== undefined && until <= from) e.until = "The end must be after the start, on the same day. Windows don't cross midnight.";
    return e;
  });
  const tooMany = rows.length > MAX_WINDOWS ? `A profile can have at most ${MAX_WINDOWS} windows.` : undefined;
  if (rows.length === 0) return { windows: undefined, errors, tooMany: 'Add at least one window, or choose Never.' };
  if (tooMany || errors.some((e) => e.days || e.from || e.until)) return { windows: undefined, errors, ...(tooMany ? { tooMany } : {}) };
  return { windows: rows.map((r) => ({ days: WEEK.filter((d) => r.days.includes(d)), from: tidy(r.from), until: tidy(r.until) })), errors };
}
