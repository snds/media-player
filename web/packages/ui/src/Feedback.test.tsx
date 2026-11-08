import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { Meter, ProgressBar, Status } from './Feedback';
import { axeViolations } from './test-axe';

afterEach(cleanup);

describe('WEB-018: ProgressBar and Meter', () => {
  it('pass axe, named by a label or by another element', async () => {
    render(() => (
      <main>
        <h2 id="space">Segment space</h2>
        <ProgressBar label="How far into The Film" value={30} max={120} />
        <ProgressBar label="Scanning" />
        <Meter label="Processor use" value={61.5} />
        <Meter labelledBy="space" value={4} />
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('say their values to screen readers through the native elements', () => {
    render(() => (
      <>
        <h2 id="space">Segment space</h2>
        <ProgressBar label="How far into The Film" value={30} max={120} />
        <Meter labelledBy="space" value={4} />
      </>
    ));
    const bar = screen.getByRole('progressbar', { name: 'How far into The Film' }) as HTMLProgressElement;
    expect(bar.value).toBe(30);
    expect(bar.max).toBe(120);
    const meter = screen.getByRole('meter', { name: 'Segment space' }) as HTMLMeterElement;
    expect(meter.value).toBe(4);
    expect(meter.min).toBe(0);
    expect(meter.max).toBe(100);
  });

  it('are never in the tab order: they show, and nothing presses them', async () => {
    const user = userEvent.setup();
    render(() => (
      <>
        <ProgressBar label="Film" value={1} />
        <Meter label="Use" value={1} />
        <button type="button">After</button>
      </>
    ));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'After' }));
  });
});

describe('WEB-018: Status', () => {
  it('passes axe, drawn or read only', async () => {
    render(() => (
      <main>
        <Status>Reading the list…</Status>
        <Status visuallyHidden id="said">
          Films, 12 results.
        </Status>
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('is a polite live region that stays on the page while its words change', () => {
    const [words, setWords] = createSignal('');
    render(() => <Status>{words()}</Status>);
    const line = screen.getByRole('status');
    // role="status" is polite and read whole: a screen reader waits for a pause, then says all of it.
    expect(line.getAttribute('aria-live')).toBeNull();
    setWords('Adding the library…');
    expect(screen.getByRole('status')).toBe(line);
    expect(line.textContent).toBe('Adding the library…');
  });

  it('can be read by screen readers only', () => {
    render(() => <Status visuallyHidden>Films, 12 results.</Status>);
    expect(screen.getByRole('status').classList.contains('ui-visually-hidden')).toBe(true);
  });
});
