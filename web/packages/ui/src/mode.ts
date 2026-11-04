import { normaliseMode, type DSMode } from '@ds/tokens';

type MatchMedia = (query: string) => { matches: boolean };

/**
 * Picks the token mode from what the system reports. Dark is the default; light is a user setting, so it
 * isn't guessed here. TV shells will set the form directly when they exist.
 */
export function detectMode(matchMedia: MatchMedia = (q) => window.matchMedia(q)): DSMode {
  return normaliseMode({
    form: matchMedia('(pointer: coarse)').matches ? 'handheld' : 'desktop',
    theme: matchMedia('(prefers-contrast: more)').matches ? 'high-contrast' : 'dark',
    motion: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'reduced' : 'full',
  });
}

/** Sets the attributes that tokens.css switches on. */
export function applyMode(mode: Partial<DSMode>, root: HTMLElement = document.documentElement): DSMode {
  const m = normaliseMode(mode);
  root.dataset['form'] = m.form;
  root.dataset['theme'] = m.theme;
  root.dataset['motion'] = m.motion;
  return m;
}
