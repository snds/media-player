// WEB-054, WEB-055: the player's subtitle menu in jsdom, against a stand-in server: what it lists and says,
// the <track> it puts on the video, the style the video wears for `::cue`, a 409 said beside the menu, a
// late answer dropped, the keyboard, and the accessibility scanner.
import { cleanup, fireEvent, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createApiClient } from '@web/api';
import { axeViolations } from '../../../packages/ui/src/test-axe';
import { fakeFetch, json } from './fake-server';
import { fakeSettings } from './fake-settings';
import { SubtitleMenu, type CueUrls } from './SubtitleMenu';
import { sub } from './fake-subtitles';
import type { Subtitle } from './subtitles';

afterEach(() => {
  cleanup();
  document.body.replaceChildren();
});

const ORIGIN = 'http://127.0.0.1:8096';
const VTT = 'WEBVTT\n\n00:00.000 --> 00:05.000\nHello there.\n';

const english = sub({ id: 3, beside: false, url: '/media/sessions/ses_1/subtitles/3.vtt' });
const spanish = sub({ id: 10000, language: 'es', url: '/media/sessions/ses_1/subtitles/10000.vtt' });
const pictures = sub({ id: 4, beside: false, kind: 'image', format: 'pgs', language: 'fr', url: null, signed_url: null });

function setup(tracks: Subtitle[], routes: Record<string, (request: Request) => Response | Promise<Response>> = {}, stored?: Record<string, unknown>) {
  const settings = fakeSettings('prf_1', stored ? { stored } : {});
  const server = fakeFetch({
    ...settings.routes,
    'GET /media/sessions/ses_1/subtitles/3.vtt': () => new Response(VTT, { status: 200, headers: { 'content-type': 'text/vtt' } }),
    'GET /media/sessions/ses_1/subtitles/10000.vtt': () => new Response(VTT.replace('Hello there.', 'Hola.'), { status: 200 }),
    ...routes,
  });
  const made: string[] = [];
  const revoked: string[] = [];
  const urls: CueUrls = {
    create: (text) => {
      made.push(text);
      return `blob:${ORIGIN}/${made.length}`;
    },
    revoke: (url) => revoked.push(url),
  };
  // The player's page: the video and the menu inside the main landmark, as on the player screen.
  const main = document.createElement('main');
  const video = document.createElement('video');
  main.append(video);
  document.body.append(main);
  const [changes, setChanges] = createSignal(0);
  const client = createApiClient({ baseUrl: ORIGIN, fetch: server.fetch, accessToken: () => 'tok-1' });
  render(() => (
    <SubtitleMenu
      video={video}
      tracks={tracks}
      origin={ORIGIN}
      fetch={(input) => server.fetch(input, { headers: { authorization: 'Bearer tok-1' } })}
      client={client}
      profileId="prf_1"
      changes={changes}
      urls={urls}
    />
  ), { container: main });
  return { video, calls: server.calls, settings, made, revoked, bump: () => setChanges((n) => n + 1) };
}

const menu = () => screen.getByLabelText('Subtitles') as HTMLSelectElement;
const tracksOn = (video: HTMLVideoElement) => [...video.querySelectorAll('track')];
const describedBy = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ');

describe('WEB-054: the subtitle menu', () => {
  it('lists Off and every track by name; pictures are listed, disabled, and why is said under the menu', async () => {
    setup([english, pictures, spanish]);
    const options = [...menu().options].map((o) => [o.textContent, o.disabled]);
    expect(options).toEqual([
      ['Off', false],
      ['English', false],
      ["French: pictures, which this player can't show yet", true],
      ['Spanish', false],
    ]);
    expect(describedBy(menu())).toContain("Some subtitles are pictures, which this player can't show yet");
    expect(menu().value).toBe('off');
    expect(await axeViolations()).toEqual([]);
  });

  it("starts on the server's pick, fetched with the sign-in, as a <track> on the video", async () => {
    const { video, calls, made } = setup([{ ...english, chosen: true }, spanish]);
    expect(menu().value).toBe('3');
    await waitFor(() => expect(tracksOn(video)).toHaveLength(1));
    const fetched = calls.find((c) => c.path === '/media/sessions/ses_1/subtitles/3.vtt')!;
    expect(fetched.authorization).toBe('Bearer tok-1');
    expect(made).toEqual([VTT]);
    const track = tracksOn(video)[0]!;
    expect(track.kind).toBe('subtitles');
    expect(track.srclang).toBe('en');
    expect(track.label).toBe('English');
    expect(track.getAttribute('src')).toBe(`blob:${ORIGIN}/1`);
  });

  it('picks another track, then Off, taking each one down and letting its address go', async () => {
    const { video, revoked } = setup([english, spanish]);
    expect(tracksOn(video)).toHaveLength(0);
    fireEvent.change(menu(), { target: { value: '10000' } });
    await waitFor(() => expect(tracksOn(video).map((t) => t.srclang)).toEqual(['es']));
    fireEvent.change(menu(), { target: { value: '3' } });
    await waitFor(() => expect(tracksOn(video).map((t) => t.srclang)).toEqual(['en']));
    expect(revoked).toEqual([`blob:${ORIGIN}/1`]);
    fireEvent.change(menu(), { target: { value: 'off' } });
    await waitFor(() => expect(tracksOn(video)).toHaveLength(0));
    expect(revoked).toEqual([`blob:${ORIGIN}/1`, `blob:${ORIGIN}/2`]);
  });

  it('says a 409 beside the menu in plain words, tied to it, and shows nothing', async () => {
    const { video } = setup([english, spanish], {
      'GET /media/sessions/ses_1/subtitles/3.vtt': () =>
        new Response(JSON.stringify({ code: 'SUBTITLE.UNREADABLE', title: 'Unreadable', status: 409 }), {
          status: 409,
          headers: { 'content-type': 'application/problem+json' },
        }),
    });
    fireEvent.change(menu(), { target: { value: '3' } });
    const said = await screen.findByText("These subtitles couldn't be read on the server, so they can't be shown. Pick another, or leave them off.");
    expect(said.getAttribute('role')).toBe('alert');
    expect(describedBy(menu())).toContain("couldn't be read on the server");
    expect(menu().getAttribute('aria-invalid')).toBe('true');
    expect(tracksOn(video)).toHaveLength(0);
    expect(await axeViolations()).toEqual([]);
    // Another pick clears it.
    fireEvent.change(menu(), { target: { value: '10000' } });
    await waitFor(() => expect(tracksOn(video)).toHaveLength(1));
    expect(screen.queryByText(/couldn't be read on the server/)).toBeNull();
  });

  it("drops an earlier pick's answer that arrives after a later one's", async () => {
    let release!: () => void;
    const slow = new Promise<void>((resolve) => (release = resolve));
    const { video } = setup([english, spanish], {
      'GET /media/sessions/ses_1/subtitles/3.vtt': async () => {
        await slow;
        return new Response(VTT, { status: 200 });
      },
    });
    fireEvent.change(menu(), { target: { value: '3' } });
    fireEvent.change(menu(), { target: { value: '10000' } });
    await waitFor(() => expect(tracksOn(video).map((t) => t.srclang)).toEqual(['es']));
    release();
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(tracksOn(video).map((t) => t.srclang)).toEqual(['es']);
  });

  it('works from the keyboard: Tab reaches it, and a picture track cannot be picked', async () => {
    const user = userEvent.setup();
    const { video } = setup([english, pictures]);
    const before = document.createElement('button');
    document.body.prepend(before);
    before.focus();
    await user.tab();
    expect(document.activeElement).toBe(menu());
    await user.selectOptions(menu(), '3');
    await waitFor(() => expect(tracksOn(video)).toHaveLength(1));
    // user-event, like a browser, won't pick a disabled option.
    await user.selectOptions(menu(), '4').catch(() => undefined);
    expect(menu().value).toBe('3');
    expect(menu().selectedOptions[0]?.textContent).toBe('English');
  });
});

describe('WEB-055: the words in the saved style', () => {
  it("puts the profile's saved style on the video, for ::cue, drawn with Cinema's tokens", async () => {
    const { video, calls } = setup([english], {}, { subtitles: { size: 'large', colour: 'yellow', background: 'solid', edge: 'outline', position: 'top' } });
    expect(video.dataset['theme']).toBe('cinema');
    await waitFor(() => expect(video.dataset['cueSize']).toBe('large'));
    expect({ ...video.dataset }).toMatchObject({ cueColour: 'yellow', cueBackground: 'solid', cueEdge: 'outline', cuePosition: 'top' });
    expect(calls.some((c) => c.method === 'GET' && c.path === '/api/v1/profiles/prf_1/settings')).toBe(true);
  });

  it('reads the style again when another device saves it, and takes the new one', async () => {
    const { video, settings, bump } = setup([english]);
    await waitFor(() => expect(video.dataset['cueSize']).toBe('medium'));
    settings.stored = { subtitles: { size: 'largest', colour: 'cyan', background: 'none', edge: 'shadow' } };
    bump();
    await waitFor(() => expect(video.dataset['cueSize']).toBe('largest'));
    expect(video.dataset['cueColour']).toBe('cyan');
    expect(video.dataset['cuePosition']).toBe('bottom');
  });

  it('moves the cues to the saved position once loaded, and again on a change, and has the browser draw them again', async () => {
    // jsdom's <track> has no TextTrack: this one stands in, recording each mode it's put in.
    const fakes = new WeakMap<HTMLTrackElement, { mode: string; modes: string[]; cues: { line: number | 'auto'; snapToLines: boolean }[] }>();
    const descriptor = Object.getOwnPropertyDescriptor(HTMLTrackElement.prototype, 'track');
    Object.defineProperty(HTMLTrackElement.prototype, 'track', {
      configurable: true,
      get(this: HTMLTrackElement) {
        if (!fakes.has(this)) {
          const modes: string[] = [];
          let mode = 'disabled';
          fakes.set(this, {
            get mode() {
              return mode;
            },
            set mode(m: string) {
              mode = m;
              modes.push(m);
            },
            modes,
            cues: [{ line: 'auto', snapToLines: true }],
          });
        }
        return fakes.get(this);
      },
    });
    try {
      const { video, settings, bump } = setup([{ ...english, chosen: true }], {}, { subtitles: { position: 'top' } });
      await waitFor(() => expect(video.dataset['cuePosition']).toBe('top'));
      await waitFor(() => expect(tracksOn(video)).toHaveLength(1));
      const element = tracksOn(video)[0]!;
      const fake = fakes.get(element)!;
      element.dispatchEvent(new Event('load'));
      expect(fake.cues[0]).toEqual({ line: 0, snapToLines: true });
      expect(fake.modes.slice(-2)).toEqual(['hidden', 'showing']);
      settings.stored = { subtitles: { position: 'bottom' } };
      bump();
      await waitFor(() => expect(fake.cues[0]).toEqual({ line: 'auto', snapToLines: true }));
      expect(fake.modes.slice(-2)).toEqual(['hidden', 'showing']);
    } finally {
      if (descriptor) Object.defineProperty(HTMLTrackElement.prototype, 'track', descriptor);
      else delete (HTMLTrackElement.prototype as { track?: unknown }).track;
    }
  });

  it('keeps drawing as before when the settings cannot be read', async () => {
    const { video } = setup([english], { 'GET /api/v1/profiles/prf_1/settings': () => json(500, {}) });
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(video.dataset['cueSize']).toBe('medium');
  });
});
