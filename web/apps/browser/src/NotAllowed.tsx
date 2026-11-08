import type { JSX } from 'solid-js';

/** What a screen this sign-in may not open shows instead: plain words and one way back. `who` says who may. */
export function NotAllowed(props: { onBack: () => void; who?: string }): JSX.Element {
  return (
    <section class="app__card" aria-labelledby="not-allowed-heading">
      <h1 class="app__title" id="not-allowed-heading">
        You can't open this
      </h1>
      <p class="app__body">{props.who ?? "Only the server's owner and admins can see this. Ask one of them if you need it."}</p>
      <button class="app__back" type="button" onClick={() => props.onBack()}>
        Back to Home
      </button>
    </section>
  );
}
