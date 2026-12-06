#!/usr/bin/env node
/**
 * Headless Chrome GPU screenshot & error-capture script using raw CDP
 * over Node 24's built-in WebSocket (zero npm dependencies).
 *
 * Usage:
 *   node tools/shot.mjs [--url http://127.0.0.1:5173] [--out shots]
 *     [--width 1280] [--height 720] [--wait 1000]
 *     [--click <selector>] [--settle <ms after the click>] [--key <key>] [--mobile]
 */

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const SAFETY_TIMEOUT_MS = 25000;

function parseArgs(argv) {
  const opts = {
    url: 'http://127.0.0.1:5173',
    out: 'shots',
    width: 1280,
    height: 720,
    wait: 1000,
    click: null,
    settle: 0,
    key: null,
    mobile: false,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--help' || a === '-h') {
      console.log(
        'Usage: node tools/shot.mjs [--url URL] [--out DIR] [--width N] [--height N] [--wait MS] [--click SEL] [--key KEY] [--mobile]'
      );
      process.exit(0);
    } else if (a === '--url') opts.url = argv[++i];
    else if (a === '--out') opts.out = argv[++i];
    else if (a === '--width') opts.width = Number(argv[++i]);
    else if (a === '--height') opts.height = Number(argv[++i]);
    else if (a === '--wait') opts.wait = Number(argv[++i]);
    else if (a === '--click') opts.click = argv[++i];
    else if (a === '--settle') opts.settle = Number(argv[++i]);
    else if (a === '--key') opts.key = argv[++i];
    else if (a === '--mobile') opts.mobile = true;
    else throw new Error(`Unknown argument: ${a}`);
  }
  if (!Number.isFinite(opts.width) || opts.width <= 0) throw new Error('Invalid --width');
  if (!Number.isFinite(opts.height) || opts.height <= 0) throw new Error('Invalid --height');
  if (!Number.isFinite(opts.wait) || opts.wait < 0) throw new Error('Invalid --wait');
  return opts;
}

function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

async function launchChrome(userDataDir) {
  const chromeBin = process.env.CHROME_BIN || 'google-chrome';
  const args = [
    '--headless=new',
    '--use-gl=angle',
    '--use-angle=gl',
    '--enable-gpu',
    '--ignore-gpu-blocklist',
    '--remote-debugging-port=0',
    '--no-first-run',
    '--no-default-browser-check',
    '--disable-background-networking',
    `--user-data-dir=${userDataDir}`,
    'about:blank',
  ];

  const proc = spawn(chromeBin, args, { stdio: ['ignore', 'ignore', 'pipe'] });

  const wsUrl = await new Promise((resolve, reject) => {
    let stderrBuf = '';
    const onData = (chunk) => {
      stderrBuf += chunk.toString('utf8');
      const m = stderrBuf.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (m) {
        cleanup();
        resolve(m[1]);
      }
    };
    const onExit = (code, sig) => {
      cleanup();
      reject(new Error(`Chrome exited early (code=${code}, sig=${sig}): ${stderrBuf.slice(0, 400)}`));
    };
    const onError = (err) => {
      cleanup();
      reject(new Error(`Failed to spawn ${chromeBin}: ${err.message}`));
    };
    const cleanup = () => {
      proc.stderr.off('data', onData);
      proc.off('exit', onExit);
      proc.off('error', onError);
    };
    proc.stderr.on('data', onData);
    proc.once('exit', onExit);
    proc.once('error', onError);
  });

  const port = new URL(wsUrl).port;
  let pageWsUrl = null;
  for (let attempt = 0; attempt < 20; attempt++) {
    const res = await fetch(`http://127.0.0.1:${port}/json/list`);
    const targets = await res.json();
    const page = targets.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
    if (page) {
      pageWsUrl = page.webSocketDebuggerUrl;
      break;
    }
    await sleep(50);
  }
  if (!pageWsUrl) {
    throw new Error('Could not find page target WebSocket URL');
  }
  return { proc, pageWsUrl };
}

function createCdpClient(wsUrl) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(wsUrl);
    let nextId = 1;
    const pending = new Map();
    const listeners = new Map();

    ws.addEventListener('open', () => {
      resolve({
        send(method, params = {}) {
          const id = nextId++;
          return new Promise((res, rej) => {
            pending.set(id, { res, rej, method });
            ws.send(JSON.stringify({ id, method, params }));
          });
        },
        on(event, fn) {
          if (!listeners.has(event)) listeners.set(event, []);
          listeners.get(event).push(fn);
        },
        once(event, timeoutMs = 15000) {
          return new Promise((res, rej) => {
            const timer = setTimeout(() => {
              rej(new Error(`Timed out waiting for CDP event ${event}`));
            }, timeoutMs);
            const arr = listeners.get(event) || [];
            const wrapper = (params) => {
              clearTimeout(timer);
              const idx = arr.indexOf(wrapper);
              if (idx >= 0) arr.splice(idx, 1);
              res(params);
            };
            arr.push(wrapper);
            listeners.set(event, arr);
          });
        },
        close() {
          try {
            ws.close();
          } catch {}
        },
      });
    });

    ws.addEventListener('message', (ev) => {
      const msg = JSON.parse(typeof ev.data === 'string' ? ev.data : ev.data.toString());
      if (msg.id !== undefined) {
        const entry = pending.get(msg.id);
        if (entry) {
          pending.delete(msg.id);
          if (msg.error) entry.rej(new Error(`${entry.method}: ${msg.error.message}`));
          else entry.res(msg.result);
        }
      } else if (msg.method) {
        const arr = listeners.get(msg.method);
        if (arr) {
          for (const fn of [...arr]) fn(msg.params);
        }
      }
    });

    ws.addEventListener('error', (err) => {
      reject(new Error(`CDP WebSocket error: ${err.message || 'connection failed'}`));
    });
  });
}

async function killChrome(proc, userDataDir) {
  if (proc && proc.exitCode === null) {
    proc.kill('SIGTERM');
    await Promise.race([
      new Promise((r) => proc.once('exit', r)),
      sleep(1000).then(() => {
        if (proc.exitCode === null) proc.kill('SIGKILL');
      }),
    ]);
  }
  try {
    fs.rmSync(userDataDir, { recursive: true, force: true });
  } catch {}
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  fs.mkdirSync(opts.out, { recursive: true });
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'nerd-shot-'));

  let proc = null;
  let cdp = null;

  const safetyTimer = setTimeout(async () => {
    console.error(`Safety timeout (${SAFETY_TIMEOUT_MS}ms) reached, terminating Chrome.`);
    if (cdp) cdp.close();
    await killChrome(proc, userDataDir);
    process.exit(2);
  }, SAFETY_TIMEOUT_MS);
  safetyTimer.unref();

  try {
    const launched = await launchChrome(userDataDir);
    proc = launched.proc;
    cdp = await createCdpClient(launched.pageWsUrl);

    const consoleEvents = [];
    const exceptions = [];
    const logEntries = [];

    cdp.on('Runtime.consoleAPICalled', (p) => {
      const text = (p.args || []).map((a) => a.value ?? a.description ?? a.type).join(' ');
      consoleEvents.push({ type: p.type, text, timestamp: p.timestamp });
    });
    cdp.on('Runtime.exceptionThrown', (p) => {
      const d = p.exceptionDetails || {};
      exceptions.push({
        text: d.exception?.description || d.text || 'Uncaught exception',
        line: d.lineNumber,
        column: d.columnNumber,
        url: d.url,
      });
    });
    cdp.on('Log.entryAdded', (p) => {
      if (p.entry) {
        logEntries.push({
          source: p.entry.source,
          level: p.entry.level,
          text: p.entry.text,
          url: p.entry.url,
        });
      }
    });

    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Log.enable');
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: opts.width,
      height: opts.height,
      deviceScaleFactor: 1,
      mobile: false,
    });

    const loadPromise = cdp.once('Page.loadEventFired', 15000);
    await cdp.send('Page.navigate', { url: opts.url });
    await loadPromise;

    if (opts.wait > 0) await sleep(opts.wait);

    if (opts.click) {
      const evalRes = await cdp.send('Runtime.evaluate', {
        returnByValue: true,
        expression: `(() => {
          const el = document.querySelector(${JSON.stringify(opts.click)});
          if (!el) return null;
          el.scrollIntoView({ block: 'center', inline: 'center' });
          const r = el.getBoundingClientRect();
          return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
        })()`,
      });
      const pt = evalRes?.result?.value;
      if (!pt) throw new Error(`--click selector not found: ${opts.click}`);
      await cdp.send('Input.dispatchMouseEvent', {
        type: 'mousePressed',
        x: pt.x,
        y: pt.y,
        button: 'left',
        clickCount: 1,
      });
      await cdp.send('Input.dispatchMouseEvent', {
        type: 'mouseReleased',
        x: pt.x,
        y: pt.y,
        button: 'left',
        clickCount: 1,
      });
      await sleep(150 + Math.max(0, opts.settle));
    }

    if (opts.key) {
      // The game reads `code`, so a letter key needs KeyX alongside `key`.
      const code = opts.key.length === 1 ? `Key${opts.key.toUpperCase()}` : opts.key;
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'keyDown',
        key: opts.key,
        code,
        text: opts.key.length === 1 ? opts.key : undefined,
      });
      await cdp.send('Input.dispatchKeyEvent', {
        type: 'keyUp',
        key: opts.key,
        code,
      });
      await sleep(600);
    }

    const screenshots = [];
    const desktopShot = await cdp.send('Page.captureScreenshot', { format: 'png' });
    const desktopPath = path.join(opts.out, 'shot.png');
    fs.writeFileSync(desktopPath, Buffer.from(desktopShot.data, 'base64'));
    screenshots.push({ name: 'desktop', width: opts.width, height: opts.height, path: desktopPath });

    if (opts.mobile) {
      await cdp.send('Emulation.setDeviceMetricsOverride', {
        width: 360,
        height: 640,
        deviceScaleFactor: 2,
        mobile: true,
      });
      await sleep(300);
      const mobileShot = await cdp.send('Page.captureScreenshot', { format: 'png' });
      const mobilePath = path.join(opts.out, 'shot-mobile.png');
      fs.writeFileSync(mobilePath, Buffer.from(mobileShot.data, 'base64'));
      screenshots.push({ name: 'mobile', width: 360, height: 640, path: mobilePath });
    }

    const report = {
      url: opts.url,
      timestamp: new Date().toISOString(),
      screenshots,
      console: consoleEvents,
      exceptions,
      logs: logEntries,
    };
    const reportPath = path.join(opts.out, 'report.json');
    fs.writeFileSync(reportPath, JSON.stringify(report, null, 2));

    console.log(
      `Captured ${screenshots.map((s) => path.basename(s.path)).join(', ')} in ${opts.out}/ ` +
        `(console=${consoleEvents.length}, exceptions=${exceptions.length}, logs=${logEntries.length})`
    );
  } finally {
    clearTimeout(safetyTimer);
    if (cdp) cdp.close();
    await killChrome(proc, userDataDir);
  }
}

main().catch((err) => {
  console.error(`shot.mjs error: ${err.message}`);
  process.exit(1);
});
