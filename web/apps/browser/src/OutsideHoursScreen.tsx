// "It's outside viewing hours" (WEB-036, SRV-037): what a child's profile shows outside its time windows,
// when the server refuses its libraries, items, search, home and playback. Calm words, the hours if the
// session gives them, and two ways on: Switch profile (which asks for the PIN) and Check again. Loaded only
// when it's needed.
import { Button } from '@web/ui/button';
import { For, Match, onMount, Switch, type JSX } from 'solid-js';
import { describeHours, zoneWords, type TimeWindow } from './viewing-hours';
import './pins.css';

export function OutsideHoursScreen(props: {
  name: string;
  windows: readonly TimeWindow[] | null | undefined;
  busy: boolean;
  onSwitch: () => void;
  onCheck: () => void;
}): JSX.Element {
  let heading: HTMLHeadingElement | undefined;
  // Focus goes to the heading, so a screen reader says where it is now.
  onMount(() => heading?.focus());
  const hours = () => describeHours(props.windows);
  return (
    <section class="app__card app__outside" aria-labelledby="outside-heading">
      <h1 class="app__title" id="outside-heading" tabIndex={-1} ref={(el) => (heading = el)}>
        It's outside viewing hours
      </h1>
      <Switch>
        <Match when={hours().kind === 'windows' && (hours() as { lines: string[] }).lines}>
          {(lines) => (
            <>
              <p class="app__body">{props.name}'s profile can be used at these times:</p>
              <ul class="app__hours">
                <For each={lines()}>{(line) => <li>{line}</li>}</For>
              </ul>
              <p class="app__body">{zoneWords(undefined)}</p>
            </>
          )}
        </Match>
        <Match when={hours().kind === 'never'}>
          <p class="app__body">{props.name}'s profile isn't set to be used at any time just now.</p>
        </Match>
        <Match when={hours().kind === 'any'}>
          <p class="app__body">{props.name}'s profile can't be used just now.</p>
        </Match>
      </Switch>
      <p class="app__body">Ask a grown-up if you'd like to watch something else.</p>
      <div class="app__pin-actions">
        <Button variant="primary" onClick={() => props.onSwitch()}>
          Switch profile
        </Button>
        <Button loading={props.busy} onClick={() => props.onCheck()}>
          Check again
        </Button>
      </div>
    </section>
  );
}
