// WEB-037: a profile's own settings — how subtitles look, the quality to stream at, and the languages to
// prefer — kept apart from the screen so they test without a DOM.
//
// They're kept on the server (SRV-294, `GET` and `PUT /api/v1/profiles/{profile_id}/settings`), so every
// device of the profile has them. The server's document says the same things in its own words: see
// `fromServer` and `toServer`. Fields this app doesn't know are kept and sent back as they came, so a newer
// app's choices survive a save from this one. Settings an older version of this screen kept on this browser
// (`mp-settings:<server>:<user>:<profile>`) go to the server once, the first time the screen opens, if the
// server has none for the profile; then they're deleted from the browser. A shared computer never reads or
// writes the browser's storage for them (WEB-105).
import type { ApiClient, components } from '@web/api';
import { readThemeChoice, type ThemeChoice } from '@web/ui/mode';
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

/**
 * DS-005: how the app looks on this profile's devices. Automatic follows each device's own light and
 * contrast settings; the others are Warm Cinema's three modes. Kept on the server as `appearance`, a field
 * the server doesn't know and keeps as it came (SRV-294).
 */
export const APPEARANCES: readonly { value: ThemeChoice; label: string }[] = [
  { value: 'auto', label: "Automatic: follow this device's light and contrast settings" },
  { value: 'cinema', label: 'Cinema: dark' },
  { value: 'matinee', label: 'Matinee: light' },
  { value: 'projector', label: 'Projector: high contrast' },
];

/** The select's value for "type a code instead". */
export const OTHER = 'other';

export type TextSize = (typeof TEXT_SIZES)[number]['value'];
export type TextColour = (typeof TEXT_COLOURS)[number]['value'];
export type Background = (typeof BACKGROUNDS)[number]['value'];
export type Edge = (typeof EDGES)[number]['value'];
/**
 * `auto`, or a ceiling in kbps as digits. Usually one of QUALITIES, but another device, or a limit lowered
 * after a save, can leave any value from 100 to 1000000 on the server, and it's kept as it is.
 */
export type Quality = (typeof QUALITIES)[number]['value'] | `${number}`;

/** The lowest and highest ceilings the server takes, in kbps. */
export const MIN_QUALITY_KBPS = 100;
export const MAX_QUALITY_KBPS = 1_000_000;

const isQuality = (v: unknown): v is Quality =>
  v === 'auto' || (typeof v === 'string' && /^\d{3,7}$/.test(v) && Number(v) >= MIN_QUALITY_KBPS && Number(v) <= MAX_QUALITY_KBPS);

/** A rate in words: `8 Mbps`, `2.5 Mbps`, `800 kbps`. */
export const rateWords = (kbps: number) => (kbps >= 1000 ? `${Number((kbps / 1000).toFixed(1))} Mbps` : `${kbps} kbps`);

/** The quality choices to offer: the usual ones, and the saved one too when it isn't one of them. */
export function qualityOptions(current: Quality): { value: Quality; label: string }[] {
  const usual: { value: Quality; label: string }[] = QUALITIES.map((q) => ({ value: q.value, label: q.label }));
  if (usual.some((q) => q.value === current)) return usual;
  return [...usual, { value: current, label: `Up to ${rateWords(Number(current))}` }];
}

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
  /** How the app looks (DS-005). */
  appearance: ThemeChoice;
}

export const DEFAULTS: Settings = {
  subtitles: { size: 'medium', colour: 'white', background: 'see-through', edge: 'none' },
  quality: 'auto',
  audioLanguage: '',
  subtitleLanguage: '',
  appearance: 'auto',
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
    quality: isQuality(v['quality']) ? v['quality'] : DEFAULTS.quality,
    audioLanguage: lang(v['audioLanguage']),
    subtitleLanguage: lang(v['subtitleLanguage']),
    appearance: readThemeChoice(v['appearance']),
  };
}

/** Whose settings: one server, one account, one profile. */
export interface SettingsOwner {
  serverId: string;
  userId: string;
  profileId: string;
}

/** Where an older version of this screen kept a profile's settings on this browser. Read once, then deleted. */
export const settingsKey = (owner: SettingsOwner) => `mp-settings:${owner.serverId}:${owner.userId}:${owner.profileId}`;

/** The server's document. Fields it doesn't know (and this app doesn't either) are kept in it as they came. */
export type ServerSettings = components['schemas']['ProfileSettings'];
type Doc = Record<string, unknown>;

const isDoc = (v: unknown): v is Doc => typeof v === 'object' && v !== null && !Array.isArray(v);

/** The server writes `see_through` for this app's `see-through`; the rest are spelt the same. */
const toServerBackground = (b: Background) => (b === 'see-through' ? 'see_through' : b);
const fromServerBackground = (b: unknown) => (b === 'see_through' ? 'see-through' : b);

/** The server's document in this app's words. Anything missing, unknown or damaged reads as its default. */
export function fromServer(doc: unknown): Settings {
  const d = isDoc(doc) ? doc : {};
  const s = isDoc(d['subtitles']) ? d['subtitles'] : {};
  const kbps = d['quality_cap_kbps'];
  return readSettings({
    subtitles: { ...s, background: fromServerBackground(s['background']) },
    quality: typeof kbps === 'number' && Number.isInteger(kbps) ? String(kbps) : 'auto',
    audioLanguage: d['audio_language'],
    subtitleLanguage: d['subtitle_language'],
    appearance: d['appearance'],
  });
}

/**
 * These settings as the server's document, over `base` (the last document the server gave): every field
 * this app doesn't know is sent back as it came, at the top and inside `subtitles`. With `styleOnly` (a
 * child's own profile), only how subtitles look is taken from `settings`; the rest is `base`'s, which the
 * server takes as unchanged.
 */
export function toServer(settings: Settings, base: Doc, styleOnly = false): Doc {
  const doc = JSON.parse(JSON.stringify(base)) as Doc;
  const version = doc['version'];
  doc['version'] = typeof version === 'number' && Number.isInteger(version) && version >= 1 ? version : 1;
  doc['subtitles'] = {
    ...(isDoc(doc['subtitles']) ? doc['subtitles'] : {}),
    size: settings.subtitles.size,
    colour: settings.subtitles.colour,
    background: toServerBackground(settings.subtitles.background),
    edge: settings.subtitles.edge,
  };
  if (!styleOnly) {
    doc['quality_cap_kbps'] = settings.quality === 'auto' ? null : Number(settings.quality);
    doc['audio_language'] = settings.audioLanguage || null;
    doc['subtitle_language'] = settings.subtitleLanguage || null;
    // Written once someone has chosen, so a profile that never did keeps the server's document as it was.
    if (settings.appearance !== 'auto' || 'appearance' in doc) doc['appearance'] = settings.appearance;
  }
  return doc;
}

const KNOWN_TOP = ['version', 'subtitles', 'quality_cap_kbps', 'audio_language', 'subtitle_language', 'appearance'];
const KNOWN_STYLE = ['size', 'colour', 'background', 'edge'];

/**
 * Whether the server has nothing saved for the profile. It answers a profile that never saved with the
 * defaults, so a document that is exactly the defaults, with nothing else in it, counts as none.
 */
export function isUnsaved(doc: Doc): boolean {
  const style = isDoc(doc['subtitles']) ? doc['subtitles'] : {};
  return (
    Object.keys(doc).every((k) => KNOWN_TOP.includes(k)) &&
    Object.keys(style).every((k) => KNOWN_STYLE.includes(k)) &&
    JSON.stringify(fromServer(doc)) === JSON.stringify(DEFAULTS)
  );
}

/** A refusal or failure, said in plain words, and the field it's about, if one. */
export interface SettingsProblem {
  message: string;
  field?: 'quality' | 'audioLanguage' | 'subtitleLanguage' | undefined;
  /** A child's profile: only how subtitles look can change. */
  locked?: boolean | undefined;
  /** The server couldn't be reached, so trying again may work. */
  unreachable?: boolean | undefined;
}

/** Thrown by `load`, `reload` and `save`, with what to say. */
export class SettingsError extends Error {
  constructor(readonly problem: SettingsProblem) {
    super(problem.message);
    this.name = 'SettingsError';
  }
}

/** What the screen says beside Quality when the server refuses a ceiling above the profile's limit. */
export function qualityLimitMessage(maxKbps: number | null | undefined): string {
  const limit = maxKbps ? `up to ${rateWords(maxKbps)}` : 'only up to a limit the server sets';
  return `This profile can stream ${limit}, so its quality can't be set higher. Pick a lower one, or Automatic.`;
}

/** Why a child's profile can change only how subtitles look. */
export const LOCKED_MESSAGE =
  'On a kids profile, only how subtitles look can be changed here. A grown-up sets the quality and languages from their own profile.';

const LANGUAGE_REFUSED = "The server didn't take this language code. Check it, or pick a language from the list.";
const UNREACHABLE = "the server couldn't be reached. Check the connection, then try again.";

function saveProblem(status: number, problem: components['schemas']['Problem'] | undefined, maxKbps: number | null | undefined): SettingsProblem {
  const code = problem?.code;
  if (code === 'PROFILE.QUALITY_ABOVE_LIMIT') return { field: 'quality', message: qualityLimitMessage(maxKbps) };
  if (code === 'PROFILE.SETTING_LOCKED') return { locked: true, message: LOCKED_MESSAGE };
  const fields = (problem?.errors ?? []).map((e) => e.field);
  if (fields.includes('audio_language')) return { field: 'audioLanguage', message: LANGUAGE_REFUSED };
  if (fields.includes('subtitle_language')) return { field: 'subtitleLanguage', message: LANGUAGE_REFUSED };
  if (fields.includes('quality_cap_kbps')) return { field: 'quality', message: "The server didn't take this quality. Pick another, or Automatic." };
  if (status === 413) return { message: "Your settings weren't saved: they're larger than the server keeps for a profile." };
  return { message: `Your settings weren't saved. ${problem?.title ?? `The server answered ${status}.`}` };
}

export interface SettingsStoreOptions {
  /**
   * This browser's localStorage, where an older version of this screen kept them: read once, sent to the
   * server if it has none, then deleted. Undefined on a shared computer, so it's never touched there.
   */
  legacy?: StorageLike | undefined;
  /** A child's own profile: only how subtitles look can change. */
  styleOnly?: boolean | undefined;
  /** The profile's quality limit, to say it in words and to keep moved settings under it. */
  maxKbps?: number | null | undefined;
}

/** One profile's settings, on the server. */
export class SettingsStore {
  /** The last document the server gave, so fields this app doesn't know go back with the next save. */
  private base: Doc = toServer(DEFAULTS, {});

  constructor(
    private readonly client: ApiClient,
    private readonly owner: SettingsOwner,
    private readonly options: SettingsStoreOptions = {},
  ) {}

  /** Reads them from the server. The first time, settings left on this browser go to the server if it has none. */
  async load(): Promise<Settings> {
    const doc = await this.read();
    this.base = (await this.moveFromBrowser(doc)) ?? doc;
    return fromServer(this.base);
  }

  /** Reads them again, after another device saved. */
  async reload(): Promise<Settings> {
    this.base = await this.read();
    return fromServer(this.base);
  }

  /** Saves them, and gives back what the server kept (it tidies language codes, for one). */
  async save(settings: Settings): Promise<Settings> {
    this.base = await this.write(toServer(settings, this.base, this.options.styleOnly));
    return fromServer(this.base);
  }

  private async read(): Promise<Doc> {
    let answer;
    try {
      answer = await this.client.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: this.owner.profileId } } });
    } catch {
      throw new SettingsError({ message: `Your settings couldn't be read: ${UNREACHABLE}`, unreachable: true });
    }
    if (isDoc(answer.data)) return answer.data;
    throw new SettingsError({ message: `Your settings couldn't be read. ${answer.error?.title ?? `The server answered ${answer.response.status}.`}` });
  }

  private async write(doc: Doc): Promise<Doc> {
    let answer;
    try {
      answer = await this.client.PUT('/api/v1/profiles/{profile_id}/settings', {
        params: { path: { profile_id: this.owner.profileId } },
        body: doc as ServerSettings,
      });
    } catch {
      throw new SettingsError({ message: `Your settings weren't saved: ${UNREACHABLE}`, unreachable: true });
    }
    if (isDoc(answer.data)) return answer.data;
    throw new SettingsError(saveProblem(answer.response.status, answer.error, this.options.maxKbps));
  }

  /**
   * Settings an older version of this screen kept on this browser, moved to the server if it has none for
   * this profile. Gives the server's document after the move, or undefined when nothing moved. The copy on
   * the browser is deleted once the server has them, has its own, or refuses them; it stays only when the
   * server couldn't be reached, to try again at the next open.
   */
  private async moveFromBrowser(doc: Doc): Promise<Doc | undefined> {
    const storage = this.options.legacy;
    if (!storage) return undefined;
    const key = settingsKey(this.owner);
    let raw: string | null;
    try {
      raw = storage.getItem(key);
    } catch {
      return undefined;
    }
    if (!raw) return undefined;
    const forget = () => {
      try {
        storage.removeItem(key);
      } catch {
        // Refused: the server's copy is no longer empty, so it isn't moved again anyway.
      }
    };
    if (!isUnsaved(doc)) {
      forget();
      return undefined;
    }
    let local: Settings;
    try {
      local = readSettings(JSON.parse(raw));
    } catch {
      forget();
      return undefined;
    }
    // Kept under the profile's limit, so the server takes it.
    const max = this.options.maxKbps;
    if (max && local.quality !== 'auto' && Number(local.quality) > max) local = { ...local, quality: `${max}` };
    try {
      const saved = await this.write(toServer(local, doc, this.options.styleOnly));
      forget();
      return saved;
    } catch (error) {
      if (!(error instanceof SettingsError && error.problem.unreachable)) forget();
      return undefined;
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
  /** Only from the server: a ceiling above the profile's limit. */
  quality?: string | undefined;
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
  appearance: ThemeChoice;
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
  return {
    settings: readSettings({ subtitles: form.subtitles, quality: form.quality, audioLanguage, subtitleLanguage, appearance: form.appearance }),
  };
}

/** The hint under quality when the server caps this profile lower than some choices. */
export function qualityHint(maxKbps: number | null | undefined): string {
  const base = 'The highest quality to stream at when a film starts.';
  if (!maxKbps) return base;
  return `${base} The server limits this profile to ${rateWords(maxKbps)}, so it can't be set higher.`;
}
