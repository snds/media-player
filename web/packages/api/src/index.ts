// WEB-010: the typed client for the server's HTTP API.
// Types come from src/generated/schema.ts, which is generated from server/openapi/openapi.json.
import createClient, { type Client, type Middleware } from 'openapi-fetch';
import { specVersion, type components, type operations, type paths } from './generated/schema';

export type { components, operations, paths };
export { specVersion };

type Schemas = components['schemas'];
export type Problem = Schemas['Problem'];
export type StartPlaybackRequest = Schemas['StartPlaybackRequest'];
export type PlaybackAnswer = Schemas['PlaybackAnswer'];
export type ServerDiscovery = Schemas['ServerDiscovery'];
export type MediaFile = Schemas['MediaFile'];
export type Library = Schemas['Library'];

export type ApiClient = Client<paths>;

export interface ApiClientOptions {
  /** The server's origin, such as `https://127.0.0.1:8096`. Paths in the document start with `/`. */
  baseUrl: string;
  /** The access token for routes that need a sign-in, read fresh for each request. */
  accessToken?: () => string | undefined;
  /** For tests, or a platform with its own fetch. */
  fetch?: typeof globalThis.fetch;
}

/** A client whose paths, bodies and answers are all checked against the server's document. */
export function createApiClient(options: ApiClientOptions): ApiClient {
  const client = createClient<paths>({
    baseUrl: options.baseUrl.replace(/\/+$/, ''),
    ...(options.fetch ? { fetch: options.fetch } : {}),
  });
  const { accessToken } = options;
  if (accessToken) {
    const auth: Middleware = {
      onRequest({ request }) {
        const token = accessToken();
        if (token && !request.headers.has('authorization')) {
          request.headers.set('authorization', `Bearer ${token}`);
        }
        return request;
      },
    };
    client.use(auth);
  }
  return client;
}

/**
 * Whether a server speaks the document this client was generated from. A different `spec_version` means
 * the client may call routes or send fields the server doesn't have, so the app should ask to reload.
 */
export function speaksOurDocument(discovery: Pick<ServerDiscovery, 'spec_version'>): boolean {
  return discovery.spec_version === specVersion;
}

/** The two answers that aren't errors: a session that's ready, or a reasoned "nothing can play". */
export type StartPlaybackResult =
  | { started: true; answer: PlaybackAnswer; location: string | null }
  | { started: false; answer: PlaybackAnswer };

/** Thrown for an answer the server sent as a problem document (RFC 9457), or with no body at all. */
export class ApiProblem extends Error {
  readonly status: number;
  readonly problem: Problem | undefined;
  constructor(status: number, problem: Problem | undefined) {
    super(problem?.title ?? `The server answered ${status}.`);
    this.name = 'ApiProblem';
    this.status = status;
    this.problem = problem;
  }
}

/**
 * POST /api/v1/playback/sessions. `201` starts a session and `200` says why nothing can play.
 * The request's `capabilities` is the browser's DeviceCaps report (see @web/capabilities).
 */
export async function startPlayback(
  client: ApiClient,
  body: StartPlaybackRequest,
): Promise<StartPlaybackResult> {
  const { data, error, response } = await client.POST('/api/v1/playback/sessions', { body });
  if (data !== undefined && response.status === 201) {
    return { started: true, answer: data, location: response.headers.get('location') };
  }
  if (data !== undefined && response.status === 200) {
    return { started: false, answer: data };
  }
  throw new ApiProblem(response.status, asProblem(error));
}

function asProblem(value: unknown): Problem | undefined {
  if (value && typeof value === 'object' && 'title' in value && 'status' in value) {
    return value as Problem;
  }
  return undefined;
}
