#!/usr/bin/env node
// Visits places in the real game: seeds save slot 1 with a position, presses Continue, waits for the
// HUD and takes a screenshot. Needs a running server (node tools/serve.mjs) and Chrome.
//
//   node tools/tour.mjs --stop cove=12,-260 --stop canteen=0,-130,3.14 [--url http://127.0.0.1:5173/]
//                       [--out tour-shots] [--width 1280] [--height 720] [--press KeyN] [--yaw-wait 0]
//
// A stop is name=x,z[,heading radians] in world metres on island seed 5 (any finite position loads). --press sends
// one key (a KeyboardEvent.code such as KeyN or Escape) after the HUD is up, before the screenshot.
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const opts = { url: 'http://127.0.0.1:5173/', out: 'tour-shots', width: 1280, height: 720, press: '', stops: [] };
const argv = process.argv.slice(2);
for (let i = 0; i < argv.length; i++) {
  const a = argv[i];
  if (a === '--url') opts.url = argv[++i];
  else if (a === '--out') opts.out = argv[++i];
  else if (a === '--width') opts.width = Number(argv[++i]);
  else if (a === '--height') opts.height = Number(argv[++i]);
  else if (a === '--press') opts.press = argv[++i];
  else if (a === '--stop') {
    const m = /^([\w-]+)=(-?[\d.]+),(-?[\d.]+)(?:,(-?[\d.]+))?$/.exec(argv[++i] || '');
    if (!m) throw new Error('--stop needs name=x,z');
    opts.stops.push({ name: m[1], x: Number(m[2]), z: Number(m[3]), heading: Number(m[4] ?? Math.PI) });
  } else throw new Error(`unknown argument ${a}`);
}
if (!opts.stops.length) throw new Error('give at least one --stop name=x,z');
if (!['http:', 'https:'].includes(new URL(opts.url).protocol)) throw new Error('URL must be HTTP(S)');
fs.mkdirSync(opts.out, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'nerd-tour-'));
const chrome = spawn('nice', ['-n', '10', process.env.CHROME_BIN || 'google-chrome',
  '--headless=new', '--use-gl=angle', '--use-angle=gl', '--enable-gpu', '--ignore-gpu-blocklist',
  '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check',
  '--disable-background-networking', `--user-data-dir=${profile}`, 'about:blank'],
{ stdio: ['ignore', 'ignore', 'pipe'] });

function endpoint() {
  return new Promise((resolve, reject) => {
    let err = '';
    const timer = setTimeout(() => reject(new Error(`Chrome did not start: ${err.slice(-500)}`)), 15000);
    chrome.stderr.on('data', (c) => {
      err += c;
      const m = err.match(/DevTools listening on (ws:\/\/[^\s]+)/);
      if (m) { clearTimeout(timer); resolve(m[1]); }
    });
    chrome.once('exit', () => { clearTimeout(timer); reject(new Error('Chrome exited early')); });
  });
}

async function main() {
  const ws0 = await endpoint();
  const port = new URL(ws0).port;
  let target;
  for (let i = 0; i < 40 && !target; i++) {
    const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
    target = list.find((t) => t.type === 'page' && t.webSocketDebuggerUrl);
    if (!target) await sleep(50);
  }
  if (!target) throw new Error('no page target');
  const socket = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((res, rej) => { socket.onopen = res; socket.onerror = () => rej(new Error('CDP connect failed')); });
  let next = 1;
  const pending = new Map();
  const problems = [];
  socket.onmessage = (ev) => {
    const msg = JSON.parse(ev.data);
    if (msg.id && pending.has(msg.id)) {
      const { res, rej } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? rej(new Error(msg.error.message)) : res(msg.result);
    } else if (msg.method === 'Runtime.exceptionThrown') {
      problems.push(msg.params.exceptionDetails?.exception?.description || 'exception');
    } else if (msg.method === 'Runtime.consoleAPICalled' && msg.params.type === 'error') {
      problems.push(`console.error: ${msg.params.args.map((a) => a.value ?? a.description).join(' ')}`);
    }
  };
  const send = (method, params = {}) => new Promise((res, rej) => {
    const id = next++;
    pending.set(id, { res, rej });
    socket.send(JSON.stringify({ id, method, params }));
  });
  const evaluate = async (expression) => (await send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true })).result.value;

  await send('Page.enable');
  await send('Runtime.enable');
  await send('Emulation.setDeviceMetricsOverride', { width: opts.width, height: opts.height, deviceScaleFactor: 1, mobile: false });

  const report = [];
  for (const stop of opts.stops) {
    const blob = JSON.stringify({ v: 1, seed_lo: 5, seed_hi: 0, time: 0, x: stop.x, z: stop.z, heading: stop.heading });
    const seed = await send('Page.addScriptToEvaluateOnNewDocument', {
      source: `try { localStorage.setItem('nerd.save.slot-1', ${JSON.stringify(blob)}); } catch (e) {}`,
    });
    await send('Page.navigate', { url: `${opts.url}${opts.url.includes('?') ? '&' : '?'}seed=5` });
    await sleep(2500);
    const clickText = (text) => evaluate(`(() => { const b = [...document.querySelectorAll('button')].find((e) => e.textContent.trim().startsWith(${JSON.stringify(text)}) && !e.disabled); if (!b) return false; b.click(); return true; })()`);
    let ok = false;
    for (let i = 0; i < 20 && !ok; i++) { ok = await clickText('Continue'); if (!ok) await sleep(250); }
    await sleep(500);
    let slot = false;
    for (let i = 0; i < 20 && !slot; i++) { slot = await clickText('Slot 1') || await clickText('1'); if (!slot) await sleep(250); }
    await sleep(2500);
    await clickText('Close');
    let hud = false;
    for (let i = 0; i < 160 && !hud; i++) {
      hud = await evaluate(`/\\d+°/.test(document.body.innerText) && !/Continue/.test(document.body.innerText)`);
      if (!hud) await sleep(250);
    }
    await sleep(3500);
    if (opts.press) {
      const code = opts.press;
      const key = code.startsWith('Key') ? code.slice(3).toLowerCase() : code;
      await send('Input.dispatchKeyEvent', { type: 'keyDown', key, code, text: key.length === 1 ? key : undefined });
      await send('Input.dispatchKeyEvent', { type: 'keyUp', key, code });
      await sleep(900);
    }
    const shot = await send('Page.captureScreenshot', { format: 'png' });
    const file = path.join(opts.out, `${stop.name}.png`);
    fs.writeFileSync(file, Buffer.from(shot.data, 'base64'));
    report.push({ ...stop, continued: ok, slot, hud, file });
    await send('Page.removeScriptToEvaluateOnNewDocument', { identifier: seed.identifier });
  }
  console.log(JSON.stringify({ stops: report, problems }, null, 1));
  socket.close();
}

main().catch((e) => { console.error(e.message); process.exitCode = 1; }).finally(() => { chrome.kill(); try { fs.rmSync(profile, { recursive: true, force: true }); } catch {} });
