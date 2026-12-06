import { writeFileSync, mkdtempSync, rmSync, readFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { deflateSync } from 'node:zlib';
import { pathToFileURL } from 'node:url';

// All artwork is built from the same primitives for SVG and the offline raster fallback.
const C={paper:'#EEF3FA',shade:'#DCE5F2',grid:'#B8C7E0',ink:'#0F1B3D',soft:'#3A4A78',blue:'#2457E6',red:'#F0412D',yellow:'#FFD23F',amber:'#FFB04A',spruce:'#1E4A47',green:'#3DFFA8',verified:'#1FA971',violet:'#7A5CFF',snow:'#E9EEF5',shadow:'#9FAFD8'};
const glyph={T:[[0,0,8,0],[4,0,4,10]],H:[[0,0,0,10],[8,0,8,10],[0,5,8,5]],E:[[8,0,0,0,0,10,8,10],[0,5,6,5]],N:[[0,10,0,0,8,10,8,0]],R:[[0,10,0,0,5,0,8,2,8,4,5,5,0,5],[4,5,8,10]],D:[[0,10,0,0,4,0,8,2,8,8,4,10,0,10]],G:[[8,2,6,0,2,0,0,2,0,8,2,10,8,10,8,6,5,6]],A:[[0,10,0,3,3,0,5,0,8,3,8,10],[0,6,8,6]],M:[[0,10,0,0,4,5,8,0,8,10]]};
Object.assign(glyph,{K:[[0,0,0,10],[8,0,0,5,8,10]],V:[[0,0,4,10,8,0]],I:[[4,0,4,10]],L:[[0,0,0,10,8,10]],S:[[8,0,0,0,0,5,8,5,8,10,0,10]],O:[[2,0,6,0,8,2,8,8,6,10,2,10,0,8,0,2,2,0]],P:[[0,10,0,0,8,0,8,5,0,5]],Y:[[0,0,4,5,8,0],[4,5,4,10]],C:[[8,0,0,0,0,10,8,10]],F:[[0,10,0,0,8,0],[0,5,6,5]],'3':[[0,0,8,0,8,10,0,10],[3,5,8,5]],'&':[[8,10,1,3,1,1,5,0,7,2,7,4,1,7,1,9,3,10,6,10,8,7]],'.':[[4,9,4,10]],',':[[4,9,3,11]],'·':[[4,5,4,6]]});
const lowerGlyph={a:[[8,10,8,4,6,3,2,3,0,5,0,8,2,10,8,10],[0,7,8,7]],c:[[8,4,6,3,2,3,0,5,0,8,2,10,6,10,8,9]],d:[[8,0,8,10],[8,4,6,3,2,3,0,5,0,8,2,10,8,10]],e:[[0,7,8,7,8,5,6,3,2,3,0,5,0,8,2,10,8,10]],h:[[0,0,0,10],[0,5,2,3,6,3,8,5,8,10]],i:[[4,0,4,1],[4,3,4,10]],l:[[4,0,4,10]],n:[[0,10,0,3],[0,5,2,3,6,3,8,5,8,10]],o:[[2,3,6,3,8,5,8,8,6,10,2,10,0,8,0,5,2,3]],s:[[8,3,2,3,0,5,2,6,6,7,8,8,6,10,0,10]],t:[[4,0,4,8,5,10,8,10],[1,3,8,3]],v:[[0,3,4,10,8,3]],y:[[0,3,4,10,8,3],[4,10,2,13]]};
function scene(w,h){
 const shapes=[]; const poly=(pts,fill,stroke='none',sw=1)=>shapes.push({type:'poly',pts,fill,stroke,sw});
 let seed=34821; const line=(pts,stroke,sw=1)=>{if(stroke!==C.grid && pts.length>4){pts=pts.map((v,i)=>{seed=(1664525*seed+1013904223)>>>0;return v+((seed/4294967295)-.5)*.8})}shapes.push({type:'line',pts,fill:'none',stroke,sw})};
 const curve=(a,c,sw)=>{const pts=[];for(let i=0;i<=48;i++){const t=i/48,u=1-t;pts.push(u**3*a[0]+3*u*u*t*a[2]+3*u*t*t*a[4]+t**3*a[6],u**3*a[1]+3*u*u*t*a[3]+3*u*t*t*a[5]+t**3*a[7])} shapes.push({type:'line',pts,fill:'none',stroke:c,sw,curve:a})};
 const circle=(x,y,r,fill,stroke='none',sw=1)=>shapes.push({type:'circle',x,y,r,fill,stroke,sw});
 const rect=(x,y,a,b,fill,stroke='none',sw=1)=>poly([x,y,x+a,y,x+a,y+b,x,y+b],fill,stroke,sw);
 const word=(s,x,y,size,stroke=C.ink)=>{let p=x; for(const c of s){if(c===' '){p+=size*.65;continue} for(const seg of glyph[c]||[]){const pts=[];for(let i=0;i<seg.length;i+=2)pts.push(p+seg[i]*size/10,y+seg[i+1]*size/10);line(pts,stroke,size*.085)}p+=size*1.08;}};
 const subWord=(s,x,y,size,stroke=C.soft)=>{let p=x; for(const c of s){if(c===' '){p+=size*.52;continue} const segs=lowerGlyph[c]||glyph[c]||[]; for(const seg of segs){const pts=[];for(let i=0;i<seg.length;i+=2)pts.push(p+seg[i]*size/10,y+seg[i+1]*size/10);shapes.push({type:'line',pts,fill:'none',stroke,sw:Math.max(1.4,size*.105)})} const narrow=(c==='i'||c==='l'||c==='I'||c==='.'||c===','||c==='·'); p+=size*(narrow?.58:.98);}};
 const icon=w===512&&h===512||w===64; const social=h===640; 
 rect(0,0,w,h,C.paper); for(let x=0;x<w;x+=8)line([x,0,x,h],C.grid,.45); for(let y=0;y<h;y+=8)line([0,y,w,y],C.grid,.45);
 if(icon){
  const s=w/512; const P=(a)=>a.map(v=>v*s); const L=(a,c,sw)=>line(P(a),c,sw*s); const Q=(a,f,st=C.ink,sw=3)=>poly(P(a),f,st,sw*s); const O=(x,y,r,f,st,sw)=>circle(x*s,y*s,r*s,f,st,sw*s);
  Q([20,52,52,20,492,20,492,492,20,492],C.paper,C.ink,5); for(let i=64;i<480;i+=32){L([i,25,i,487],C.grid,.7);L([25,i,487,i],C.grid,.7)}
  Q([30,405,112,324,165,350,256,169,347,350,400,324,482,405,482,468,30,468],C.shadow);
  Q([30,405,112,324,165,350,256,169,240,278,205,257,165,350,112,324],C.snow);
  Q([256,169,347,350,400,324,482,405,482,468,310,468,240,278],C.shade);
  L([30,405,112,324,165,350,256,169,347,350,400,324,482,405],C.ink,4);
  Q([218,259,218,235,225,215,239,203,256,198,273,203,287,215,294,235,294,259],C.paper,C.ink,4);
  L([210,260,302,260],C.ink,5); L([256,198,256,184],C.ink,3);
  L([256,201,245,217,242,236],C.soft,2);L([256,201,267,217,270,236],C.soft,2);
  Q([249,256,249,240,263,240,263,256],C.amber,C.ink,3);
  const arc=[];for(let x=72;x<=440;x+=4)arc.push(x,351+0.0038*(x-256)**2);line(P(arc),C.red,7*s);
  O(256,351,11,C.paper,C.verified,4);O(256,351,3,C.verified,C.verified,1);
  O(208,409,30,C.paper,C.ink,5);O(304,409,30,C.paper,C.ink,5);
  L([238,408,249,403,256,402,263,403,274,408],C.ink,4);
  L([192,405,203,394],C.ink,3);L([288,405,299,394],C.ink,3);

 }else{
  const titleY=social?130:70; const titleSize=social?76:61;
  poly([36,20,w-28,20,w-28,h-20,20,h-20,20,36],C.paper,C.ink,2); for(let x=32;x<w-28;x+=8)line([x,22,x,h-22],C.grid,.42);for(let y=32;y<h-20;y+=8)line([22,y,w-30,y],C.grid,.42);
  rect(50,titleY+titleSize*.63,social?1010:810,social?26:22,C.yellow); word('THE NERD GAME',60,titleY,titleSize);
  // The scene is a field sketch, rather than a literal map of the island.
  const base=social?570:375, top=social?260:179;
  poly([32,base,222,top+120,317,top+170,514,top+40,686,top+155,791,top+105,966,top+170,1090,top+110,1248,base],C.shadow,C.ink,2);
  poly([32,base,222,top+120,317,top+170,514,top+40,550,top+116,509,top+99,465,top+142,415,top+139,317,top+170,222,top+120],C.snow,C.ink,2);
  poly([514,top+40,686,top+155,791,top+105,966,top+170,1090,top+110,1248,base,927,base,791,Math.min(base,top+230),686,top+155,550,top+116],C.shade,C.ink,2);
  // Landing Cove: varied conifers, timber roofs and a small pier.
  const tree=(x,y,h)=>{const width=h*.31;line([x,y-5,x,y+5],C.ink,2);for(let tier=0;tier<3;tier++){let yy=y-h+tier*h*.22, ww=width*(.55+tier*.22);poly([x,yy,x-ww,yy+h*.43,x+ww,yy+h*.43],C.spruce,C.ink,1.3);line([x-ww*.32,yy+h*.14,x,yy,x+ww*.32,yy+h*.14],C.snow,2)}};
  for(const [x,dy,ht] of [[90,0,38],[115,0,55],[145,1,33],[355,0,38],[382,0,52],[420,0,31],[700,0,33],[730,0,45],[1160,0,42],[1190,0,30]])tree(x,base+dy,ht);
  poly([163,base-10,163,base-30,183,base-43,205,base-30,205,base-10],C.shade,C.ink,2);line([158,base-30,183,base-46,210,base-30],C.ink,3);rect(172,base-26,8,9,C.amber,C.ink,1);rect(190,base-26,8,9,C.amber,C.ink,1);
  line([37,base-4,153,base-4],C.ink,3);for(const x of [48,77,108,138])line([x,base-4,x,base+3],C.ink,2);
  const ox=790,oy=top+99; poly([ox-38,oy+32,ox-38,oy+4,ox-32,oy-12,ox-18,oy-23,ox,oy-27,ox+18,oy-23,ox+32,oy-12,ox+38,oy+4,ox+38,oy+32],C.paper,C.ink,3);line([ox-46,oy+32,ox+46,oy+32],C.ink,4);
  curve([ox,oy-27,ox-20,oy-21,ox-23,oy-4,ox-23,oy+7],C.soft,1.4);curve([ox,oy-27,ox+20,oy-21,ox+23,oy-4,ox+23,oy+7],C.soft,1.4);
  line([ox-5,oy-19,ox+2,oy-25,ox+9,oy-21],C.ink,3);rect(ox-20,oy+12,10,15,C.amber,C.ink,1.5);rect(ox+10,oy+12,10,15,C.amber,C.ink,1.5);line([ox,oy-27,ox,oy-45,ox+13,oy-40,ox,oy-37],C.ink,2);
  curve([869,top+22,966,top-36,1066,top-22,1203,top+5],C.green,3);curve([880,top+33,981,top-19,1092,top-13,1195,top+17],C.violet,2);
  for(const [x,y,r] of [[906,9,1.4],[943,34,1],[985,2,1.3],[1029,31,1],[1074,7,1.5],[1125,38,1],[1170,27,1.4],[1214,45,1]])circle(x,top+y,r,C.soft);
  for(let x=0;x<240;x+=18){const wave=[];for(let dx=0;dx<=11;dx+=1)wave.push(55+x+dx,base-53-Math.sin((x+dx)/24)*13);line(wave,C.blue,2.5)}
  for(let x=350;x<=1150;x+=80)line([640+(x-640)*.35,base-31,x,base-3],C.grid,.8);for(const d of [5,12,20,29])line([350,base-d,1215,base-d],C.grid,.7);
  const parab=[];for(let x=0;x<=300;x+=3)parab.push(903+x,base-24-0.003*(x*(300-x)));line(parab,C.red,4);
  const vx=1053,vy=base-91.5;circle(vx,vy,10,C.paper,C.verified,2);circle(vx,vy,6,'none',C.verified,1.5);circle(vx,vy,2.7,C.verified);line([vx-19,vy-2,vx+19,vy-2],C.red,1.6);
  // Pure vector geometric subtitle (no host <text> / font-family dependency).
  subWord('Kelvin Island · Math, Physics & CS in 3D',62,titleY+titleSize+22,social?20:16,C.soft);
 }
 return shapes;
}
function svg(w,h,shapes){return `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" role="img"><title>The Nerd Game — Kelvin Island</title>${shapes.map(s=>s.type==='text'?`<text x="${s.x}" y="${s.y}" fill="${s.fill}" font-family="system-ui, sans-serif" font-size="${s.size}">${s.text.replaceAll('&','&amp;')}</text>`:s.type==='circle'?`<circle cx="${s.x}" cy="${s.y}" r="${s.r}" fill="${s.fill}" stroke="${s.stroke}" stroke-width="${s.sw}"/>`:`<path d="${(s.curve?`M ${s.curve[0]} ${s.curve[1]} C ${s.curve.slice(2).join(' ')}`:s.pts.map((v,i)=>`${i===0?'M':i%2===0?' L':' '}${v}`).join(''))}${s.type==='poly'?' Z':''}" fill="${s.fill}" stroke="${s.stroke}" stroke-width="${s.sw}" stroke-linejoin="round" stroke-linecap="round"/>`).join('')}</svg>`;}
const table=new Uint32Array(256); for(let n=0;n<256;n++){let c=n;for(let k=0;k<8;k++)c=c&1?0xedb88320^(c>>>1):c>>>1;table[n]=c>>>0;}
function chunk(type,data){const t=Buffer.from(type),b=Buffer.alloc(12+data.length);b.writeUInt32BE(data.length);t.copy(b,4);data.copy(b,8);let c=0xffffffff;for(const v of Buffer.concat([t,data]))c=table[(c^v)&255]^(c>>>8);b.writeUInt32BE((c^0xffffffff)>>>0,8+data.length);return b;}
// Independent software renderer: scanline polygon fills and round pen strokes.
function fallback(w,h,shapes){const p=Buffer.alloc(w*h*4,255); const rgb=s=>[1,3,5].map(i=>parseInt(s.slice(i,i+2),16));
 function pixel(x,y,c){x=Math.round(x);y=Math.round(y);if(x>=0&&y>=0&&x<w&&y<h){let i=(y*w+x)*4;p[i]=c[0];p[i+1]=c[1];p[i+2]=c[2]}}
 function disk(x,y,r,c){r=Math.max(.5,r);for(let dy=-Math.ceil(r);dy<=r;dy++)for(let dx=-Math.ceil(r);dx<=r;dx++)if(dx*dx+dy*dy<=r*r+.25)pixel(x+dx,y+dy,c)}
 function stroke(a,b,c,d,color,thick){let steps=Math.ceil(Math.hypot(c-a,d-b)*1.5);for(let i=0;i<=steps;i++){let t=steps?i/steps:0;disk(a+(c-a)*t,b+(d-b)*t,thick/2,color)}}
 for(const s of shapes){if(s.type==='text'){let x=s.x;for(const ch of s.text){const segments=lowerGlyph[ch]||glyph[ch];if(segments)for(const seg of segments)for(let k=0;k+3<seg.length;k+=2)stroke(x+seg[k]*s.size/14,s.y-s.size+seg[k+1]*s.size/14,x+seg[k+2]*s.size/14,s.y-s.size+seg[k+3]*s.size/14,rgb(s.fill),Math.max(1,s.size/20));x+=s.size*.7;}continue}let pts=s.pts;if(s.type==='circle'){pts=[];for(let i=0;i<64;i++){let a=i*Math.PI/32;pts.push(s.x+Math.cos(a)*s.r,s.y+Math.sin(a)*s.r)}}if(s.fill!=='none'){let col=rgb(s.fill),ys=pts.filter((_,i)=>i%2),lo=Math.max(0,Math.floor(Math.min(...ys))),hi=Math.min(h-1,Math.ceil(Math.max(...ys)));for(let y=lo;y<=hi;y++){let xs=[];for(let i=0;i<pts.length;i+=2){let j=(i+2)%pts.length,x1=pts[i],y1=pts[i+1],x2=pts[j],y2=pts[j+1];if((y1<=y&&y2>y)||(y2<=y&&y1>y))xs.push(x1+(y-y1)*(x2-x1)/(y2-y1))}xs.sort((a,b)=>a-b);for(let i=0;i+1<xs.length;i+=2)for(let x=Math.max(0,Math.ceil(xs[i]));x<=Math.min(w-1,Math.floor(xs[i+1]));x++)pixel(x,y,col)}}if(s.stroke!=='none'){let col=rgb(s.stroke),end=s.type==='line'?pts.length-2:pts.length;for(let i=0;i<end;i+=2){let j=(i+2)%pts.length;stroke(pts[i],pts[i+1],pts[j],pts[j+1],col,s.sw)}}}
 const rows=Buffer.alloc((w*4+1)*h);for(let y=0;y<h;y++)p.copy(rows,y*(w*4+1)+1,y*w*4,(y+1)*w*4);const ih=Buffer.alloc(13);ih.writeUInt32BE(w,0);ih.writeUInt32BE(h,4);ih[8]=8;ih[9]=6;return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',ih),chunk('IDAT',deflateSync(rows)),chunk('IEND',Buffer.alloc(0))]);}
const out=resolve('assets'); const temp=mkdtempSync(join(tmpdir(),'nerd-assets-'));
try {const definitions=[['logo',512,512],['favicon',64,64],['banner',1280,420],['social-preview',1280,640]];const scenes=new Map();for(const [name,w,h] of definitions){let s=scene(w,h);scenes.set(name,{w,h,s});writeFileSync(join(out,name+'.svg'),svg(w,h,s))}
 const has=c=>spawnSync('which',[c],{stdio:'ignore'}).status===0;const renderer=has('rsvg-convert')?'rsvg-convert':has('google-chrome')?'google-chrome':null;
 function raster(name,w,h){const original=scenes.get(name),path=join(temp,`${name}-${w}x${h}.png`),src=join(temp,`${name}-${w}x${h}.svg`);writeFileSync(src,svg(original.w,original.h,original.s).replace(`width="${original.w}" height="${original.h}"`,`width="${w}" height="${h}"`));let result;if(renderer==='rsvg-convert')result=spawnSync(renderer,['-w',String(w),'-h',String(h),'-o',path,src]);else if(renderer==='google-chrome')result=spawnSync(renderer,['--headless','--no-sandbox','--disable-gpu','--hide-scrollbars',`--user-data-dir=${join(temp,'chrome')}`,`--window-size=${w},${h}`,`--screenshot=${path}`,pathToFileURL(src).href],{timeout:30000,stdio:'ignore'});if(result?.status===0){let png=readFileSync(path);if(png.readUInt32BE(16)===w&&png.readUInt32BE(20)===h)return png;}const sx=w/original.w,sy=h/original.h;const scaled=original.s.map(s=>s.type==='text'?{...s,x:s.x*sx,y:s.y*sy,size:s.size*sy}:s.type==='circle'?{...s,x:s.x*sx,y:s.y*sy,r:s.r*sx,sw:s.sw*sx}:{...s,pts:s.pts.map((v,i)=>v*(i%2?sy:sx)),sw:s.sw*sx});return fallback(w,h,scaled);}
 const images=new Map();for(const [name,source,w,h] of [['icon-256','logo',256,256],['icon-512','logo',512,512],['social-preview','social-preview',1280,640],['banner','banner',1280,420]]){let b=raster(source,w,h);images.set(`${source}-${w}`,b);writeFileSync(join(out,name+'.png'),b)}
 const frames=[32,64,256].map(n=>images.get(`logo-${n}`)||raster('logo',n,n));let head=Buffer.alloc(6+16*frames.length);head.writeUInt16LE(1,2);head.writeUInt16LE(frames.length,4);let offset=head.length;frames.forEach((b,i)=>{let n=[32,64,256][i],p=6+i*16;head[p]=n===256?0:n;head[p+1]=n===256?0:n;head.writeUInt16LE(1,p+4);head.writeUInt16LE(32,p+6);head.writeUInt32LE(b.length,p+8);head.writeUInt32LE(offset,p+12);offset+=b.length});writeFileSync(join(out,'icon.ico'),Buffer.concat([head,...frames]));
 const chunks=[[128,'ic07'],[256,'ic08'],[512,'ic09']].map(([n,type])=>{let b=images.get(`logo-${n}`)||raster('logo',n,n),header=Buffer.alloc(8);header.write(type);header.writeUInt32BE(b.length+8,4);return Buffer.concat([header,b])});let header=Buffer.alloc(8);header.write('icns');header.writeUInt32BE(8+chunks.reduce((n,b)=>n+b.length,0),4);writeFileSync(join(out,'icon.icns'),Buffer.concat([header,...chunks]));console.log(`Generated assets with ${renderer||'Node fallback'}.`);
 const pngSize=(b,w,h)=>{if(b.length<24||!b.subarray(0,8).equals(Buffer.from('89504e470d0a1a0a','hex'))||b.toString('ascii',12,16)!=='IHDR'||b.readUInt32BE(16)!==w||b.readUInt32BE(20)!==h)throw Error(`Invalid PNG ${w}x${h}`)};
 const rows=[];for(const [name,w,h] of definitions){const b=readFileSync(join(out,name+'.svg'));if(!b.length||!b.toString().includes(`width="${w}" height="${h}"`))throw Error(`Invalid SVG ${name}`);rows.push([name+'.svg',`${w}x${h}`,b.length])}
 for(const [name,w,h] of [['icon-256',256,256],['icon-512',512,512],['social-preview',1280,640],['banner',1280,420]]){const b=readFileSync(join(out,name+'.png'));pngSize(b,w,h);rows.push([name+'.png',`${w}x${h}`,b.length])}
 const ico=readFileSync(join(out,'icon.ico'));if(ico.readUInt16LE(0)!==0||ico.readUInt16LE(2)!==1||ico.readUInt16LE(4)!==3)throw Error('Invalid ICO header');for(const [i,n] of [32,64,256].entries()){const p=6+i*16, len=ico.readUInt32LE(p+8),off=ico.readUInt32LE(p+12);if((ico[p]||256)!==n||(ico[p+1]||256)!==n||off+len>ico.length)throw Error('Invalid ICO entry');pngSize(ico.subarray(off,off+len),n,n)}rows.push(['icon.ico','32x32, 64x64, 256x256',ico.length]);
 const icns=readFileSync(join(out,'icon.icns'));if(icns.toString('ascii',0,4)!=='icns'||icns.readUInt32BE(4)!==icns.length)throw Error('Invalid ICNS header');let pos=8;for(const [tag,n] of [['ic07',128],['ic08',256],['ic09',512]]){if(pos+8>icns.length||icns.toString('ascii',pos,pos+4)!==tag)throw Error('Invalid ICNS chunk');const len=icns.readUInt32BE(pos+4);if(len<8||pos+len>icns.length)throw Error('Invalid ICNS length');pngSize(icns.subarray(pos+8,pos+len),n,n);pos+=len}if(pos!==icns.length)throw Error('Trailing ICNS data');rows.push(['icon.icns','128x128, 256x256, 512x512',icns.length]);
 console.log('File | Dimensions | Bytes');for(const row of rows)console.log(row.join(' | '));
} finally {rmSync(temp,{recursive:true,force:true})}
