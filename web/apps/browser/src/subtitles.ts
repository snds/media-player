// WEB-054, WEB-055: the player's subtitle menu and its rules, kept apart from the screen so they test without
// a DOM.
//
// The play start's answer lists every subtitle track the film offers (SRV-100): its own, then files beside it.
// The server marks the one it picked (`chosen`: from the profile's saved subtitle language, or a forced track
// in the sound's language). A text track the server can give has a `url`, which answers WebVTT. Pictures
// (PGS, VobSub, DVB) have none: they're shown in the menu, explained, and can't be picked, since this player
// draws only text. A track the server can't read answers 409, which is said beside the menu in plain words.
//
// The words are drawn by the browser itself, from a <track> on the <video>, and styled through `::cue` with
// the person's saved style (subtitle-style.css), so they show in full screen too.
import type { components } from '@web/api';

export type Subtitle = components['schemas']['PlaybackSubtitle'];

/** The menu's value for no subtitles. */
export const OFF = 'off';

/** One choice in the menu. */
export interface SubtitleOption {
  /** `off`, or the track's id as text. */
  value: string;
  /** Its name, in plain words. */
  label: string;
  /** Pictures, or text the server can't give: shown, so it isn't silently missing, but not pickable. */
  disabled: boolean;
  track?: Subtitle | undefined;
}

/** A language's name in English (`pt-BR` → "Portuguese (Brazil)"), or undefined for a code nobody knows. */
export function languageName(code: string | null | undefined): string | undefined {
  if (!code) return undefined;
  try {
    const name = new Intl.DisplayNames(['en'], { type: 'language' }).of(code);
    // An unknown code comes back as itself.
    return name && name.toLowerCase() !== code.toLowerCase() ? name : undefined;
  } catch {
    return undefined;
  }
}

/** Whether this player can show a track: text, with a WebVTT address from the server. */
export const canShow = (t: Subtitle) => t.kind === 'text' && !!t.url;

/** A track's name: its language, then what's special about it, then its own title if that says more. */
export function trackLabel(t: Subtitle): string {
  const language = languageName(t.language) ?? 'Unknown language';
  const notes: string[] = [];
  if (t.is_forced) notes.push('only when another language is spoken');
  if (t.is_hearing_impaired) notes.push('with sounds described');
  const title = t.title?.trim();
  if (title && title.toLowerCase() !== language.toLowerCase()) notes.push(title);
  if (t.kind === 'image') notes.push("pictures, which this player can't show yet");
  else if (!t.url) notes.push("the server can't convert this one");
  return notes.length ? `${language}: ${notes.join(', ')}` : language;
}

/**
 * The menu: Off, then each track in the server's order. Two tracks with the same name are numbered, so each
 * can be told apart. Pictures and text the server can't give are listed, disabled, with why in their name.
 */
export function subtitleOptions(tracks: readonly Subtitle[]): SubtitleOption[] {
  const labels = tracks.map(trackLabel);
  const counts = new Map<string, number>();
  for (const l of labels) counts.set(l, (counts.get(l) ?? 0) + 1);
  const seen = new Map<string, number>();
  const options = tracks.map((track, i) => {
    let label = labels[i]!;
    if (counts.get(label)! > 1) {
      const n = (seen.get(label) ?? 0) + 1;
      seen.set(label, n);
      label = `${label} (${n})`;
    }
    return { value: String(track.id), label, disabled: !canShow(track), track };
  });
  return [{ value: OFF, label: 'Off', disabled: false }, ...options];
}

/** What shows at first: the server's pick, if this player can show it; otherwise nothing. */
export function initialChoice(tracks: readonly Subtitle[]): string {
  const chosen = tracks.find((t) => t.chosen);
  return chosen && canShow(chosen) ? String(chosen.id) : OFF;
}

/**
 * A line under the menu when something can't be picked: the server chose pictures, or some tracks are
 * pictures. Undefined when every track can be shown.
 */
export function menuNote(tracks: readonly Subtitle[]): string | undefined {
  const chosen = tracks.find((t) => t.chosen);
  if (chosen && chosen.kind === 'image') {
    return `The subtitles picked for you (${languageName(chosen.language) ?? 'unknown language'}) are pictures, which this player can't show yet. Pick another, or leave them off.`;
  }
  if (tracks.some((t) => t.kind === 'image')) return "Some subtitles are pictures, which this player can't show yet, so they can't be picked.";
  if (tracks.some((t) => !canShow(t))) return "Some subtitles can't be picked: the server can't convert them for this player.";
  return undefined;
}

/** What a refused track (409) means, in plain words, by the server's code. */
export function refusalWords(code: string | undefined): string {
  switch (code) {
    case 'SUBTITLE.IMAGE_ONLY':
      return "These subtitles are pictures, which this player can't show yet. Pick another, or leave them off.";
    case 'SUBTITLE.UNREADABLE':
      return "These subtitles couldn't be read on the server, so they can't be shown. Pick another, or leave them off.";
    default:
      return "These subtitles can't be shown. Pick another, or leave them off.";
  }
}

/** A track's WebVTT, or why there isn't any, in words. */
export type Fetched = { ok: true; text: string } | { ok: false; message: string };

/** Fetches a track's WebVTT with the session's sign-in. A 409 is said by its code; anything else plainly. */
export async function fetchTrack(fetch: (input: string) => Promise<Response>, origin: string, track: Subtitle): Promise<Fetched> {
  if (!track.url) return { ok: false, message: refusalWords(track.kind === 'image' ? 'SUBTITLE.IMAGE_ONLY' : undefined) };
  let answer: Response;
  try {
    answer = await fetch(new URL(track.url, origin).toString());
  } catch {
    return { ok: false, message: "The subtitles couldn't be fetched: the server can't be reached. Try again in a moment." };
  }
  if (answer.ok) return { ok: true, text: await answer.text() };
  if (answer.status === 409) {
    let code: string | undefined;
    try {
      code = ((await answer.json()) as { code?: string }).code;
    } catch {
      code = undefined;
    }
    return { ok: false, message: refusalWords(code) };
  }
  return { ok: false, message: `The subtitles couldn't be fetched. The server answered ${answer.status}.` };
}

/**
 * Hands out a number for each pick, so that only the latest one's answer is used: arrows on a closed menu
 * pick each track in turn, and an earlier track's answer can arrive after a later one's.
 */
export class LatestPick {
  private n = 0;
  next(): number {
    return ++this.n;
  }
  isLatest(n: number): boolean {
    return n === this.n;
  }
}

/** The part of a VTTCue that says where it sits. */
export interface PlacedCue {
  line: number | 'auto';
  snapToLines: boolean;
}

/**
 * Moves each cue to the person's position: `top` puts it on the first line from the top; `bottom` gives it
 * back where the file put it. `originals` keeps each cue's own place, the first time it's moved.
 */
export function placeCues(cues: Iterable<PlacedCue>, position: string, originals: WeakMap<PlacedCue, PlacedCue>): void {
  for (const cue of cues) {
    if (!originals.has(cue)) originals.set(cue, { line: cue.line, snapToLines: cue.snapToLines });
    const own = originals.get(cue)!;
    if (position === 'top') {
      cue.snapToLines = true;
      cue.line = 0;
    } else {
      cue.snapToLines = own.snapToLines;
      cue.line = own.line;
    }
  }
}
