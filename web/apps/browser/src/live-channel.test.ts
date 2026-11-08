import { describe, expect, it } from 'vitest';
import { closing, fakeSockets, ready, watchChanged } from './fake-live';
import { manualTime } from './fake-session';
import {
  afterClose,
  BACKOFF_CAP_MS,
  backoffDelay,
  ChannelRefused,
  EventChannel,
  REPLACED_BASE_MS,
  REPLACED_CAP_MS,
  SETTLED_MS,
  type ChannelOptions,
} from './live-channel';
import type { LiveEvent } from './live-events';

/** Lets the ticket's promise settle. */
const settle = () => new Promise((resolve) => setTimeout(resolve, 0));

function setup(over: Partial<ChannelOptions> = {}, random = () => 0) {
  const time = manualTime();
  const sockets = fakeSockets();
  const events: LiveEvent[] = [];
  let tickets = 0;
  let signedOut = 0;
  let resyncs = 0;
  const channel = new EventChannel({
    ticketUrl: async () => `ws://server/api/v1/events?ticket=mpe_${++tickets}`,
    open: sockets.open,
    onEvent: (e) => events.push(e),
    onSignedOut: () => signedOut++,
    onResync: () => resyncs++,
    setTimer: time.setTimer,
    now: time.now,
    random,
    ...over,
  });
  return { channel, time, sockets, events, tickets: () => tickets, signedOut: () => signedOut, resyncs: () => resyncs };
}

describe('backoffDelay', () => {
  it('doubles from 1 s, with up to half again at random, and never passes 30 s', () => {
    expect([0, 1, 2, 3, 4].map((n) => backoffDelay(n, () => 0))).toEqual([500, 1000, 2000, 4000, 8000]);
    expect([0, 1, 2, 3, 4].map((n) => backoffDelay(n, () => 0.999999))).toEqual([1000, 2000, 4000, 8000, 16000]);
    for (const attempt of [5, 6, 10, 50, 10_000]) {
      expect(backoffDelay(attempt, () => 0.999999)).toBeLessThanOrEqual(BACKOFF_CAP_MS);
      expect(backoffDelay(attempt, () => 0)).toBe(BACKOFF_CAP_MS / 2);
    }
  });

  it('spreads browsers out: different random numbers give different waits', () => {
    const waits = new Set([0.1, 0.3, 0.5, 0.7, 0.9].map((r) => backoffDelay(3, () => r)));
    expect(waits.size).toBe(5);
  });
});

describe('afterClose', () => {
  it('stops for good on 4001 or a signed_out goodbye, waits long on 4002, and retries anything else', () => {
    expect(afterClose(4001, undefined)).toBe('signed-out');
    expect(afterClose(1006, 'signed_out')).toBe('signed-out');
    expect(afterClose(4002, undefined)).toBe('replaced');
    expect(afterClose(1006, 'replaced')).toBe('replaced');
    for (const code of [1000, 1001, 1006, 1011, 4003, 4004, 4999]) expect(afterClose(code, undefined)).toBe('retry');
  });
});

describe('EventChannel', () => {
  it('opens with a fresh ticket, passes events on, and keeps the connection messages to itself', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    expect(t.sockets.opened.map((s) => s.url)).toEqual(['ws://server/api/v1/events?ticket=mpe_1']);
    t.sockets.last().send(ready());
    expect(t.channel.state).toBe('open');
    t.sockets.last().send(watchChanged());
    t.sockets.last().send('not json');
    t.sockets.last().send({ type: 'something.new', version: 1, id: 'x', occurred_at_ms: 1, data: {} });
    expect(t.events).toEqual([{ type: 'watch_state.changed', profileId: 'prf_1', byDeviceId: 'dev_2' }]);
    // The first connection fetches nothing again: the screens were just read.
    expect(t.resyncs()).toBe(0);
  });

  it('after a drop, opens again with a new ticket after a growing wait, and fetches the screens again once connected', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    t.sockets.last().send(ready());
    t.sockets.last().drop();
    expect(t.channel.state).toBe('waiting');
    expect(t.time.pending()).toEqual([500]);
    t.time.advance(499);
    await settle();
    expect(t.tickets()).toBe(1);
    t.time.advance(1);
    await settle();
    expect(t.tickets()).toBe(2);
    // It fails again before connecting: the wait doubles.
    t.sockets.last().drop();
    expect(t.time.pending()).toEqual([1000]);
    t.time.advance(1000);
    await settle();
    t.sockets.last().drop();
    expect(t.time.pending()).toEqual([2000]);
    t.time.advance(2000);
    await settle();
    expect(t.tickets()).toBe(4);
    // Connected: the screens are fetched again, and the count starts over.
    t.sockets.last().send(ready());
    expect(t.resyncs()).toBe(1);
    t.sockets.last().closeWith(4004);
    expect(t.time.pending()).toEqual([500]);
  });

  it('keeps waiting no longer than 30 s however many times it fails', async () => {
    const t = setup({}, () => 0.999999);
    t.channel.start();
    await settle();
    for (let i = 0; i < 12; i++) {
      t.sockets.last().drop();
      const [wait] = t.time.pending();
      expect(wait).toBeLessThanOrEqual(BACKOFF_CAP_MS);
      t.time.advance(wait!);
      await settle();
    }
    expect(t.time.pending()).toEqual([]);
    t.sockets.last().drop();
    expect(t.time.pending()).toEqual([BACKOFF_CAP_MS]);
  });

  it('never opens again after 4001: the device was signed out', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    t.sockets.last().send(ready());
    t.sockets.last().closeWith(4001);
    expect(t.signedOut()).toBe(1);
    expect(t.channel.state).toBe('stopped');
    expect(t.time.pending()).toEqual([]);
    t.time.advance(60 * 60_000);
    t.channel.wake();
    t.channel.start();
    await settle();
    expect(t.tickets()).toBe(1);
    expect(t.sockets.opened).toHaveLength(1);
  });

  it('treats a signed_out goodbye followed by a dropped close as signed out too', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    t.sockets.last().send(ready());
    t.sockets.last().send(closing('signed_out'));
    t.sockets.last().drop();
    expect(t.signedOut()).toBe(1);
    expect(t.time.pending()).toEqual([]);
  });

  it('after 4002 (replaced) waits at least a minute, then longer each time, up to ten minutes', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    t.sockets.last().send(ready());
    t.sockets.last().closeWith(4002);
    expect(t.signedOut()).toBe(0);
    expect(t.time.pending()).toEqual([REPLACED_BASE_MS]);
    t.time.advance(BACKOFF_CAP_MS);
    await settle();
    expect(t.tickets()).toBe(1);
    t.time.advance(REPLACED_BASE_MS - BACKOFF_CAP_MS);
    await settle();
    expect(t.tickets()).toBe(2);
    t.sockets.last().send(ready());
    t.sockets.last().closeWith(4002);
    expect(t.time.pending()).toEqual([REPLACED_BASE_MS * 2]);
    for (let i = 0; i < 6; i++) {
      t.time.advance(t.time.pending()[0]!);
      await settle();
      t.sockets.last().closeWith(4002);
    }
    expect(t.time.pending()[0]).toBeLessThanOrEqual(REPLACED_CAP_MS);
    expect(t.time.pending()[0]).toBe(REPLACED_CAP_MS / 2);
  });

  it('starts the replaced wait over after a connection that stayed open a while', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    t.sockets.last().closeWith(4002);
    t.time.advance(t.time.pending()[0]!);
    await settle();
    t.sockets.last().closeWith(4002);
    expect(t.time.pending()).toEqual([REPLACED_BASE_MS * 2]);
    t.time.advance(REPLACED_BASE_MS * 2);
    await settle();
    t.sockets.last().send(ready());
    t.time.advance(SETTLED_MS);
    t.sockets.last().closeWith(4002);
    expect(t.time.pending()).toEqual([REPLACED_BASE_MS]);
  });

  it('tries again when the ticket fails, and stops when the server refuses this device the channel', async () => {
    let fail: Error | undefined = new TypeError('network');
    let asked = 0;
    const t = setup({
      ticketUrl: async () => {
        asked++;
        if (fail) throw fail;
        return 'ws://server/api/v1/events?ticket=mpe_x';
      },
    });
    t.channel.start();
    await settle();
    expect(t.time.pending()).toEqual([500]);
    fail = new ChannelRefused();
    t.time.advance(500);
    await settle();
    expect(asked).toBe(2);
    expect(t.channel.state).toBe('stopped');
    expect(t.time.pending()).toEqual([]);
    expect(t.sockets.opened).toHaveLength(0);
  });

  it('stop() closes the socket, and nothing more is reported or opened', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    const socket = t.sockets.last();
    socket.send(ready());
    t.channel.stop();
    expect(socket.closedByApp).toBe(1000);
    socket.send(watchChanged());
    socket.closeWith(4001);
    t.time.advance(60_000);
    await settle();
    expect(t.events).toEqual([]);
    expect(t.signedOut()).toBe(0);
    expect(t.tickets()).toBe(1);
  });

  it('stop() while the ticket is on its way opens nothing', async () => {
    const t = setup();
    t.channel.start();
    t.channel.stop();
    await settle();
    expect(t.sockets.opened).toHaveLength(0);
  });

  it('wake() stops a wait and connects at once', async () => {
    const t = setup();
    t.channel.start();
    await settle();
    t.sockets.last().drop();
    t.time.advance(500);
    await settle();
    t.sockets.last().drop();
    expect(t.time.pending()).toEqual([1000]);
    t.channel.wake();
    await settle();
    expect(t.tickets()).toBe(3);
    expect(t.time.pending()).toEqual([]);
  });

  it('says when it opens and closes, so a screen can stop or start reading on a timer', async () => {
    const said: boolean[] = [];
    const t = setup({ onOpenChange: (open) => said.push(open) });
    t.channel.start();
    await settle();
    // Not open until the server says it's ready.
    expect(said).toEqual([]);
    t.sockets.last().send(ready());
    expect(said).toEqual([true]);
    t.sockets.last().drop();
    expect(said).toEqual([true, false]);
    // A connection that fails before it's ready was never open: nothing more to say.
    t.time.advance(500);
    await settle();
    t.sockets.last().drop();
    expect(said).toEqual([true, false]);
    t.time.advance(1000);
    await settle();
    t.sockets.last().send(ready());
    expect(said).toEqual([true, false, true]);
  });

  it('with resyncFirst, fetches the screens again at the first connection too, for a tab taking over', async () => {
    const t = setup({ resyncFirst: true });
    t.channel.start();
    await settle();
    t.sockets.last().send(ready());
    expect(t.resyncs()).toBe(1);
  });
});
