// WEB-019: the poster card, one film, show, season, episode or library on a rail or in a grid. It is a
// native <button>: Enter and Space open it, and the rail or grid around it decides which card holds the tab
// stop (its tabIndex) and where the arrows go. Plain Solid, no Ark UI, so Home can carry it in the first
// download.
//
// What it shows, top to bottom: the artwork, if there is any and it loads; the title; a small note (a year,
// "38 min left"); a Watched mark; and a bar for how far it's been watched. With no artwork, or artwork that
// fails to load, the card is a plain tile with the title, which is how every card looks until the server
// has artwork. The look waits for the visual direction (DS-005) and the component specs (DS-100).
import { createEffect, createSignal, on, Show, splitProps, type JSX } from 'solid-js';
import './poster-card.css';

/** What a card shows. A rail or grid builds one per item. */
export interface PosterCardContent {
  /** The visible title. A blank one shows "Untitled". Long titles wrap to two lines and are cut there. */
  title: string;
  /** A small line under the title, such as the year or "38 min left". */
  note?: string | undefined;
  /**
   * What a screen reader says for the card, such as "The Quiet Hill, film, 1998, 1 of 12". Without it, the
   * card is named by its title and note. The Watched mark is added to it either way.
   */
  label?: string | undefined;
  /** The artwork's address. Missing, or failing to load: the card is a plain title tile. */
  art?: string | undefined;
  /** Watched to the end. */
  watched?: boolean | undefined;
  /**
   * How far it's been watched, 0 to 1, drawn as a bar. The bar is only a picture, so the screen reader
   * isn't told it twice: say it in words in `note` (the screens say the time left).
   */
  progress?: number | undefined;
}

export interface PosterCardProps
  extends PosterCardContent,
    Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, 'class' | 'title' | 'children' | 'aria-label' | 'type'> {
  /** Extra classes, for layout only. */
  class?: string;
}

/** The words a blank title shows as. */
export const UNTITLED = 'Untitled';

/**
 * The card's spoken name: the screen's label, or else the title and note ("Brightwater, 1998"), with
 * "watched" added when it is. Built here rather than left to the card's text, which a screen reader can
 * run together ("Brightwater1998").
 */
export function cardName(content: Pick<PosterCardContent, 'title' | 'note' | 'label' | 'watched'>): string {
  const base = content.label ?? [content.title.trim() || UNTITLED, content.note ?? ''].filter(Boolean).join(', ');
  return content.watched ? `${base}, watched` : base;
}

/** The bar's share, kept between 0 and 1; anything that isn't a number draws no bar. */
export function progressShare(progress: number | undefined): number | undefined {
  if (progress === undefined || !Number.isFinite(progress)) return undefined;
  return Math.min(1, Math.max(0, progress));
}

export function PosterCard(props: PosterCardProps): JSX.Element {
  const [own, rest] = splitProps(props, ['title', 'note', 'label', 'art', 'watched', 'progress', 'class']);
  // Artwork that fails to load falls back to the title tile; new artwork gets a fresh try.
  const [broken, setBroken] = createSignal(false);
  createEffect(on(() => own.art, () => setBroken(false), { defer: true }));
  const art = () => (own.art && !broken() ? own.art : undefined);
  const share = () => progressShare(own.progress);

  return (
    <button
      {...rest}
      type="button"
      class={own.class ? `ui-poster-card ${own.class}` : 'ui-poster-card'}
      data-art={art() ? 'image' : 'none'}
      aria-label={cardName(own)}
    >
      <Show when={art()}>
        {(src) => (
          // The card's name says what it is, so the picture has no words of its own.
          <img class="ui-poster-card__art" src={src()} alt="" loading="lazy" decoding="async" onError={() => setBroken(true)} />
        )}
      </Show>
      <span class="ui-poster-card__title">{own.title.trim() || UNTITLED}</span>
      <Show when={own.note}>{(note) => <span class="ui-poster-card__note">{note()}</span>}</Show>
      <Show when={own.watched}>
        <span class="ui-poster-card__watched">Watched</span>
      </Show>
      <Show when={share() !== undefined}>
        <span class="ui-poster-card__progress" aria-hidden="true">
          <span class="ui-poster-card__progress-fill" style={{ 'inline-size': `${(share() ?? 0) * 100}%` }} />
        </span>
      </Show>
    </button>
  );
}
