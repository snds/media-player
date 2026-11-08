// WEB-037: Settings for the profile signed in here — how subtitles look (with a preview that changes as each
// choice does), the quality to stream at, and the languages to prefer. The server can't store them yet, so
// they're kept on this browser for this profile, and the screen says so. Errors sit beside their field, tied
// to it, and the first one gets focus. Leaving with changes not saved asks first. Loaded only when opened.
import { Button } from '@web/ui/button';
import { Dialog } from '@web/ui/dialog';
import { Status } from '@web/ui/feedback';
import { Select, TextField } from '@web/ui/field';
import { createMemo, createSignal, For, Show, untrack, type JSX } from 'solid-js';
import type { StorageLike } from './session';
import {
  BACKGROUNDS,
  checkSettings,
  DEFAULTS,
  EDGES,
  LANGUAGES,
  languageChoice,
  NotSaved,
  OTHER,
  QUALITIES,
  qualityHint,
  SettingsStore,
  subtitleCss,
  TEXT_COLOURS,
  TEXT_SIZES,
  type Background,
  type Edge,
  type Quality,
  type Settings,
  type SettingsErrors,
  type SettingsForm,
  type SettingsOwner,
  type TextColour,
  type TextSize,
} from './settings';
import './settings.css';

export interface SettingsScreenProps {
  owner: SettingsOwner;
  /** Where they're kept: localStorage, or on a shared computer a store that lasts only as long as the tab. */
  storage: StorageLike | undefined;
  /** A shared computer: nothing is written to the browser's storage, and the help says so. */
  shared: boolean;
  profileName: string;
  /** The server's quality limit on this profile, if any. */
  maxKbps?: number | null | undefined;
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
  };
}

const same = (a: SettingsForm, b: SettingsForm) => JSON.stringify(a) === JSON.stringify(b);

export function SettingsScreen(props: SettingsScreenProps): JSX.Element {
  const store = untrack(() => new SettingsStore(props.storage, props.owner));
  const loaded = formFor(store.load());
  const [saved, setSaved] = createSignal(loaded);
  const [form, setForm] = createSignal(loaded);
  const [errors, setErrors] = createSignal<SettingsErrors>({});
  const [formError, setFormError] = createSignal<string>();
  const [said, setSaid] = createSignal('');
  const [leaving, setLeaving] = createSignal(false);
  const changed = createMemo(() => !same(form(), saved()));
  let audioCode: HTMLInputElement | undefined;
  let subtitleCode: HTMLInputElement | undefined;

  const set = (patch: Partial<SettingsForm>) => {
    setSaid('');
    setForm((f) => ({ ...f, ...patch }));
  };
  const setStyle = (patch: Partial<SettingsForm['subtitles']>) => set({ subtitles: { ...form().subtitles, ...patch } });
  // The preview follows the form, saved or not.
  const preview = createMemo(() => subtitleCss(form().subtitles));

  const onSubmit = (event: SubmitEvent) => {
    event.preventDefault();
    setFormError(undefined);
    const checked = checkSettings(form());
    if ('errors' in checked) {
      setErrors(checked.errors);
      if (checked.errors.audioLanguage) audioCode?.focus();
      else if (checked.errors.subtitleLanguage) subtitleCode?.focus();
      return;
    }
    setErrors({});
    try {
      store.save(checked.settings);
    } catch (error) {
      setFormError(
        `Your settings weren't saved. ${error instanceof NotSaved ? error.message : ''} Private windows sometimes refuse; try a normal window.`.replace(/\s+/g, ' '),
      );
      return;
    }
    // Shown as saved, tidied as stored (a typed code such as PT-br becomes pt-BR).
    const next = formFor(checked.settings);
    setSaved(next);
    setForm(next);
    setSaid(props.shared ? 'Saved for as long as this tab stays open.' : 'Saved on this browser.');
  };

  const resetToDefaults = () => {
    setErrors({});
    set(formFor(DEFAULTS));
  };

  const back = () => {
    if (changed()) setLeaving(true);
    else props.onBack();
  };

  return (
    <section class="app__card" aria-labelledby="settings-heading">
      <Button onClick={back}>
        Back to Home
      </Button>
      <h1 class="app__title" id="settings-heading">
        Settings for {props.profileName}
      </h1>
      <p class="app__body" id="settings-where">
        {props.shared
          ? "On a shared computer these are kept only until this tab closes, and nothing is written to the browser's storage. "
          : 'These are kept on this browser, for this profile only. '}
        The server can't store them yet, so your other devices won't see them.
      </p>
      <p class="app__body">
        This browser's player doesn't use them yet either: it draws no subtitles of its own, and it doesn't choose
        quality or tracks for you. They're kept ready for when it does.
      </p>
      <form class="app__form" onSubmit={onSubmit} novalidate aria-describedby="settings-where">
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
          <figure class="app__subtitle-preview" aria-labelledby="settings-preview-caption">
            <div class="app__subtitle-stage">
              <span
                class="app__subtitle-sample"
                data-testid="subtitle-sample"
                style={{
                  'font-size': preview()['font-size'],
                  color: preview().color,
                  'background-color': preview()['background-color'],
                  'text-shadow': preview()['text-shadow'],
                }}
              >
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
            hint={qualityHint(props.maxKbps)}
            id="settings-quality"
            value={form().quality}
            onChange={(e) => set({ quality: e.currentTarget.value as Quality })}
          >
            <For each={QUALITIES}>{(o) => <option value={o.value}>{o.label}</option>}</For>
          </Select>
        </fieldset>

        <fieldset class="app__settings-group">
          <legend class="app__settings-legend">Languages</legend>
          <Select
            label="Audio language"
            hint="Played when a film has it. Otherwise the film's own main track."
            id="settings-audio"
            value={form().audioChoice}
            onChange={(e) => set({ audioChoice: e.currentTarget.value })}
          >
            <option value="">The film's own main track</option>
            <For each={LANGUAGES}>{(l) => <option value={l.code}>{l.label}</option>}</For>
            <option value={OTHER}>Another language…</option>
          </Select>
          <Show when={form().audioChoice === OTHER}>
            <TextField
              label="Audio language code"
              hint="Two or three letters, then a region if you like, such as nl or pt-BR."
              error={errors().audioLanguage}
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
            hint="Shown when a film has it. Otherwise only the subtitles a film needs, such as for a scene in another language."
            id="settings-subtitles"
            value={form().subtitleChoice}
            onChange={(e) => set({ subtitleChoice: e.currentTarget.value })}
          >
            <option value="">Only when needed</option>
            <For each={LANGUAGES}>{(l) => <option value={l.code}>{l.label}</option>}</For>
            <option value={OTHER}>Another language…</option>
          </Select>
          <Show when={form().subtitleChoice === OTHER}>
            <TextField
              label="Subtitle language code"
              hint="Two or three letters, then a region if you like, such as nl or pt-BR."
              error={errors().subtitleLanguage}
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

        <Show when={formError()}>
          <p class="app__error" role="alert">
            {formError()}
          </p>
        </Show>
        <Status>{said()}</Status>
        <div class="app__settings-actions">
          <Button variant="primary" type="submit">
            Save settings
          </Button>
          <Button onClick={resetToDefaults}>Back to the defaults</Button>
        </div>
      </form>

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
