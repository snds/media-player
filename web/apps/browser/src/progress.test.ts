import { describe, expect, it } from 'vitest';
import { manualTime } from './fake-session';
import { backoffMs, FIRST_BACKOFF_MS, MAX_BACKOFF_MS, ProgressReporter, REPORT_EVERY_MS, REQUEST_LIMIT_MS, watchPlayback, type ProgressOptions } from './progress';

const ORIGIN = 'http://127.0.0.1:8096';
const PATH = '/api/v1/playback/sessions/ses_1/progress';

interface Sent {
  url: string;
  method: string | undefined;
  body: { position_ms: number; state: string };
  keepalive: boolean;
  signal: AbortSignal | undefined;
  answer(status: number): Promise<void>;
  fail(): Promise<void>;
}

/** A fetch that holds each request until the test answers it. */
function heldFetch() {
  const sent: Sent[] = [];
  const fetch = (url: string, init: RequestInit) =>
    new Promise<Response>((resolve, reject) => {
      init.signal?.addEventListener('abort', () => reject(new DOMException('aborted', 'AbortError')));
      sent.push({
        url,
        method: init.method,
        body: JSON.parse(init.body as string),
        keepalive: init.keepalive === true,
        signal: init.signal ?? undefined,
        answer: async (status) => {
          resolve(new Response(null, { status }));
          await settle();
        },
        fail: async () => {
          reject(new TypeError('network down'));
          await settle();
        },
      });
    });
  return { sent, fetch };
}

/** Lets the reporter's promise chains run. */
async function settle() {
  for (let i = 0; i < 10; i++) await Promise.resolve();
}

function setup(extra: Partial<ProgressOptions> = {}) {
  const time = manualTime();
  const net = heldFetch();
  const reporter = new ProgressReporter({ sessionId: 'ses_1', origin: ORIGIN, fetch: net.fetch, now: time.now, setTimer: time.setTimer, ...extra });
  const bodies = () => net.sent.map((s) => s.body);
  return { time, net, reporter, bodies };
}

describe('the rules, as the core keeps them', () => {
  it('backs off 5 s, doubling to 5 minutes', () => {
    expect([1, 2, 3, 4, 5, 6, 7, 50].map(backoffMs)).toEqual([5_000, 10_000, 20_000, 40_000, 80_000, 160_000, 300_000, 300_000]);
    expect(FIRST_BACKOFF_MS).toBe(5_000);
    expect(MAX_BACKOFF_MS).toBe(300_000);
    expect(REPORT_EVERY_MS).toBe(10_000);
  });
});

describe('ProgressReporter', () => {
  it('sends PUT to the session with position_ms and state', async () => {
    const { net, reporter } = setup();
    reporter.report('playing', 1234.4);
    expect(net.sent).toHaveLength(1);
    expect(net.sent[0]).toMatchObject({ url: ORIGIN + PATH, method: 'PUT', body: { position_ms: 1234, state: 'playing' }, keepalive: false });
  });

  it('a new position on its own goes at most every 10 s', async () => {
    const { time, net, reporter, bodies } = setup();
    reporter.report('playing', 0);
    await net.sent[0]!.answer(204);
    for (let t = 1; t <= 9; t++) {
      time.advance(1_000);
      reporter.report('playing', t * 1_000);
    }
    expect(net.sent).toHaveLength(1);
    time.advance(1_000);
    reporter.report('playing', 10_000);
    expect(bodies()).toEqual([
      { position_ms: 0, state: 'playing' },
      { position_ms: 10_000, state: 'playing' },
    ]);
  });

  it('the same position says nothing, however long it has been', async () => {
    const { time, net, reporter } = setup();
    reporter.report('paused', 5_000);
    await net.sent[0]!.answer(204);
    time.advance(60_000);
    reporter.report('paused', 5_000);
    expect(net.sent).toHaveLength(1);
  });

  it('a change of state goes at once, whatever the cadence', async () => {
    const { time, net, reporter, bodies } = setup();
    reporter.report('playing', 0);
    await net.sent[0]!.answer(204);
    time.advance(1_000);
    reporter.report('paused', 1_000);
    await net.sent[1]!.answer(204);
    time.advance(100);
    reporter.report('playing', 1_000);
    await net.sent[2]!.answer(204);
    reporter.report('buffering', 1_000);
    expect(bodies().map((b) => b.state)).toEqual(['playing', 'paused', 'playing', 'buffering']);
  });

  it('one request at a time, and only the latest of those made meanwhile is sent', async () => {
    const { time, net, reporter, bodies } = setup();
    reporter.report('playing', 0);
    reporter.report('paused', 500);
    reporter.report('playing', 600);
    reporter.report('buffering', 700);
    expect(net.sent).toHaveLength(1);
    expect(reporter.plan.superseded).toBe(2);
    time.advance(100);
    await net.sent[0]!.answer(204);
    expect(bodies()).toEqual([
      { position_ms: 0, state: 'playing' },
      { position_ms: 700, state: 'buffering' },
    ]);
  });

  it('a failure waits 5 s, then 10, then 20, and sends the latest; a success starts again from nothing', async () => {
    const { time, net, reporter, bodies } = setup();
    reporter.report('playing', 0);
    await net.sent[0]!.fail();
    // Nothing is sent before the wait is over, even a change of state.
    reporter.report('paused', 100);
    time.advance(4_999);
    expect(net.sent).toHaveLength(1);
    time.advance(1);
    expect(net.sent).toHaveLength(2);
    expect(net.sent[1]!.body).toEqual({ position_ms: 100, state: 'paused' });
    await net.sent[1]!.answer(500);
    time.advance(9_999);
    expect(net.sent).toHaveLength(2);
    time.advance(1);
    // The same one again: nothing newer was made.
    expect(net.sent[2]!.body).toEqual({ position_ms: 100, state: 'paused' });
    await net.sent[2]!.fail();
    time.advance(19_999);
    expect(net.sent).toHaveLength(3);
    time.advance(1);
    await net.sent[3]!.answer(204);
    // Success: the next failure waits 5 s again.
    reporter.report('playing', 200);
    await net.sent[4]!.fail();
    time.advance(5_000);
    expect(net.sent).toHaveLength(6);
    expect(bodies().at(-1)).toEqual({ position_ms: 200, state: 'playing' });
  });

  it('a request that hangs counts as a failure after 5 s', async () => {
    const { time, net, reporter } = setup();
    reporter.report('playing', 0);
    expect(net.sent[0]!.signal?.aborted).toBe(false);
    time.advance(REQUEST_LIMIT_MS);
    await settle();
    expect(net.sent[0]!.signal?.aborted).toBe(true);
    // Then it waits like any failure.
    time.advance(FIRST_BACKOFF_MS - 1);
    expect(net.sent).toHaveLength(1);
    time.advance(1);
    expect(net.sent).toHaveLength(2);
  });

  it('a 404 stops every report to that session', async () => {
    const { time, net, reporter } = setup();
    reporter.report('playing', 0);
    reporter.report('paused', 100);
    await net.sent[0]!.answer(404);
    // The one waiting is dropped too.
    expect(net.sent).toHaveLength(1);
    time.advance(60_000);
    reporter.report('playing', 200);
    reporter.pageHide(300);
    await reporter.finish(400);
    expect(net.sent).toHaveLength(1);
    expect(time.pending()).toEqual([]);
  });

  it('never sends without a session id', async () => {
    for (const sessionId of [undefined, '']) {
      const { net, reporter } = setup({ sessionId });
      reporter.report('playing', 0);
      reporter.pageHide(10);
      await reporter.finish(10);
      expect(net.sent).toHaveLength(0);
    }
  });

  it('offline, reports are dropped, not queued', async () => {
    let online = false;
    const { time, net, reporter, bodies } = setup({ online: () => online });
    reporter.report('playing', 0);
    reporter.report('paused', 100);
    reporter.pageHide(100);
    expect(net.sent).toHaveLength(0);
    online = true;
    time.advance(1_000);
    reporter.report('playing', 1_000);
    expect(bodies()).toEqual([{ position_ms: 1_000, state: 'playing' }]);
  });

  it('on stop, the last position goes once as paused, even with the same state and within 10 s', async () => {
    const { time, net, reporter, bodies } = setup();
    reporter.report('paused', 3_000);
    await net.sent[0]!.answer(204);
    time.advance(1_000);
    const finished = reporter.finish(3_000);
    expect(bodies()).toEqual([
      { position_ms: 3_000, state: 'paused' },
      { position_ms: 3_000, state: 'paused' },
    ]);
    let done = false;
    void finished.then(() => (done = true));
    await settle();
    expect(done).toBe(false);
    await net.sent[1]!.answer(204);
    expect(done).toBe(true);
    // Nothing after it.
    reporter.report('playing', 4_000);
    expect(net.sent).toHaveLength(2);
  });

  it('on stop, the last report waits for the one on its way, then goes at once even after a failure', async () => {
    const { net, reporter, bodies, time } = setup();
    reporter.report('playing', 0);
    const finished = reporter.finish(2_500);
    expect(net.sent).toHaveLength(1);
    await net.sent[0]!.fail();
    // No 5 s wait: the session is about to end.
    expect(bodies()).toEqual([
      { position_ms: 0, state: 'playing' },
      { position_ms: 2_500, state: 'paused' },
    ]);
    // One try: a failure ends it, with nothing waiting.
    await net.sent[1]!.fail();
    await finished;
    time.advance(MAX_BACKOFF_MS);
    expect(net.sent).toHaveLength(2);
  });

  it('on page hide, the last position goes as paused with keepalive, abandoning the one on its way', async () => {
    const { time, net, reporter } = setup();
    reporter.report('playing', 0);
    time.advance(2_000);
    reporter.pageHide(2_000);
    expect(net.sent[0]!.signal?.aborted).toBe(true);
    expect(net.sent).toHaveLength(2);
    expect(net.sent[1]).toMatchObject({ body: { position_ms: 2_000, state: 'paused' }, keepalive: true });
    // A keepalive request is left to outlive the page: no limit of its own.
    expect(net.sent[1]!.signal).toBeUndefined();
    await settle();
    await net.sent[1]!.answer(204);
    // The page came back (back-forward cache): playing goes at once.
    reporter.report('playing', 2_000);
    expect(net.sent[2]!.body).toEqual({ position_ms: 2_000, state: 'playing' });
  });

  it('on page hide, the wait after a failure is skipped', async () => {
    const { net, reporter } = setup();
    reporter.report('playing', 0);
    await net.sent[0]!.fail();
    reporter.pageHide(700);
    expect(net.sent[1]).toMatchObject({ body: { position_ms: 700, state: 'paused' }, keepalive: true });
  });

  it('a clock that goes back counts as time enough', async () => {
    let now = 50_000;
    const time = manualTime();
    const net = heldFetch();
    const reporter = new ProgressReporter({ sessionId: 'ses_1', origin: ORIGIN, fetch: net.fetch, now: () => now, setTimer: time.setTimer });
    reporter.report('playing', 0);
    await net.sent[0]!.answer(204);
    now = 40_000;
    reporter.report('playing', 1_000);
    expect(net.sent).toHaveLength(2);
  });
});

/** A stand-in video element: events, a clock and paused. */
function fakeVideo() {
  const target = new EventTarget() as EventTarget & { currentTime: number; paused: boolean };
  target.currentTime = 0;
  target.paused = true;
  return target;
}

describe('watchPlayback', () => {
  function watched() {
    const s = setup();
    const video = fakeVideo();
    const page = new EventTarget();
    const stop = watchPlayback(video as unknown as HTMLVideoElement, s.reporter, page as unknown as Window);
    const fire = async (name: string, seconds?: number) => {
      if (seconds !== undefined) video.currentTime = seconds;
      video.dispatchEvent(new Event(name));
      await settle();
    };
    const answerAll = async () => {
      for (const sent of s.net.sent) await sent.answer(204);
    };
    return { ...s, video, page, stop, fire, answerAll };
  }

  it('says nothing about positions before the first change of state', async () => {
    const { net, fire } = watched();
    await fire('timeupdate', 0);
    await fire('seeked', 3);
    expect(net.sent).toHaveLength(0);
  });

  it('maps the element events to playing, paused and buffering, positions to the cadence', async () => {
    const { time, video, fire, bodies, answerAll } = watched();
    video.paused = false;
    await fire('playing', 0);
    await answerAll();
    time.advance(4_000);
    await fire('timeupdate', 4);
    time.advance(6_000);
    await fire('timeupdate', 10);
    await answerAll();
    video.paused = true;
    await fire('pause', 10.5);
    await answerAll();
    video.paused = false;
    await fire('playing', 10.5);
    await answerAll();
    await fire('waiting', 11);
    await answerAll();
    await fire('playing', 11);
    await answerAll();
    await fire('stalled', 12);
    await answerAll();
    expect(bodies()).toEqual([
      { position_ms: 0, state: 'playing' },
      { position_ms: 10_000, state: 'playing' },
      { position_ms: 10_500, state: 'paused' },
      { position_ms: 10_500, state: 'playing' },
      { position_ms: 11_000, state: 'buffering' },
      { position_ms: 11_000, state: 'playing' },
      { position_ms: 12_000, state: 'buffering' },
    ]);
  });

  it('a stall that the picture plays through turns back to playing when the position moves', async () => {
    const { video, fire, bodies, answerAll } = watched();
    video.paused = false;
    await fire('playing', 1);
    await answerAll();
    await fire('stalled', 2);
    await answerAll();
    await fire('timeupdate', 2);
    await fire('timeupdate', 2.25);
    await answerAll();
    expect(bodies().map((b) => b.state)).toEqual(['playing', 'buffering', 'playing']);
  });

  it('a seek reports the new position at the cadence, in the same state', async () => {
    const { time, fire, bodies, answerAll } = watched();
    await fire('pause', 1);
    await answerAll();
    await fire('seeked', 30);
    time.advance(REPORT_EVERY_MS);
    await fire('seeked', 40);
    await answerAll();
    expect(bodies()).toEqual([
      { position_ms: 1_000, state: 'paused' },
      { position_ms: 40_000, state: 'paused' },
    ]);
  });

  it('the end goes as paused at the end, even right after the pause before it', async () => {
    const { fire, bodies, answerAll, video } = watched();
    video.paused = false;
    await fire('playing', 0);
    await answerAll();
    video.paused = true;
    await fire('pause', 6);
    await answerAll();
    await fire('ended', 6.001);
    expect(bodies().at(-1)).toEqual({ position_ms: 6_001, state: 'paused' });
  });

  it('page hide sends the last position with keepalive', async () => {
    const { page, video, net, fire, answerAll } = watched();
    video.paused = false;
    await fire('playing', 0);
    await answerAll();
    video.currentTime = 3.2;
    page.dispatchEvent(new Event('pagehide'));
    expect(net.sent.at(-1)).toMatchObject({ body: { position_ms: 3_200, state: 'paused' }, keepalive: true });
  });

  it('after stop, no event reaches the reporter', async () => {
    const { stop, page, net, fire } = watched();
    stop();
    await fire('playing', 0);
    page.dispatchEvent(new Event('pagehide'));
    expect(net.sent).toHaveLength(0);
  });

  it('a reporter that throws never reaches the player', async () => {
    const video = fakeVideo();
    const broken = { report: () => { throw new Error('boom'); }, pageHide: () => { throw new Error('boom'); } } as unknown as ProgressReporter;
    const page = new EventTarget();
    watchPlayback(video as unknown as HTMLVideoElement, broken, page as unknown as Window);
    const errors: unknown[] = [];
    const onError = (e: ErrorEvent) => errors.push(e.error);
    window.addEventListener('error', onError);
    video.dispatchEvent(new Event('playing'));
    page.dispatchEvent(new Event('pagehide'));
    window.removeEventListener('error', onError);
    expect(errors).toEqual([]);
  });
});
