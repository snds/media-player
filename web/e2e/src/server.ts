// Starts the real server binary on a temporary data folder, with a synthetic library made by FFmpeg, and
// claims it with a test owner. Nothing here changes the server: it is driven only through its config
// variables and its HTTP API, as a person setting it up would.
import { spawn, spawnSync, type ChildProcess } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { build } from 'vite';
import { createApiClient, type ApiClient, type Library } from '@web/api';

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../../..');
const appRoot = path.join(repo, 'web/apps/browser');

/**
 * Builds the browser app into a new temporary folder and returns it. The server serves it from there
 * (`web.root`, SRV-228), so build it before starting the server, which reads it once at start.
 */
export async function buildApp(prefix = 'mp-e2e-app-'): Promise<string> {
  const outDir = mkdtempSync(path.join(tmpdir(), prefix));
  await build({ root: appRoot, configFile: path.join(appRoot, 'vite.config.ts'), logLevel: 'silent', build: { outDir, emptyOutDir: true } });
  return outDir;
}

/** The server binary, from MP_SERVER_BIN or the debug build in server/target. */
export function serverBinary(): string {
  const bin = process.env['MP_SERVER_BIN'] ?? path.join(repo, 'server/target/debug/mp-server');
  if (!existsSync(bin)) {
    throw new Error(`No server binary at ${bin}. Build it with \`cargo build -p mp-server\` in server/, or set MP_SERVER_BIN.`);
  }
  return bin;
}

/** The LGPL FFmpeg, from MP_TEST_FFMPEG or server/target/ffmpeg-lgpl. Its ffprobe sits beside it. */
export function ffmpegTools(): { ffmpeg: string; ffprobe: string } {
  const ffmpeg = process.env['MP_TEST_FFMPEG'] ?? path.join(repo, 'server/target/ffmpeg-lgpl/bin/ffmpeg');
  const ffprobe = path.join(path.dirname(ffmpeg), process.platform === 'win32' ? 'ffprobe.exe' : 'ffprobe');
  for (const tool of [ffmpeg, ffprobe]) {
    if (!existsSync(tool)) {
      throw new Error(`No ${path.basename(tool)} at ${tool}. Run server/scripts/build-ffmpeg-lgpl.sh, or set MP_TEST_FFMPEG.`);
    }
  }
  return { ffmpeg, ffprobe };
}

/** Synthetic test owner. Not a real account anywhere. */
export const OWNER = { username: 'owner', password: 'e2e owner passphrase' };
/** The film's own title, which must never reach the player or the answer. */
export const SECRET_TITLE = 'E2ESECRETTITLE';

/**
 * Six seconds (or `seconds`) of a moving test pattern and a 440 Hz tone, drawn by FFmpeg's own filters: H.264 from
 * OpenH264 and AAC, in Matroska. Stereo, at 48 kHz. A browser can't read Matroska, so the server has to repackage it as
 * HLS, and the picture is copied, not converted.
 */
export function makeClip(ffmpeg: string, out: string, seconds = 6): void {
  const run = spawnSync(
    ffmpeg,
    [
      '-hide_banner', '-nostdin', '-v', 'error', '-y',
      '-filter_complex', `testsrc2=s=320x180:r=24:d=${seconds},format=yuv420p[v];sine=frequency=440:duration=${seconds}[a]`,
      '-map', '[v]', '-map', '[a]',
      '-c:v', 'libopenh264', '-b:v', '400k', '-g', '24',
      '-c:a', 'aac', '-b:a', '64k', '-ac', '2', '-ar', '48000',
      '-metadata', `title=${SECRET_TITLE}`,
      out,
    ],
    { encoding: 'utf8', timeout: 60_000 },
  );
  if (run.status !== 0) throw new Error(`FFmpeg could not make the clip: ${run.stderr || run.error?.message}`);
}

export interface RunningServer {
  origin: string;
  dataDir: string;
  mediaDir: string;
  /** Everything it wrote to stderr: JSON log lines, for diagnosing a failure. */
  logs(): string;
  stop(): Promise<void>;
}

/**
 * Starts the binary on 127.0.0.1 with a port the system picks, and waits for its startup notice. It serves
 * the app built in `webRoot` (from `buildApp`) on the same origin as its API. `settings` adds config
 * variables for this run, such as `MP_SERVER_DISCOVERY__ADVERTISE`.
 */
export async function startServer(bin: string, ffprobe: string, webRoot: string, settings: Record<string, string> = {}): Promise<RunningServer> {
  const root = mkdtempSync(path.join(tmpdir(), 'mp-e2e-'));
  const dataDir = path.join(root, 'data');
  const mediaDir = path.join(root, 'media', 'films');
  mkdirSync(mediaDir, { recursive: true });
  // Only this run's settings: none of the caller's MP_SERVER_ variables get through.
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('MP_SERVER_')));
  const child: ChildProcess = spawn(bin, [], {
    env: {
      ...env,
      MP_SERVER_SERVER__BIND: '127.0.0.1:0',
      MP_SERVER_SERVER__DATA_DIR: dataDir,
      MP_SERVER_SCAN__FFPROBE_PATH: ffprobe,
      MP_SERVER_LOGGING__LEVEL: 'info',
      MP_SERVER_WEB__ROOT: webRoot,
      ...settings,
    },
    stdio: ['ignore', 'pipe', 'pipe'],
  });
  let stderr = '';
  child.stderr?.on('data', (d: Buffer) => (stderr += d.toString()));
  const exited = new Promise<number | null>((resolve) => child.once('exit', (code) => resolve(code)));
  const origin = await new Promise<string>((resolve, reject) => {
    let stdout = '';
    const timer = setTimeout(() => reject(new Error(`The server didn't start in 30 s.\n${stderr}`)), 30_000);
    child.stdout?.on('data', (d: Buffer) => {
      stdout += d.toString();
      const listening = /Listening on (http:\/\/\S+)/.exec(stdout);
      if (listening && /Setup( code file)?:/.test(stdout)) {
        clearTimeout(timer);
        resolve(listening[1]!);
      }
    });
    void exited.then((code) => {
      clearTimeout(timer);
      reject(new Error(`The server stopped with code ${code} before it was ready.\n${stderr}`));
    });
  });
  return {
    origin,
    dataDir,
    mediaDir,
    logs: () => stderr,
    async stop() {
      if (child.exitCode === null) {
        child.kill('SIGTERM');
        const timer = setTimeout(() => child.kill('SIGKILL'), 15_000);
        await exited;
        clearTimeout(timer);
      }
      rmSync(root, { recursive: true, force: true });
    },
  };
}

/** Claims the server with the setup code from its data folder, as the owner would on first run. */
export async function claim(server: RunningServer): Promise<{ client: ApiClient; token: string }> {
  const setupCode = readFileSync(path.join(server.dataDir, 'setup-code'), 'utf8').trim();
  const open = createApiClient({ baseUrl: server.origin });
  const { data, error } = await open.POST('/api/v1/setup/owner', {
    body: { setup_code: setupCode, ...OWNER, device_name: 'e2e setup', platform: 'test' },
  });
  if (!data) throw new Error(`Setup failed: ${JSON.stringify(error)}`);
  const token = data.access_token;
  return { client: createApiClient({ baseUrl: server.origin, accessToken: () => token }), token };
}

/** Creates a library on the media folder and scans it, waiting for the scan job to finish. */
export async function addLibrary(client: ApiClient, name: string, folder: string): Promise<Library> {
  const created = await client.POST('/api/v1/libraries', { body: { name, folders: [folder] } });
  if (!created.data) throw new Error(`Could not create the library: ${JSON.stringify(created.error)}`);
  const library = created.data;
  const scan = await client.POST('/api/v1/libraries/{library_id}/scan', { params: { path: { library_id: library.id } } });
  if (!scan.data) throw new Error(`Could not start the scan: ${JSON.stringify(scan.error)}`);
  const deadline = Date.now() + 60_000;
  for (;;) {
    const job = await client.GET('/api/v1/jobs/{job_id}', { params: { path: { job_id: scan.data.id } } });
    const state = job.data?.state;
    if (state === 'succeeded') return library;
    if (state === 'failed' || state === 'unknown' || Date.now() > deadline) {
      throw new Error(`The scan ended ${state ?? 'unread'}: ${JSON.stringify(job.data ?? job.error)}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
}
