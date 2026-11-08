// WEB-056: what the stream details panel says, from the server's answer to a playback start. Kept apart
// from the component so the wording rules test without a DOM. English only until WEB-020 brings i18n.
import type { components } from '@web/api';

type Schemas = components['schemas'];
export type PlaybackAnswer = Schemas['PlaybackAnswer'];
type Reason = Schemas['PlaybackReason'];
type Severity = Schemas['PlaybackSeverity'];

export interface ReasonLine {
  code: string;
  message: string;
  severity: Severity;
  /** Who the line is for, in plain words. */
  audience: string;
}

export interface StreamDetailsView {
  /** "Direct play", "Direct stream", "Transcode" or "Can't play". */
  mode: string;
  /** One sentence on what that means. */
  meaning: string;
  picture: string;
  sound: string;
  engine: string | null;
  /** "Step 1 of 8", or null when nothing plays. */
  step: string | null;
  /** Blocking first, then subtitle problems, details, and notes for the server's owner. */
  reasons: ReasonLine[];
}

const MODES: Record<Schemas['PlaybackMode'], [string, string]> = {
  direct_play: ['Direct play', 'The file plays as it is. The server only sends it.'],
  direct_stream: ['Direct stream', 'The server repackages the file as it plays. The picture is not converted.'],
  transcode: ['Transcode', 'The server converts the picture or the sound as it plays.'],
};

const PICTURES: Record<Schemas['PlaybackPicture'], string> = {
  none: 'No picture',
  sdr: 'SDR',
  hlg_as_sdr: 'HLG, shown as SDR',
  hlg: 'HLG',
  hdr10: 'HDR10',
  hdr10_plus: 'HDR10+',
  dolby_vision: 'Dolby Vision',
};

const ORDER: Severity[] = ['blocking', 'subtitle_error', 'diagnostic', 'admin'];
const AUDIENCE: Record<Severity, string> = {
  blocking: 'Stops playback',
  subtitle_error: 'Subtitles',
  diagnostic: 'Detail',
  admin: "For the server's owner",
};

function sound(channels: number, atmos: boolean): string {
  const layout = channels === 0 ? 'No sound' : channels === 1 ? 'Mono' : channels === 2 ? 'Stereo' : `${channels} channels`;
  return atmos && channels > 0 ? `${layout}, with Atmos` : layout;
}

export function describeAnswer(answer: PlaybackAnswer): StreamDetailsView {
  const playing = answer.status === 'ready' && answer.mode != null;
  const [mode, meaning] = playing
    ? MODES[answer.mode!]
    : ["Can't play", 'Nothing can play this on this device. The reasons are below.'];
  const expected = answer.plan.expected;
  const reasons = answer.reasons
    .map((r: Reason, i) => ({ r, i }))
    .sort((a, b) => ORDER.indexOf(a.r.severity) - ORDER.indexOf(b.r.severity) || a.i - b.i)
    .map(({ r }) => ({ code: r.code, message: r.message, severity: r.severity, audience: AUDIENCE[r.severity] }));
  const step = answer.plan.ladder_step;
  return {
    mode,
    meaning,
    picture: PICTURES[expected.picture],
    sound: sound(expected.channels, expected.has_atmos),
    engine: answer.plan.engine ?? null,
    step: playing && step > 0 ? `Step ${step} of 8` : null,
    reasons,
  };
}
