// The built app on one origin with a stand-in for the server's API, for browser tests that need a
// particular library rather than a real server: the 10,000-title scroll test (WEB-033). Answers come from
// the app's own fake server (apps/browser/src/fake-server.ts), shaped as the generated types say, and its
// sign-in cookie stand-in, so the app signs in as it would against the real server.
import { readFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import path from 'node:path';

const TYPES: Record<string, string> = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.svg': 'image/svg+xml',
};
const API_ROUTES = ['/api/', '/media/', '/.well-known/'];

export interface MockFront {
  origin: string;
  close(): Promise<void>;
}

/** Serves `appDir` (the app's build), and answers the server's routes with `answer`. */
export async function startMockFront(appDir: string, answer: (request: Request) => Promise<Response>): Promise<MockFront> {
  const server: Server = createServer((req, res) => {
    const url = req.url ?? '/';
    if (API_ROUTES.some((r) => url.startsWith(r))) {
      const chunks: Buffer[] = [];
      req.on('data', (c: Buffer) => chunks.push(c));
      req.on('end', () => {
        const headers = new Headers();
        for (const [k, v] of Object.entries(req.headers)) if (typeof v === 'string') headers.set(k, v);
        const method = req.method ?? 'GET';
        const body = method === 'GET' || method === 'HEAD' ? undefined : Buffer.concat(chunks);
        const request = new Request(`http://${req.headers.host ?? '127.0.0.1'}${url}`, { method, headers, ...(body?.length ? { body } : {}) });
        answer(request)
          .then(async (response) => {
            res.writeHead(response.status, Object.fromEntries(response.headers));
            res.end(Buffer.from(await response.arrayBuffer()));
          })
          .catch(() => res.writeHead(500).end());
      });
      return;
    }
    const pathname = url.split('?')[0]!;
    const file = pathname === '/' ? 'index.html' : path.normalize(pathname).replace(/^([/\\])+/, '');
    if (file.includes('..')) return void res.writeHead(404).end();
    try {
      const body = readFileSync(path.join(appDir, file));
      return void res.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' }).end(body);
    } catch {
      return void res.writeHead(200, { 'content-type': 'text/html' }).end(readFileSync(path.join(appDir, 'index.html')));
    }
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return {
    origin: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections();
        server.close(() => resolve());
      }),
  };
}
