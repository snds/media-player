// WEB-037: the rules behind the Settings screen, without a DOM.
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { createApiClient } from '@web/api';
import { fakeFetch } from './fake-server';
import { fakeSettings, serverDefaults } from './fake-settings';
import {
  checkSettings,
  DEFAULTS,
  fromServer,
  isUnsaved,
  languageChoice,
  LOCKED_MESSAGE,
  OTHER,
  qualityHint,
  qualityLimitMessage,
  qualityOptions,
  readSettings,
  SettingsError,
  settingsKey,
  SettingsStore,
  cueAttributes,
  tidyLanguage,
  toServer,
  type Settings,
  type SettingsForm,
  type SettingsStoreOptions,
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
  appearance: 'auto',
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
      subtitles: { size: 'largest', colour: 'yellow', background: 'solid', edge: 'outline', position: 'top' },
      quality: '4000',
      audioLanguage: 'ja',
      subtitleLanguage: 'pt-BR',
      appearance: 'matinee',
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

const chosen: Settings = {
  subtitles: { size: 'large', colour: 'yellow', background: 'see-through', edge: 'outline', position: 'bottom' },
  quality: '8000',
  audioLanguage: 'pt-BR',
  subtitleLanguage: 'en',
  appearance: 'auto',
};

const defaultStyle = () => serverDefaults()['subtitles'] as Record<string, unknown>;

describe("the server's words", () => {
  it("reads the server's document in this app's words: see_through, kbps and null", () => {
    expect(fromServer(serverDefaults())).toEqual(DEFAULTS);
    expect(
      fromServer({
        version: 1,
        subtitles: { size: 'large', colour: 'yellow', background: 'see_through', edge: 'outline' },
        quality_cap_kbps: 8000,
        audio_language: 'pt-BR',
        subtitle_language: 'en',
      }),
    ).toEqual(chosen);
    // A ceiling another device chose, off this app's list, is kept as it is.
    expect(fromServer({ ...serverDefaults(), quality_cap_kbps: 6500 }).quality).toBe('6500');
    expect(fromServer({ ...serverDefaults(), quality_cap_kbps: 5 }).quality).toBe('auto');
  });

  it("writes the server's words, over the last document, keeping fields this app doesn't know", () => {
    const base = { ...serverDefaults(), version: 3, dialogue_boost: true, subtitles: { ...defaultStyle(), font: 'serif' } };
    expect(toServer(chosen, base)).toEqual({
      version: 3,
      dialogue_boost: true,
      subtitles: { size: 'large', colour: 'yellow', background: 'see_through', edge: 'outline', font: 'serif' },
      quality_cap_kbps: 8000,
      audio_language: 'pt-BR',
      subtitle_language: 'en',
    });
    expect(toServer(DEFAULTS, {})).toEqual(serverDefaults());
  });

  it("on a child's profile, sends back the server's own quality and languages, whatever the form says", () => {
    const base = { ...serverDefaults(), quality_cap_kbps: 1500, audio_language: 'fr' };
    const doc = toServer(chosen, base, true);
    expect(doc['subtitles']).toEqual({ size: 'large', colour: 'yellow', background: 'see_through', edge: 'outline' });
    expect(doc['quality_cap_kbps']).toBe(1500);
    expect(doc['audio_language']).toBe('fr');
    expect(doc['subtitle_language']).toBeNull();
  });

  it("DS-005: keeps the appearance as `appearance`, written once chosen, and reads anything unknown as Automatic", () => {
    expect(fromServer({ ...serverDefaults(), appearance: 'projector' }).appearance).toBe('projector');
    expect(fromServer({ ...serverDefaults(), appearance: 'drive-in' }).appearance).toBe('auto');
    expect(toServer({ ...DEFAULTS, appearance: 'matinee' }, serverDefaults())['appearance']).toBe('matinee');
    // Never chosen: the document stays as the server gave it.
    expect('appearance' in toServer(DEFAULTS, serverDefaults())).toBe(false);
    // Chosen once and set back to Automatic: written, so other devices follow.
    expect(toServer(DEFAULTS, { ...serverDefaults(), appearance: 'cinema' })['appearance']).toBe('auto');
    // A child's profile sends back what's there: the grown-ups set it.
    expect(toServer({ ...DEFAULTS, appearance: 'matinee' }, { ...serverDefaults(), appearance: 'cinema' }, true)['appearance']).toBe('cinema');
    expect(isUnsaved({ ...serverDefaults(), appearance: 'auto' })).toBe(true);
    expect(isUnsaved({ ...serverDefaults(), appearance: 'matinee' })).toBe(false);
  });

  it('counts only the bare defaults as nothing saved', () => {
    expect(isUnsaved(serverDefaults())).toBe(true);
    expect(isUnsaved({ ...serverDefaults(), quality_cap_kbps: 4000 })).toBe(false);
    expect(isUnsaved({ ...serverDefaults(), newer: 1 })).toBe(false);
    expect(isUnsaved({ ...serverDefaults(), subtitles: { ...defaultStyle(), font: 'serif' } })).toBe(false);
  });

  it('offers a saved ceiling that is off the list as well as the usual ones', () => {
    expect(qualityOptions('8000').map((o) => o.value)).toEqual(['auto', '20000', '8000', '4000', '1500']);
    expect(qualityOptions('6500').at(-1)).toEqual({ value: '6500', label: 'Up to 6.5 Mbps' });
  });
});

function storeFor(fake: ReturnType<typeof fakeSettings>, options: SettingsStoreOptions = {}, profileId = 'prf_1') {
  const server = fakeFetch(fake.routes);
  const client = createApiClient({ baseUrl: 'http://127.0.0.1:8096', accessToken: () => 'tok', fetch: server.fetch });
  return { store: new SettingsStore(client, { ...owner, profileId }, options), calls: server.calls };
}

describe('SettingsStore, on the server', () => {
  it("loads a never-saved profile as the defaults, and saves in the server's words", async () => {
    const fake = fakeSettings('prf_1');
    const { store } = storeFor(fake);
    expect(await store.load()).toEqual(DEFAULTS);
    expect(await store.save(chosen)).toEqual(chosen);
    expect(fake.puts).toEqual([
      {
        version: 1,
        subtitles: { size: 'large', colour: 'yellow', background: 'see_through', edge: 'outline' },
        quality_cap_kbps: 8000,
        audio_language: 'pt-BR',
        subtitle_language: 'en',
      },
    ]);
    // Another device reads what this one saved.
    expect(await storeFor(fake).store.load()).toEqual(chosen);
  });

  it("never drops fields it doesn't know when saving", async () => {
    const fake = fakeSettings('prf_1', {
      stored: { version: 2, dialogue_boost: true, subtitles: { size: 'small', colour: 'white', background: 'none', edge: 'none', font: 'serif' } },
    });
    const { store } = storeFor(fake);
    await store.load();
    await store.save({ ...DEFAULTS, quality: '4000' });
    const sent = fake.puts[0] as Record<string, unknown>;
    expect(sent['version']).toBe(2);
    expect(sent['dialogue_boost']).toBe(true);
    expect((sent['subtitles'] as Record<string, unknown>)['font']).toBe('serif');
    expect(fake.stored?.['dialogue_boost']).toBe(true);
  });

  it('turns a ceiling above the limit (400) into words for the quality field', async () => {
    const fake = fakeSettings('prf_1', { limitKbps: 4000 });
    const { store } = storeFor(fake, { maxKbps: 4000 });
    await store.load();
    const error = await store.save({ ...DEFAULTS, quality: '8000' }).catch((e: unknown) => e);
    expect(error).toBeInstanceOf(SettingsError);
    expect((error as SettingsError).problem).toEqual({ field: 'quality', message: qualityLimitMessage(4000) });
    expect(qualityLimitMessage(4000)).toBe("This profile can stream up to 4 Mbps, so its quality can't be set higher. Pick a lower one, or Automatic.");
    expect(fake.stored).toBeUndefined();
  });

  it("turns a child's locked setting (403) into words, and a child's style-only save goes through", async () => {
    const fake = fakeSettings('prf_kid', { child: true, stored: { quality_cap_kbps: 1500 } });
    // A store that doesn't know it's a child's sends the form's quality, and is refused.
    const naive = storeFor(fake, {}, 'prf_kid').store;
    await naive.load();
    const error = await naive.save({ ...DEFAULTS, quality: 'auto' }).catch((e: unknown) => e);
    expect((error as SettingsError).problem).toEqual({ locked: true, message: LOCKED_MESSAGE });

    const { store } = storeFor(fake, { styleOnly: true }, 'prf_kid');
    await store.load();
    const saved = await store.save({ ...DEFAULTS, quality: 'auto', subtitles: { ...DEFAULTS.subtitles, size: 'largest' } });
    expect(saved.subtitles.size).toBe('largest');
    expect(saved.quality).toBe('1500');
  });

  it('says plainly when the server cannot be reached', async () => {
    const fake = fakeSettings('prf_1');
    fake.offline = true;
    const error = await storeFor(fake).store.load().catch((e: unknown) => e);
    expect((error as SettingsError).problem.unreachable).toBe(true);
    expect((error as SettingsError).message).toContain("couldn't be reached");
  });

  it('reads them again after another device saves', async () => {
    const fake = fakeSettings('prf_1');
    const { store } = storeFor(fake);
    await store.load();
    await storeFor(fake).store.save(chosen);
    expect(await store.reload()).toEqual(chosen);
  });
});

describe('moving settings kept on this browser to the server, once', () => {
  const old = { subtitles: { size: 'largest', colour: 'cyan', background: 'solid', edge: 'none' }, quality: '20000', audioLanguage: 'ja', subtitleLanguage: '' };

  it('sends them on the first open when the server has none, then deletes them from the browser', async () => {
    const legacy = memoryStorage();
    legacy.setItem(settingsKey(owner), JSON.stringify(old));
    legacy.setItem('mp-other', 'kept');
    expect(settingsKey(owner)).toBe('mp-settings:srv_1:usr_1:prf_1');
    const fake = fakeSettings('prf_1');
    const loaded = await storeFor(fake, { legacy }).store.load();
    expect(loaded.subtitles.colour).toBe('cyan');
    expect(loaded.quality).toBe('20000');
    expect(fake.puts).toHaveLength(1);
    expect((fake.puts[0] as Record<string, unknown>)['quality_cap_kbps']).toBe(20000);
    expect(legacy.values.has(settingsKey(owner))).toBe(false);
    expect(legacy.getItem('mp-other')).toBe('kept');
    // The second open sends nothing: the server is the truth now.
    await storeFor(fake, { legacy }).store.load();
    expect(fake.puts).toHaveLength(1);
  });

  it("leaves the server's alone when it has its own, and deletes the browser's copy", async () => {
    const legacy = memoryStorage();
    legacy.setItem(settingsKey(owner), JSON.stringify(old));
    const fake = fakeSettings('prf_1', { stored: { quality_cap_kbps: 1500 } });
    const loaded = await storeFor(fake, { legacy }).store.load();
    expect(loaded.quality).toBe('1500');
    expect(loaded.subtitles.colour).toBe('white');
    expect(fake.puts).toEqual([]);
    expect(legacy.values.has(settingsKey(owner))).toBe(false);
  });

  it("keeps a moved ceiling under the profile's limit, and a child's moves only its style", async () => {
    const legacy = memoryStorage();
    legacy.setItem(settingsKey(owner), JSON.stringify(old));
    const limited = fakeSettings('prf_1', { limitKbps: 8000 });
    expect((await storeFor(limited, { legacy, maxKbps: 8000 }).store.load()).quality).toBe('8000');

    const kid = memoryStorage();
    kid.setItem(settingsKey({ ...owner, profileId: 'prf_kid' }), JSON.stringify(old));
    const child = fakeSettings('prf_kid', { child: true });
    const loaded = await storeFor(child, { legacy: kid, styleOnly: true }, 'prf_kid').store.load();
    expect(loaded.subtitles.colour).toBe('cyan');
    expect(loaded.quality).toBe('auto');
    expect(loaded.audioLanguage).toBe('');
    expect(kid.values.size).toBe(0);
  });

  it('keeps the browser copy to try again when the server could not be reached', async () => {
    const legacy = memoryStorage();
    legacy.setItem(settingsKey(owner), JSON.stringify(old));
    const fake = fakeSettings('prf_1');
    const put = fake.routes['PUT /api/v1/profiles/prf_1/settings']!;
    // The read works, the move doesn't.
    fake.routes['PUT /api/v1/profiles/prf_1/settings'] = () => {
      throw new TypeError('Failed to fetch');
    };
    expect(await storeFor(fake, { legacy }).store.load()).toEqual(DEFAULTS);
    expect(legacy.values.has(settingsKey(owner))).toBe(true);
    fake.routes['PUT /api/v1/profiles/prf_1/settings'] = put;
    expect((await storeFor(fake, { legacy }).store.load()).quality).toBe('20000');
    expect(legacy.values.has(settingsKey(owner))).toBe(false);
  });

  it('reads nothing from the browser without legacy storage (a shared computer)', async () => {
    const fake = fakeSettings('prf_1');
    await storeFor(fake).store.load();
    expect(fake.puts).toEqual([]);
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

describe('cueAttributes', () => {
  it('puts a style on an element as the data attributes subtitle-style.css draws', () => {
    expect(cueAttributes(DEFAULTS.subtitles)).toEqual({
      'data-cue-size': 'medium',
      'data-cue-colour': 'white',
      'data-cue-background': 'see-through',
      'data-cue-edge': 'none',
      'data-cue-position': 'bottom',
    });
    expect(cueAttributes({ size: 'largest', colour: 'black', background: 'light', edge: 'shadow', position: 'top' })['data-cue-position']).toBe('top');
  });
});

describe('the subtitle position (WEB-055)', () => {
  it('reads top or bottom from the server, and anything else as the bottom', () => {
    expect(fromServer({ subtitles: { position: 'top' } }).subtitles.position).toBe('top');
    expect(fromServer({ subtitles: { position: 'middle' } }).subtitles.position).toBe('bottom');
    expect(fromServer({ subtitles: {} }).subtitles.position).toBe('bottom');
  });

  it('is written only once someone moves them, so a profile that never did still counts as never saved', () => {
    const untouched = toServer(DEFAULTS, {});
    expect('position' in (untouched['subtitles'] as Record<string, unknown>)).toBe(false);
    expect(isUnsaved(untouched)).toBe(true);
    const moved = toServer({ ...DEFAULTS, subtitles: { ...DEFAULTS.subtitles, position: 'top' } }, {});
    expect((moved['subtitles'] as Record<string, unknown>)['position']).toBe('top');
    expect(isUnsaved(moved)).toBe(false);
    // Moved back: kept as the server has it, so the bottom is saved too.
    const back = toServer(DEFAULTS, moved);
    expect((back['subtitles'] as Record<string, unknown>)['position']).toBe('bottom');
  });

  it("on a child's profile, the position is part of the style it may save", () => {
    const doc = toServer({ ...chosen, subtitles: { ...chosen.subtitles, position: 'top' } }, { quality_cap_kbps: 1500 }, true);
    expect((doc['subtitles'] as Record<string, unknown>)['position']).toBe('top');
    expect(doc['quality_cap_kbps']).toBe(1500);
  });
});

describe('qualityHint', () => {
  it("names the server's limit on the profile, when it has one", () => {
    expect(qualityHint(undefined)).not.toContain('limits');
    expect(qualityHint(3000)).toContain("The server limits this profile to 3 Mbps, so it can't be set higher.");
    expect(qualityHint(2500)).toContain('2.5 Mbps');
    expect(qualityHint(800)).toContain('800 kbps');
  });
});

describe('settings.css', () => {
  const here = path.dirname(fileURLToPath(import.meta.url));
  const css = fs.readFileSync(path.join(here, 'settings.css'), 'utf8');
  const tokens = fs.readFileSync(createRequire(import.meta.url).resolve('@web/tokens/tokens.css'), 'utf8');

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
