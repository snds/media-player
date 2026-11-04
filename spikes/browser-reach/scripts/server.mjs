// Small static server with byte-range support. Binds to this Mac only. Port 8830.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
const root = path.resolve(new URL('..', import.meta.url).pathname);
const types = { '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript', '.json': 'application/json', '.mp4': 'video/mp4', '.mkv': 'video/x-matroska', '.webm': 'video/webm', '.ts': 'video/mp2t', '.avi': 'video/x-msvideo' };
const port = +(process.env.PORT || 8830);
http.createServer((req, res) => {
  const u = new URL(req.url, 'http://x');
  if (req.method === 'POST' && u.pathname.startsWith('/save/')) {
    const name = path.basename(u.pathname).replace(/[^\w.-]/g, '');
    let body = ''; req.on('data', (d) => (body += d));
    req.on('end', () => { fs.writeFileSync(path.join(root, 'results', 'raw-' + name.replace(/\.json$/, '') + '.json'), body); res.end('saved'); console.log('saved', name); });
    return;
  }
  const rel = u.pathname === '/' ? 'scripts/page.html' : u.pathname === '/matrix.json' ? 'scripts/matrix.json' : u.pathname.slice(1);
  const file = path.join(root, path.normalize(rel));
  if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) { res.statusCode = 404; return res.end('nope'); }
  const size = fs.statSync(file).size;
  const head = { 'Content-Type': types[path.extname(file)] || 'application/octet-stream', 'Accept-Ranges': 'bytes', 'Cache-Control': 'no-store' };
  const r = /bytes=(\d*)-(\d*)/.exec(req.headers.range || '');
  if (r) {
    const start = r[1] ? +r[1] : 0, end = r[2] ? +r[2] : size - 1;
    res.writeHead(206, { ...head, 'Content-Range': `bytes ${start}-${end}/${size}`, 'Content-Length': end - start + 1 });
    fs.createReadStream(file, { start, end }).pipe(res);
  } else { res.writeHead(200, { ...head, 'Content-Length': size }); fs.createReadStream(file).pipe(res); }
}).listen(port, '127.0.0.1', () => console.log('listening on', port));
