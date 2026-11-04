// Serves the harness on 127.0.0.1:8820 and drives one Chromium binary through a run plan over CDP.
// Every run is a new process with a new profile, so nothing is cached.
// node scripts/serve-run.mjs <label> <chromePath> <rate,rate> <reps> <build,build> <mode,mode> [extraFlag...]
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import {spawn, execSync} from 'node:child_process';
const [label, chrome, ratesS, repsS, buildsS, modesS, ...extra] = process.argv.slice(2);
const root = path.resolve(import.meta.dirname, '..');
const types = {'.html':'text/html','.js':'text/javascript','.json':'application/json','.wasm':'application/wasm'};
let pending = null;
const srv = http.createServer((q, s) => {
  const u = new URL(q.url, 'http://x');
  if (u.pathname === '/report') { let b=''; q.on('data',d=>b+=d); q.on('end',()=>{s.end('ok'); pending && pending(JSON.parse(b));}); return; }
  let p = decodeURIComponent(u.pathname);
  if (p === '/favicon.ico') { s.statusCode = 204; return s.end(); }
  const f = p.startsWith('/out/') ? path.join(root,'build',p) : path.join(root,'harness',p);
  fs.readFile(f,(e,d)=>{ if(e){s.statusCode=404;return s.end();} s.setHeader('content-type',types[path.extname(f)]||'text/plain'); s.setHeader('cache-control','no-store'); s.end(d); });
});
await new Promise(r=>srv.listen(8820,'127.0.0.1',r));
const sleep = ms => new Promise(r=>setTimeout(r,ms));
function rssOf(pid){
  try {
    const out = execSync('ps -ax -o pid=,ppid=,rss=,command=',{encoding:'utf8'});
    let total=0, rows=[];
    for (const l of out.split('\n')) { const m=l.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/); if(!m)continue; if(+m[1]===pid||+m[2]===pid){ total+=+m[3]; const t=(m[4].match(/--type=([a-z-]+)/)||[])[1]||'browser'; rows.push([t,+m[3]]);} }
    return {total_kb:total,rows};
  } catch(e){ return {error:String(e.message).slice(0,80)}; }
}
async function runOne(build, mode, rate, workload, tag){
  const dir = fs.mkdtempSync(path.join(process.env.TMPDIR||os.tmpdir(),'cw-'));
  const flags = ['--headless','--no-sandbox','--disable-gpu','--no-first-run','--disable-extensions','--disable-background-networking','--disable-sync','--mute-audio','--remote-debugging-port=8821','--user-data-dir='+dir,...extra,'about:blank'];
  const cp = spawn(chrome, flags, {stdio:['ignore','pipe','pipe']});
  let log=''; cp.stderr.on('data',d=>{log+=d}); cp.stdout.on('data',d=>{log+=d});
  let target=null;
  for(let i=0;i<150&&!target;i++){ await sleep(200); try{ const t=await (await fetch('http://127.0.0.1:8821/json')).json(); target=t.find(x=>x.type==='page'); }catch{} }
  if(!target){ cp.kill('SIGKILL'); return {fatal:'no devtools', log:log.slice(0,500)}; }
  const ws = new WebSocket(target.webSocketDebuggerUrl);
  await new Promise((r,j)=>{ws.onopen=r;ws.onerror=j});
  let id=0; const waits={};
  ws.onmessage=e=>{const m=JSON.parse(e.data); if(m.id&&waits[m.id]){waits[m.id](m);delete waits[m.id];}};
  const cmd=(method,params={})=>new Promise(r=>{const i=++id;waits[i]=r;ws.send(JSON.stringify({id:i,method,params}))});
  await cmd('Emulation.setCPUThrottlingRate',{rate});
  await cmd('Performance.enable');
  const url=`http://127.0.0.1:8820/index.html?build=${build}&mode=${mode}&rate=${rate}&workload=${workload?1:0}&tag=${tag}&lib=${process.env.LIB||0}`;
  const got=new Promise(r=>{pending=r;});
  await cmd('Page.navigate',{url});
  const res=await Promise.race([got,sleep(120000).then(()=>({fatal:'timeout'}))]);
  const metrics=await cmd('Performance.getMetrics');
  res.page_metrics=Object.fromEntries((metrics.result?.metrics||[]).filter(x=>/JSHeap|Documents|Nodes/.test(x.name)).map(x=>[x.name,x.value]));
  await sleep(300);
  res.rss=rssOf(cp.pid);
  ws.close(); cp.kill('SIGKILL');
  await sleep(250);
  try{fs.rmSync(dir,{recursive:true,force:true})}catch{}
  return res;
}
const outf=path.join(root,'results',`raw-${label}.jsonl`);
for(const build of buildsS.split(',')) for(const mode of modesS.split(',')) for(const rate of ratesS.split(',').map(Number)) {
  for(let i=0;i<+repsS;i++){
    const r=await runOne(build,mode,rate,i===0,label);
    r.label=label; r.rep=i; r.build=build; r.mode=mode; r.rate=rate; r.flags=extra.join(' ');
    fs.appendFileSync(outf,JSON.stringify(r)+'\n');
    console.log(label,build,mode,'x'+rate,'#'+i, r.fatal||r.error||'ok', 'cold',r.cold_total_ms?.toFixed?.(1),'compile',r.steps?.compile_ms?.toFixed?.(1),'calib',r.calib?.toFixed?.(0),'mem',r.mem_after_start,r.mem_after_workload);
  }
}
srv.close(); process.exit(0);
