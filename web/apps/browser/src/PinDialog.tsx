// PIN entry (WEB-036, SRV-037) in the shared Dialog: one field that keeps digits only, read as a count of
// digits and never the digits (GP-3), a wrong PIN said beside the field, and the lockout in plain words
// with when it ends, if the server says. Loaded only when a PIN is asked for.
import { Button } from '@web/ui/button';
import { Dialog } from '@web/ui/dialog';
import { Status } from '@web/ui/feedback';
import { TextField } from '@web/ui/field';
import { createSignal, onCleanup, Show, untrack, type JSX } from 'solid-js';
import { busyMessage, checkPin, cleanPin, digitsEntered, lockedMessage, MAX_PIN_DIGITS, MIN_PIN_DIGITS, pinWords, WRONG_PIN, type PinPurpose } from './pin-entry';
import { sayError, type SwitchOutcome } from './server';
import './pins.css';

export interface PinDialogProps {
  purpose: PinPurpose;
  /** Whose PIN it is. */
  name: string;
  /** Sends the PIN. The dialog stays open on a refusal and says why; on success the app takes it away. */
  submit: (pin: string) => Promise<SwitchOutcome>;
  /** A lock already known from an earlier try (ms since 1970), or `true` when its end isn't known. */
  lockedUntil?: number | true | undefined;
  /** Called when the server says the PIN is locked, so a dialog opened again still knows. */
  onLocked?: (until: number | true) => void;
  /** Another way out, such as the account password. */
  other?: { label: string; go: () => void } | undefined;
  now: () => number;
  setTimer: (fn: () => void, ms: number) => () => void;
  onClose: () => void;
}

export function PinDialog(props: PinDialogProps): JSX.Element {
  const words = untrack(() => pinWords(props.purpose, props.name));
  const [pin, setPin] = createSignal('');
  const [error, setError] = createSignal<string>();
  const [busy, setBusy] = createSignal(false);
  const [locked, setLocked] = createSignal<number | true | undefined>();
  let field: HTMLInputElement | undefined;
  let cancelUnlock: (() => void) | undefined;
  onCleanup(() => cancelUnlock?.());

  /** Shows the lock, and lifts it on screen when it ends. */
  const lock = (until: number | true) => {
    setLocked(until);
    setError(lockedMessage(props.name, until === true ? undefined : until, props.now()));
    cancelUnlock?.();
    if (until !== true) {
      cancelUnlock = props.setTimer(
        () => {
          setLocked(undefined);
          setError(undefined);
        },
        Math.max(0, until - props.now()),
      );
    }
  };
  // A lock known before the dialog opened is said at once, while it lasts.
  untrack(() => {
    const known = props.lockedUntil;
    if (known === true || (known !== undefined && known > props.now())) lock(known);
  });

  const again = (message: string) => {
    setError(message);
    setPin('');
    if (field) field.value = '';
    field?.focus();
  };

  const onSubmit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (busy() || locked() !== undefined) return;
    const value = pin();
    const problem = checkPin(value);
    if (problem) return again(problem);
    setBusy(true);
    setError(undefined);
    try {
      const outcome = await props.submit(value);
      if (outcome.ok) return;
      switch (outcome.why) {
        case 'wrong':
          return again(WRONG_PIN);
        case 'locked': {
          const until = outcome.retryAfterSecs !== undefined ? props.now() + outcome.retryAfterSecs * 1000 : true;
          props.onLocked?.(until);
          lock(until);
          field?.focus();
          return;
        }
        case 'busy':
          return again(busyMessage(outcome.retryAfterSecs !== undefined ? props.now() + outcome.retryAfterSecs * 1000 : undefined, props.now()));
        case 'blocked':
          return again(`${props.name}'s profile has no PIN, so it can't be left this way. Use the account password instead.`);
        case 'gone':
          return again("That profile isn't on this account any more. Cancel, and choose again.");
      }
    } catch (e) {
      again(sayError(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog title={words.title} onClose={() => props.onClose()}>
      <form class="app__form" onSubmit={(e) => void onSubmit(e)} noValidate>
        <p class="app__body">{words.body}</p>
        <TextField
          ref={(el: HTMLInputElement) => (field = el)}
          label="PIN"
          name="pin"
          type="password"
          inputmode="numeric"
          autocomplete="off"
          maxlength={MAX_PIN_DIGITS}
          hint={`${MIN_PIN_DIGITS} to ${MAX_PIN_DIGITS} digits.`}
          error={error()}
          errorRole="alert"
          data-autofocus=""
          value={pin()}
          onInput={(e) => {
            const kept = cleanPin(e.currentTarget.value);
            // Letters and spaces never reach the field.
            if (e.currentTarget.value !== kept) e.currentTarget.value = kept;
            setPin(kept);
          }}
        />
        {/* How many digits are in, never which. */}
        <Status visuallyHidden>{digitsEntered(pin().length)}</Status>
        <div class="app__pin-actions">
          <Button type="submit" variant="primary" loading={busy()} disabled={locked() !== undefined}>
            Continue
          </Button>
          <Button onClick={() => props.onClose()}>Cancel</Button>
        </div>
        <Show when={props.other}>
          {(other) => (
            <Button class="app__pin-other" onClick={() => other().go()}>
              {other().label}
            </Button>
          )}
        </Show>
      </form>
    </Dialog>
  );
}
