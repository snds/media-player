// Subtitle tracks as the play start lists them (SRV-100), for tests.
import type { Subtitle } from './subtitles';

/** A subtitle track as the play start lists it: English text from a file beside the film, unless told otherwise. */
export function sub(over: Partial<Subtitle> = {}): Subtitle {
  return {
    id: 10000,
    beside: true,
    chosen: false,
    format: 'srt',
    in_play: false,
    is_default: false,
    is_forced: false,
    is_hearing_impaired: false,
    kind: 'text',
    language: 'en',
    title: null,
    url: '/media/sessions/ses_1/subtitles/10000.vtt',
    signed_url: '/media/sessions/ses_1/subtitles/10000.vtt?sig=mps_A.B.C',
    ...over,
  };
}
