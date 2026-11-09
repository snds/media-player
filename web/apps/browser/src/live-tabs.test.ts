import { describe, expect, it } from 'vitest';
import { fakeBroadcastBus } from './fake-live';
import { fakeLocks } from './fake-session';
import type { LiveEvent } from './live-events';
import { lockName, LiveTabs, type LiveMessage } from './live-tabs';
import type { LocksLike } from './session';

const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
const event: LiveEvent = { type: 'watch_state.changed', profileId: 'prf_1', byDeviceId: 'dev_9' };

/** A "tab": its LiveTabs, what it heard, and whether and how it led. */
function tab(locks: LocksLike | undefined, bus: ReturnType<typeof fakeBroadcastBus> | undefined, deviceId = 'dev_1') {
  const heard: LiveMessage[] = [];
  const leads: boolean[] = [];
  let stops = 0;
  let say: ((m: LiveMessage) => void) | undefined;
  const tabs = new LiveTabs({
    deviceId,
    locks,
    broadcast: bus?.channel(),
    lead: (s, takingOver) => {
      say = s;
      leads.push(takingOver);
      return { stop: () => stops++ };
    },
    onMessage: (m) => heard.push(m),
  });
  tabs.start();
  return { tabs, heard, leads, stops: () => stops, say: (m: LiveMessage) => say!(m) };
}

describe('LiveTabs: one connection per device across tabs', () => {
  it('only the first tab leads; what it hears reaches every tab of the device, once each', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus);
    const b = tab(locks, bus);
    const c = tab(locks, bus);
    await settle();
    expect([a.leads, b.leads, c.leads]).toEqual([[false], [], []]);
    expect(a.tabs.isLeader).toBe(true);
    expect(locks.held.has(lockName('dev_1'))).toBe(true);
    a.say({ kind: 'event', event });
    a.say({ kind: 'resync' });
    await settle();
    for (const t of [a, b, c]) expect(t.heard).toEqual([{ kind: 'event', event }, { kind: 'resync' }]);
  });

  it('when the leader leaves, the next tab takes over at once, says it is taking over, and leads for the rest', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus);
    const b = tab(locks, bus);
    const c = tab(locks, bus);
    await settle();
    a.tabs.stop();
    await settle();
    expect(a.stops()).toBe(1);
    expect([b.leads, c.leads]).toEqual([[true], []]);
    b.say({ kind: 'event', event });
    await settle();
    expect(a.heard).toEqual([]);
    expect(c.heard).toEqual([{ kind: 'event', event }]);
    expect(b.heard).toEqual([{ kind: 'event', event }]);
    b.tabs.stop();
    await settle();
    expect(c.leads).toEqual([true]);
  });

  it('a tab that leaves while waiting never leads', async () => {
    const locks = fakeLocks();
    const a = tab(locks, undefined);
    const b = tab(locks, undefined);
    await settle();
    b.tabs.stop();
    a.tabs.stop();
    await settle();
    expect(b.leads).toEqual([]);
    expect(locks.held.size).toBe(0);
  });

  it('tabs on different devices (another profile) each lead, and never hear each other', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus, 'dev_1');
    const b = tab(locks, bus, 'dev_2');
    // A second tab on dev_2, waiting behind b: it hears b, never a.
    const b2 = tab(locks, bus, 'dev_2');
    await settle();
    expect([a.leads, b.leads, b2.leads]).toEqual([[false], [false], []]);
    a.say({ kind: 'signed-out' });
    await settle();
    expect(b.heard).toEqual([]);
    expect(b2.heard).toEqual([]);
    b.say({ kind: 'resync' });
    await settle();
    expect(b2.heard).toEqual([{ kind: 'resync' }]);
    expect(a.heard).toEqual([{ kind: 'signed-out' }]);
  });

  it('ignores a broadcast that is not one of its own messages', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus);
    await settle();
    const stranger = bus.channel();
    stranger.postMessage('hello');
    stranger.postMessage({ device: 42, message: {} });
    stranger.postMessage({ device: 'dev_1' });
    await settle();
    expect(a.heard).toEqual([]);
  });

  it("tell() reaches every other tab of the device, leader included, and never another device's", async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus);
    const b = tab(locks, bus);
    const c = tab(locks, bus);
    const other = tab(locks, bus, 'dev_2');
    await settle();
    expect(a.tabs.isLeader).toBe(true);
    const saved: LiveEvent = { type: 'profile.settings_changed', profileId: 'prf_1', byDeviceId: 'dev_1' };
    b.tabs.tell(saved);
    await settle();
    expect(a.heard).toEqual([{ kind: 'event', event: saved }]);
    expect(c.heard).toEqual([{ kind: 'event', event: saved }]);
    // Not to itself, and not to another device's tabs.
    expect(b.heard).toEqual([]);
    expect(other.heard).toEqual([]);
    // A tab may only pass on an event: it can't sign the leader out.
    bus.channel().postMessage({ device: 'dev_1', message: { kind: 'signed-out' }, fromTab: true });
    await settle();
    expect(a.heard).toHaveLength(1);
  });

  it('a leader does not take a broadcast as news: only what its own connection hears', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus);
    await settle();
    bus.channel().postMessage({ device: 'dev_1', message: { kind: 'signed-out' } });
    await settle();
    expect(a.heard).toEqual([]);
  });

  it('without Web Locks, every tab leads on its own', async () => {
    const a = tab(undefined, undefined);
    const b = tab(undefined, undefined);
    await settle();
    expect([a.leads, b.leads]).toEqual([[false], [false]]);
  });

  it('stop() closes its BroadcastChannel and nothing more is heard', async () => {
    const locks = fakeLocks();
    const bus = fakeBroadcastBus();
    const a = tab(locks, bus);
    const b = tab(locks, bus);
    await settle();
    expect(bus.size).toBe(2);
    b.tabs.stop();
    expect(bus.size).toBe(1);
    a.say({ kind: 'event', event });
    await settle();
    expect(b.heard).toEqual([]);
  });
});
