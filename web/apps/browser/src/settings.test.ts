// WEB-037: the rules behind the Settings screen, without a DOM.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import {
  checkSettings,
  DEFAULTS,
  languageChoice,
  NotSaved,
  OTHER,
  qualityHint,
  readSettings,
  settingsKey,
  SettingsStore,
  subtitleCss,
  tidyLanguage,
  type SettingsForm,
} from './settings';
import type { StorageLike } from './session';

const owner = { serverId: 'srv_1', userId: 'usr_1', profileId: 'prf_1' };

function memoryStorage(): StorageLike & { values: Map<string, string> } {
  const values = new Map<string, string>();
  return { values, getItem: (k) => values.get(k) ?? null, setItem: (k, v) => void values.set(k, v), removeItem: (k) => void values.delete(k) };
}

const form = (over: Partial<SettingsForm> = {}): SettingsForm => ({
  subtitles: { ...DEFAULTS.subtitles },
  quality: 'auto',
  audioChoice: '',
  audioCode: '',
  subtitleChoice: '',
  subtitleCode: '',
  ...over,
});

describe('tidyLanguage', () => {
  it('accepts a language code with a region or script, and writes it as BCP 47 does', () => {
    expect(tidyLanguage('nl')).toBe('nl');
    expect(tidyLanguage(' PT-br ')).toBe('pt-BR');
    expect(tidyLanguage('zh_hant_tw')).toBe('zh-Hant-TW');
    expect(tidyLanguage('fil')).toBe('fil');
  });

  it('refuses what is not a language code', () => {
    for (const bad of ['', 'e', 'english', 'en-', 'en--us', 'e1', 'en-ü', '12']) expect(tidyLanguage(bad), bad).toBeUndefined();
  });
});

describe('readSettings', () => {
  it('keeps every known value', () => {
    const saved = {
      subtitles: { size: 'largest', colour: 'yellow', background: 'solid', edge: 'outline' },
      quality: '4000',
      audioLanguage: 'ja',
      subtitleLanguage: 'pt-BR',
    };
    expect(readSettings(saved)).toEqual(saved);
  });

  it('falls back to the default field by field for anything missing, unknown or damaged', () => {
    expect(readSettings(null)).toEqual(DEFAULTS);
    expect(readSettings({ subtitles: { size: 'huge', colour: 'yellow' }, quality: 123, audioLanguage: 'not a code', subtitleLanguage: 7 })).toEqual({
      ...DEFAULTS,
      subtitles: { ...DEFAULTS.subtitles, colour: 'yellow' },
    });
  });
});

describe('SettingsStore', () => {
  it('keeps each profile apart, under the server, account and profile', () => {
    const storage = memoryStorage();
    const mine = new SettingsStore(storage, owner);
    const theirs = new SettingsStore(storage, { ...owner, profileId: 'prf_2' });
    mine.save({ ...DEFAULTS, quality: '1500' });
    expect(theirs.load()).toEqual(DEFAULTS);
    expect(mine.load().quality).toBe('1500');
    expect([...storage.values.keys()]).toEqual([settingsKey(owner)]);
    expect(settingsKey(owner)).toBe('mp-settings:srv_1:usr_1:prf_1');
  });

  it('gives the defaults when the stored value is damaged or storage refuses', () => {
    const storage = memoryStorage();
    storage.setItem(settingsKey(owner), '{not json');
    expect(new SettingsStore(storage, owner).load()).toEqual(DEFAULTS);
    const refusing: StorageLike = {
      getItem: () => {
        throw new Error('denied');
      },
      setItem: () => {
        throw new Error('full');
      },
      removeItem: () => {},
    };
    expect(new SettingsStore(refusing, owner).load()).toEqual(DEFAULTS);
    expect(() => new SettingsStore(refusing, owner).save(DEFAULTS)).toThrow(NotSaved);
    expect(() => new SettingsStore(undefined, owner).save(DEFAULTS)).toThrow(NotSaved);
  });
});

describe('checkSettings', () => {
  it('takes a language from the list as it is', () => {
    expect(checkSettings(form({ audioChoice: 'fr', subtitleChoice: 'en' }))).toEqual({
      settings: { ...DEFAULTS, audioLanguage: 'fr', subtitleLanguage: 'en' },
    });
  });

  it('takes a typed code, tidied, when "Another language" is picked', () => {
    expect(checkSettings(form({ audioChoice: OTHER, audioCode: 'PT-br' }))).toEqual({ settings: { ...DEFAULTS, audioLanguage: 'pt-BR' } });
  });

  it('says what is wrong beside each code field: empty, or not a code', () => {
    const result = checkSettings(form({ audioChoice: OTHER, audioCode: ' ', subtitleChoice: OTHER, subtitleCode: 'english' }));
    expect(result).toEqual({
      errors: {
        audioLanguage: expect.stringContaining('Type a language code'),
        subtitleLanguage: expect.stringContaining("isn't a language code"),
      },
    });
  });

  it('ignores a typed code once a language from the list is picked instead', () => {
    expect(checkSettings(form({ audioChoice: 'de', audioCode: 'nonsense!' }))).toEqual({ settings: { ...DEFAULTS, audioLanguage: 'de' } });
  });
});

describe('languageChoice', () => {
  it('puts a listed language in the select, and any other in the code field', () => {
    expect(languageChoice('')).toEqual({ choice: '', code: '' });
    expect(languageChoice('ja')).toEqual({ choice: 'ja', code: '' });
    expect(languageChoice('pt-BR')).toEqual({ choice: OTHER, code: 'pt-BR' });
  });
});

describe('subtitleCss', () => {
  it('turns a style into what the preview and a cue layer draw with', () => {
    expect(subtitleCss(DEFAULTS.subtitles)).toEqual({
      'font-size': '100%',
      color: 'white',
      'background-color': 'rgb(0 0 0 / 0.6)',
      'text-shadow': 'none',
    });
    const big = subtitleCss({ size: 'largest', colour: 'black', background: 'light', edge: 'shadow' });
    expect(big['font-size']).toBe('200%');
    expect(big.color).toBe('black');
    expect(big['background-color']).toBe('white');
    // Black words get a light shadow, so the edge shows.
    expect(big['text-shadow']).toContain('white');
    expect(subtitleCss({ ...DEFAULTS.subtitles, edge: 'outline' })['text-shadow'].split(',')).toHaveLength(4);
  });
});

describe('qualityHint', () => {
  it("names the server's limit on the profile, when it has one", () => {
    expect(qualityHint(undefined)).not.toContain('limits');
    expect(qualityHint(3000)).toContain('The server limits this profile to 3 Mbps');
    expect(qualityHint(2500)).toContain('2.5 Mbps');
    expect(qualityHint(800)).toContain('800 kbps');
  });
});

describe('settings.css', () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const css = fs.readFileSync(path.join(here, 'settings.css'), 'utf8');
  const tokens = fs.readFileSync(createRequire(import.meta.url).resolve('@ds/tokens/tokens.css'), 'utf8');

  it('uses tokens only, each of which exists', () => {
    const used = [...css.matchAll(/var\((--[\w-]+)\)/g)].map((m) => m[1]!);
    expect(used.length).toBeGreaterThan(5);
    for (const name of used) expect(tokens, name).toContain(`${name}:`);
    expect(css).not.toMatch(/#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(|\b\d+m?s\b/i);
    for (const line of css.split('\n').filter((l) => /^\s*(font|color|background|letter-spacing|padding|border-radius|gap)\b/.test(l))) {
      expect(line).toContain('var(--');
    }
  });
});
