// A stand-in for the server's per-profile settings route (SRV-294), for tests: `GET` and `PUT
// /api/v1/profiles/{id}/settings` with the server's rules, written from its documentation
// (`server/crates/api/src/profile_settings.rs`). A never-saved profile reads as the defaults; a save
// replaces the known fields and keeps every other one; a background must be the server's `see_through`,
// not the browser's `see-through`; a ceiling above the limit is 400 `PROFILE.QUALITY_ABOVE_LIMIT`; on a
// child's own profile anything but the subtitle style changing is 403 `PROFILE.SETTING_LOCKED`.
import { json } from './fake-server';

type Doc = Record<string, unknown>;
type Handler = (request: Request, body: unknown) => Response | Promise<Response>;

export const serverDefaults = (): Doc => ({
  version: 1,
  subtitles: { size: 'medium', colour: 'white', background: 'see_through', edge: 'none' },
  quality_cap_kbps: null,
  audio_language: null,
  subtitle_language: null,
});

const isDoc = (v: unknown): v is Doc => typeof v === 'object' && v !== null && !Array.isArray(v);

function overlay(base: Doc, top: Doc): Doc {
  const out: Doc = { ...base };
  for (const [k, v] of Object.entries(top)) {
    out[k] = k === 'subtitles' && isDoc(out[k]) && isDoc(v) ? { ...(out[k] as Doc), ...v } : v;
  }
  return out;
}

const fieldProblem = (status: number, code: string, title: string, field: string, fieldCode = code) =>
  new Response(
    JSON.stringify({ type: `urn:mp:problem:${code}`, status, code, title, correlation_id: 'req_1', retryable: false, errors: [{ field, code: fieldCode }] }),
    { status, headers: { 'content-type': 'application/problem+json' } },
  );

export interface FakeSettings {
  /** What's stored, as the server keeps it, or undefined when never saved. */
  stored: Doc | undefined;
  /** Every body sent with a PUT, in order. */
  puts: unknown[];
  /** When set, the next request fails as a dropped network would. */
  offline: boolean;
  routes: Record<string, Handler>;
}

export function fakeSettings(profileId: string, options: { limitKbps?: number; child?: boolean; stored?: Doc } = {}): FakeSettings {
  const path = `/api/v1/profiles/${profileId}/settings`;
  const answered = (): Doc => {
    const doc = overlay(serverDefaults(), fake.stored ?? {});
    const q = doc['quality_cap_kbps'];
    if (options.limitKbps && typeof q === 'number' && q > options.limitKbps) doc['quality_cap_kbps'] = options.limitKbps;
    return doc;
  };
  const fake: FakeSettings = {
    stored: options.stored,
    puts: [],
    offline: false,
    routes: {
      [`GET ${path}`]: () => {
        if (fake.offline) throw new TypeError('Failed to fetch');
        return json(200, answered());
      },
      [`PUT ${path}`]: (_request, body) => {
        if (fake.offline) throw new TypeError('Failed to fetch');
        fake.puts.push(body);
        if (!isDoc(body) || !isDoc(body['subtitles'])) return fieldProblem(400, 'REQUEST.INVALID', 'Not settings', 'subtitles', 'REQUEST.MISSING');
        if (!['none', 'see_through', 'solid', 'light'].includes(body['subtitles']['background'] as string)) {
          return fieldProblem(400, 'REQUEST.INVALID', 'Some of these settings aren’t ones this server knows.', 'subtitles.background', 'REQUEST.OUT_OF_RANGE');
        }
        const lang = (v: unknown) => v === undefined || v === null || (typeof v === 'string' && (v.trim() === '' || /^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$/.test(v)));
        for (const field of ['audio_language', 'subtitle_language']) {
          if (!lang(body[field])) return fieldProblem(400, 'REQUEST.INVALID', 'Some of these settings aren’t ones this server knows.', field, 'REQUEST.INVALID');
        }
        const sent: Doc = { ...body };
        for (const field of ['audio_language', 'subtitle_language']) if (typeof sent[field] === 'string' && !(sent[field] as string).trim()) sent[field] = null;
        if (options.child) {
          const current = answered();
          for (const [k, v] of Object.entries(sent)) {
            if (k === 'version' || k === 'subtitles') continue;
            if (JSON.stringify(current[k]) !== JSON.stringify(v)) {
              return fieldProblem(403, 'PROFILE.SETTING_LOCKED', 'On a child’s profile, only how subtitles look can be changed here.', k);
            }
          }
          fake.stored = overlay(fake.stored ?? {}, { subtitles: sent['subtitles'] });
          return json(200, answered());
        }
        const q = sent['quality_cap_kbps'];
        if (options.limitKbps && typeof q === 'number' && q > options.limitKbps) {
          return fieldProblem(400, 'PROFILE.QUALITY_ABOVE_LIMIT', `This profile is limited to ${options.limitKbps} kbps.`, 'quality_cap_kbps');
        }
        fake.stored = overlay(fake.stored ?? {}, sent);
        return json(200, answered());
      },
    },
  };
  return fake;
}
