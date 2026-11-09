import { describe, expect, it } from 'vitest';
import { checkHours, describeDays, describeHours, describeWindow, formFor, minutesOf, zoneWords, type WindowForm } from './viewing-hours';

describe('viewing hours in words', () => {
  it('groups days: every day, ranges of three or more, pairs and single days', () => {
    expect(describeDays(['sunday', 'monday', 'tuesday', 'wednesday', 'thursday', 'friday', 'saturday'])).toBe('Every day');
    expect(describeDays(['friday', 'monday', 'tuesday', 'wednesday', 'thursday'])).toBe('Monday to Friday');
    expect(describeDays(['saturday', 'sunday'])).toBe('Saturday and Sunday');
    expect(describeDays(['monday', 'wednesday', 'friday'])).toBe('Monday, Wednesday and Friday');
    expect(describeDays(['monday', 'tuesday', 'wednesday', 'saturday'])).toBe('Monday to Wednesday and Saturday');
  });

  it('says a window as days and times, with 24:00 as midnight', () => {
    expect(describeWindow({ days: ['monday', 'tuesday', 'wednesday', 'thursday', 'friday'], from: '15:30', until: '19:00' })).toBe('Monday to Friday, 15:30 to 19:00');
    expect(describeWindow({ days: ['saturday'], from: '08:00', until: '24:00' })).toBe('Saturday, 08:00 to midnight');
  });

  it('tells no limit (null), never ([]) and windows apart, as the server does', () => {
    expect(describeHours(null)).toEqual({ kind: 'any' });
    expect(describeHours(undefined)).toEqual({ kind: 'any' });
    expect(describeHours([])).toEqual({ kind: 'never' });
    expect(describeHours([{ days: ['sunday'], from: '09:00', until: '10:00' }])).toEqual({ kind: 'windows', lines: ['Sunday, 09:00 to 10:00'] });
  });

  it("names the server's time zone, never the device's", () => {
    expect(zoneWords('Europe/London')).toBe("Times are on the server's clock, in the Europe/London time zone, never this device's.");
    expect(zoneWords('')).toMatch(/server computer's own time zone/);
    expect(zoneWords(undefined)).toMatch(/in its time zone/);
  });
});

describe('the viewing hours form', () => {
  const row = (over: Partial<WindowForm> = {}): WindowForm => ({ days: ['monday'], from: '15:30', until: '19:00', ...over });

  it('starts from what the profile has', () => {
    expect(formFor(null).mode).toBe('any');
    expect(formFor([]).mode).toBe('never');
    expect(formFor([{ days: ['sunday', 'monday'], from: '08:00', until: '09:00' }])).toEqual({ mode: 'windows', rows: [{ days: ['monday', 'sunday'], from: '08:00', until: '09:00' }] });
  });

  it('sends null for any time, [] for never, and the rows tidied for set times', () => {
    expect(checkHours('any', [row()]).windows).toBeNull();
    expect(checkHours('never', [row()]).windows).toEqual([]);
    expect(checkHours('windows', [row({ from: '9:05', days: ['friday', 'monday'] })]).windows).toEqual([{ days: ['monday', 'friday'], from: '09:05', until: '19:00' }]);
    expect(checkHours('windows', [row({ until: '24:00' })]).windows).toEqual([{ days: ['monday'], from: '15:30', until: '24:00' }]);
  });

  it('puts each error beside its field: no days, a bad time, an end not after the start (no crossing midnight)', () => {
    const checked = checkHours('windows', [row({ days: [] }), row({ from: '25:00' }), row({ until: '15:30' }), row({ from: '24:00' })]);
    expect(checked.windows).toBeUndefined();
    expect(checked.errors[0]).toEqual({ days: 'Choose at least one day.' });
    expect(checked.errors[1]?.from).toMatch(/HH:MM/);
    expect(checked.errors[2]?.until).toMatch(/after the start/);
    expect(checked.errors[3]?.from).toMatch(/HH:MM/);
  });

  it('takes at most 28 windows, as the server does, and at least one', () => {
    expect(checkHours('windows', Array.from({ length: 29 }, () => row())).tooMany).toMatch(/at most 28/);
    expect(checkHours('windows', Array.from({ length: 28 }, () => row())).windows).toHaveLength(28);
    expect(checkHours('windows', []).windows).toBeUndefined();
  });

  it('reads HH:MM on a 24-hour clock', () => {
    expect(minutesOf('00:00', false)).toBe(0);
    expect(minutesOf('23:59', false)).toBe(23 * 60 + 59);
    expect(minutesOf('24:00', false)).toBeUndefined();
    expect(minutesOf('24:00', true)).toBe(24 * 60);
    expect(minutesOf('7pm', true)).toBeUndefined();
  });
});
