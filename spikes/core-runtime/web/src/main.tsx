/* @refresh skip */
import { render } from 'solid-js/web';
import { For, Show } from 'solid-js';
import { createStore, reconcile } from 'solid-js/store';
import { CoreClient } from './client';
import type { Action, CardModel, HomeState, LoadStatus } from './types';

const origin = location.origin;
const core = new CoreClient(origin, 'small');
const empty: HomeState = { status: 'Idle', profile: null, rails: [], banner: null };
const [view, setView] = createStore<{ home: HomeState; footer: string }>({ home: empty, footer: 'starting' });

const short = (s: LoadStatus) => (typeof s === 'string' ? s : 'Failed');
let version = 0;
let digest = '';
let events = 0;
let waiters: { pred: () => boolean; resolve: () => void }[] = [];

function show(state: HomeState) { setView('home', reconcile(state, { key: 'item_id', merge: false })); }
function settle() {
  const ready = waiters.filter((w) => w.pred());
  waiters = waiters.filter((w) => !w.pred());
  ready.forEach((w) => w.resolve());
}
async function changed() {
  events++;
  const s = await core.snapshot();
  if (s.version > version) { version = s.version; digest = s.digest; show(s.state); }
  settle();
}
core.onChanged = changed;
const until = (pred: () => boolean) =>
  new Promise<void>((resolve) => { if (pred()) resolve(); else waiters.push({ pred, resolve }); });

let failed = 0, total = 0;
function check(ok: boolean, name: string, detail = '') {
  total++; if (!ok) failed++;
  console.log(`CHECK ${ok ? 'PASS' : 'FAIL'} ${name} ${detail}`);
}
function renderLog(phase: string) {
  const st = view.home;
  console.log(`RENDER ${phase} status=${short(st.status)} profile=${st.profile?.name ?? '-'} banner=${st.banner ?? '-'}`);
  for (const r of st.rails) {
    console.log(`RENDER ${phase} rail=${r.id}|${r.title}|${r.items.length}`);
    for (const c of r.items) {
      const p = c.progress ? `${c.progress.percent}:${c.progress.label}` : '-';
      console.log(`RENDER ${phase} card=${c.item_id}|${c.title}|${c.subtitle ?? '-'}|${c.art_color}|${p}|${c.badges.join(',')}|${c.primary_label}|${c.context.length}|${c.a11y}`);
    }
  }
  console.log(`DIGEST ${phase} ${digest}`);
}
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

/** Longest gap between 4 ms ticks. Browser timers clamp to about 4 ms, so this matches the native method. */
function stallMonitor() {
  const gaps: number[] = [];
  let last = performance.now();
  const id = setInterval(() => { const n = performance.now(); gaps.push(n - last - 4); last = n; }, 4);
  return () => {
    clearInterval(id);
    const s = gaps.sort((a, b) => a - b);
    const p99 = s[Math.floor((s.length - 1) * 0.99)];
    return `worst ${s[s.length - 1].toFixed(1)} ms, p99 ${p99.toFixed(1)} ms, over-16ms ${s.filter((g) => g > 16).length} of ${s.length} ticks`;
  };
}

async function run() {
  await core.ready;
  console.log(`LOAD wasm init in worker: ${core.wasmMs.toFixed(1)} ms; page start to core ready: ${performance.now().toFixed(1)} ms`);
  await sleep(1000);
  const t0 = performance.now();
  core.dispatch('Start');
  await until(() => short(view.home.status) !== 'Idle' && short(view.home.status) !== 'Loading');
  if (view.home.status !== 'Fresh') { console.log('CHECK FAIL load-fresh'); console.log('SPIKE-DONE failed=1 total=1'); return; }
  console.log(`LOAD dispatch(Start) to Fresh on main: ${(performance.now() - t0).toFixed(1)} ms`);
  const sizes = view.home.rails.map((r) => r.items.length);
  check(JSON.stringify(sizes) === '[3,4]', 'load-fresh', `rails [${sizes.join(', ')}]`);
  renderLog('A');
  const digestA = digest;
  const snapA = JSON.parse(JSON.stringify(view.home)) as HomeState;

  const removeDune = snapA.rails[0].items[0].context[0] as Action;
  let v = version;
  core.dispatch(removeDune);
  await until(() => version >= v + 1);
  check(view.home.rails[0].items.length === 2, 'remove-optimistic');
  renderLog('B');
  const digestB = digest;
  const snapB = JSON.parse(JSON.stringify(view.home)) as HomeState;

  v = version;
  core.dispatch('Refresh');
  await until(() => version >= v + 2 && view.home.status === 'Fresh');
  renderLog('C');
  check(digest === digestA && digestA !== digestB, 'refresh-restores-a');

  v = version;
  core.dispatch(snapA.rails[1].items[0].primary);
  await until(() => version >= v + 1);
  check(view.home.banner === 'Opening Blade Runner 2049', 'open-details', view.home.banner ?? 'nil');
  renderLog('D');
  v = version;
  core.dispatch('Refresh');
  await until(() => version >= v + 2 && view.home.status === 'Fresh');

  // Nothing listens on 8819 and the browser blocks the cross-origin call, either way: a failed fetch.
  const dead = new CoreClient('http://127.0.0.1:8819', 'small');
  await dead.ready;
  dead.dispatch('Start');
  let deadStatus: LoadStatus = 'Idle';
  for (let i = 0; i < 500 && short(deadStatus) !== 'Failed'; i++) { await sleep(10); deadStatus = (await dead.snapshot()).state.status; }
  check(short(deadStatus) === 'Failed', 'server-down-is-view-state', short(deadStatus));

  const before = events;
  const cycles = 100;
  const frameMs = 16; // One update per frame, so the DOM really changes for each one.
  for (let round = 1; round <= 2; round++) {
    const stop = stallMonitor();
    const t1 = performance.now();
    for (let i = 0; i < cycles; i++) {
      v = version;
      core.dispatch(removeDune);
      await until(() => version >= v + 1);
      await sleep(frameMs);
      core.dispatch('Refresh');
      await until(() => version >= v + 3 && view.home.status === 'Fresh');
      await sleep(frameMs);
    }
    const perCycle = (performance.now() - t1) / cycles;
    console.log(`STALL rust round ${round}: ${stop()}; ${perCycle.toFixed(1)} ms per cycle`);
    const loading: HomeState = { ...snapB, status: 'Loading', banner: null };
    const stopCtl = stallMonitor();
    for (let i = 0; i < cycles; i++) {
      for (const s of [snapB, loading, snapA]) { show(s); await sleep(frameMs); }
    }
    console.log(`STALL control round ${round} (same redraws, no Rust): ${stopCtl()}`);
    show((await core.snapshot()).state);
  }
  check(events - before >= cycles * 3, 'callback-stream', `${events - before} events in the rust rounds`);

  const big = new CoreClient(origin, 'big');
  await big.ready;
  big.dispatch('Start');
  for (;;) { const s = await big.snapshot(); if (s.state.status === 'Fresh') break; await sleep(5); }
  for (const [name, c] of [['small', core], ['big', big]] as const) {
    const times: number[] = [];
    let last = await c.snapshot();
    for (let i = 0; i < 500; i++) { const t = performance.now(); last = await c.snapshot(); times.push(performance.now() - t); }
    times.sort((a, b) => a - b);
    const cards = last.state.rails.reduce((n, r) => n + r.items.length, 0);
    const mean = times.reduce((a, b) => a + b, 0) / 500;
    console.log(`SNAPSHOT ${name} ${cards} cards, json ${new TextEncoder().encode(last.json).length} bytes: mean ${mean.toFixed(3)} ms, p99 ${times[494].toFixed(3)} ms, worst ${times[499].toFixed(3)} ms`);
  }

  renderLog('Z');
  setView('footer', `view-state digest ${digest} · Solid in Chromium`);
  (window as any).__viewState = (await core.snapshot()).json;
  console.log(`SPIKE-DONE failed=${failed} total=${total}`);
}

function Card(props: { card: CardModel }) {
  return (
    <button
      class="card" aria-label={props.card.a11y}
      onClick={() => core.dispatch(props.card.primary)}
      onFocus={() => console.log(`FOCUS ${props.card.item_id}`)}
    >
      <div class="tile" style={{ background: props.card.art_color }}>
        <small>{props.card.badges.join(' · ')}</small>
        <b>{props.card.title}</b>
      </div>
      <Show when={props.card.progress} fallback={<span class="meta">{props.card.subtitle} · {props.card.primary_label}</span>}>
        {(p) => (
          <>
            <div class="bar"><i style={{ width: `${p().percent}%` }} /></div>
            <span class="meta">{p().label} · {props.card.primary_label}</span>
          </>
        )}
      </Show>
    </button>
  );
}

function Home() {
  return (
    <main>
      <header><h1>Home</h1><span>{view.home.profile?.name}</span></header>
      <Show when={view.home.banner}><p class="banner">{view.home.banner}</p></Show>
      <Show when={typeof view.home.status !== 'string'}><p>{(view.home.status as any).Failed?.text}</p></Show>
      <For each={view.home.rails}>
        {(rail) => (
          <section>
            <h2>{rail.title}</h2>
            <div class="row"><For each={rail.items}>{(c) => <Card card={c} />}</For></div>
          </section>
        )}
      </For>
      <footer>{view.footer}</footer>
    </main>
  );
}

const style = document.createElement('style');
style.textContent = `
  :root { color-scheme: dark; font-family: system-ui, sans-serif; }
  body { margin: 0; background: #111; color: #eee; }
  main { padding: 54px 96px; }
  header { display: flex; justify-content: space-between; align-items: center; }
  h1 { font-size: 56px; margin: 0; } header span { font-size: 30px; }
  h2 { font-size: 36px; margin: 40px 0 16px; }
  .banner { color: #ffa726; font-size: 30px; }
  .row { display: flex; gap: 32px; overflow-x: auto; padding: 12px; }
  .card { all: unset; width: 392px; flex: none; cursor: pointer; border-radius: 12px; }
  .card:focus .tile { outline: 4px solid #fff; outline-offset: 2px; }
  .tile { height: 220px; border-radius: 12px; padding: 16px; box-sizing: border-box; display: flex; flex-direction: column; justify-content: flex-end; color: #fff; }
  .tile small { font-size: 20px; opacity: .85; } .tile b { font-size: 30px; }
  .bar { height: 6px; background: #444; margin-top: 8px; } .bar i { display: block; height: 100%; background: #fff; }
  .meta { display: block; margin-top: 8px; font-size: 22px; color: #bbb; }
  footer { margin-top: 32px; color: #888; font-size: 22px; }
`;
document.head.append(style);
render(() => <Home />, document.getElementById('root')!);
run();
