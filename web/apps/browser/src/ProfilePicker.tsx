import { For, onMount, Show, type JSX } from 'solid-js';
import { nextIndex, profileLabel } from './profiles';
import type { Profile } from './server';

/**
 * "Who's watching?" (WEB-036, GP-3): one row of profiles, focus on the last one used. Tab reaches the row
 * once (one tab stop, a roving tabindex), arrows and Home/End move along it, and Enter or a click picks.
 * Child profiles carry a "Kids" tag, and one that will ask for a PIN a "PIN" tag (GP-3's lock). Plain
 * layout on the existing tokens; the look waits for DS-005.
 */
export function ProfilePicker(props: {
  profiles: Profile[];
  /** The profile focused first. */
  focusId: string | undefined;
  /** The profile used last, which the screen reader names as such. */
  lastId: string | undefined;
  /** Whether picking this profile asks for a PIN first. */
  needsPin?: (profile: Profile) => boolean;
  disabled: boolean;
  onPick: (profile: Profile) => void;
  /** From Switch profile: a way back without changing anything. */
  onCancel?: () => void;
}): JSX.Element {
  const buttons: HTMLButtonElement[] = [];

  const move = (from: number, event: KeyboardEvent) => {
    const to = nextIndex(event.key, from, props.profiles.length);
    if (to === undefined) return;
    event.preventDefault();
    for (const [i, b] of buttons.entries()) b.tabIndex = i === to ? 0 : -1;
    buttons[to]?.focus();
  };

  onMount(() => {
    const first = Math.max(
      0,
      props.profiles.findIndex((p) => p.id === props.focusId),
    );
    buttons[first]?.focus();
  });

  return (
    <section class="app__card" aria-labelledby="profiles-heading">
      <h1 class="app__title" id="profiles-heading">
        Who's watching?
      </h1>
      <ul class="app__profiles" aria-labelledby="profiles-heading">
        <For each={props.profiles}>
          {(profile, index) => (
            <li>
              <button
                ref={(el) => (buttons[index()] = el)}
                class="app__profile"
                type="button"
                tabIndex={profile.id === props.focusId ? 0 : -1}
                aria-label={profileLabel(profile, index(), props.profiles.length, profile.id === props.lastId, props.needsPin?.(profile) ?? false)}
                // Not `disabled`, which would drop focus from the row while a pick is under way.
                aria-disabled={props.disabled}
                onKeyDown={(event) => move(index(), event)}
                onClick={() => {
                  if (!props.disabled) props.onPick(profile);
                }}
              >
                <span class="app__avatar" aria-hidden="true">
                  {Array.from(profile.name.trim())[0]?.toUpperCase() ?? '?'}
                </span>
                <span>{profile.name}</span>
                <Show when={profile.is_child}>
                  <span class="app__tag" aria-hidden="true">
                    Kids
                  </span>
                </Show>
                <Show when={props.needsPin?.(profile)}>
                  <span class="app__tag" aria-hidden="true">
                    PIN
                  </span>
                </Show>
              </button>
            </li>
          )}
        </For>
      </ul>
      <Show when={props.onCancel}>
        {(cancel) => (
          <button class="app__back" type="button" onClick={() => cancel()()}>
            Cancel
          </button>
        )}
      </Show>
    </section>
  );
}
