import { describe, expect, it } from 'vitest';
import { profile } from './fake-server';
import { memoryStorage } from './fake-session';
import { focusFirst, LAST_PROFILE_KEY, nextIndex, pinNeeded, ProfileMemory, profileLabel, RETURN_PROFILE_KEY, shouldAsk } from './profiles';

describe('ProfileMemory', () => {
  it('recalls the last profile for the same sign-in name, whatever its case, and only that name', () => {
    const storage = memoryStorage();
    const memory = new ProfileMemory(storage);
    memory.remember({ username: ' Owner ', userId: 'usr_1', profileId: 'prf_kids' });
    expect(memory.recall('OWNER')).toBe('prf_kids');
    expect(memory.recall('someone')).toBeUndefined();
    expect(memory.recallFor('usr_1')).toEqual({ username: 'owner', userId: 'usr_1', profileId: 'prf_kids' });
    expect(memory.recallFor('usr_2')).toBeUndefined();
  });

  it('keeps IDs and the name only, and forgets them', () => {
    const storage = memoryStorage();
    const memory = new ProfileMemory(storage);
    memory.remember({ username: 'owner', userId: 'usr_1', profileId: 'prf_1' });
    expect(JSON.parse(storage.getItem(LAST_PROFILE_KEY)!)).toEqual({ username: 'owner', userId: 'usr_1', profileId: 'prf_1' });
    memory.forget();
    expect(storage.map.size).toBe(0);
  });

  it('treats a broken entry, a refusing storage, or no storage as nothing remembered', () => {
    const storage = memoryStorage();
    storage.setItem(LAST_PROFILE_KEY, '{not json');
    expect(new ProfileMemory(storage).recall('owner')).toBeUndefined();
    storage.setItem(LAST_PROFILE_KEY, JSON.stringify({ username: 'owner' }));
    expect(new ProfileMemory(storage).recall('owner')).toBeUndefined();
    const refusing = {
      getItem: () => {
        throw new Error('denied');
      },
      setItem: () => {
        throw new Error('denied');
      },
      removeItem: () => {
        throw new Error('denied');
      },
    };
    const memory = new ProfileMemory(refusing);
    expect(() => memory.remember({ username: 'a', userId: 'b', profileId: 'c' })).not.toThrow();
    expect(memory.recall('a')).toBeUndefined();
    expect(() => memory.forget()).not.toThrow();
    expect(new ProfileMemory(undefined).recall('a')).toBeUndefined();
  });
});

describe('shouldAsk', () => {
  it("never asks with one profile to choose from, which is all a child's sign-in sees", () => {
    for (const switching of [true, false]) for (const shared of [true, false]) expect(shouldAsk(1, { switching, shared, remembered: false })).toBe(false);
  });

  it('asks once, until a choice is remembered; always when switching, and on a shared computer', () => {
    expect(shouldAsk(2, { switching: false, shared: false, remembered: false })).toBe(true);
    expect(shouldAsk(2, { switching: false, shared: false, remembered: true })).toBe(false);
    expect(shouldAsk(2, { switching: true, shared: false, remembered: true })).toBe(true);
    expect(shouldAsk(2, { switching: false, shared: true, remembered: true })).toBe(true);
  });
});

describe('focusFirst', () => {
  const profiles = [profile('prf_1', 'Sam'), profile('prf_kids', 'Mia', true)];
  it('takes the first wanted profile that is there, or else the first', () => {
    expect(focusFirst(profiles, [undefined, 'prf_gone', 'prf_kids'])).toBe('prf_kids');
    expect(focusFirst(profiles, ['prf_gone'])).toBe('prf_1');
    expect(focusFirst([], ['prf_1'])).toBeUndefined();
  });
});

describe('profileLabel', () => {
  it('says the name, the kind, the place in the row and whether it was used last, as GP-3 asks', () => {
    expect(profileLabel(profile('prf_1', 'Sam'), 0, 4, true)).toBe('Sam, profile, 1 of 4, used last time');
    expect(profileLabel(profile('prf_kids', 'Mia', true), 1, 4, false)).toBe('Mia, kids profile, 2 of 4');
  });
});

describe('nextIndex: arrows along one row, for a keyboard or a D-pad', () => {
  it('moves back and on, stops at the ends, and jumps with Home and End', () => {
    expect(nextIndex('ArrowRight', 0, 3)).toBe(1);
    expect(nextIndex('ArrowDown', 1, 3)).toBe(2);
    expect(nextIndex('ArrowRight', 2, 3)).toBe(2);
    expect(nextIndex('ArrowLeft', 2, 3)).toBe(1);
    expect(nextIndex('ArrowUp', 0, 3)).toBe(0);
    expect(nextIndex('End', 0, 3)).toBe(2);
    expect(nextIndex('Home', 2, 3)).toBe(0);
  });

  it('leaves every other key to the browser', () => {
    expect(nextIndex('Enter', 0, 3)).toBeUndefined();
    expect(nextIndex('Tab', 0, 3)).toBeUndefined();
    expect(nextIndex('ArrowRight', 0, 0)).toBeUndefined();
  });
});

describe('pinNeeded: what a switch needs, by the server rules (SRV-037)', () => {
  const sam = profile('prf_1', 'Sam');
  const ben = { ...profile('prf_ben', 'Ben'), has_pin: true };
  const mia = profile('prf_kids', 'Mia', true);
  const miaWithPin = { ...mia, has_pin: true };

  it("leaving a child's profile needs the child's PIN, whatever the target, even a grown-up's with its own", () => {
    expect(pinNeeded(miaWithPin, sam)).toBe('leave');
    expect(pinNeeded(miaWithPin, ben)).toBe('leave');
  });

  it("a child's profile with no PIN can't be left this way", () => {
    expect(pinNeeded(mia, sam)).toBe('blocked');
  });

  it("entering a grown-up's profile with a PIN needs that PIN; a child's or one with no PIN needs nothing", () => {
    expect(pinNeeded(sam, ben)).toBe('enter');
    expect(pinNeeded(sam, miaWithPin)).toBe('none');
    expect(pinNeeded(ben, sam)).toBe('none');
  });

  it('staying on the same profile needs nothing, even a locked-in child', () => {
    expect(pinNeeded(mia, mia)).toBe('none');
    expect(pinNeeded(ben, ben)).toBe('none');
  });
});

describe('the way back from a kids profile', () => {
  it('keeps one profile ID per account, never a name, and forgets it with everything else', () => {
    const storage = memoryStorage();
    const memory = new ProfileMemory(storage);
    memory.rememberReturn('usr_1', 'prf_1');
    expect(JSON.parse(storage.getItem(RETURN_PROFILE_KEY)!)).toEqual({ userId: 'usr_1', profileId: 'prf_1' });
    expect(memory.recallReturn('usr_1')).toBe('prf_1');
    expect(memory.recallReturn('usr_2')).toBeUndefined();
    memory.forgetReturn();
    expect(memory.recallReturn('usr_1')).toBeUndefined();
    memory.rememberReturn('usr_1', 'prf_1');
    memory.forget();
    expect(storage.map.size).toBe(0);
  });
});

describe('profileLabel with a PIN', () => {
  it('says "needs a PIN" before the place in the row', () => {
    expect(profileLabel(profile('prf_ben', 'Ben'), 2, 3, false, true)).toBe('Ben, profile, needs a PIN, 3 of 3');
  });
});
