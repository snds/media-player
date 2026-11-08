// A recording stop in front of the server, as a reverse proxy would be: every request, the app's own
// files included, goes straight through to the server, which serves the app itself (SRV-228). Every
// request is recorded, so the tests can see what the browser really sent.
import { createServer, request, type IncomingHttpHeaders, type IncomingMessage, type Server } from 'node:http';
import type { AddressInfo } from 'node:net';
import type { Duplex } from 'node:stream';

export interface Seen {
  method: string;
  url: string;
  status: number;
  headers: IncomingHttpHeaders;
  /** The request body, for API calls only. */
  body?: string;
}

export interface Front {
  origin: string;
  seen: Seen[];
  close(): Promise<void>;
}

/** Starts the stop in front of the server at `serverOrigin`. */
export async function startFront(serverOrigin: string): Promise<Front> {
  const target = new URL(serverOrigin);
  const seen: Seen[] = [];
  const server: Server = createServer((req, res) => {
    const url = req.url ?? '/';
    const chunks: Buffer[] = [];
    req.on('data', (c: Buffer) => chunks.push(c));
    req.on('end', () => {
      const body = Buffer.concat(chunks);
      const upstream = request(
        // Host as the browser sent it, as a reverse proxy in front of the server keeps it, so the server's
        // same-origin check on the sign-in cookie (WEB-105) sees this page's own origin.
        { host: target.hostname, port: target.port, method: req.method, path: url, headers: { ...req.headers } },
        (answer) => {
          seen.push({
            method: req.method ?? 'GET',
            url,
            status: answer.statusCode ?? 0,
            headers: req.headers,
            ...(url.startsWith('/api/') ? { body: body.toString('utf8') } : {}),
          });
          res.writeHead(answer.statusCode ?? 502, answer.headers);
          answer.pipe(res);
        },
      );
      upstream.on('error', () => res.writeHead(502).end());
      upstream.end(body);
    });
  });
  // WebSocket upgrades (the event channel, WEB-012) go straight through too, both ways, as a reverse proxy
  // passes them. Recorded like any other request, with status 101 once the server has switched.
  const upgraded = new Set<Duplex>();
  server.on('upgrade', (req: IncomingMessage, socket: Duplex, head: Buffer) => {
    const url = req.url ?? '/';
    if (!url.startsWith('/api/')) return void socket.destroy();
    const upstream = request({ host: target.hostname, port: target.port, method: req.method, path: url, headers: { ...req.headers } });
    upstream.on('upgrade', (answer, upstreamSocket, upstreamHead) => {
      seen.push({ method: req.method ?? 'GET', url, status: answer.statusCode ?? 101, headers: req.headers });
      const lines = [`HTTP/1.1 ${answer.statusCode ?? 101} ${answer.statusMessage ?? 'Switching Protocols'}`];
      for (let i = 0; i < answer.rawHeaders.length; i += 2) lines.push(`${answer.rawHeaders[i]}: ${answer.rawHeaders[i + 1]}`);
      socket.write(`${lines.join('\r\n')}\r\n\r\n`);
      if (upstreamHead.length) socket.write(upstreamHead);
      if (head.length) upstreamSocket.write(head);
      upstreamSocket.pipe(socket).pipe(upstreamSocket);
      upstreamSocket.on('error', () => socket.destroy());
      socket.on('error', () => upstreamSocket.destroy());
      upgraded.add(socket);
      socket.on('close', () => upgraded.delete(socket));
    });
    upstream.on('response', (answer) => {
      seen.push({ method: req.method ?? 'GET', url, status: answer.statusCode ?? 0, headers: req.headers });
      const lines = [`HTTP/1.1 ${answer.statusCode ?? 502} ${answer.statusMessage ?? ''}`];
      for (let i = 0; i < answer.rawHeaders.length; i += 2) lines.push(`${answer.rawHeaders[i]}: ${answer.rawHeaders[i + 1]}`);
      socket.write(`${lines.join('\r\n')}\r\n\r\n`);
      answer.pipe(socket);
    });
    upstream.on('error', () => socket.destroy());
    upstream.end();
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  return {
    origin: `http://127.0.0.1:${(server.address() as AddressInfo).port}`,
    seen,
    close: () =>
      new Promise((resolve) => {
        server.closeAllConnections();
        for (const socket of upgraded) socket.destroy();
        server.close(() => resolve());
      }),
  };
}
