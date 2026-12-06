#!/usr/bin/env node
/**
 * Headless Chrome GPU frame-time & memory benchmark over raw CDP
 * using Node 24's built-in WebSocket (zero npm dependencies).
 *
 * Usage:
 *   node tools/bench.mjs [--url http://127.0.0.1:5173] [--frames 300]
 *     [--wait 1000] [--width 1280] [--height 720] [--out bench.json]
 */

import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import process from 'node:process';

const TARGET_FRAME_MS = 16.67;

function parseArgs(argv) {
  const opts = {
    url: 'http://127.0.0.1:5173',
    frames: 300,
    wait: 1000,
    width: 1280,
    height: 720,
    out: null,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--help' || a === '-h') {
      console.log(
        'Usage: node tools/bench.mjs [--url URL] [--frames N] [--wait MS] [--width N] [--height N] [--out PATH]'
      );
      process.exit(0);
    } else if (a === '--url') opts.url = argv[++i];
    else if (a === '--frames') opts.frames = Number(argv[++i]);
    else if (a === '--wait') opts.wait = Number(argv[++i]);
    else if (a === '--width') opts.width = Number(argv[++i]);
    else if (a === '--height') opts.height = Number(argv[++i]);
    else if (a === '--out') opts.out = argv[++i];
    else throw new Error(`Unknown argument: ${a}`);
  }
  if (!Number.isInteger(opts.frames) || opts.frames < 2) throw new Error('--frames must be an integer >= 2');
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

function percentile(sorted, p) {
  if (sorted.length === 0) return 0;
  const idx = Math.min(sorted.length - 1, Math.ceil((p / 100) * sorted.length) - 1);
  return sorted[Math.max(0, idx)];
}

async function main() {
  const opts = parseArgs(process.argv.slice(2));
  const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), 'nerd-bench-'));
  const safetyTimeoutMs = Math.max(25000, opts.frames * 50 + 15000);

  let proc = null;
  let cdp = null;

  const safetyTimer = setTimeout(async () => {
    console.error(`Safety timeout (${safetyTimeoutMs}ms) reached, terminating Chrome.`);
    if (cdp) cdp.close();
    await killChrome(proc, userDataDir);
    process.exit(2);
  }, safetyTimeoutMs);
  safetyTimer.unref();

  try {
    const launched = await launchChrome(userDataDir);
    proc = launched.proc;
    cdp = await createCdpClient(launched.pageWsUrl);

    await cdp.send('Page.enable');
    await cdp.send('Runtime.enable');
    await cdp.send('Performance.enable');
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

    const benchRes = await cdp.send('Runtime.evaluate', {
      awaitPromise: true,
      returnByValue: true,
      expression: `(() => new Promise((resolve) => {
        let renderer = null;
        try {
          const c = document.createElement('canvas');
          const gl = c.getContext('webgl2') || c.getContext('webgl');
          if (gl) {
            const ext = gl.getExtension('WEBGL_debug_renderer_info');
            renderer = ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : gl.getParameter(gl.RENDERER);
          }
        } catch {}

        const deltas = [];
        let last = null;
        let count = 0;
        const target = ${opts.frames};

        function step(now) {
          if (last !== null) {
            deltas.push(now - last);
          }
          last = now;
          count++;
          if (count <= target) {
            requestAnimationFrame(step);
          } else {
            const mem = performance.memory ? {
              usedJSHeapSize: performance.memory.usedJSHeapSize,
              totalJSHeapSize: performance.memory.totalJSHeapSize,
              jsHeapSizeLimit: performance.memory.jsHeapSizeLimit,
            } : null;
            resolve({
              deltas,
              renderer,
              memory: mem,
              nerdStats: window.__nerdStats ?? null,
            });
          }
        }
        requestAnimationFrame(step);
      }))()`,
    });

    if (benchRes.exceptionDetails) {
      throw new Error(benchRes.exceptionDetails.text || 'Evaluation failed');
    }

    const data = benchRes.result.value;
    const perfMetrics = await cdp.send('Performance.getMetrics');
    const metricsMap = Object.fromEntries(
      (perfMetrics.metrics || []).map((m) => [m.name, m.value])
    );

    const deltas = data.deltas;
    const sorted = [...deltas].sort((a, b) => a - b);
    const sum = deltas.reduce((acc, v) => acc + v, 0);
    const avg = deltas.length ? sum / deltas.length : 0;
    const p50 = percentile(sorted, 50);
    const p95 = percentile(sorted, 95);
    const p99 = percentile(sorted, 99);
    const minDelta = sorted[0] ?? 0;
    const maxDelta = sorted[sorted.length - 1] ?? 0;

    const avgFps = avg > 0 ? 1000 / avg : 0;
    const minFps = maxDelta > 0 ? 1000 / maxDelta : 0;
    const maxFps = minDelta > 0 ? 1000 / minDelta : 0;
    const status = p99 <= TARGET_FRAME_MS ? 'PASS' : 'WARN';

    const heapUsedMB = Number(
      ((data.memory?.usedJSHeapSize ?? metricsMap.JSHeapUsedSize ?? 0) / (1024 * 1024)).toFixed(2)
    );
    const heapTotalMB = Number(
      ((data.memory?.totalJSHeapSize ?? metricsMap.JSHeapTotalSize ?? 0) / (1024 * 1024)).toFixed(2)
    );

    const report = {
      url: opts.url,
      timestamp: new Date().toISOString(),
      frames: deltas.length,
      renderer: data.renderer,
      frameTimeMs: {
        avg: Number(avg.toFixed(3)),
        p50: Number(p50.toFixed(3)),
        p95: Number(p95.toFixed(3)),
        p99: Number(p99.toFixed(3)),
        min: Number(minDelta.toFixed(3)),
        max: Number(maxDelta.toFixed(3)),
      },
      fps: {
        avg: Number(avgFps.toFixed(1)),
        min: Number(minFps.toFixed(1)),
        max: Number(maxFps.toFixed(1)),
      },
      jsHeapMB: { used: heapUsedMB, total: heapTotalMB },
      nerdStats: data.nerdStats,
      targetMs: TARGET_FRAME_MS,
      status,
    };

    if (opts.out) {
      const outFile = opts.out.endsWith('.json')
        ? opts.out
        : path.join(opts.out, 'bench.json');
      fs.mkdirSync(path.dirname(outFile), { recursive: true });
      fs.writeFileSync(outFile, JSON.stringify(report, null, 2));
    }

    console.log(
      `[${status}] ${deltas.length} frames | avg=${report.frameTimeMs.avg}ms p50=${report.frameTimeMs.p50}ms ` +
        `p95=${report.frameTimeMs.p95}ms p99=${report.frameTimeMs.p99}ms (target <=${TARGET_FRAME_MS}ms) | ` +
        `fps=${report.fps.avg} (${report.fps.min}-${report.fps.max}) | heap=${heapUsedMB}/${heapTotalMB}MB | ` +
        `gpu=${data.renderer ?? 'unknown'}`
    );
  } finally {
    clearTimeout(safetyTimer);
    if (cdp) cdp.close();
    await killChrome(proc, userDataDir);
  }
}

main().catch((err) => {
  console.error(`bench.mjs error: ${err.message}`);
  process.exit(1);
});
