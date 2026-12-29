// A loopback-only HTTPS host for development. Like Nginx in production, it
// tunnels WebSocket upgrades to Rust without parsing or logging RL payloads.
import { createServer } from 'node:https';
import { connect, checkServerIdentity } from 'node:tls';
import { readFileSync, readdirSync } from 'node:fs';
import { join, extname } from 'node:path';
import { fileURLToPath } from 'node:url';

const host = '127.0.0.1';
const port = Number(process.env.RIPPLE_WEB_PORT ?? 8080);
const upstream = Number(process.env.RIPPLE_WEB_SERVER_PORT);
const caPath = process.env.RIPPLE_WEB_CA;
if (![port, upstream].every(p => Number.isInteger(p) && p > 0 && p < 65536) || !caPath || port === upstream) {
  throw Error('Set RIPPLE_WEB_CA and RIPPLE_WEB_SERVER_PORT for the local TLS service');
}
const ca = readFileSync(caPath);
const authority = host + ':' + port;
const origin = 'https://' + authority;
const tls = {
  key: readFileSync(process.env.RIPPLE_WEB_KEY), cert: readFileSync(process.env.RIPPLE_WEB_CERT), minVersion: 'TLSv1.3'
};
const root = fileURLToPath(new URL('dist/', import.meta.url));
const types = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' };
const files = new Map();
for (const file of readdirSync(root, { recursive: true })) {
  if (Object.hasOwn(types, extname(file))) files.set('/' + file.replaceAll('\\', '/'), readFileSync(join(root, file)));
}
if (!files.has('/index.html') || !files.has('/app.js')) throw Error('Build the client first');
const server = createServer(tls, (req, res) => {
  if (req.url === '/' && req.headers.host === authority) {
    res.writeHead(302, { Location: '/ripple/web/' }).end();
    return;
  }
  const name = req.url === '/ripple/web/' ? '/index.html' :
    req.url.startsWith('/ripple/web/') ? req.url.slice('/ripple/web'.length) : '';
  if (req.headers.host !== authority || !['GET', 'HEAD'].includes(req.method) || !files.has(name)) {
    res.writeHead(404).end();
    return;
  }
  res.writeHead(200, {
    'Content-Type': types[extname(name)], 'X-Content-Type-Options': 'nosniff',
    'Cache-Control': 'no-store', 'Referrer-Policy': 'no-referrer',
    'Cross-Origin-Resource-Policy': 'same-origin', 'Cross-Origin-Opener-Policy': 'same-origin',
    'Content-Security-Policy': "default-src 'none'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src wss://" + authority
  });
  res.end(req.method === 'GET' ? files.get(name) : undefined);
});
server.on('upgrade', (req, socket, head) => {
  const headers = req.headers;
  if (req.method !== 'GET' || req.url !== '/ripple/web/rpc' || headers.host !== authority ||
      headers.origin !== origin || headers.upgrade?.toLowerCase() !== 'websocket' ||
      headers['sec-websocket-version'] !== '13' || headers['sec-websocket-protocol'] !== 'ripple.rl' ||
      !/^[a-zA-Z0-9+/]{22}==$/.test(headers['sec-websocket-key'])) {
    socket.end('HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n');
    return;
  }
  socket.pause();
  const link = connect({ host, port: upstream, ca, minVersion: 'TLSv1.3', rejectUnauthorized: true,
    checkServerIdentity: (_, cert) => checkServerIdentity(host, cert) });
  const close = () => { link.destroy(); socket.destroy(); };
  link.on('error', close).on('close', close);
  socket.on('error', close).on('close', close);
  link.setTimeout(10000, close);
  link.on('secureConnect', () => {
    link.setTimeout(90000);
    link.write([
      'GET /ripple/web/rpc HTTP/1.1', 'Host: ' + authority, 'Origin: ' + origin,
      'Connection: Upgrade', 'Upgrade: websocket', 'Sec-WebSocket-Version: 13',
      'Sec-WebSocket-Key: ' + headers['sec-websocket-key'], 'Sec-WebSocket-Protocol: ripple.rl',
      'X-Real-IP: 127.0.0.1', '', ''
    ].join('\r\n'));
    if (head.length) link.write(head);
    link.pipe(socket);
    socket.pipe(link);
  });
});
server.listen(port, host, () => console.log('Ripple Web ready at', origin));
