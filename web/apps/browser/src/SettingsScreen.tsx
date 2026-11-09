// WEB-037: Settings for the profile signed in here — how subtitles look (with a preview that changes as each
// choice does), the quality to stream at, the languages to prefer, and how the app looks (DS-005: Automatic,
// Cinema, Matinee or Projector, drawn when saved). They're kept on the server for the
// profile (SRV-294), so every device of it has them, and a save on another device shows here as it happens.
// On a child's own profile only how subtitles look can change: the rest is shown, disabled, with why. Errors
// sit beside their field, tied to it, and the first one gets focus. Leaving with changes not saved asks
// first. Loaded only when opened.
import type { ApiClient } from '@web/api';
import { Button } from '@web/ui/button';
import { Dialog } from '@web/ui/dialog';
import { Status } from '@web/ui/feedback';
import { Select, TextField } from '@web/ui/field';
import { createEffect, createMemo, createSignal, For, Index, on, onMount, Show, untrack, type Accessor, type JSX } from 'solid-js';
import type { StorageLike } from './session';
import type { ThemeChoice } from '@web/ui/mode';
import {
  APPEARANCES,
  BACKGROUNDS,
  checkSettings,
  DEFAULTS,
  EDGES,
  LANGUAGES,
  languageChoice,
  LOCKED_MESSAGE,
  OTHER,
  qualityHint,
  qualityOptions,
  SettingsError,
  SettingsStore,
  cueAttributes,
  POSITIONS,
  TEXT_COLOURS,
  TEXT_SIZES,
  type Background,
  type Edge,
  type Position,
  type Quality,
  type Settings,
  type SettingsErrors,
  type SettingsForm,
  type SettingsOwner,
  type TextColour,
  type TextSize,
} from './settings';
import './settings.css';
import './subtitle-style.css';

export interface SettingsScreenProps {
  owner: SettingsOwner;
  client: ApiClient;
  /**
   * localStorage, where an older version of this screen kept them, so they move to the server once.
   * Undefined on a shared computer: nothing there is read from or written to the browser's storage.
   */
  legacy?: StorageLike | undefined;
  /** A shared computer: the help says nothing is kept in this browser. */
  shared: boolean;
  /** A child's own profile: only how subtitles look can change. */
  child: boolean;
  profileName: string;
  /** The server's quality limit on this profile, if any. */
  maxKbps?: number | null | undefined;
  /** Goes up each time another device or tab saves this profile's settings, so they're read again. */
  changes?: Accessor<number> | undefined;
  /** Called after each save with what the server kept, so the app can tell this device's other tabs and redraw in the chosen appearance. */
  onSaved?: ((settings: Settings) => void) | undefined;
  onBack: () => void;
}

/** The form's values for saved settings. */
function formFor(settings: Settings): SettingsForm {
  const audio = languageChoice(settings.audioLanguage);
  const subs = languageChoice(settings.subtitleLanguage);
  return {
    subtitles: { ...settings.subtitles },
    quality: settings.quality,
    audioChoice: audio.choice,
    audioCode: audio.code,
    subtitleChoice: subs.choice,
    subtitleCode: subs.code,
    appearance: settings.appearance,
  };
}

const same = (a: SettingsForm, b: SettingsForm) => JSON.stringify(a) === JSON.stringify(b);

const LOCKED_HINT = 'A grown-up sets this on a kids profile.';

export function SettingsScreen(props: SettingsScreenProps): JSX.Element {
  const store = untrack(
    () => new SettingsStore(props.client, props.owner, { legacy: props.legacy, styleOnly: props.child, maxKbps: props.maxKbps }),
  );
  const [state, setState] = createSignal<'loading' | 'ready' | { failed: string }>('loading');
  const [saved, setSaved] = createSignal(formFor(DEFAULTS));
  const [form, setForm] = createSignal(formFor(DEFAULTS));
  const [errors, setErrors] = createSignal<SettingsErrors>({});
  const [formError, setFormError] = createSignal<string>();
  const [said, setSaid] = createSignal('');
  const [saving, setSaving] = createSignal(false);
  const [leaving, setLeaving] = createSignal(false);
  const changed = createMemo(() => !same(form(), saved()));
  const failed = () => {
    const s = state();
    return typeof s === 'object' ? s.failed : undefined;
  };
  const locked = () => props.child;
  let quality: HTMLSelectElement | undefined;
  let audio: HTMLSelectElement | undefined;
  let audioCode: HTMLInputElement | undefined;
  let subtitles: HTMLSelectElement | undefined;
  let subtitleCode: HTMLInputElement | undefined;

  const show = (settings: Settings) => {
    const next = formFor(settings);
    setSaved(next);
    setForm(next);
  };

  const load = async () => {
    setState('loading');
    try {
      show(await store.load());
      setState('ready');
    } catch (error) {
      setState({ failed: error instanceof SettingsError ? error.message : "Your settings couldn't be read." });
    }
  };
  onMount(() => void load());

  // Saved on another device or in another tab: read again, without moving focus. Changes not saved yet
  // here stay in the form, and saving them replaces what the other device saved.
  createEffect(
    on(
      () => props.changes?.(),
      () => {
        if (state() !== 'ready' || saving()) return;
        void store.reload().then(
          (settings) => {
            const next = formFor(settings);
            const editing = changed();
            setSaved(next);
            if (editing) {
              setSaid('These settings were just changed on another device. Saving keeps your changes instead.');
            } else {
              setForm(next);
              setSaid('Updated with changes from another device.');
            }
          },
          () => {
            // A hint that couldn't be acted on: the form keeps what it has, and the next open reads again.
          },
        );
      },
      { defer: true },
    ),
  );

  const set = (patch: Partial<SettingsForm>) => {
    setSaid('');
    setForm((f) => ({ ...f, ...patch }));
  };
  const setStyle = (patch: Partial<SettingsForm['subtitles']>) => set({ subtitles: { ...form().subtitles, ...patch } });
  // The preview follows the form, saved or not.
  const preview = createMemo(() => cueAttributes(form().subtitles));

  /** Puts a refusal beside its field and focuses that field, or above the buttons when it has none. */
  const refused = (error: unknown) => {
    if (!(error instanceof SettingsError)) {
      setFormError("Your settings weren't saved. Try again.");
      return;
    }
    const { field, message } = error.problem;
    if (field === 'quality') {
      setErrors({ quality: message });
      quality?.focus();
    } else if (field === 'audioLanguage') {
      setErrors({ audioLanguage: message });
      (form().audioChoice === OTHER ? audioCode : audio)?.focus();
    } else if (field === 'subtitleLanguage') {
      setErrors({ subtitleLanguage: message });
      (form().subtitleChoice === OTHER ? subtitleCode : subtitles)?.focus();
    } else {
      setFormError(message);
    }
  };

  const onSubmit = async (event: SubmitEvent) => {
    event.preventDefault();
    if (saving()) return;
    setFormError(undefined);
    setSaid('');
    const checked = checkSettings(form());
    if ('errors' in checked) {
      setErrors(checked.errors);
      if (checked.errors.audioLanguage) audioCode?.focus();
      else if (checked.errors.subtitleLanguage) subtitleCode?.focus();
      return;
    }
    setErrors({});
    setSaving(true);
    let kept: Settings;
    try {
      // Shown as saved, tidied as the server kept them (a typed code such as PT-br becomes pt-BR).
      kept = await store.save(checked.settings);
      show(kept);
    } catch (error) {
      refused(error);
      return;
    } finally {
      setSaving(false);
    }
    setSaid('Saved. Your other devices get them too.');
    props.onSaved?.(kept);
  };

  const resetToDefaults = () => {
    setErrors({});
    // On a kids profile only the subtitle style is the child's to reset.
    if (locked()) setStyle({ ...DEFAULTS.subtitles });
    else set(formFor(DEFAULTS));
  };

  const back = () => {
    if (changed()) setLeaving(true);
    else props.onBack();
  };

  const audioError = () => (form().audioChoice === OTHER ? undefined : errors().audioLanguage);
  const subtitleError = () => (form().subtitleChoice === OTHER ? undefined : errors().subtitleLanguage);

  return (
    <section class="app__card" aria-labelledby="settings-heading">
      <Button onClick={back}>
        Back to Home
      </Button>
      <h1 class="app__title" id="settings-heading">
        Settings for {props.profileName}
      </h1>
      <p class="app__body" id="settings-where">
        These are kept on the server for this profile, so your other devices have them too.
        {props.shared ? " Nothing about them is kept in this shared computer's browser." : ''}
      </p>
      <p class="app__body">
        When a film starts, the server plays it at your quality and in your audio language, and picks subtitles in
        your subtitle language. The player draws them in the style you choose here.
      </p>
      <Show when={state() === 'loading'}>
        <p class="app__status">Loading your settings…</p>
      </Show>
      <Show when={failed()}>
        {(message) => (
          <div>
            <p class="app__error" role="alert">
              {message()}
            </p>
            <Button onClick={() => void load()}>Try again</Button>
          </div>
        )}
      </Show>
      <Show when={state() === 'ready'}>
        <form class="app__form" onSubmit={(e) => void onSubmit(e)} novalidate aria-describedby="settings-where" aria-busy={saving()}>
          <Show when={locked()}>
            <p class="app__body" id="settings-locked">
              {LOCKED_MESSAGE}
            </p>
          </Show>
          <fieldset class="app__settings-group">
            <legend class="app__settings-legend">Subtitles</legend>
            <Select
              label="Text size"
              id="settings-size"
              value={form().subtitles.size}
              onChange={(e) => setStyle({ size: e.currentTarget.value as TextSize })}
            >
              <For each={TEXT_SIZES}>{(o) => <option value={o.value}>{o.label}</option>}</For>
            </Select>
            <Select
              label="Text colour"
              id="settings-colour"
              value={form().subtitles.colour}
              onChange={(e) => setStyle({ colour: e.currentTarget.value as TextColour })}
            >
              <For each={TEXT_COLOURS}>{(o) => <option value={o.value}>{o.label}</option>}</For>
            </Select>
            <Select
              label="Background"
              hint="What's behind the words, so they stay readable over a bright picture."
              id="settings-background"
              value={form().subtitles.background}
              onChange={(e) => setStyle({ background: e.currentTarget.value as Background })}
            >
              <For each={BACKGROUNDS}>{(o) => <option value={o.value}>{o.label}</option>}</For>
            </Select>
            <Select
              label="Edge"
              hint="A line or shadow around each letter."
              id="settings-edge"
              value={form().subtitles.edge}
              onChange={(e) => setStyle({ edge: e.currentTarget.value as Edge })}
            >
              <For each={EDGES}>{(o) => <option value={o.value}>{o.label}</option>}</For>
            </Select>
            <Select
              label="Position"
              hint="Where they sit on the picture."
              id="settings-position"
              value={form().subtitles.position}
              onChange={(e) => setStyle({ position: e.currentTarget.value as Position })}
            >
              <For each={POSITIONS}>{(o) => <option value={o.value}>{o.label}</option>}</For>
            </Select>
            <figure class="app__subtitle-preview" aria-labelledby="settings-preview-caption">
              {/* On the picture, which is dark in every look, so it's drawn with Cinema's tokens (subtitle-style.css). */}
              <div class="app__subtitle-stage" data-theme="cinema">
                <span class="app__subtitle-sample" data-testid="subtitle-sample" {...preview()}>
                  This is how subtitles will look.
                </span>
              </div>
              <figcaption class="app__body" id="settings-preview-caption">
                Preview. It changes as you choose, before you save.
              </figcaption>
            </figure>
          </fieldset>

          <fieldset class="app__settings-group">
            <legend class="app__settings-legend">Streaming quality</legend>
            <Select
              label="Quality"
              hint={locked() ? `${LOCKED_HINT} ${qualityHint(props.maxKbps)}` : qualityHint(props.maxKbps)}
              error={errors().quality}
              disabled={locked()}
              id="settings-quality"
              value={form().quality}
              onChange={(e) => {
                setErrors((x) => ({ ...x, quality: undefined }));
                set({ quality: e.currentTarget.value as Quality });
              }}
              ref={(el: HTMLSelectElement) => (quality = el)}
            >
              {/* By position, so a change elsewhere in the form never rebuilds the options (which would reset the choice). */}
              <Index each={qualityOptions(form().quality)}>{(o) => <option value={o().value}>{o().label}</option>}</Index>
            </Select>
          </fieldset>

          <fieldset class="app__settings-group">
            <legend class="app__settings-legend">Languages</legend>
            <Select
              label="Audio language"
              hint={locked() ? LOCKED_HINT : "Played when a film has it. Otherwise the film's own main track."}
              error={audioError()}
              disabled={locked()}
              id="settings-audio"
              value={form().audioChoice}
              onChange={(e) => set({ audioChoice: e.currentTarget.value })}
              ref={(el: HTMLSelectElement) => (audio = el)}
            >
              <option value="">The film's own main track</option>
              <For each={LANGUAGES}>{(l) => <option value={l.code}>{l.label}</option>}</For>
              <option value={OTHER}>Another language…</option>
            </Select>
            <Show when={form().audioChoice === OTHER}>
              <TextField
                label="Audio language code"
                hint={locked() ? LOCKED_HINT : 'Two or three letters, then a region if you like, such as nl or pt-BR.'}
                error={errors().audioLanguage}
                disabled={locked()}
                id="settings-audio-code"
                autocomplete="off"
                spellcheck={false}
                maxlength={35}
                value={form().audioCode}
                onInput={(e) => set({ audioCode: e.currentTarget.value })}
                ref={(el: HTMLInputElement) => (audioCode = el)}
              />
            </Show>
            <Select
              label="Subtitle language"
              hint={
                locked()
                  ? LOCKED_HINT
                  : 'Shown when a film has it. Otherwise only the subtitles a film needs, such as for a scene in another language.'
              }
              error={subtitleError()}
              disabled={locked()}
              id="settings-subtitles"
              value={form().subtitleChoice}
              onChange={(e) => set({ subtitleChoice: e.currentTarget.value })}
              ref={(el: HTMLSelectElement) => (subtitles = el)}
            >
              <option value="">Only when needed</option>
              <For each={LANGUAGES}>{(l) => <option value={l.code}>{l.label}</option>}</For>
              <option value={OTHER}>Another language…</option>
            </Select>
            <Show when={form().subtitleChoice === OTHER}>
              <TextField
                label="Subtitle language code"
                hint={locked() ? LOCKED_HINT : 'Two or three letters, then a region if you like, such as nl or pt-BR.'}
                error={errors().subtitleLanguage}
                disabled={locked()}
                id="settings-subtitles-code"
                autocomplete="off"
                spellcheck={false}
                maxlength={35}
                value={form().subtitleCode}
                onInput={(e) => set({ subtitleCode: e.currentTarget.value })}
                ref={(el: HTMLInputElement) => (subtitleCode = el)}
              />
            </Show>
          </fieldset>

          <fieldset class="app__settings-group">
            <legend class="app__settings-legend">Appearance</legend>
            <Select
              label="Look"
              hint={
                locked()
                  ? LOCKED_HINT
                  : 'Cinema is dark, Matinee is light for daytime, Projector has the most contrast. It changes when you save.'
              }
              disabled={locked()}
              id="settings-appearance"
              value={form().appearance}
              onChange={(e) => set({ appearance: e.currentTarget.value as ThemeChoice })}
            >
              <For each={APPEARANCES}>{(o) => <option value={o.value}>{o.label}</option>}</For>
            </Select>
          </fieldset>

          <Show when={formError()}>
            <p class="app__error" role="alert">
              {formError()}
            </p>
          </Show>
          <Status>{said()}</Status>
          <div class="app__settings-actions">
            {/* Not disabled while saving, so focus stays on it; a second press waits for the first. */}
            <Button variant="primary" type="submit">
              Save settings
            </Button>
            <Button onClick={resetToDefaults}>Back to the defaults</Button>
          </div>
        </form>
      </Show>

      <Show when={leaving()}>
        <Dialog title="Leave without saving?" titleId="settings-leave-heading" onClose={() => setLeaving(false)}>
          <p class="app__body">Your changes to these settings haven't been saved.</p>
          <div class="app__settings-actions">
            <Button data-autofocus onClick={() => setLeaving(false)}>
              Stay
            </Button>
            <Button variant="danger" onClick={() => props.onBack()}>
              Leave without saving
            </Button>
          </div>
        </Dialog>
      </Show>
    </section>
  );
}
