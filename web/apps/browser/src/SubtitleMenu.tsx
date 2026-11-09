// WEB-054, WEB-055: the player's subtitle menu, and the subtitles over the film in the person's saved style.
// Off, then each track the film offers, in plain words; pictures are listed but can't be picked, and why is
// said under the menu. A track the server refuses (409) is said beside the menu. The words are drawn by the
// browser from a <track> on the <video>, styled through `::cue` (subtitle-style.css) with the style kept on
// the server (WEB-037), which is read again when another device saves it (`profile.settings_changed`).
// Fetched with the player only when the film has subtitles. Rules in subtitles.ts.
import type { ApiClient } from '@web/api';
import { Select } from '@web/ui/field';
import { createEffect, createSignal, For, on, onCleanup, onMount, untrack, type Accessor, type JSX } from 'solid-js';
import { cueAttributes, DEFAULTS, fromServer, type SubtitleStyle } from './settings';
import { fetchTrack, initialChoice, LatestPick, menuNote, OFF, placeCues, subtitleOptions, type PlacedCue, type Subtitle } from './subtitles';
import './subtitle-style.css';

/** Turns WebVTT text into an address a <track> can load, and lets it go. The page's policy allows `blob:` media. */
export interface CueUrls {
  create(text: string): string;
  revoke(url: string): void;
}

const blobUrls: CueUrls = {
  create: (text) => URL.createObjectURL(new Blob([text], { type: 'text/vtt' })),
  revoke: (url) => URL.revokeObjectURL(url),
};

export interface SubtitleMenuProps {
  /** The player's <video>, which the <track> goes on and whose `::cue` draws the words. */
  video: HTMLVideoElement;
  /** The start's `subtitles`. */
  tracks: readonly Subtitle[];
  /** The server's origin, for the tracks' addresses. */
  origin: string;
  /** A fetch with the session's sign-in on it. */
  fetch: (input: string) => Promise<Response>;
  client: ApiClient;
  /** The profile whose style to read. */
  profileId: string | undefined;
  /** Goes up each time the profile's settings change on another device or tab. */
  changes?: Accessor<number> | undefined;
  urls?: CueUrls | undefined;
}

export function SubtitleMenu(props: SubtitleMenuProps): JSX.Element {
  // Read once: the player starts a new menu for each film.
  const urls = untrack(() => props.urls) ?? blobUrls;
  const options = () => subtitleOptions(props.tracks);
  const [choice, setChoice] = createSignal(untrack(() => initialChoice(props.tracks)));
  const [problem, setProblem] = createSignal<string>();
  const [style, setStyle] = createSignal<SubtitleStyle>(DEFAULTS.subtitles);
  const latest = new LatestPick();
  const originals = new WeakMap<PlacedCue, PlacedCue>();
  let shown: { element: HTMLTrackElement; url: string } | undefined;


  const cuesOf = (element: HTMLTrackElement): PlacedCue[] => Array.from((element.track?.cues ?? []) as ArrayLike<unknown>) as PlacedCue[];

  /** Puts each cue of `element` in the person's position, and has the browser draw them again there. */
  const place = (element: HTMLTrackElement) => {
    placeCues(cuesOf(element), style().position, originals);
    // Chromium keeps drawing a cue on screen where it was until the track is shown again.
    const track = element.track;
    if (track && track.mode === 'showing') {
      track.mode = 'hidden';
      track.mode = 'showing';
    }
  };

  const takeDown = () => {
    if (!shown) return;
    if (shown.element.track) shown.element.track.mode = 'disabled';
    shown.element.remove();
    urls.revoke(shown.url);
    shown = undefined;
  };

  const show = async (value: string) => {
    const pick = latest.next();
    setProblem(undefined);
    takeDown();
    if (value === OFF) return;
    const track = props.tracks.find((t) => String(t.id) === value);
    if (!track) return;
    const fetched = await fetchTrack(props.fetch, props.origin, track);
    // Only the latest pick: an earlier track's answer arriving late is dropped.
    if (!latest.isLatest(pick)) return;
    if (!fetched.ok) {
      setProblem(fetched.message);
      return;
    }
    const element = document.createElement('track');
    element.kind = 'subtitles';
    element.label = options().find((o) => o.value === value)?.label ?? '';
    if (track.language) element.srclang = track.language;
    const url = urls.create(fetched.text);
    element.src = url;
    element.default = true;
    element.addEventListener('load', () => place(element));
    props.video.append(element);
    if (element.track) element.track.mode = 'showing';
    shown = { element, url };
  };

  const readStyle = async () => {
    if (!props.profileId) return;
    try {
      const answer = await props.client.GET('/api/v1/profiles/{profile_id}/settings', { params: { path: { profile_id: props.profileId } } });
      if (answer.data) setStyle(fromServer(answer.data).subtitles);
    } catch {
      // Unreachable: keep drawing as now. The next change on another device reads again.
    }
  };

  // The style, on the <video> for `::cue`, and each shown cue in its place.
  createEffect(() => {
    const attributes = cueAttributes(style());
    for (const [name, value] of Object.entries(attributes)) props.video.setAttribute(name, value);
    if (shown) place(shown.element);
  });

  createEffect(on(choice, (value) => void show(value)));
  onMount(() => {
    // The picture is dark in every look, so the words are drawn with Cinema's tokens.
    props.video.dataset['theme'] = 'cinema';
    void readStyle();
  });
  createEffect(on(() => props.changes?.(), () => void readStyle(), { defer: true }));
  onCleanup(() => {
    latest.next();
    takeDown();
  });

  return (
    <div>
      <Select
        label="Subtitles"
        id="player-subtitles"
        hint={menuNote(props.tracks)}
        error={problem()}
        errorRole="alert"
        value={choice()}
        onChange={(e) => setChoice(e.currentTarget.value)}
      >
        <For each={options()}>
          {(o) => (
            <option value={o.value} disabled={o.disabled}>
              {o.label}
            </option>
          )}
        </For>
      </Select>
    </div>
  );
}
