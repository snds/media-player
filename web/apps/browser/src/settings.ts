// WEB-037: a profile's own settings — how subtitles look, the quality to stream at, and the languages to
// prefer — kept apart from the screen so they test without a DOM.
//
// The server has no route to store them yet: a profile has no preferences in the API, and the sync events
// carry watch state only. So they're kept on this browser, under the server, account and profile, and
// never written on a shared computer (WEB-105). When the server can hold them, `SettingsStore` is the one
// place that changes, and the acceptance line ("settings sync to other devices") can be met.
import type { StorageLike } from './session';

export const TEXT_SIZES = [
  { value: 'small', label: 'Small', percent: 75 },
  { value: 'medium', label: 'Medium', percent: 100 },
  { value: 'large', label: 'Large', percent: 150 },
  { value: 'largest', label: 'Largest', percent: 200 },
] as const;

// These are the person's choice of how subtitles look over the film, not the app's theme, so they're
// plain colour names rather than design tokens. DS-023 will add subtitle tokens; these then map onto them.
export const TEXT_COLOURS = [
  { value: 'white', label: 'White', css: 'white' },
  { value: 'yellow', label: 'Yellow', css: 'yellow' },
  { value: 'cyan', label: 'Cyan', css: 'cyan' },
  { value: 'black', label: 'Black', css: 'black' },
] as const;

export const BACKGROUNDS = [
  { value: 'none', label: 'None', css: 'transparent' },
  { value: 'see-through', label: 'Dark, see-through', css: 'rgb(0 0 0 / 0.6)' },
  { value: 'solid', label: 'Solid black', css: 'black' },
  { value: 'light', label: 'Solid white', css: 'white' },
] as const;

export const EDGES = [
  { value: 'none', label: 'None' },
  { value: 'outline', label: 'Outline' },
  { value: 'shadow', label: 'Drop shadow' },
  { value: 'raised', label: 'Raised' },
  { value: 'depressed', label: 'Sunken' },
] as const;

/** The ceilings offered, in kbps. `auto` leaves it to the connection and the server. */
export const QUALITIES = [
  { value: 'auto', label: 'Automatic: the best the connection allows', kbps: undefined },
  { value: '20000', label: 'Up to 20 Mbps (4K)', kbps: 20_000 },
  { value: '8000', label: 'Up to 8 Mbps (1080p)', kbps: 8_000 },
  { value: '4000', label: 'Up to 4 Mbps (720p)', kbps: 4_000 },
  { value: '1500', label: 'Up to 1.5 Mbps (480p)', kbps: 1_500 },
] as const;

/** Languages offered by name. Any other is typed as a code under "Another language". */
export const LANGUAGES = [
  { code: 'en', label: 'English' },
  { code: 'es', label: 'Spanish' },
  { code: 'fr', label: 'French' },
  { code: 'de', label: 'German' },
  { code: 'it', label: 'Italian' },
  { code: 'pt', label: 'Portuguese' },
  { code: 'nl', label: 'Dutch' },
  { code: 'ja', label: 'Japanese' },
  { code: 'ko', label: 'Korean' },
  { code: 'zh', label: 'Chinese' },
  { code: 'hi', label: 'Hindi' },
  { code: 'ar', label: 'Arabic' },
] as const;

/** The select's value for "type a code instead". */
export const OTHER = 'other';

export type TextSize = (typeof TEXT_SIZES)[number]['value'];
export type TextColour = (typeof TEXT_COLOURS)[number]['value'];
export type Background = (typeof BACKGROUNDS)[number]['value'];
export type Edge = (typeof EDGES)[number]['value'];
export type Quality = (typeof QUALITIES)[number]['value'];

export interface SubtitleStyle {
  size: TextSize;
  colour: TextColour;
  background: Background;
  edge: Edge;
}

export interface Settings {
  subtitles: SubtitleStyle;
  quality: Quality;
  /** A language code, such as `en` or `pt-BR`. Empty: the file's own default audio track. */
  audioLanguage: string;
  /** A language code. Empty: only subtitles the film needs (forced ones), as the player does today. */
  subtitleLanguage: string;
}

export const DEFAULTS: Settings = {
  subtitles: { size: 'medium', colour: 'white', background: 'see-through', edge: 'none' },
  quality: 'auto',
  audioLanguage: '',
  subtitleLanguage: '',
};

const oneOf = <T extends string>(list: readonly { value: T }[], value: unknown, fallback: T): T =>
  list.some((x) => x.value === value) ? (value as T) : fallback;

/**
 * A language code as people write it: a primary language of two or three letters, then any parts such as a
 * region or script (BCP 47). Returns it tidied (`PT-br` → `pt-BR`), or undefined when it isn't one.
 */
export function tidyLanguage(raw: string): string | undefined {
  const parts = raw.trim().replace(/_/g, '-').split('-');
  const [first, ...rest] = parts;
  if (!first || !/^[a-z]{2,3}$/i.test(first)) return undefined;
  if (rest.some((p) => !/^[a-z0-9]{2,8}$/i.test(p))) return undefined;
  return [
    first.toLowerCase(),
    ...rest.map((p) => (/^[a-z]{2}$/i.test(p) ? p.toUpperCase() : /^[a-z]{4}$/i.test(p) ? p[0]!.toUpperCase() + p.slice(1).toLowerCase() : p.toLowerCase())),
  ].join('-');
}

/** Reads a saved value field by field: anything missing, unknown or damaged falls back to its default. */
export function readSettings(value: unknown): Settings {
  const v = (value && typeof value === 'object' ? value : {}) as Record<string, unknown>;
  const s = (v['subtitles'] && typeof v['subtitles'] === 'object' ? v['subtitles'] : {}) as Record<string, unknown>;
  const lang = (x: unknown) => (typeof x === 'string' ? (tidyLanguage(x) ?? '') : '');
  return {
    subtitles: {
      size: oneOf(TEXT_SIZES, s['size'], DEFAULTS.subtitles.size),
      colour: oneOf(TEXT_COLOURS, s['colour'], DEFAULTS.subtitles.colour),
      background: oneOf(BACKGROUNDS, s['background'], DEFAULTS.subtitles.background),
      edge: oneOf(EDGES, s['edge'], DEFAULTS.subtitles.edge),
    },
    quality: oneOf(QUALITIES, v['quality'], DEFAULTS.quality),
    audioLanguage: lang(v['audioLanguage']),
    subtitleLanguage: lang(v['subtitleLanguage']),
  };
}

/** Whose settings: one server, one account, one profile. */
export interface SettingsOwner {
  serverId: string;
  userId: string;
  profileId: string;
}

export const settingsKey = (owner: SettingsOwner) => `mp-settings:${owner.serverId}:${owner.userId}:${owner.profileId}`;

/** Thrown by `save` when the browser refuses to store them, so the screen can say so. */
export class NotSaved extends Error {}

/** One profile's settings in a browser store. */
export class SettingsStore {
  constructor(
    private readonly storage: StorageLike | undefined,
    private readonly owner: SettingsOwner,
  ) {}

  load(): Settings {
    try {
      const raw = this.storage?.getItem(settingsKey(this.owner));
      return raw ? readSettings(JSON.parse(raw)) : DEFAULTS;
    } catch {
      // Refused or damaged: the defaults, which is what a new profile gets.
      return DEFAULTS;
    }
  }

  save(settings: Settings): void {
    if (!this.storage) throw new NotSaved('This browser has nowhere to keep settings.');
    try {
      this.storage.setItem(settingsKey(this.owner), JSON.stringify(settings));
    } catch {
      throw new NotSaved('This browser refused to store them.');
    }
  }
}

/** The text-shadow for an edge, scaled to the text with `em`, in the text's opposite tone. */
function edgeShadow(edge: Edge, colour: TextColour): string {
  const dark = colour === 'black' ? 'white' : 'black';
  const light = colour === 'black' ? 'black' : 'white';
  switch (edge) {
    case 'outline':
      return [`0.06em 0 ${dark}`, `-0.06em 0 ${dark}`, `0 0.06em ${dark}`, `0 -0.06em ${dark}`].join(', ');
    case 'shadow':
      return `0.08em 0.08em 0.12em ${dark}`;
    case 'raised':
      return `-0.04em -0.04em 0 ${light}, 0.06em 0.06em 0 ${dark}`;
    case 'depressed':
      return `0.04em 0.04em 0 ${light}, -0.06em -0.06em 0 ${dark}`;
    default:
      return 'none';
  }
}

/**
 * The CSS for subtitles in this style: the preview draws with it, and it's what a cue layer would use
 * (`::cue` for the browser's own WebVTT drawing, or WEB-055's renderer). Font size is a percentage of what
 * the subtitle text would otherwise be.
 */
export function subtitleCss(style: SubtitleStyle): { 'font-size': string; color: string; 'background-color': string; 'text-shadow': string } {
  const size = TEXT_SIZES.find((s) => s.value === style.size) ?? TEXT_SIZES[1];
  const colour = TEXT_COLOURS.find((c) => c.value === style.colour) ?? TEXT_COLOURS[0];
  const background = BACKGROUNDS.find((b) => b.value === style.background) ?? BACKGROUNDS[1];
  return {
    'font-size': `${size.percent}%`,
    color: colour.css,
    'background-color': background.css,
    'text-shadow': edgeShadow(style.edge, style.colour),
  };
}

/** What's wrong with the form, by field. */
export interface SettingsErrors {
  audioLanguage?: string;
  subtitleLanguage?: string;
}

/** The form as typed: a language select holds a code, '' or OTHER; with OTHER, the typed code is used. */
export interface SettingsForm {
  subtitles: SubtitleStyle;
  quality: Quality;
  audioChoice: string;
  audioCode: string;
  subtitleChoice: string;
  subtitleCode: string;
}

/** The select's value and the typed code for a saved language. */
export function languageChoice(code: string): { choice: string; code: string } {
  if (!code) return { choice: '', code: '' };
  return LANGUAGES.some((l) => l.code === code) ? { choice: code, code: '' } : { choice: OTHER, code };
}

const CODE_EMPTY = 'Type a language code, such as nl or pt-BR, or pick a language from the list.';
const CODE_WRONG = "That isn't a language code. Use two or three letters, then a region if you like, such as nl or pt-BR.";

/** Checks the form and turns it into settings, or says what's wrong beside each field. */
export function checkSettings(form: SettingsForm): { settings: Settings } | { errors: SettingsErrors } {
  const errors: SettingsErrors = {};
  const pick = (choice: string, typed: string, field: keyof SettingsErrors): string => {
    if (choice !== OTHER) return choice;
    if (!typed.trim()) {
      errors[field] = CODE_EMPTY;
      return '';
    }
    const tidy = tidyLanguage(typed);
    if (!tidy) errors[field] = CODE_WRONG;
    return tidy ?? '';
  };
  const audioLanguage = pick(form.audioChoice, form.audioCode, 'audioLanguage');
  const subtitleLanguage = pick(form.subtitleChoice, form.subtitleCode, 'subtitleLanguage');
  if (errors.audioLanguage || errors.subtitleLanguage) return { errors };
  return { settings: readSettings({ subtitles: form.subtitles, quality: form.quality, audioLanguage, subtitleLanguage }) };
}

/** The hint under quality when the server caps this profile lower than some choices. */
export function qualityHint(maxKbps: number | null | undefined): string {
  const base = 'The highest quality to stream at when a film starts.';
  if (!maxKbps) return base;
  const mbps = maxKbps >= 1000 ? `${Number((maxKbps / 1000).toFixed(1))} Mbps` : `${maxKbps} kbps`;
  return `${base} The server limits this profile to ${mbps}, so anything higher plays at ${mbps}.`;
}
