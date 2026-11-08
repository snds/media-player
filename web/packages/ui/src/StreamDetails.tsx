import { For, Show, type JSX } from 'solid-js';
import { describeAnswer, type PlaybackAnswer } from './stream-details';
import './stream-details.css';

/**
 * WEB-056: how this film reaches the device, and why. A plain layout on the existing tokens: the player
 * chrome's look waits for WEB-050 and the visual direction (DS-005).
 */
export function StreamDetails(props: { answer: PlaybackAnswer; headingId?: string }): JSX.Element {
  const view = () => describeAnswer(props.answer);
  const id = () => props.headingId ?? 'stream-details-heading';
  return (
    <section class="stream-details" aria-labelledby={id()}>
      <h2 class="stream-details__title" id={id()}>
        Stream details
      </h2>
      <p class="stream-details__mode">{view().mode}</p>
      <p class="stream-details__meaning">{view().meaning}</p>
      <dl class="stream-details__facts">
        <dt>Picture</dt>
        <dd>{view().picture}</dd>
        <dt>Sound</dt>
        <dd>{view().sound}</dd>
        <Show when={view().engine}>
          <dt>Player</dt>
          <dd>{view().engine}</dd>
        </Show>
        <Show when={view().step}>
          <dt>Route</dt>
          <dd>{view().step}</dd>
        </Show>
      </dl>
      <Show when={view().reasons.length > 0} fallback={<p class="stream-details__meaning">Nothing needed changing.</p>}>
        <h3 class="stream-details__subtitle">Why</h3>
        <ul class="stream-details__reasons">
          <For each={view().reasons}>
            {(reason) => (
              <li class="stream-details__reason" data-severity={reason.severity}>
                <span class="stream-details__audience">{reason.audience}</span>
                <span class="stream-details__message">{reason.message}</span>
                <code class="stream-details__code">{reason.code}</code>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </section>
  );
}
