import { cleanup, render, screen } from '@solidjs/testing-library';
import { afterEach, describe, expect, it } from 'vitest';
import { DetailsHeader } from './DetailsHeader';
import { axeViolations } from './test-axe';

afterEach(cleanup);

describe('WEB-019: DetailsHeader', () => {
  it('passes axe inside the section it names', async () => {
    render(() => (
      <main>
        <section aria-labelledby="d">
          <DetailsHeader headingId="d" title="The Quiet Hill" facts="1998 · PG · 1 h 52 min" summary="A hill, quietly." />
        </section>
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('makes the title the page heading, which names the section, then the facts and the summary in reading order', () => {
    render(() => (
      <section aria-labelledby="d">
        <DetailsHeader headingId="d" title="The Quiet Hill" facts="1998 · PG" summary="A hill, quietly." />
      </section>
    ));
    expect(screen.getByRole('heading', { level: 1, name: 'The Quiet Hill' })).toBeTruthy();
    expect(screen.getByRole('region', { name: 'The Quiet Hill' })).toBeTruthy();
    expect([...screen.getByRole('region').querySelectorAll('h1, p')].map((e) => e.textContent)).toEqual(['The Quiet Hill', '1998 · PG', 'A hill, quietly.']);
  });

  it('leaves out a facts line or summary with nothing to say, rather than an empty line', () => {
    render(() => <DetailsHeader headingId="d" title="Clip" facts="" summary={null} />);
    expect(document.querySelectorAll('p')).toHaveLength(0);
    cleanup();
    render(() => <DetailsHeader headingId="d" title="Clip" facts="  " summary="   " />);
    expect(document.querySelectorAll('p')).toHaveLength(0);
  });

  it('says "Untitled" for a blank title, so the page always has a heading', () => {
    render(() => <DetailsHeader headingId="d" title=" " />);
    expect(screen.getByRole('heading', { level: 1, name: 'Untitled' })).toBeTruthy();
  });

  it('keeps a very long title and summary whole', () => {
    const title = 'A Title That Keeps Going '.repeat(10).trim();
    const summary = 'Words. '.repeat(400).trim();
    render(() => <DetailsHeader headingId="d" title={title} summary={summary} />);
    expect(screen.getByRole('heading', { name: title })).toBeTruthy();
    expect(document.querySelector('.ui-details-header__summary')!.textContent).toBe(summary);
  });
});
