// DS-005: every pair README.md ("Which token goes where" and "Contrast, measured") says is drawn together,
// and how much contrast each needs: 4.5:1 for text, 7:1 for text in projector, 3:1 for control edges, the
// focus ring and a progress fill against its track. A see-through colour is laid over what it sits on.
import { flatten, ratio } from './wcag';

export interface Pair {
  /** What is drawn, for the failure message. */
  what: string;
  /** The foreground, laid over the background. */
  fg: string;
  /** The background, bottom layer first. */
  bg: string[];
  kind: 'text' | 'edge';
}

const SURFACES = ['--surface-0', '--surface-1', '--surface-2', '--surface-3'];
const ART = ['--media-1', '--media-2', '--media-3', '--media-4', '--media-hero'];

export function pairs(): Pair[] {
  const list: Pair[] = [];
  const text = (fg: string, ...bg: string[]) => list.push({ what: `${fg} on ${bg.join(' over ')}`, fg, bg: bg.reverse(), kind: 'text' });
  const edge = (fg: string, ...bg: string[]) => list.push({ what: `${fg} on ${bg.join(' over ')}`, fg, bg: bg.reverse(), kind: 'edge' });

  // The page, nav, dialogs, cards without art and fields.
  for (const s of ['--surface-0', '--surface-1', '--surface-3']) for (const ink of ['--ink', '--ink-muted', '--ink-subtle']) text(ink, s);
  // The feature banner.
  for (const ink of ['--ink', '--ink-muted', '--accent-text']) text(ink, '--surface-2');
  // Quiet buttons and chips, on the page or in a dialog.
  for (const s of ['--surface-0', '--surface-1']) for (const f of ['--fill-quiet', '--fill-quiet-hover']) text('--ink', f, s);
  // The main action.
  for (const f of ['--accent', '--accent-hover']) text('--accent-ink', f);
  // Amber words.
  for (const s of ['--surface-0', '--surface-1', '--surface-2']) text('--accent-text', s);
  // Artwork, and controls on it.
  for (const a of ART) {
    text('--on-media', a);
    text('--on-media', '--scrim-media', a);
  }
  // Status, on the page, in a dialog, and on its own tint.
  for (const status of ['--success', '--warning', '--danger']) for (const s of ['--surface-0', '--surface-1', `${status}-surface`]) text(status, s);
  // A destructive button.
  text('--on-danger', '--danger');

  // Edges of buttons and fields, and the focus ring, on every surface.
  for (const s of SURFACES) {
    edge('--border-control', s);
    edge('--focus-ring', s);
  }
  // Progress, against its track, on a surface and on art.
  for (const s of ['--surface-0', '--surface-1', '--surface-3']) list.push({ what: `--progress-fill against --progress-track on ${s}`, fg: '--progress-fill', bg: [s, '--progress-track'], kind: 'edge' });
  for (const a of ART.slice(0, 4))
    list.push({ what: `--progress-fill-media against --progress-track-media on ${a}`, fg: '--progress-fill-media', bg: [a, '--progress-track-media'], kind: 'edge' });
  return list;
}

/** The least contrast a pair needs in a theme. */
export const needed = (pair: Pair, theme: string) => (pair.kind === 'edge' ? 3 : theme === 'projector' ? 7 : 4.5);

/** A pair's contrast in one theme's values. */
export function measure(pair: Pair, values: Record<string, string>): number {
  const get = (name: string) => {
    const v = values[name];
    if (!v) throw new Error(`${name} has no value`);
    return v;
  };
  const bg = flatten(...pair.bg.map(get));
  const fg = flatten(...pair.bg.map(get), get(pair.fg));
  return ratio(fg, bg);
}
