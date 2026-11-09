// DS-005: which Warm Cinema mode the app is drawn in, and the device's form and motion.
//
// The modes are `cinema` (the dark warm room, the default), `matinee` (light) and `projector` (high
// contrast). A person picks one in Settings, or Automatic, which follows the system: `prefers-contrast:
// more` picks projector, `prefers-color-scheme: light` picks matinee, anything else cinema. The chosen mode
// is set as `data-theme` on <html>, which tokens.css switches on. Before the app sets it, tokens.css follows
// the system by itself, so the first paint is already right.
import { THEMES, type Theme } from '@web/tokens';

export { THEMES, type Theme };

/** What a person can choose: a mode, or Automatic. */
export type ThemeChoice = 'auto' | Theme;
export const THEME_CHOICES: readonly ThemeChoice[] = ['auto', ...THEMES];

export type Form = 'handheld' | 'desktop' | 'tv';
export type Motion = 'full' | 'reduced';

export interface DSMode {
  form: Form;
  theme: Theme;
  motion: Motion;
}

type MatchMedia = (query: string) => { matches: boolean };

const defaultMatch: MatchMedia = (q) => window.matchMedia(q);

/** The mode the system asks for, when the person chose Automatic. */
export function systemTheme(matchMedia: MatchMedia = defaultMatch): Theme {
  if (matchMedia('(prefers-contrast: more)').matches) return 'projector';
  if (matchMedia('(prefers-color-scheme: light)').matches) return 'matinee';
  return 'cinema';
}

/** Matinee is for phone and web in daylight; a TV is always in a dark room, so it gets cinema instead. */
const forForm = (theme: Theme, form: Form): Theme => (form === 'tv' && theme === 'matinee' ? 'cinema' : theme);

/** Any value as a choice: anything unknown reads as Automatic. */
export const readThemeChoice = (v: unknown): ThemeChoice => (THEME_CHOICES.includes(v as ThemeChoice) ? (v as ThemeChoice) : 'auto');

/** The mode to draw in for a choice. */
export function resolveTheme(choice: ThemeChoice, form: Form, matchMedia: MatchMedia = defaultMatch): Theme {
  return forForm(choice === 'auto' ? systemTheme(matchMedia) : choice, form);
}

/** Picks the form, mode and motion from what the system reports. TV shells will set the form directly. */
export function detectMode(matchMedia: MatchMedia = defaultMatch): DSMode {
  const form: Form = matchMedia('(pointer: coarse)').matches ? 'handheld' : 'desktop';
  return {
    form,
    theme: resolveTheme('auto', form, matchMedia),
    motion: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'reduced' : 'full',
  };
}

/** Sets the attributes tokens.css switches on. */
export function applyMode(mode: Partial<DSMode>, root: HTMLElement = document.documentElement): DSMode {
  const m: DSMode = { form: mode.form ?? 'desktop', theme: 'cinema', motion: mode.motion ?? 'full' };
  m.theme = forForm(mode.theme ?? 'cinema', m.form);
  root.dataset['form'] = m.form;
  root.dataset['theme'] = m.theme;
  root.dataset['motion'] = m.motion;
  return m;
}

type WatchableMedia = (query: string) => { matches: boolean; addEventListener?: (type: 'change', fn: () => void) => void };

/**
 * Keeps <html>'s mode on a person's choice. With Automatic it follows the system as it changes (a phone
 * going light at sunrise, say). `choose` changes the choice; the mode it draws in is returned.
 */
export function themeKeeper(form: Form, root: HTMLElement = document.documentElement, matchMedia: WatchableMedia = (q) => window.matchMedia(q)) {
  let choice: ThemeChoice = 'auto';
  const draw = () => {
    const theme = resolveTheme(choice, form, matchMedia);
    root.dataset['theme'] = theme;
    root.dataset['themeChoice'] = choice;
    return theme;
  };
  for (const q of ['(prefers-contrast: more)', '(prefers-color-scheme: light)']) {
    matchMedia(q).addEventListener?.('change', () => {
      if (choice === 'auto') draw();
    });
  }
  draw();
  return {
    choose(next: ThemeChoice): Theme {
      choice = next;
      return draw();
    },
    get choice(): ThemeChoice {
      return choice;
    },
  };
}

export type ThemeKeeper = ReturnType<typeof themeKeeper>;
