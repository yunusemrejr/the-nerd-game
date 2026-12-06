#!/usr/bin/env node
/**
 * Static file server for web/, for playing and checking the game locally.
 *
 *   node tools/serve.mjs [port]      default port 5173
 *
 * Listens on 127.0.0.1 only, so nothing else on the network can reach it.
 * Node built-ins only.
 */

import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import process from 'node:process';
import { pipeline } from 'node:stream';

const HOST = '127.0.0.1';
const DEFAULT_PORT = 5173;

// The browser refuses to compile WebAssembly unless it arrives as application/wasm,
// and ES modules need a JavaScript type, so these entries are required.
const MIME_TYPES = new Map([
  ['.html', 'text/html; charset=utf-8'],
  ['.js', 'text/javascript; charset=utf-8'],
  ['.mjs', 'text/javascript; charset=utf-8'],
  ['.css', 'text/css; charset=utf-8'],
  ['.json', 'application/json; charset=utf-8'],
  ['.wasm', 'application/wasm'],
  ['.svg', 'image/svg+xml'],
  ['.png', 'image/png'],
  ['.ico', 'image/x-icon'],
  ['.txt', 'text/plain; charset=utf-8'],
  ['.webmanifest', 'application/manifest+json'],
]);
const FALLBACK_TYPE = 'application/octet-stream';

// no-store stops a rebuilt wasm or script from being served stale during development.
const BASE_HEADERS = {
  'Cache-Control': 'no-store',
  'X-Content-Type-Options': 'nosniff',
};

const NOT_FOUND_BODY = '<!doctype html>\n<meta charset="utf-8">\n<title>404 Not found</title>\n<p>404 Not found</p>\n';

function findWebRoot() {
  const dir = path.resolve(import.meta.dirname, '..', 'web');
  try {
    // The real path, so every later check compares like with like.
    return fs.realpathSync(dir);
  } catch (err) {
    console.error(`serve: web folder not found at ${dir} (${err.code ?? err.message})`);
    process.exit(1);
  }
}

const WEB_ROOT = findWebRoot();

function isInsideRoot(p) {
  return p === WEB_ROOT || p.startsWith(WEB_ROOT + path.sep);
}

async function realpathOrNull(p) {
  try {
    return await fs.promises.realpath(p);
  } catch (err) {
    if (err.code === 'ENOENT' || err.code === 'ENOTDIR') return null;
    throw err;
  }
}

// Maps a request path to a real file inside WEB_ROOT, or null for anything else.
async function findFile(urlPath) {
  let decoded;
  try {
    decoded = decodeURIComponent(urlPath);
  } catch {
    return null; // malformed percent-encoding
  }
  if (decoded.includes('\0')) return null;

  // The lexical check stops plain "..": path.join resolves it before the disk is touched.
  const lexical = path.join(WEB_ROOT, decoded);
  if (!isInsideRoot(lexical)) return null;

  // The real-path check stops a symlink inside web/ that points elsewhere.
  let target = await realpathOrNull(lexical);
  if (target === null) return null;
  let stat = await fs.promises.stat(target);
  if (stat.isDirectory()) {
    target = await realpathOrNull(path.join(target, 'index.html'));
    if (target === null) return null;
    stat = await fs.promises.stat(target);
  }
  if (!isInsideRoot(target) || !stat.isFile()) return null;
  return { file: target, size: stat.size };
}

function sendSimple(req, res, status, contentType, body, headers = {}) {
  res.writeHead(status, {
    ...BASE_HEADERS,
    'Content-Type': contentType,
    'Content-Length': Buffer.byteLength(body),
    ...headers,
  });
  res.end(req.method === 'HEAD' ? undefined : body);
}

async function handleRequest(req, res) {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    sendSimple(req, res, 405, 'text/plain; charset=utf-8', '405 Method Not Allowed\n', { Allow: 'GET, HEAD' });
    return;
  }

  let found;
  try {
    found = await findFile(new URL(req.url, 'http://localhost').pathname);
  } catch (err) {
    console.error(`serve: ${req.url}: ${err.message}`);
    sendSimple(req, res, 500, 'text/plain; charset=utf-8', '500 Internal Server Error\n');
    return;
  }
  if (!found) {
    sendSimple(req, res, 404, 'text/html; charset=utf-8', NOT_FOUND_BODY);
    return;
  }

  res.writeHead(200, {
    ...BASE_HEADERS,
    'Content-Type': MIME_TYPES.get(path.extname(found.file).toLowerCase()) ?? FALLBACK_TYPE,
    'Content-Length': found.size,
  });
  if (req.method === 'HEAD') {
    res.end();
    return;
  }
  pipeline(fs.createReadStream(found.file), res, (err) => {
    // The headers are already sent, so a failed read can only cut the body short.
    if (err && err.code !== 'ERR_STREAM_PREMATURE_CLOSE') {
      console.error(`serve: ${req.url}: ${err.message}`);
    }
  });
}

function parsePort(arg) {
  if (arg === undefined) return DEFAULT_PORT;
  const port = Number(arg);
  return /^\d+$/.test(arg) && port >= 1 && port <= 65535 ? port : null;
}

const port = parsePort(process.argv[2]);
if (port === null) {
  console.error(`serve: port must be an integer from 1 to 65535, got "${process.argv[2]}"`);
  process.exit(2);
}

const server = http.createServer((req, res) => {
  handleRequest(req, res).catch((err) => {
    console.error(`serve: ${req.url}: ${err.message}`);
    res.destroy();
  });
});

server.on('error', (err) => {
  console.error(`serve: cannot listen on ${HOST}:${port}: ${err.message}`);
  process.exit(1);
});

server.listen(port, HOST, () => {
  console.log(`Serving ${WEB_ROOT}`);
  console.log(`http://${HOST}:${port}/  (Ctrl+C to stop)`);
});
