// Runs in a worker or on the page. Measures load, first decision, workload and memory.
// ES2017 only, so a syntax problem can only come from the wasm-bindgen glue.
importOrInclude('wasm-probes.js');
function importOrInclude(u){ if(typeof importScripts==='function') importScripts(u); else { var x=new XMLHttpRequest(); x.open('GET',u,false); x.send(); (0,eval)(x.responseText+'\n;if(typeof wasm_bindgen!=="undefined")self.wasm_bindgen=wasm_bindgen;'); } }
function now(){return performance.now();}
function pct(a,p){a=a.slice().sort(function(x,y){return x-y});return a[Math.min(a.length-1,Math.floor(a.length*p))];}
function b64(s){var b=atob(s),u=new Uint8Array(b.length);for(var i=0;i<b.length;i++)u[i]=b.charCodeAt(i);return u;}
function jsProbes(){
  var syntax={optional_chaining:'a?.b',nullish:'a??b',class_fields:'class A{x=1}',private_fields:'class A{#x=1}',private_methods:'class A{#m(){}}',bigint_literal:'1n',dynamic_import:'import("x")',async_await:'async function f(){await 1}',async_iter:'async function*f(){}',object_spread:'({...a})',optional_catch:'try{}catch{}',logical_assign:'a||=1',numeric_sep:'1_000',static_block:'class A{static{}}',top_level_await_na:'0'};
  var out={};
  Object.keys(syntax).forEach(function(k){try{new Function('var a={};'+syntax[k]);out[k]=true}catch(e){out[k]=false}});
  var api={globalThis:typeof globalThis!=='undefined',Promise_allSettled:typeof Promise.allSettled==='function',Promise_any:typeof Promise.any==='function',String_matchAll:typeof ''.matchAll==='function',String_replaceAll:typeof ''.replaceAll==='function',Array_flat:typeof [].flat==='function',Array_at:typeof [].at==='function',Object_fromEntries:typeof Object.fromEntries==='function',WeakRef:typeof WeakRef!=='undefined',FinalizationRegistry:typeof FinalizationRegistry!=='undefined',structuredClone:typeof structuredClone!=='undefined',BigInt:typeof BigInt!=='undefined',TextDecoder:typeof TextDecoder!=='undefined',AbortController:typeof AbortController!=='undefined',SharedArrayBuffer:typeof SharedArrayBuffer!=='undefined',WebAssembly:typeof WebAssembly!=='undefined',wasm_instantiateStreaming:typeof WebAssembly!=='undefined'&&typeof WebAssembly.instantiateStreaming==='function',performance_memory:!!(self.performance&&performance.memory)};
  Object.keys(api).forEach(function(k){out[k]=api[k]});
  return out;
}
function wasmProbes(){var o={};Object.keys(self.WASM_PROBES).forEach(function(k){try{o[k]=WebAssembly.validate(b64(self.WASM_PROBES[k]))}catch(e){o[k]=false}});return o;}
function calib(){var t=now(),x=0;for(var i=0;i<3e7;i++){x=(x+i*i)|0}return {ms:now()-t,x:x};}
function library(n){
  var A=['Dune','Heat','Alien','Arrival','Blade','Runner','Moon','Solaris','Stalker','Tenet','Memento','Sicario','Zodiac','Gravity','Contact','Ronin','Amelie','Parasite','Rashomon','Oldboy'];
  var C=['Ada Moss','Ben Roy','Cleo Vance','Dara Khan','Eli Stone','Fay Wong','Gus Arnold','Hana Ito'];
  var out=[];for(var i=0;i<n;i++){out.push({id:i+1,title:A[i%20]+' '+A[(i*7+3)%20]+' '+(i%97),year:1950+(i%75),kind:i%3?'movie':'show',cast:[C[i%8],C[(i*3+1)%8],C[(i*5+2)%8]]});}
  return out;
}
function start(cfg,done){
  var r={steps:{},js:jsProbes(),wasm_features:wasmProbes(),calib:calib().ms};
  var T0=now();
  var tick=function(k,t){r.steps[k]=now()-t;return now();};
  try{
    var t=now();
    if(typeof importScripts==='function')importScripts('out/'+cfg.build+'/core.js');else importOrInclude('out/'+cfg.build+'/core.js');
    t=tick('glue_ms',t);
    fetch('out/'+cfg.build+'/core.wasm').then(function(x){return x.arrayBuffer()}).then(function(buf){
      r.wasm_bytes=buf.byteLength;
      t=tick('fetch_ms',t);
      r.valid=WebAssembly.validate(new Uint8Array(buf));
      t=tick('validate_ms',t);
      return WebAssembly.compile(buf);
    }).then(function(mod){
      t=tick('compile_ms',t);
      return wasm_bindgen({module_or_path:mod});
    }).then(function(wasm){
      t=tick('instantiate_ms',t);
      r.mem_after_init=wasm.memory.buffer.byteLength;
      t=now();var abi=wasm_bindgen.core_abi();r.abi=abi;
      t=tick('first_call_ms',t);
      return fetch('sample-probe.json').then(function(x){return x.text()}).then(function(probe){
        t=tick('probe_fetch_ms',t);
        var p=wasm_bindgen.decide_json('webos',2021,'OLED55C1',probe);
        t=tick('first_decide_ms',t);
        r.plan_len=p.length;r.plan_step=JSON.parse(p).step;
        var core=null;
        if(wasm_bindgen.AppCore){
          t=now();
          core=new wasm_bindgen.AppCore('{"surface":"webos","year":2021,"model":"OLED55C1"}');
          t=tick('core_new_ms',t);
          core.dispatch('{"t":"AppForegrounded"}');
          var s=core.snapshot('home');
          r.home_len=s.length;
          r.fmt=core.format('time-left','{"mins":38}');
          t=tick('first_snapshot_ms',t);
        }
        r.cold_total_ms=now()-T0;
        r.mem_after_start=wasm.memory.buffer.byteLength;
        if(!cfg.workload)return;
        var w={},i,d=[];
        for(i=0;i<200;i++){t=now();wasm_bindgen.decide_json(i%2?'tizen':'webos',2021,'x',probe);d.push(now()-t);}
        w.decide_p50=pct(d,.5);w.decide_p95=pct(d,.95);
        if(core){
          t=now();core.dispatch(JSON.stringify({t:'LoadLibrary',items:library(cfg.lib||5000)}));w.library5k_ms=now()-t;
          r.mem_after_library=wasm.memory.buffer.byteLength;
          d=[];['dune','blade ronner','stalkr','arrival 12','cleo'].forEach(function(q){t=now();core.dispatch(JSON.stringify({t:'Search',q:q}));d.push(now()-t)});
          w.search_p50=pct(d,.5);w.search_max=Math.max.apply(null,d);
          var rail={id:'r',title:{key:'home-recent',args:{}},kind:'poster',items:[],more:null};
          for(i=0;i<30;i++)rail.items.push({item:i,title:'Card '+i,subtitle:null,art:{poster:'p/'+i,backdrop:null,logo:null,colour:null},progress:null,badges:['4K'],primary:'Back',context:['a','b'],a11y:'Card '+i});
          var data=JSON.stringify({t:'Screen',screen:'home',action:{Loaded:{data:{status:'Fresh',version:0,title:{key:'x',args:{}},rails:[rail,rail,rail,rail,rail,rail],profile:null,banner:null,continue_row:[]}}}});
          d=[];var d2=[];
          for(i=0;i<300;i++){t=now();core.dispatch(data);d.push(now()-t);t=now();core.snapshot('home');d2.push(now()-t);}
          w.home_load_p50=pct(d,.5);w.home_load_p95=pct(d,.95);w.home_snapshot_p50=pct(d2,.5);w.home_snapshot_p95=pct(d2,.95);w.home_json_len=data.length;
          d=[];for(i=0;i<2000;i++){t=now();core.dispatch('{"t":"Player","event":{"Tick":{"pos_ms":'+i*250+'}}}');d.push(now()-t);}
          w.tick_p50=pct(d,.5);w.tick_p95=pct(d,.95);
        }
        r.workload=w;
        r.mem_after_workload=wasm.memory.buffer.byteLength;
        r.calib_after=calib().ms;
        if(self.performance&&performance.memory){r.js_heap_used=performance.memory.usedJSHeapSize;}
      });
    }).then(function(){done(r)}).catch(function(e){r.error=String(e&&e.message||e);done(r);});
  }catch(e){r.error='sync: '+String(e&&e.message||e);done(r);}
}
if(typeof importScripts==='function'){self.onmessage=function(e){start(e.data,function(r){self.postMessage(r)})};}
else{self.startSpike=start;}
