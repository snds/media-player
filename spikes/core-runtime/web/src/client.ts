// CoreClient: the one thing the Solid app knows about the core (core/01 §5.3 rule 2).
import type { Action, HomeState, Snapshot } from './types';

export class CoreClient {
  private worker = new Worker(new URL('./core.worker.ts', import.meta.url), { type: 'module' });
  private pending = new Map<number, (s: Snapshot) => void>();
  private nextId = 1;
  onChanged: (version: number) => void = () => {};
  wasmMs = 0;
  ready: Promise<void>;

  constructor(server: string, scenario: string) {
    this.ready = new Promise((resolve) => {
      this.worker.onmessage = (e) => {
        const m = e.data;
        if (m.kind === 'ready') { this.wasmMs = m.wasmMs; resolve(); }
        else if (m.kind === 'changed') this.onChanged(m.version);
        else if (m.kind === 'snapshot') {
          const state = JSON.parse(m.json) as HomeState;
          this.pending.get(m.id)!({ version: m.version, state, digest: m.digest, json: m.json });
          this.pending.delete(m.id);
        }
      };
    });
    this.worker.postMessage({ kind: 'init', server, scenario });
  }
  // A string, not the object: a Solid store value is a proxy, and postMessage can't clone a proxy.
  dispatch(action: Action) { this.worker.postMessage({ kind: 'dispatch', action: JSON.stringify(action) }); }
  snapshot(): Promise<Snapshot> {
    return new Promise((resolve) => {
      const id = this.nextId++;
      this.pending.set(id, resolve);
      this.worker.postMessage({ kind: 'snapshot', id });
    });
  }
}
