import { cleanup, render, screen, within } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { StreamDetails } from './StreamDetails';
import { describeAnswer, type PlaybackAnswer } from './stream-details';

afterEach(cleanup);

const reason = (code: string, severity: PlaybackAnswer['reasons'][number]['severity'], message: string) => ({
  code,
  severity,
  message,
  params: {},
});

const ready: PlaybackAnswer = {
  status: 'ready',
  mode: 'transcode',
  session_id: 's1',
  decision_rules_version: 5,
  alternatives: [],
  plan: {
    delivery: 'Transcode',
    video: 'Copy',
    audio: 'Convert',
    subtitles: 'Off',
    engine: 'mse',
    ladder_step: 3,
    expected: { picture: 'hdr10', channels: 6, has_atmos: false },
  },
  reasons: [
    reason('AUDIO.CONVERTED_TRUEHD', 'diagnostic', 'This browser can’t play TrueHD, so the server converts the sound.'),
    reason('SERVER.ENCODER_SOFTWARE', 'admin', 'The server is converting without hardware help.'),
    reason('SUBS.PGS_BURN_IN', 'subtitle_error', 'These subtitles can’t be shown here.'),
  ],
};

const unplayable: PlaybackAnswer = {
  status: 'unplayable',
  mode: null,
  decision_rules_version: 5,
  alternatives: [],
  plan: { delivery: 'None', video: 'None', audio: 'None', subtitles: 'Off', ladder_step: 0, expected: { picture: 'none', channels: 0, has_atmos: false } },
  reasons: [reason('VIDEO.NO_ROUTE', 'blocking', 'No way to play this picture on this device.')],
};

describe('describeAnswer', () => {
  it('names the route in plain words, for each mode', () => {
    const modes = (['direct_play', 'direct_stream', 'transcode'] as const).map((mode) => describeAnswer({ ...ready, mode }).mode);
    expect(modes).toEqual(['Direct play', 'Direct stream', 'Transcode']);
    expect(describeAnswer({ ...ready, mode: 'direct_stream' }).meaning).toBe(
      'The server repackages the file as it plays. The picture is not converted.',
    );
  });

  it('says what to expect, picture and sound', () => {
    const view = describeAnswer(ready);
    expect([view.picture, view.sound, view.engine, view.step]).toEqual(['HDR10', '6 channels', 'mse', 'Step 3 of 8']);
    const atmos = describeAnswer({ ...ready, plan: { ...ready.plan, expected: { picture: 'dolby_vision', channels: 8, has_atmos: true } } });
    expect([atmos.picture, atmos.sound]).toEqual(['Dolby Vision', '8 channels, with Atmos']);
    const stereo = describeAnswer({ ...ready, plan: { ...ready.plan, expected: { picture: 'sdr', channels: 2, has_atmos: false } } });
    expect(stereo.sound).toBe('Stereo');
  });

  it('puts subtitle problems before details, and notes for the owner last, keeping the server’s order otherwise', () => {
    expect(describeAnswer(ready).reasons.map((r) => [r.code, r.audience])).toEqual([
      ['SUBS.PGS_BURN_IN', 'Subtitles'],
      ['AUDIO.CONVERTED_TRUEHD', 'Detail'],
      ['SERVER.ENCODER_SOFTWARE', "For the server's owner"],
    ]);
  });

  it("says it can't play, with no route step, when nothing was started", () => {
    const view = describeAnswer(unplayable);
    expect(view.mode).toBe("Can't play");
    expect(view.step).toBeNull();
    expect(view.reasons[0]).toMatchObject({ code: 'VIDEO.NO_ROUTE', audience: 'Stops playback' });
  });

  it('treats a ready answer with no mode as not playing', () => {
    expect(describeAnswer({ ...ready, mode: null }).mode).toBe("Can't play");
  });
});

describe('StreamDetails', () => {
  it('is a labelled region with the route, the facts and each reason’s words and code', () => {
    render(() => <StreamDetails answer={ready} />);
    const region = screen.getByRole('region', { name: 'Stream details' });
    expect(within(region).getByText('Transcode')).toBeTruthy();
    expect(within(region).getByText('HDR10')).toBeTruthy();
    const items = within(region).getAllByRole('listitem');
    expect(items).toHaveLength(3);
    expect(items[0]!.textContent).toContain('These subtitles can’t be shown here.');
    expect(items[0]!.dataset.severity).toBe('subtitle_error');
    expect(within(items[1]!).getByText('AUDIO.CONVERTED_TRUEHD').tagName).toBe('CODE');
  });

  it('says nothing needed changing when there are no reasons', () => {
    render(() => <StreamDetails answer={{ ...ready, mode: 'direct_play', reasons: [] }} />);
    expect(screen.getByText('Nothing needed changing.')).toBeTruthy();
    expect(screen.queryByRole('list')).toBeNull();
  });

  it('leaves out the player and route rows when nothing plays', () => {
    render(() => <StreamDetails answer={unplayable} />);
    expect(screen.getByText("Can't play")).toBeTruthy();
    expect(screen.queryByText('Route')).toBeNull();
    expect(screen.queryByText('Player')).toBeNull();
  });
});
