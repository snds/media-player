import { describe, expect, it } from 'vitest';
import { sub } from './fake-subtitles';
import {
  canShow,
  fetchTrack,
  initialChoice,
  languageName,
  LatestPick,
  menuNote,
  OFF,
  placeCues,
  refusalWords,
  subtitleOptions,
  trackLabel,
  type PlacedCue,
  type Subtitle,
} from './subtitles';

const pgs = (over: Partial<Subtitle> = {}) => sub({ id: 4, beside: false, format: 'pgs', kind: 'image', url: null, signed_url: null, language: 'fr', ...over });

describe('track names (WEB-054)', () => {
  it('says the language by name, and Unknown language when there is none or nobody knows it', () => {
    expect(languageName('pt-BR')).toBe('Brazilian Portuguese');
    expect(languageName('xx-nonsense-123')).toBeUndefined();
    expect(trackLabel(sub())).toBe('English');
    expect(trackLabel(sub({ language: null }))).toBe('Unknown language');
  });

  it('adds forced, described sounds and its own title in plain words, but not a title that only repeats the language', () => {
    expect(trackLabel(sub({ is_forced: true }))).toBe('English: only when another language is spoken');
    expect(trackLabel(sub({ is_hearing_impaired: true, title: 'SDH' }))).toBe('English: with sounds described, SDH');
    expect(trackLabel(sub({ title: 'english' }))).toBe('English');
    expect(trackLabel(sub({ title: "Director's commentary" }))).toBe("English: Director's commentary");
  });

  it("says why a track can't be picked in its own name", () => {
    expect(trackLabel(pgs())).toBe("French: pictures, which this player can't show yet");
    expect(trackLabel(sub({ id: 3, beside: false, url: null }))).toBe("English: the server can't convert this one");
  });
});

describe('the menu (WEB-054)', () => {
  it('is Off, then every track in the server order, pictures included but disabled', () => {
    const options = subtitleOptions([sub({ id: 3, beside: false }), pgs(), sub({ id: 10000, language: 'es' })]);
    expect(options.map((o) => [o.value, o.label, o.disabled])).toEqual([
      [OFF, 'Off', false],
      ['3', 'English', false],
      ['4', "French: pictures, which this player can't show yet", true],
      ['10000', 'Spanish', false],
    ]);
  });

  it('numbers two tracks of the same name, so each can be told apart', () => {
    const labels = subtitleOptions([sub({ id: 2 }), sub({ id: 3 }), sub({ id: 4, language: 'de' })]).map((o) => o.label);
    expect(labels).toEqual(['Off', 'English (1)', 'English (2)', 'German']);
  });

  it("disables text the server can't give, as well as pictures", () => {
    expect(canShow(sub())).toBe(true);
    expect(canShow(sub({ url: null }))).toBe(false);
    expect(canShow(pgs({ url: '/x.vtt' }))).toBe(false);
  });

  it("starts on the server's pick only when this player can show it", () => {
    expect(initialChoice([sub({ id: 3 }), sub({ id: 5, chosen: true })])).toBe('5');
    expect(initialChoice([sub({ id: 3 })])).toBe(OFF);
    expect(initialChoice([pgs({ chosen: true }), sub({ id: 3 })])).toBe(OFF);
    expect(initialChoice([sub({ id: 3, chosen: true, url: null })])).toBe(OFF);
  });

  it("says under the menu what can't be picked, and why", () => {
    expect(menuNote([sub()])).toBeUndefined();
    expect(menuNote([sub(), pgs()])).toBe("Some subtitles are pictures, which this player can't show yet, so they can't be picked.");
    expect(menuNote([sub(), pgs({ chosen: true })])).toContain('The subtitles picked for you (French) are pictures');
    expect(menuNote([sub({ url: null })])).toContain("the server can't convert them");
  });
});

describe('fetching a track', () => {
  const answering = (response: Response | Error) => {
    const asked: string[] = [];
    const fetch = async (input: string) => {
      asked.push(input);
      if (response instanceof Error) throw response;
      return response;
    };
    return { fetch, asked };
  };

  it("gets the WebVTT from the track's address on the server's origin", async () => {
    const { fetch, asked } = answering(new Response('WEBVTT\n\n00:00.000 --> 00:01.000\nHi', { status: 200 }));
    expect(await fetchTrack(fetch, 'http://127.0.0.1:8096', sub())).toEqual({ ok: true, text: 'WEBVTT\n\n00:00.000 --> 00:01.000\nHi' });
    expect(asked).toEqual(['http://127.0.0.1:8096/media/sessions/ses_1/subtitles/10000.vtt']);
  });

  it('says a 409 in plain words by its code', async () => {
    const refused = (code: string) => new Response(JSON.stringify({ code, title: 'x', status: 409 }), { status: 409, headers: { 'content-type': 'application/problem+json' } });
    expect(await fetchTrack(answering(refused('SUBTITLE.IMAGE_ONLY')).fetch, 'http://s', sub())).toEqual({ ok: false, message: refusalWords('SUBTITLE.IMAGE_ONLY') });
    expect(await fetchTrack(answering(refused('SUBTITLE.UNREADABLE')).fetch, 'http://s', sub())).toEqual({ ok: false, message: refusalWords('SUBTITLE.UNREADABLE') });
    expect(refusalWords('SUBTITLE.UNREADABLE')).toBe("These subtitles couldn't be read on the server, so they can't be shown. Pick another, or leave them off.");
    expect(refusalWords('SUBTITLE.IMAGE_ONLY')).toContain('pictures');
    // A 409 with no body still says something plain.
    expect(await fetchTrack(answering(new Response('', { status: 409 })).fetch, 'http://s', sub())).toEqual({ ok: false, message: refusalWords(undefined) });
  });

  it('says an unreachable server and any other answer plainly, and asks nothing for a track with no address', async () => {
    expect(await fetchTrack(answering(new TypeError('offline')).fetch, 'http://s', sub())).toMatchObject({ ok: false, message: expect.stringContaining("can't be reached") });
    expect(await fetchTrack(answering(new Response(null, { status: 404 })).fetch, 'http://s', sub())).toMatchObject({ ok: false, message: expect.stringContaining('404') });
    const { fetch, asked } = answering(new Response('', { status: 200 }));
    expect(await fetchTrack(fetch, 'http://s', pgs())).toEqual({ ok: false, message: refusalWords('SUBTITLE.IMAGE_ONLY') });
    expect(asked).toEqual([]);
  });

  it('takes only the latest pick', () => {
    const latest = new LatestPick();
    const first = latest.next();
    const second = latest.next();
    expect(latest.isLatest(first)).toBe(false);
    expect(latest.isLatest(second)).toBe(true);
  });
});

describe('where the cues sit (WEB-055)', () => {
  it("moves each cue to the top, and gives it back its own place at the bottom", () => {
    const own: PlacedCue = { line: -2, snapToLines: true };
    const auto: PlacedCue = { line: 'auto', snapToLines: false };
    const originals = new WeakMap<PlacedCue, PlacedCue>();
    placeCues([own, auto], 'top', originals);
    expect([own, auto]).toEqual([
      { line: 0, snapToLines: true },
      { line: 0, snapToLines: true },
    ]);
    // Moved twice: still remembers where the file put it.
    placeCues([own, auto], 'top', originals);
    placeCues([own, auto], 'bottom', originals);
    expect([own, auto]).toEqual([
      { line: -2, snapToLines: true },
      { line: 'auto', snapToLines: false },
    ]);
  });
});
