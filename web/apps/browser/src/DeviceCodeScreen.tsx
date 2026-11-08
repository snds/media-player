// WEB-039 (code part): "Pair a device", the page at the address a TV shows (`/link`). The person types the code
// on the TV, sees what is asking (its name, kind, when it asked and when the code runs out), chooses which of
// their profiles it gets, and approves it or turns it away. A code from the address (`/link?code=`, the TV's QR
// code) only fills the field: nothing is sent until the person presses Find device, because every lookup of a
// wrong code spends one of their tries before the lockout, and a crafted link must not spend them. Only the
// Approve button approves. Loaded only when opened.
import type { ApiClient } from '@web/api';
import { createSignal, For, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import {
  approveCode,
  checkCode,
  codeTrouble,
  denyCode,
  lookUpCode,
  profileChoices,
  sayCodeCheck,
  sayCodeTrouble,
  showCode,
  type CodeTrouble,
  type DeviceCodeDetails,
} from './device-code';
import { Dialog } from './Dialog';
import { adviceLine, ago, bindableProfiles, expiresIn, PAIRING_TICK_MS, platformName, type ProfileGroup } from './pairing';

export interface DeviceCodeProps {
  client: ApiClient;
  setTimer: (fn: () => void, ms: number) => () => void;
  now: () => number;
  /** The code from the address, already normalised. Only fills the field: never looked up or approved by itself. */
  initialCode: string | undefined;
  onBack: () => void;
}

/** Where the page is: typing a code, looking at what asked, or done. */
type Step =
  | { name: 'enter' }
  | { name: 'found'; code: string; details: DeviceCodeDetails }
  | { name: 'done'; approved: boolean; deviceName: string; profileName: string | undefined };

/** A clock time, in the reader's own format. */
const clock = (iso: string) => {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? 'an unknown time' : new Date(at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
};

export function DeviceCodeScreen(props: DeviceCodeProps): JSX.Element {
  // Read once: the page talks to one server, with one clock, for as long as it's open.
  const { client, now: clockNow, setTimer, initialCode } = untrack(() => ({
    client: props.client,
    now: props.now,
    setTimer: props.setTimer,
    initialCode: props.initialCode,
  }));
  const [step, setStep] = createSignal<Step>({ name: 'enter' });
  const [typed, setTyped] = createSignal(initialCode ? showCode(initialCode) : '');
  // The field's problem, tied to it: what was typed can't be a code, or the server found none.
  const [fieldError, setFieldError] = createSignal<string>();
  // A problem with approving or turning away, shown with the device.
  const [actionError, setActionError] = createSignal<string>();
  const [working, setWorking] = createSignal<string>();
  const [nowMs, setNowMs] = createSignal(clockNow());
  const [groups, setGroups] = createSignal<ProfileGroup[]>();
  const [groupsError, setGroupsError] = createSignal<string>();
  // The turn-away confirmation is open: the TV can't undo it, so it's asked first.
  const [confirmDeny, setConfirmDeny] = createSignal(false);
  let field: HTMLInputElement | undefined;
  let foundHeading: HTMLHeadingElement | undefined;
  let doneHeading: HTMLHeadingElement | undefined;
  let denyButton: HTMLButtonElement | undefined;
  let stopped = false;
  let cancelTick: (() => void) | undefined;

  /** Back to the field with a problem said beside it, and focus on it. */
  const backToField = (message: string | undefined) => {
    cancelTick?.();
    cancelTick = undefined;
    setConfirmDeny(false);
    setStep({ name: 'enter' });
    setWorking(undefined);
    setFieldError(message);
    queueMicrotask(() => field?.focus());
  };

  /** While a code is on screen: the times shown are kept fresh, and at its `expires_at` the page says it ran out. */
  const tick = (expiresAtMs: number) => {
    cancelTick?.();
    const t = clockNow();
    setNowMs(t);
    if (!Number.isNaN(expiresAtMs) && t >= expiresAtMs) {
      cancelTick = undefined;
      backToField(sayCodeTrouble('expired'));
      return;
    }
    const wait = Number.isNaN(expiresAtMs) ? PAIRING_TICK_MS : Math.min(PAIRING_TICK_MS, Math.max(0, expiresAtMs - t));
    cancelTick = setTimer(() => {
      cancelTick = undefined;
      if (!stopped) tick(expiresAtMs);
    }, wait);
  };

  /** The profiles this account may give a device, read once. The server's own rule decides, through `mayBindTo`. */
  const readProfiles = async () => {
    if (groups()) return;
    setGroupsError(undefined);
    try {
      const found = await bindableProfiles(client);
      if (!stopped) setGroups(found);
    } catch {
      if (!stopped) setGroupsError("Couldn't read your profiles, so nothing can be approved yet.");
    }
  };

  /** Checks what was typed, then asks the server what is waiting with that code. */
  const look = async (raw: string) => {
    const checked = checkCode(raw);
    if (!checked.ok) {
      setFieldError(sayCodeCheck(checked));
      field?.focus();
      return;
    }
    setFieldError(undefined);
    setWorking('Looking up the code…');
    try {
      const [details] = await Promise.all([lookUpCode(client, checked.code), readProfiles()]);
      if (stopped) return;
      setWorking(undefined);
      setActionError(undefined);
      setTyped(showCode(checked.code));
      setStep({ name: 'found', code: checked.code, details });
      tick(Date.parse(details.expires_at));
      queueMicrotask(() => foundHeading?.focus());
    } catch (error) {
      if (stopped) return;
      setWorking(undefined);
      setFieldError(sayCodeTrouble(codeTrouble(error, undefined, clockNow()), error));
      field?.focus();
    }
  };

  const onLook = (event: SubmitEvent) => {
    event.preventDefault();
    void look(typed());
  };

  /**
   * After approve or turn away fails. A code that ran out or was used goes back to the field. A 404 before its
   * time could also be a profile the server won't bind, so the code is looked up once more to tell which.
   */
  const afterFailure = async (found: Extract<Step, { name: 'found' }>, error: unknown, approving: boolean) => {
    const until = Date.parse(found.details.expires_at);
    let trouble: CodeTrouble = codeTrouble(error, Number.isNaN(until) ? Number.POSITIVE_INFINITY : until, clockNow());
    if (trouble === 'used' && approving) {
      try {
        await lookUpCode(client, found.code);
        trouble = 'profile';
      } catch {
        // Gone: it was used.
      }
    }
    if (stopped) return;
    if (trouble === 'expired' || trouble === 'used') return backToField(sayCodeTrouble(trouble));
    if (!approving) closeDeny();
    setWorking(undefined);
    setActionError(sayCodeTrouble(trouble, error));
  };

  /** Approves on the chosen profile, only ever from the Approve button. */
  const onApprove = (event: SubmitEvent) => {
    event.preventDefault();
    const found = step();
    if (found.name !== 'found') return;
    const form = new FormData(event.currentTarget as HTMLFormElement);
    const profileId = String(form.get('profile') ?? '');
    if (!profileId) {
      setActionError('Choose the profile this device will use.');
      return;
    }
    const unattended = form.get('unattended') === 'on';
    const profileName = groups()
      ?.flatMap((g) => g.profiles)
      .find((p) => p.id === profileId)?.name;
    void act(found, true, () => approveCode(client, found.code, profileId, unattended), profileName);
  };

  /** Closes the turn-away question, with focus back on the button that asked it. */
  const closeDeny = () => {
    setConfirmDeny(false);
    queueMicrotask(() => denyButton?.focus());
  };

  /** Turns the device away, only from the confirmation's own Turn away button. */
  const onDeny = () => {
    const found = step();
    if (found.name !== 'found') return;
    void act(found, false, () => denyCode(client, found.code), undefined);
  };

  const act = async (found: Extract<Step, { name: 'found' }>, approving: boolean, call: () => Promise<void>, profileName: string | undefined) => {
    setActionError(undefined);
    setWorking(approving ? 'Approving…' : 'Turning it away…');
    try {
      await call();
      if (stopped) return;
      cancelTick?.();
      cancelTick = undefined;
      setWorking(undefined);
      setConfirmDeny(false);
      setTyped('');
      setStep({ name: 'done', approved: approving, deviceName: found.details.device_name, profileName });
      queueMicrotask(() => doneHeading?.focus());
    } catch (error) {
      if (stopped) return;
      await afterFailure(found, error, approving);
    }
  };

  const another = () => {
    setTyped('');
    backToField(undefined);
  };

  // A code from the address waits in the field for Find device: opening a link sends nothing.
  onMount(() => field?.focus());
  onCleanup(() => {
    stopped = true;
    cancelTick?.();
  });

  const choices = () => profileChoices(groups() ?? []);

  return (
    <section class="app__card" aria-labelledby="link-heading">
      <button class="app__back" type="button" onClick={() => props.onBack()}>
        Back to Home
      </button>
      <h1 class="app__title" id="link-heading">
        Pair a device
      </h1>
      <p class="app__status" role="status">
        {working() ?? ''}
      </p>

      <Show when={step().name === 'enter'}>
        <p class="app__body">
          {initialCode
            ? 'The code from the link is filled in. Check it matches the code on your TV or other device, then press Find device.'
            : 'Type the code your TV or other device shows. It has 8 letters, like BCDF-GHJK.'}
        </p>
        <form class="app__form" onSubmit={onLook} novalidate>
          <label class="app__field">
            <span>Code on the device</span>
            <input
              class="app__code-input"
              id="link-code"
              name="code"
              value={typed()}
              onInput={(e) => setTyped(e.currentTarget.value)}
              autocomplete="off"
              autocapitalize="characters"
              autocorrect="off"
              spellcheck={false}
              inputmode="text"
              enterkeyhint="go"
              maxlength={24}
              aria-invalid={fieldError() ? 'true' : undefined}
              aria-describedby={fieldError() ? 'link-code-hint link-code-error' : 'link-code-hint'}
              ref={(el) => (field = el)}
            />
          </label>
          <p class="app__card-note" id="link-code-hint">
            Capitals, spaces and dashes don't matter.
          </p>
          <Show when={fieldError()}>
            <p class="app__error" id="link-code-error" role="alert">
              {fieldError()}
            </p>
          </Show>
          <button class="app__button" type="submit" disabled={!!working()}>
            Find device
          </button>
        </form>
      </Show>

      <Show when={step().name === 'found' && (step() as Extract<Step, { name: 'found' }>)}>
        {(s) => (
          <div class="app__form" aria-labelledby="link-found-heading" role="group">
            <h2 class="app__heading app__request-name" id="link-found-heading" tabindex="-1" ref={(el) => (foundHeading = el)}>
              “{s().details.device_name}” wants to join
            </h2>
            <p class="app__body">
              Check that its screen shows <strong class="app__code">{showCode(s().code)}</strong>.
            </p>
            <dl class="app__facts">
              <dt>Kind</dt>
              <dd>{platformName(s().details.platform)}</dd>
              <dt>Asked</dt>
              <dd>{ago(s().details.requested_at, nowMs())}</dd>
              <dt>Code runs out</dt>
              <dd>
                {expiresIn(s().details.expires_at, nowMs())}, at {clock(s().details.expires_at)}
              </dd>
            </dl>
            <p class="app__warning">
              <strong>Before you approve:</strong> {adviceLine(s().details.advice_code)} If someone sent you this code or link, turn it away.
            </p>
            <Show when={groupsError()}>
              <div class="app__error" role="alert">
                <p class="app__body">{groupsError()}</p>
                <button class="app__back" type="button" onClick={() => void readProfiles()}>
                  Read them again
                </button>
              </div>
            </Show>
            <form class="app__form" onSubmit={onApprove}>
              <Show when={groups()}>
                <label class="app__field">
                  <span>Profile it will use</span>
                  <select name="profile" required aria-describedby="link-profile-note">
                    <Show when={!choices().only}>
                      <option value="">Choose a profile</option>
                    </Show>
                    <For each={choices().groups}>
                      {(g) => (
                        <optgroup label={g.account}>
                          <For each={g.choices}>
                            {(c) => (
                              <option value={c.id} selected={c.id === choices().only}>
                                {c.label}
                              </option>
                            )}
                          </For>
                        </optgroup>
                      )}
                    </For>
                  </select>
                </label>
                <p class="app__card-note" id="link-profile-note">
                  The device can reach only that profile, and none of your account's rights.
                </p>
                <label class="app__check">
                  <input name="unattended" type="checkbox" />
                  <span>It plays with nobody signed in, like a kiosk or a TV in a kids' room</span>
                </label>
              </Show>
              <Show when={actionError()}>
                <p class="app__error" role="alert">
                  {actionError()}
                </p>
              </Show>
              <div class="app__actions">
                <button class="app__button" type="submit" disabled={!!working() || !groups()}>
                  Approve
                </button>
                <button
                  class="app__back"
                  type="button"
                  disabled={!!working()}
                  ref={(el) => (denyButton = el)}
                  onClick={() => {
                    setActionError(undefined);
                    setConfirmDeny(true);
                  }}
                >
                  Turn away…
                </button>
                <button class="app__back" type="button" disabled={!!working()} onClick={another}>
                  Use a different code
                </button>
              </div>
            </form>
            <Show when={confirmDeny()}>
              <Dialog onClose={closeDeny} labelledBy="link-deny-heading">
                <h2 class="app__heading" id="link-deny-heading">
                  Turn away “{s().details.device_name}”?
                </h2>
                <p class="app__body">
                  It won't get in with the code <strong class="app__code">{showCode(s().code)}</strong>. This can't be undone: to join, it will
                  need a new code.
                </p>
                {/* A failure closes this and is said beside the device, with the other problems. */}
                <div class="app__actions">
                  <button class="app__button" type="button" disabled={!!working()} onClick={onDeny}>
                    Turn away
                  </button>
                  <button class="app__back" type="button" data-autofocus onClick={closeDeny}>
                    Cancel
                  </button>
                </div>
              </Dialog>
            </Show>
          </div>
        )}
      </Show>

      <Show when={step().name === 'done' && (step() as Extract<Step, { name: 'done' }>)}>
        {(s) => (
          <div class="app__form">
            <h2 class="app__heading app__request-name" tabindex="-1" ref={(el) => (doneHeading = el)}>
              {s().approved ? `“${s().deviceName}” is paired` : `Turned away “${s().deviceName}”`}
            </h2>
            <p class="app__body">
              {s().approved
                ? `It signs in${s().profileName ? ` as ${s().profileName}` : ''} at its next check, within a few seconds.`
                : "It won't get in with that code. It can ask again with a new one."}
            </p>
            <div class="app__actions">
              <button class="app__button" type="button" onClick={another}>
                Pair another device
              </button>
              <button class="app__back" type="button" onClick={() => props.onBack()}>
                Back to Home
              </button>
            </div>
          </div>
        )}
      </Show>
    </section>
  );
}
