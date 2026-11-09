// WEB-019, DS-005: the top of a details page (GP-6): an overline saying what it is, the title as the page's
// heading (its one serif title), then one line of facts (year · rating · running time) and the summary.
// Lines with nothing to say are left out, not shown empty. A blank title shows "Untitled", so the page
// always has a heading to land on. Artwork, the backdrop and an expandable summary wait for the server's
// artwork and the component specs (DS-100).
import { Show, type JSX } from 'solid-js';
import { UNTITLED } from './PosterCard';
import './details-header.css';

export interface DetailsHeaderProps {
  title: string;
  /** The heading's id, so the page's section can be named by it (`aria-labelledby`). */
  headingId: string;
  /** A kicker above the title, in sentence case ("Film"); drawn in capitals by style. */
  overline?: string | undefined;
  /** "1998 · PG · 1 h 52 min". */
  facts?: string | undefined;
  summary?: string | null | undefined;
}

export function DetailsHeader(props: DetailsHeaderProps): JSX.Element {
  return (
    <div class="ui-details-header">
      <Show when={props.overline?.trim()}>{(text) => <p class="ui-details-header__overline">{text()}</p>}</Show>
      <h1 class="ui-details-header__title" id={props.headingId}>
        {props.title.trim() || UNTITLED}
      </h1>
      <Show when={props.facts?.trim()}>{(facts) => <p class="ui-details-header__facts">{facts()}</p>}</Show>
      <Show when={props.summary?.trim()}>{(text) => <p class="ui-details-header__summary">{text()}</p>}</Show>
    </div>
  );
}
