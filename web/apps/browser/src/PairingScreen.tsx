// WEB-039 (LAN part): "Devices asking to join", the admin's side of SRV-039. A TV on the local network asks to
// pair, shows a short code, and waits here until an owner or admin approves it on one profile or turns it
// away. The list is read when the screen opens, again whenever the event channel says the queue changed
// (`pairing.queue_changed`), and at once when the channel reconnects (`resync`). A request that runs out
// sends no event, so the screen drops it at its `expires_at` on its own timer. Loaded only when an admin
// opens it.
import { ApiProblem, type ApiClient } from '@web/api';
import { createEffect, createSignal, For, on, onCleanup, onMount, Show, untrack, type JSX } from 'solid-js';
import { NotAllowed } from './NotAllowed';
import {
  adviceLine,
  ago,
  approveRequest,
  bindableProfiles,
  denyRequest,
  expiresIn,
  nextExpiry,
  PAIRING_TICK_MS,
  platformName,
  queueLine,
  readQueue,
  sameNameWarning,
  sayPairingError,
  stillWaiting,
  type PairingRequest,
  type ProfileGroup,
} from './pairing';

export interface PairingProps {
  client: ApiClient;
  setTimer: (fn: () => void, ms: number) => () => void;
  now: () => number;
  /** Changes when the event channel opens again after a gap, so the list is read at once. */
  resync: () => number;
  /** Changes at each `pairing.queue_changed` event, so the list is read again. */
  changes: () => number;
  onBack: () => void;
}

type Dialog = { kind: 'approve' | 'deny'; request: PairingRequest; opener: HTMLElement | undefined };

/** A clock time, in the reader's own format. */
const clock = (iso: string) => {
  const at = Date.parse(iso);
  return Number.isNaN(at) ? 'an unknown time' : new Date(at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
};

/** An element ID from a server ID, keeping only characters safe in an ID. */
const domId = (prefix: string, id: string) => `${prefix}-${id.replace(/[^\w-]/g, '_')}`;

/** Whether the server refused because this sign-in may not do it. */
const isForbidden = (error: unknown) => error instanceof ApiProblem && error.status === 403;
/** A 404 that isn't a DEVICE.* problem: the request isn't waiting any more, or (approving) the profile was refused. */
const isGone = (error: unknown) => error instanceof ApiProblem && error.status === 404 && !error.problem?.code?.startsWith('DEVICE.');

export function PairingScreen(props: PairingProps): JSX.Element {
  // Read once: the screen talks to one server, with one clock, for as long as it's open.
  const { client, now: clockNow, setTimer } = untrack(() => ({ client: props.client, now: props.now, setTimer: props.setTimer }));
  // The queue as last read, less what has run out since.
  let read: PairingRequest[] = [];
  const [requests, setRequests] = createSignal<PairingRequest[]>();
  const [nowMs, setNowMs] = createSignal(clockNow());
  const [trouble, setTrouble] = createSignal<string>();
  const [denied, setDenied] = createSignal(false);
  // The last thing that happened, said politely: an approval, a refusal, a request running out.
  const [said, setSaid] = createSignal('');
  const [dialog, setDialog] = createSignal<Dialog>();
  const [dialogError, setDialogError] = createSignal<string>();
  const [working, setWorking] = createSignal(false);
  // The profiles an approval may give, read the first time Approve is pressed.
  const [groups, setGroups] = createSignal<ProfileGroup[]>();
  // Why the approve form couldn't open: its profiles couldn't be read.
  const [groupsError, setGroupsError] = createSignal<string>();
  let heading: HTMLHeadingElement | undefined;
  let stopped = false;
  let reading = false;
  let again = false;
  let cancelTick: (() => void) | undefined;

  /** Shows what's still waiting now, says what ran out, and sets the timer for the next one. */
  const refresh = () => {
    const t = clockNow();
    setNowMs(t);
    const waiting = stillWaiting(read, t);
    const gone = read.filter((r) => !waiting.includes(r));
    read = waiting;
    setRequests(waiting);
    const open = untrack(dialog);
    if (open && !waiting.some((r) => r.id === open.request.id)) closeDialog();
    if (gone.length > 0) setSaid(gone.length === 1 ? `The request from “${gone[0]!.device_name}” ran out.` : `${gone.length} requests ran out.`);
    schedule();
  };

  /** One timer: at the next request's `expires_at`, or in PAIRING_TICK_MS to update the times shown. */
  const schedule = () => {
    cancelTick?.();
    cancelTick = undefined;
    if (stopped || read.length === 0) return;
    const next = nextExpiry(read);
    const wait = next === undefined ? PAIRING_TICK_MS : Math.min(PAIRING_TICK_MS, Math.max(0, next - clockNow()));
    cancelTick = setTimer(() => {
      cancelTick = undefined;
      refresh();
    }, wait);
  };

  /** A fresh read of the queue. Requests that left it were answered: no "ran out" line for them. */
  const show = (fresh: PairingRequest[]) => {
    read = stillWaiting(fresh, clockNow());
    const open = untrack(dialog);
    if (open && !read.some((r) => r.id === open.request.id)) {
      closeDialog();
      setSaid(`The request from “${open.request.device_name}” is no longer waiting. Someone may have answered it.`);
    }
    refresh();
  };

  /** Reads the whole queue. Asked again while a read is under way, it reads once more after it. */
  const load = async () => {
    if (stopped) return;
    if (reading) {
      again = true;
      return;
    }
    reading = true;
    try {
      const fresh = await readQueue(client);
      if (stopped) return;
      setTrouble(undefined);
      show(fresh);
    } catch (error) {
      if (stopped) return;
      if (isForbidden(error)) return refuse();
      setTrouble(sayPairingError(error, 'read'));
    } finally {
      reading = false;
      if (again && !stopped) {
        again = false;
        void load();
      }
    }
  };

  /** The server took the right away (or never gave it): the normal not-allowed screen, and nothing more. */
  const refuse = () => {
    stopped = true;
    cancelTick?.();
    setDialog(undefined);
    setDenied(true);
  };

  onMount(() => void load());
  createEffect(on([() => props.resync(), () => props.changes()], () => void load(), { defer: true }));
  onCleanup(() => {
    stopped = true;
    cancelTick?.();
  });

  // ---- The approve and turn-away dialogs ----

  /**
   * Opens a dialog. The approve form needs the profiles, so they're read before it opens (once per visit),
   * and focus lands on the profile list straight away.
   */
  const openDialog = async (kind: Dialog['kind'], request: PairingRequest, event: MouseEvent) => {
    const opener = event.currentTarget instanceof HTMLElement ? event.currentTarget : undefined;
    setDialogError(undefined);
    setGroupsError(undefined);
    if (kind === 'approve' && !groups()) {
      setSaid('Reading the profiles…');
      try {
        const found = await bindableProfiles(client);
        if (stopped) return;
        setGroups(found);
        setSaid('');
      } catch (error) {
        if (stopped) return;
        if (isForbidden(error)) return refuse();
        setSaid('');
        setGroupsError("Couldn't read the profiles, so nothing can be approved yet. Try again.");
        return;
      }
      // Answered elsewhere, or run out, while the profiles were read.
      if (!read.some((r) => r.id === request.id)) return;
    }
    setDialog({ kind, request, opener });
  };

  /** Closes the dialog and puts focus back on the button that opened it, or on the heading if that's gone. */
  const closeDialog = () => {
    const open = untrack(dialog);
    if (!open) return;
    setDialog(undefined);
    setWorking(false);
    queueMicrotask(() => {
      if (open.opener?.isConnected) open.opener.focus();
      else heading?.focus();
    });
  };

  /** After a 404: the request went, or (for an approval) the server refused that profile. */
  const afterGone = async (request: PairingRequest, kind: Dialog['kind']) => {
    let fresh: PairingRequest[] | undefined;
    try {
      fresh = await readQueue(client);
    } catch {
      fresh = undefined;
    }
    if (stopped) return;
    if (kind === 'approve' && fresh?.some((r) => r.id === request.id)) {
      setWorking(false);
      setDialogError("The server wouldn't give this device that profile. Choose another one.");
      return;
    }
    closeDialog();
    setSaid(`The request from “${request.device_name}” is no longer waiting. It may have run out, or someone else answered it.`);
    if (fresh) show(fresh);
    else void load();
  };

  const answer = async (kind: Dialog['kind'], request: PairingRequest, act: () => Promise<void>, done: string) => {
    setWorking(true);
    setDialogError(undefined);
    try {
      await act();
      if (stopped) return;
      closeDialog();
      read = read.filter((r) => r.id !== request.id);
      setRequests(read);
      schedule();
      setSaid(done);
      void load();
    } catch (error) {
      if (stopped) return;
      if (isForbidden(error)) return refuse();
      if (isGone(error)) return void afterGone(request, kind);
      setWorking(false);
      setDialogError(sayPairingError(error, kind));
    }
  };

  const onApprove = (request: PairingRequest, event: SubmitEvent) => {
    event.preventDefault();
    const form = new FormData(event.currentTarget as HTMLFormElement);
    const profileId = String(form.get('profile') ?? '');
    if (!profileId) {
      setDialogError('Choose the profile this device will use.');
      return;
    }
    const unattended = form.get('unattended') === 'on';
    void answer(
      'approve',
      request,
      () => approveRequest(client, request.id, profileId, unattended),
      `Approved “${request.device_name}”. It signs in at its next check, within a few seconds.`,
    );
  };

  const onDeny = (request: PairingRequest) =>
    void answer('deny', request, () => denyRequest(client, request.id), `Turned away “${request.device_name}”. It can ask again.`);

  const count = () => requests()?.length ?? 0;

  return (
    <Show when={!denied()} fallback={<NotAllowed onBack={props.onBack} />}>
      <section class="app__card" aria-labelledby="pairing-heading">
        <button class="app__back" type="button" onClick={() => props.onBack()}>
          Back to Home
        </button>
        <h1 class="app__title" id="pairing-heading" tabindex="-1" ref={(el) => (heading = el)}>
          Devices asking to join
        </h1>
        <p class="app__body">
          TVs and other devices on your home network can ask to join this server without typing a code. Each one shows a short code on its
          own screen. Approve only a device you can see, showing the same code.
        </p>
        {/* Both are announced politely when they change: how many wait, and what just happened. */}
        <p class="app__body" role="status">
          {requests() ? queueLine(count()) : 'Reading the list…'}
        </p>
        <p class="app__body" role="status">
          {said()}
        </p>
        <Show when={trouble()}>
          <div class="app__error" role="alert">
            <p class="app__body">{trouble()}</p>
            <button class="app__back" type="button" onClick={() => void load()}>
              Try again
            </button>
          </div>
        </Show>
        <Show when={groupsError()}>
          <p class="app__error" role="alert">
            {groupsError()}
          </p>
        </Show>

        <Show when={count() > 0}>
          <ul class="app__requests" aria-label="Devices asking to join">
            <For each={requests()}>
              {(r) => {
                const warning = sameNameWarning(r);
                const nameId = domId('pairing-name', r.id);
                return (
                  <li class="app__request" aria-labelledby={nameId}>
                    <h2 class="app__heading app__request-name" id={nameId}>
                      {r.device_name}
                    </h2>
                    <p class="app__body">
                      Code on its screen: <strong class="app__code">{r.user_code}</strong>
                    </p>
                    <dl class="app__facts">
                      <dt>Kind</dt>
                      <dd>{platformName(r.platform)}</dd>
                      <dt>Model</dt>
                      <dd>{r.model || 'Not given'}</dd>
                      <dt>Address</dt>
                      <dd>{r.address}</dd>
                      <dt>Asked</dt>
                      <dd>{ago(r.requested_at, nowMs())}</dd>
                      <dt>Runs out</dt>
                      <dd>
                        {expiresIn(r.expires_at, nowMs())}, at {clock(r.expires_at)}
                      </dd>
                    </dl>
                    <Show when={warning}>
                      <p class="app__warning">
                        <strong>Warning:</strong> {warning}
                      </p>
                    </Show>
                    <p class="app__card-note">{adviceLine(r.advice_code)}</p>
                    <div class="app__actions">
                      <button
                        class="app__button"
                        type="button"
                        aria-label={`Approve ${r.device_name}, code ${r.user_code}`}
                        onClick={(e) => void openDialog('approve', r, e)}
                      >
                        Approve…
                      </button>
                      <button
                        class="app__back"
                        type="button"
                        aria-label={`Turn away ${r.device_name}, code ${r.user_code}`}
                        onClick={(e) => void openDialog('deny', r, e)}
                      >
                        Turn away…
                      </button>
                    </div>
                  </li>
                );
              }}
            </For>
          </ul>
        </Show>

        <p class="app__card-note">
          A device can ask only from your home network, and only while the server announces itself there. Requests last 10 minutes.
        </p>

        <Show when={dialog()}>
          {(d) => (
            <PairingDialog onClose={closeDialog} labelledBy="pairing-dialog-heading">
              <h2 class="app__heading" id="pairing-dialog-heading">
                {d().kind === 'approve' ? `Approve “${d().request.device_name}”?` : `Turn away “${d().request.device_name}”?`}
              </h2>
              <p class="app__body">
                Check that its screen shows <strong class="app__code">{d().request.user_code}</strong>.
              </p>
              <Show when={sameNameWarning(d().request)}>
                {(w) => (
                  <p class="app__warning">
                    <strong>Warning:</strong> {w()}
                  </p>
                )}
              </Show>
              <Show
                when={d().kind === 'approve'}
                fallback={
                  <>
                    <p class="app__body">It won't be able to join with this request. It can ask again.</p>
                    <Show when={dialogError()}>
                      <p class="app__error" role="alert">
                        {dialogError()}
                      </p>
                    </Show>
                    <div class="app__actions">
                      <button class="app__button" type="button" disabled={working()} onClick={() => onDeny(d().request)}>
                        Turn away
                      </button>
                      <button class="app__back" type="button" data-autofocus onClick={closeDialog}>
                        Cancel
                      </button>
                    </div>
                  </>
                }
              >
                <form class="app__form" onSubmit={(e) => onApprove(d().request, e)}>
                  <label class="app__field">
                    <span>Profile it will use</span>
                    <select name="profile" required data-autofocus>
                      <option value="">Choose a profile</option>
                      <For each={groups() ?? []}>
                        {(g) => (
                          <optgroup label={g.account}>
                            <For each={g.profiles}>{(p) => <option value={p.id}>{p.is_child ? `${p.name} (kids)` : p.name}</option>}</For>
                          </optgroup>
                        )}
                      </For>
                    </select>
                  </label>
                  <label class="app__check">
                    <input name="unattended" type="checkbox" />
                    <span>It plays with nobody signed in, like a kiosk or a TV in a kids' room</span>
                  </label>
                  <p class="app__card-note">The device can reach only that profile, and none of your admin rights.</p>
                  <Show when={dialogError()}>
                    <p class="app__error" role="alert">
                      {dialogError()}
                    </p>
                  </Show>
                  <div class="app__actions">
                    <button class="app__button" type="submit" disabled={working()}>
                      Approve
                    </button>
                    <button class="app__back" type="button" onClick={closeDialog}>
                      Cancel
                    </button>
                  </div>
                </form>
              </Show>
            </PairingDialog>
          )}
        </Show>
      </section>
    </Show>
  );
}

/**
 * A modal dialog: the browser's own, so focus stays inside it and Escape closes it. Focus starts on the
 * element marked `data-autofocus`, or the first control. Where `showModal` is missing (jsdom), it's shown
 * open, and Escape still closes it.
 */
function PairingDialog(props: { onClose: () => void; labelledBy: string; children: JSX.Element }): JSX.Element {
  let el: HTMLDialogElement | undefined;
  onMount(() => {
    if (!el) return;
    if (typeof el.showModal === 'function') {
      if (!el.open) el.showModal();
    } else {
      el.setAttribute('open', '');
    }
    const first = el.querySelector<HTMLElement>('[data-autofocus]') ?? el.querySelector<HTMLElement>('select, input, button');
    first?.focus();
  });
  onCleanup(() => {
    if (el?.open && typeof el.close === 'function') el.close();
  });
  return (
    <dialog
      class="app__dialog"
      aria-labelledby={props.labelledBy}
      ref={(d) => (el = d)}
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          props.onClose();
        }
      }}
    >
      {props.children}
    </dialog>
  );
}
