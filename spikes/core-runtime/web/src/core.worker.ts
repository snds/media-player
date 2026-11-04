// The core lives here, off the UI thread (core/01 §5.2 option b).
import init, { WasmCore } from './pkg/core_runtime.js';

let core: WasmCore | undefined;
const post = (m: unknown) => (self as unknown as Worker).postMessage(m);

self.onmessage = async (e: MessageEvent) => {
  const m = e.data;
  if (m.kind === 'init') {
    const t0 = performance.now();
    await init();
    const wasmMs = performance.now() - t0;
    core = new WasmCore(m.server, m.scenario);
    core.subscribe((version: number) => post({ kind: 'changed', version }));
    post({ kind: 'ready', wasmMs });
  } else if (m.kind === 'dispatch') {
    core!.dispatch(m.action);
  } else if (m.kind === 'snapshot') {
    post({ kind: 'snapshot', id: m.id, version: core!.version(), json: core!.snapshot_json(), digest: core!.snapshot_digest() });
  }
};
