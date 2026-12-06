#!/usr/bin/env node
import { spawn } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

const opts = { url: 'http://127.0.0.1:5173/', out: 'playthrough-shots', width: 1280, height: 720, maxSeconds: 240 };
const names = { '--url': 'url', '--out': 'out', '--width': 'width', '--height': 'height', '--max-seconds': 'maxSeconds' };
const report = { ok: false, steps: [], screenshots: [], final_player_position: null, console: [], exceptions: [], bridge_errors: [], titles: [], goal_ids: [], failure: null };
const sleep = ms => new Promise(r => setTimeout(r, ms));
let proc, profile, cdp, deadline, cursor = 0, count = 0;
const start = Date.now(), held = new Set();
let titles=[],goals=[];
function parseArgs(args) {
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--help') { console.log('Usage: node tools/playthrough.mjs [--url URL] [--out DIR] [--width N] [--height N] [--max-seconds N]'); process.exit(0); }
    const n = names[args[i]]; if (!n || !args[i+1] || args[i+1].startsWith('--')) throw Error('Invalid argument: ' + args[i]);
    opts[n] = ['width', 'height', 'maxSeconds'].includes(n) ? Number(args[++i]) : args[++i];
  }
  for (const n of ['width', 'height', 'maxSeconds']) if (!Number.isInteger(opts[n]) || opts[n] < 1 || opts[n] > (n === 'maxSeconds' ? 3600 : 8192)) throw Error('Invalid ' + n);
  if (!['http:', 'https:'].includes(new URL(opts.url).protocol)) throw Error('URL must be HTTP(S)');
  opts.out = path.resolve(opts.out);
}
async function launch() {
  profile = fs.mkdtempSync(path.join(os.tmpdir(), 'nerd-playthrough-'));
  const flags = ['--headless=new', '--use-gl=angle', '--use-angle=gl', '--enable-gpu', '--ignore-gpu-blocklist', '--remote-debugging-port=0', '--no-first-run', '--no-default-browser-check', '--disable-background-networking', `--user-data-dir=${profile}`, 'about:blank'];
  proc = spawn('nice', ['-n', '10', process.env.CHROME_BIN || 'google-chrome', ...flags], { stdio: ['ignore', 'ignore', 'pipe'] });
  const url = await new Promise((resolve, reject) => {
    let err = ''; const timer = setTimeout(() => reject(Error('Chrome launch timed out: ' + err.slice(-1000))), 15000);
    proc.stderr.on('data', chunk => { err += chunk; const m = err.match(/DevTools listening on (ws:\/\/[^\s]+)/); if (m) { clearTimeout(timer); resolve(m[1]); } });
    proc.once('error', e => { clearTimeout(timer); reject(e); });
    proc.once('exit', (code, sig) => { clearTimeout(timer); reject(Error(`Chrome exited ${code} ${sig}: ${err.slice(-1000)}`)); });
  });
  for (let i = 0; i < 20; i++) {
    const targets = await (await fetch(`http://127.0.0.1:${new URL(url).port}/json/list`, { signal: AbortSignal.timeout(3000) })).json();
    const p = targets.find(t => t.type === 'page' && t.webSocketDebuggerUrl); if (p) return p.webSocketDebuggerUrl; await sleep(50);
  }
  throw Error('No page target');
}
function connect(url) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(url), pending = new Map(), listeners = new Map(); let id = 0;
    const timer = setTimeout(() => reject(Error('CDP connection timed out')), 10000);
    ws.addEventListener('open', () => { clearTimeout(timer); resolve({
      on(event, fn) { const a = listeners.get(event) || []; a.push(fn); listeners.set(event, a); },
      send(method, params = {}) { return new Promise((res, rej) => {
        const n = ++id, timer = setTimeout(() => { pending.delete(n); rej(Error('CDP timeout: ' + method)); }, 10000);
        pending.set(n, { res, rej, timer, method }); try { ws.send(JSON.stringify({ id: n, method, params })); } catch (e) { clearTimeout(timer); pending.delete(n); rej(e); }
      }); }, close() { ws.close(); },
    }); });
    ws.addEventListener('message', ev => { const m = JSON.parse(ev.data); if (m.id !== undefined) {
      const p = pending.get(m.id); if (p) { pending.delete(m.id); clearTimeout(p.timer); m.error ? p.rej(Error(p.method + ': ' + m.error.message)) : p.res(m.result); }
    } else for (const fn of listeners.get(m.method) || []) fn(m.params); });
    ws.addEventListener('error', () => { clearTimeout(timer); reject(Error('CDP WebSocket error')); });
  });
}
async function evalJS(expression) { const r = await cdp.send('Runtime.evaluate', { expression, returnByValue: true }); if (r.exceptionDetails) throw Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text); return r.result.value; }
async function state() { return evalJS('({last:window.__last||{},msgs:window.__msgs||[],seq:window.__seq||0,text:document.body?.innerText?.slice(0,5000)})'); }
async function step(name, extra = {}) {
  const s = await state(), messages = s.msgs.filter(m => m.seq > cursor); cursor = s.seq;
  report.steps.push({ time_s: +((Date.now()-start)/1000).toFixed(2), step: name, message_types: messages.map(m => m.value.t), ...extra });
  if (s.last.map?.player) report.final_player_position = s.last.map.player;
  for (const m of messages) if (m.value.t === 'error') report.bridge_errors.push(m.value); return s;
}
async function shot(name) { const file = path.join(opts.out, `${String(++count).padStart(2,'0')}-${name}.png`); const r = await cdp.send('Page.captureScreenshot', { format: 'png' }); fs.writeFileSync(file, Buffer.from(r.data,'base64')); report.screenshots.push(file); }
const keyNames = { KeyW: 'w', KeyE: 'e', ArrowLeft: 'ArrowLeft', ArrowRight: 'ArrowRight', Enter: 'Enter', Escape: 'Escape', Digit1: '1' };
async function key(code, down) { if (down === held.has(code)) return; const vk = { Enter: 13, Escape: 27, ArrowLeft: 37, ArrowRight: 39, KeyW: 87, KeyE: 69, Digit1: 49 }[code]; /* A real Enter press sends a keypress with "\r"; CDP sends it only when text is given, and a focused button clicks on that keypress. */ const text = down && code === 'Enter' ? { text: '\r', unmodifiedText: '\r' } : {}; await cdp.send('Input.dispatchKeyEvent', { type: down ? 'keyDown' : 'keyUp', code, key: keyNames[code], windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, ...text }); down ? held.add(code) : held.delete(code); }
async function tap(code) { await key(code,true); await sleep(100); await key(code,false); }
async function stop() { for (const code of [...held]) await key(code,false); }
async function waitFor(fn, label, ms = 20000) {
  const end = Math.min(deadline,Date.now()+ms); while (Date.now()<end) { const s=await state(); if(fn(s)) return s; await sleep(150); }
  const s=await state(); throw Error(`Timed out waiting for ${label}; last=${JSON.stringify(s.last)}; text=${JSON.stringify(s.text)}`);
}
async function click(x,y) { await cdp.send('Input.dispatchMouseEvent',{type:'mousePressed',x,y,button:'left',buttons:1,clickCount:1}); await cdp.send('Input.dispatchMouseEvent',{type:'mouseReleased',x,y,button:'left',buttons:0,clickCount:1}); }
async function drawMargin() {
  const m=(await state()).last.margin||{};
  const goal=m.goal_id,view=m.view;
  if(!view||!['x0','y0','x1','y1'].every(k=>Number.isFinite(view[k]))||!(view.x1>view.x0)||!(view.y1>view.y0))throw Error('Margin view missing or invalid: '+JSON.stringify(view));
  let pts;
  if(goal==='path_connect'){
    const p=(m.points||[]).slice().sort((a,b)=>a[0]-b[0]);if(p.length<2)throw Error('path_connect needs at least two points');
    const a=p[0],b=p[p.length-1];pts=Array.from({length:24},(_,i)=>[a[0]+(b[0]-a[0])*i/23,a[1]+(b[1]-a[1])*i/23]);
  }else if(goal==='obstacle_arc'){
    const L=m.points?.[0],t=m.targets?.[0];if(!Array.isArray(L)||!Array.isArray(t))throw Error('obstacle_arc missing launcher or target');
    const T=[t[0],t[1]],d=T[0]-L[0],obs=m.obstacles||[];if(!(d>0)||!obs.length)throw Error('obstacle_arc needs d>0 and obstacles');
    const top=Math.max(...obs.map(o=>o[3])),h=1.4*top;
    pts=Array.from({length:40},(_,i)=>{const x=L[0]+d*i/39;return[x,L[1]+4*h*(x-L[0])*(T[0]-x)/(d*d)];});
  }else throw Error('No reference stroke for goal '+goal);
  const box=await evalJS(`(() => { const c=document.querySelector('#ui-root .margin-canvas'); if(!c)return null; const r=c.getBoundingClientRect(); return {x:r.x,y:r.y,w:r.width,h:r.height}; })()`);
  if(!box||box.w<10||box.h<10)throw Error('Margin canvas unavailable: '+JSON.stringify(box));
  const scale=Math.min(box.w/(view.x1-view.x0),box.h/(view.y1-view.y0));
  const halfX=box.w/scale/2,halfY=box.h/scale/2,cx=(view.x0+view.x1)/2,cy=(view.y0+view.y1)/2;
  const vx0=cx-halfX,vx1=cx+halfX,vy0=cy-halfY,vy1=cy+halfY;
  const px=pts.map(([x,y])=>[box.x+(x-vx0)/(vx1-vx0)*box.w,box.y+(vy1-y)/(vy1-vy0)*box.h]);
  await cdp.send('Input.dispatchMouseEvent',{type:'mousePressed',x:px[0][0],y:px[0][1],button:'left',buttons:1,clickCount:1});
  for(let i=1;i<px.length;i++){await cdp.send('Input.dispatchMouseEvent',{type:'mouseMoved',x:px[i][0],y:px[i][1],button:'left',buttons:1});await sleep(20);}
  await cdp.send('Input.dispatchMouseEvent',{type:'mouseReleased',x:px[px.length-1][0],y:px[px.length-1][1],button:'left',buttons:0,clickCount:1});
  await sleep(600);await shot('stroke');await step('stroke',{goal});
  const button=await evalJS(`(() => { const b=document.querySelector('#ui-root .margin-actions [data-focus-id=submit]'); if(!b)return null; const r=b.getBoundingClientRect(); return {x:r.x+r.width/2,y:r.y+r.height/2}; })()`);
  if(!button)throw Error('Margin submit button missing');await click(button.x,button.y);
  let verified=false;try{await waitFor(s=>s.last.margin?.verified===true,'margin verified',5000);verified=true;}catch(e){}
  if(!verified){const lm=(await state()).last.margin;const feedback=lm?.result?.feedback||await evalJS(`document.querySelector('#ui-root .margin-result')?.innerText || ''`);await shot('margin-rejected');await step('margin-rejected',{feedback,result:lm?.result??null});throw Error('Margin rejected the reference stroke: '+feedback);}
  await shot('margin-solved');await step('margin-verified');
  await waitFor(s=>s.last.margin?.open===false,'margin close',6000);await step('margin closed');
}
async function play() {
  await waitFor(s => /play|continue|start/i.test(s.text || ''),'title'); await step('title');
  const active=await evalJS(`(() => { const e=document.activeElement; if(!e)return null; const cls=typeof e.className==='string'?e.className:(e.className?.baseVal||''); return {tag:e.tagName,className:cls,text:(e.innerText||e.textContent||'').trim().slice(0,120)}; })()`);
  await step('focused before Enter',{active});await tap('Enter');await sleep(1500);
  if((await state()).last.hud?.mode==='title'){await shot('enter-not-started');throw Error('Enter on the focused element did not start the game: active='+JSON.stringify(active));}
  await waitFor(s => s.last.hud && s.last.hud.mode !== 'title' && !s.last.hud.load,'playing HUD',30000); await shot('hud'); await step('hud');
  let encounters=0,completed=0,cardSeen=0,lastPrompt=false,lastInteraction=0,lastPos,turnSign=1,trial=null,calibrated=false,lastProgress=Date.now();
  titles=[];goals=[];
  while(Date.now()<deadline && completed<3) {
    const s=await state(),m=s.last,prompt=m.prompt?.id!=null;
    const completion = s.msgs.filter(item => item.value.t === 'notebook' && item.value.cards?.length > cardSeen).at(-1);
    if (completion) { cardSeen=completion.value.cards.length; completed++; await shot('completion'); await step('completion', { cards: completion.value.cards?.map(card => card.id), toast: m.toast }); if(completed>=3) break; }
    if(m.margin?.open && Date.now()-lastInteraction<10000){await stop(); encounters++; goals.push(m.margin.goal_id??null); await shot('margin'); await step('margin open',{margin:m.margin,title:titles[titles.length-1]??null}); await drawMargin(); lastInteraction=0; lastPrompt=false; await sleep(300); continue;}
    if(m.dialogue?.lines?.length && Date.now()-lastInteraction<10000){
      await stop(); encounters++; await shot('dialogue'); await step('dialogue open',{dialogue:m.dialogue});
      for(let i=0;i<8 && Date.now()<deadline;i++){const d=(await state()).last.dialogue;if(!d?.lines?.length)break;await tap('Digit1');await sleep(350);await shot('choice');await step('choice');}
      lastInteraction=0;lastPrompt=false;continue;
    }
    if(m.device && Date.now()-lastInteraction<10000){await stop();encounters++;await shot('device');await step('device open',{device:m.device});await tap('Escape');lastInteraction=0;lastPrompt=false;continue;}
    if(prompt && !lastPrompt){
      await stop();const title=m.quest?.title??null;titles.push(title);await shot('prompt');await step('prompt',{prompt:m.prompt,title});await tap('KeyE');lastInteraction=Date.now();await sleep(600);let a=await state();
      if((title||'').startsWith('Sketch')){
        let open=!!a.last.margin?.open;if(!open)try{await waitFor(s=>s.last.margin?.open===true,'margin open',3000);open=true;}catch(e){}
        if(!open){a=await state();throw Error('Sketch interaction "'+title+'" opened no Margin overlay; instead='+JSON.stringify({margin:a.last.margin,dialogue:a.last.dialogue,device:a.last.device,prompt:a.last.prompt}));}
      }
      if(!a.last.margin?.open && !a.last.dialogue?.lines?.length && !a.last.device){const recent=a.msgs.filter(item=>item.seq>cursor);if(!recent.some(item=>['quest','notebook','toast'].includes(item.value.t)))throw Error('Interaction produced no encounter evidence: '+JSON.stringify({prompt:a.last.prompt,quest:a.last.quest,title}));encounters++;await shot('explore');await step('explore interaction',{quest:a.last.quest,map:a.last.map,title});}
      lastPrompt=true;continue;
    }
    if(!prompt)lastPrompt=false;
    const pos=m.map?.player,pois=m.map?.pois,heading=m.hud?.heading;
    if(!Array.isArray(pos)||!Array.isArray(pois)||!Number.isFinite(heading)){await sleep(150);continue;}
    if(lastPos && Math.hypot(pos[0]-lastPos[0],pos[1]-lastPos[1])>.2){lastPos=pos;lastProgress=Date.now();} if(!lastPos)lastPos=pos;
    const quests=pois.filter(p=>p.kind==='quest');const target=(quests.length?quests:pois).filter(p=>Number.isFinite(p.x)&&Number.isFinite(p.z)).sort((a,b)=>Math.hypot(a.x-pos[0],a.z-pos[1])-Math.hypot(b.x-pos[0],b.z-pos[1]))[0];
    if(!target){await sleep(150);continue;}
    if(!calibrated){if(trial===null){trial=heading;await key('KeyW',true);await key('ArrowRight',true);await sleep(700);await key('ArrowRight',false);continue;} const delta=Math.atan2(Math.sin(heading-trial),Math.cos(heading-trial)); if(Math.abs(delta)>.01)turnSign=Math.sign(delta);calibrated=true;await step('turn calibration',{before:trial,after:heading,right_sign:turnSign,target,position:pos});}
    const wanted=Math.atan2(target.x-pos[0],-(target.z-pos[1])),diff=Math.atan2(Math.sin(wanted-heading),Math.cos(wanted-heading));
    await key('ArrowLeft',diff*turnSign<-.12);await key('ArrowRight',diff*turnSign>.12);await key('KeyW',true);
    if(Date.now()-lastProgress>12000){await stop();await shot('stuck');await step('movement stalled',{position:pos,target,heading,diff,prompt:m.prompt});throw Error('No movement progress for 12 seconds');}
    await sleep(100);
  }
  await stop();const want=['Walk to the pier','Sketch a straight line','Sketch an arc'];
  if(JSON.stringify(titles)!==JSON.stringify(want))throw Error('Quest title order mismatch: '+JSON.stringify({titles,want}));
  report.titles=titles;report.goal_ids=goals;
  await step('finished',{encounters,completed,titles,goal_ids:goals,deadline_reached:Date.now()>=deadline});if(!encounters)throw Error('Loop did not reach an encounter');
  report.ok=!report.console.length&&!report.exceptions.length&&!report.bridge_errors.length;
}
async function cleanup(){
  if(cdp)cdp.close();
  if(proc && proc.exitCode===null && proc.signalCode===null){const exited=new Promise(r=>proc.once('exit',r));proc.kill('SIGTERM');await Promise.race([exited,sleep(1500)]);if(proc.exitCode===null && proc.signalCode===null){proc.kill('SIGKILL');await Promise.race([exited,sleep(1500)]);}}
  if(profile)fs.rmSync(profile,{recursive:true,force:true,maxRetries:3,retryDelay:100});
}
async function main(){
  try {
    parseArgs(process.argv.slice(2));fs.mkdirSync(opts.out,{recursive:true});deadline=Date.now()+opts.maxSeconds*1000;cdp=await connect(await launch());
    cdp.on('Runtime.consoleAPICalled',p=>{if(p.type==='error')report.console.push((p.args||[]).map(a=>a.value??a.description??a.type).join(' '));});
    cdp.on('Runtime.exceptionThrown',p=>report.exceptions.push(p.exceptionDetails?.exception?.description||p.exceptionDetails?.text||'Uncaught exception'));
    cdp.on('Log.entryAdded',p=>{if(p.entry?.level==='error')report.console.push({ text: p.entry.text, url: p.entry.url || null, source: p.entry.source });});
    await cdp.send('Page.enable');await cdp.send('Runtime.enable');await cdp.send('Log.enable');await cdp.send('Emulation.setDeviceMetricsOverride',{width:opts.width,height:opts.height,deviceScaleFactor:1,mobile:false});
    await cdp.send('Page.addScriptToEvaluateOnNewDocument',{source:`(() => { const parse=JSON.parse; window.__msgs=[]; window.__last={}; window.__seq=0; JSON.parse=function(...args) { const value=Reflect.apply(parse,this,args); if(value && typeof value==='object' && typeof value.t==='string') { window.__last[value.t]=value; window.__msgs.push({seq:++window.__seq,value}); if(window.__msgs.length>400) window.__msgs.shift(); } return value; }; })();`});
    await cdp.send('Page.navigate',{url:opts.url});await play();
  }catch(err){report.titles=titles;report.goal_ids=goals;report.failure=err.message;if(cdp){try{await stop();await shot('failure');await step('failure',{titles,goal_ids:goals});}catch(e){report.failure+='; evidence capture failed: '+e.message;}}}
  finally{try{await cleanup();}catch(err){report.ok=false;report.failure=(report.failure||'')+'; cleanup: '+err.message;}if(report.console.length||report.exceptions.length||report.bridge_errors.length||report.failure)report.ok=false;console.log(JSON.stringify(report,null,2));if(!report.ok)process.exitCode=1;}
}
main();
