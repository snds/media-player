// Profiles and PINs (WEB-036, SRV-037): where a grown-up sets a profile's PIN and a child's viewing hours.
// Its own account's profiles first, then, for an admin, every other account's. Hours are days, a start and
// an end, on the server's clock, and the screen names the server's time zone when this sign-in may read it.
// Errors sit beside their field, tied to it, and the first one gets focus. Loaded only when opened.
import type { ApiClient } from '@web/api';
import { Button } from '@web/ui/button';
import { Status } from '@web/ui/feedback';
import { Checkbox, Select, TextField } from '@web/ui/field';
import { createSignal, For, Index, onMount, Show, untrack, type JSX } from 'solid-js';
import { checkPin, cleanPin, MAX_PIN_DIGITS, MIN_PIN_DIGITS } from './pin-entry';
import { managedAccounts, serverTimeZone, setHours, setPin, type ManagedAccount } from './profile-admin';
import { sayError, type Profile } from './server';
import { checkHours, dayName, describeHours, formFor, newWindow, WEEK, zoneWords, type HoursMode, type WindowErrors, type WindowForm } from './viewing-hours';
import './pins.css';
import './profiles-admin.css';

export function ProfilesAdminScreen(props: {
  client: ApiClient;
  userId: string;
  permissions: readonly string[];
  onBack: () => void;
}): JSX.Element {
  const [accounts, setAccounts] = createSignal<ManagedAccount[]>();
  const [zone, setZone] = createSignal<string | undefined>();
  const [error, setError] = createSignal<string>();
  // The profile being edited, by ID, so a save that changes it keeps the same form on screen.
  const [editing, setEditing] = createSignal<string>();
  const profileById = (id: string) => accounts()?.flatMap((a) => a.profiles).find((p) => p.id === id);
  let heading: HTMLHeadingElement | undefined;

  onMount(() => {
    heading?.focus();
    void (async () => {
      try {
        const [list, tz] = await Promise.all([managedAccounts(props.client, props.userId, props.permissions), serverTimeZone(props.client)]);
        setAccounts(list);
        setZone(tz);
      } catch (e) {
        setError(sayError(e));
      }
    })();
  });

  /** A profile changed on the server: the list and the open form show it. */
  const changed = (profile: Profile) => {
    setAccounts((all) => all?.map((a) => ({ ...a, profiles: a.profiles.map((p) => (p.id === profile.id ? profile : p)) })));
  };

  return (
    <section class="app__card" aria-labelledby="profiles-admin-heading">
      <Button class="app__profiles-admin-back" onClick={() => props.onBack()}>
        Back to Home
      </Button>
      <h1 class="app__title" id="profiles-admin-heading" tabIndex={-1} ref={(el) => (heading = el)}>
        Profiles and PINs
      </h1>
      <p class="app__body">
        A child's profile needs its PIN to be left. Another profile's PIN is asked for when switching into it. Viewing hours
        apply to children's profiles only.
      </p>
      <p class="app__body">{zoneWords(zone())}</p>
      <Show when={error()}>
        <p class="app__error" role="alert">
          {error()}
        </p>
      </Show>
      <Show when={accounts()} fallback={<Show when={!error()}><Status>Loading the profiles…</Status></Show>}>
        {(list) => (
          <For each={list()}>
            {(account) => (
              <section class="app__section" aria-labelledby={`account-${account.userId}`}>
                <h2 class="app__heading" id={`account-${account.userId}`}>
                  {account.name ? `${account.name}'s profiles` : 'Your profiles'}
                </h2>
                <ul class="app__managed">
                  <For each={account.profiles}>
                    {(p) => (
                      <li class="app__managed-row">
                        <span class="app__body">
                          {p.name}
                          <Show when={p.is_child}> (kids profile)</Show>
                        </span>
                        <span class="app__body">{p.has_pin ? 'Has a PIN' : 'No PIN'}</span>
                        <Show when={p.is_child}>
                          <span class="app__body">{hoursSummary(p)}</span>
                        </Show>
                        <Button aria-label={`Edit ${p.name}'s PIN${p.is_child ? ' and viewing hours' : ''}`} onClick={() => setEditing(p.id)}>
                          Edit
                        </Button>
                      </li>
                    )}
                  </For>
                </ul>
              </section>
            )}
          </For>
        )}
      </Show>
      <Show when={editing()} keyed>
        {(id) => (
          <Show when={profileById(id)}>
            {(p) => <ProfileEditor client={props.client} profile={p()} zone={zone()} onChanged={changed} onDone={() => setEditing(undefined)} />}
          </Show>
        )}
      </Show>
    </section>
  );
}

/** A child's hours in a few words, for the list. */
function hoursSummary(p: Profile): string {
  const hours = describeHours(p.time_windows);
  if (hours.kind === 'any') return 'Any time';
  if (hours.kind === 'never') return 'Never';
  return hours.lines.join('; ');
}

function ProfileEditor(props: {
  client: ApiClient;
  profile: Profile;
  zone: string | undefined;
  onChanged: (profile: Profile) => void;
  onDone: () => void;
}): JSX.Element {
  let heading: HTMLHeadingElement | undefined;
  onMount(() => heading?.focus());
  const id = untrack(() => props.profile.id);

  // ---- PIN ----
  const [pin, setPinValue] = createSignal('');
  const [pinError, setPinError] = createSignal<string>();
  const [pinSaved, setPinSaved] = createSignal('');
  const [pinBusy, setPinBusy] = createSignal(false);
  let pinField: HTMLInputElement | undefined;

  const savePin = async (value: string | null) => {
    setPinSaved('');
    if (value !== null) {
      const problem = checkPin(value);
      if (problem) {
        setPinError(problem);
        pinField?.focus();
        return;
      }
    }
    setPinError(undefined);
    setPinBusy(true);
    try {
      const updated = await setPin(props.client, id, value);
      setPinValue('');
      if (pinField) pinField.value = '';
      props.onChanged(updated);
      setPinSaved(value === null ? `${props.profile.name}'s PIN is taken away.` : `${props.profile.name}'s PIN is saved.`);
    } catch (e) {
      setPinError(sayError(e));
      pinField?.focus();
    } finally {
      setPinBusy(false);
    }
  };

  // ---- Viewing hours ----
  const start = formFor(untrack(() => props.profile.time_windows));
  const [mode, setMode] = createSignal<HoursMode>(start.mode);
  const [rows, setRows] = createSignal<WindowForm[]>(start.rows);
  const [rowErrors, setRowErrors] = createSignal<WindowErrors[]>([]);
  const [hoursError, setHoursError] = createSignal<string>();
  const [hoursSaved, setHoursSaved] = createSignal('');
  const [hoursBusy, setHoursBusy] = createSignal(false);
  let hoursForm: HTMLFormElement | undefined;

  const editRow = (index: number, change: Partial<WindowForm>) => setRows((all) => all.map((r, i) => (i === index ? { ...r, ...change } : r)));

  const saveHours = async (event: SubmitEvent) => {
    event.preventDefault();
    setHoursSaved('');
    const checked = checkHours(mode(), rows());
    setRowErrors(checked.errors);
    setHoursError(checked.tooMany);
    if (checked.windows === undefined) {
      // The first field with an error gets focus, and reads its error.
      queueMicrotask(() => hoursForm?.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus());
      return;
    }
    setHoursBusy(true);
    try {
      const updated = await setHours(props.client, id, checked.windows);
      props.onChanged(updated);
      setHoursSaved(`${props.profile.name}'s viewing hours are saved.`);
    } catch (e) {
      setHoursError(sayError(e));
    } finally {
      setHoursBusy(false);
    }
  };

  return (
    <section class="app__section app__profile-editor" aria-labelledby="profile-editor-heading">
      <h2 class="app__heading" id="profile-editor-heading" tabIndex={-1} ref={(el) => (heading = el)}>
        {props.profile.name}
        {props.profile.is_child ? ', kids profile' : ''}
      </h2>
      <form
        class="app__form"
        noValidate
        onSubmit={(e) => {
          e.preventDefault();
          void savePin(pin());
        }}
      >
        <TextField
          ref={(el: HTMLInputElement) => (pinField = el)}
          label={props.profile.has_pin ? 'New PIN' : 'PIN'}
          name="new-pin"
          type="password"
          inputmode="numeric"
          autocomplete="new-password"
          maxlength={MAX_PIN_DIGITS}
          hint={
            props.profile.is_child
              ? `${MIN_PIN_DIGITS} to ${MAX_PIN_DIGITS} digits. Needed to leave ${props.profile.name}'s profile. With no PIN, it can be left only by signing in again with the account password.`
              : `${MIN_PIN_DIGITS} to ${MAX_PIN_DIGITS} digits. Asked for when switching into ${props.profile.name}'s profile.`
          }
          error={pinError()}
          onInput={(e) => {
            const kept = cleanPin(e.currentTarget.value);
            if (e.currentTarget.value !== kept) e.currentTarget.value = kept;
            setPinValue(kept);
          }}
        />
        <div class="app__pin-actions">
          <Button type="submit" variant="primary" loading={pinBusy()}>
            Save PIN
          </Button>
          <Show when={props.profile.has_pin}>
            <Button variant="danger" loading={pinBusy()} onClick={() => void savePin(null)}>
              Take the PIN away
            </Button>
          </Show>
        </div>
        <Status>{pinSaved()}</Status>
      </form>

      <Show when={props.profile.is_child}>
        <form class="app__form" noValidate ref={(el) => (hoursForm = el)} onSubmit={(e) => void saveHours(e)}>
          <h3 class="app__heading">Viewing hours</h3>
          <p class="app__body">{zoneWords(props.zone)}</p>
          <Select label={`When can ${props.profile.name} watch?`} name="hours-mode" value={mode()} onChange={(e) => setMode(e.currentTarget.value as HoursMode)}>
            <option value="any">Any time</option>
            <option value="windows">Only at set times</option>
            <option value="never">Never</option>
          </Select>
          <Show when={mode() === 'windows'}>
            <Index each={rows()}>
              {(row, index) => (
                <fieldset class="app__window">
                  <legend class="app__window-legend">Times {index + 1}</legend>
                  <fieldset
                    class="app__window-days"
                    aria-describedby={rowErrors()[index]?.days ? `days-error-${index}` : undefined}
                    aria-invalid={rowErrors()[index]?.days ? 'true' : undefined}
                    tabIndex={rowErrors()[index]?.days ? -1 : undefined}
                  >
                    <legend>Days</legend>
                    <For each={WEEK}>
                      {(day) => (
                        <Checkbox
                          label={dayName(day)}
                          checked={row().days.includes(day)}
                          onChange={(e) => editRow(index, { days: e.currentTarget.checked ? [...row().days, day] : row().days.filter((d) => d !== day) })}
                        />
                      )}
                    </For>
                    <Show when={rowErrors()[index]?.days}>
                      <p class="app__error" id={`days-error-${index}`}>
                        {rowErrors()[index]?.days}
                      </p>
                    </Show>
                  </fieldset>
                  <TextField
                    label="From"
                    name={`from-${index}`}
                    value={row().from}
                    hint="HH:MM, 24-hour clock."
                    error={rowErrors()[index]?.from}
                    onInput={(e) => editRow(index, { from: e.currentTarget.value })}
                  />
                  <TextField
                    label="Until"
                    name={`until-${index}`}
                    value={row().until}
                    hint="HH:MM, 24-hour clock. 24:00 is midnight. This minute is outside."
                    error={rowErrors()[index]?.until}
                    onInput={(e) => editRow(index, { until: e.currentTarget.value })}
                  />
                  <Show when={rows().length > 1}>
                    <Button onClick={() => setRows((all) => all.filter((_, i) => i !== index))}>Remove times {index + 1}</Button>
                  </Show>
                </fieldset>
              )}
            </Index>
            <Button onClick={() => setRows((all) => [...all, newWindow()])}>Add more times</Button>
          </Show>
          <Show when={hoursError()}>
            <p class="app__error" role="alert">
              {hoursError()}
            </p>
          </Show>
          <div class="app__pin-actions">
            <Button type="submit" variant="primary" loading={hoursBusy()}>
              Save viewing hours
            </Button>
          </div>
          <Status>{hoursSaved()}</Status>
        </form>
      </Show>
      <Button onClick={() => props.onDone()}>Done with {props.profile.name}</Button>
    </section>
  );
}
