import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { cardName, PosterCard, progressShare } from './PosterCard';
import { axeViolations } from './test-axe';

afterEach(cleanup);

describe('WEB-019: PosterCard', () => {
  it('passes axe in every state: plain, with a note, labelled, with artwork, watched, part-watched, untitled', async () => {
    render(() => (
      <main>
        <PosterCard title="The Quiet Hill" />
        <PosterCard title="Brightwater" note="1998" />
        <PosterCard title="Lantern" label="Lantern, film, 2004, 3 of 12" />
        <PosterCard title="Harbour" art="/art/harbour.jpg" />
        <PosterCard title="Seen It" watched />
        <PosterCard title="Halfway" note="38 min left" progress={0.4} />
        <PosterCard title="   " />
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('tells a screen reader its title, note and Watched mark as words apart when no label is given', () => {
    render(() => (
      <>
        <PosterCard title="Brightwater" note="1998" watched />
        <PosterCard title="Films" />
      </>
    ));
    expect(screen.getByRole('button', { name: 'Brightwater, 1998, watched' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Films' })).toBeTruthy();
  });

  it("says the screen's label in place of what it shows, and adds 'watched' to it", () => {
    render(() => (
      <>
        <PosterCard title="Lantern" note="2004" label="Lantern, film, 2004, 3 of 12" />
        <PosterCard title="Seen" label="Seen, film, 1 of 2" watched />
      </>
    ));
    expect(screen.getByRole('button', { name: 'Lantern, film, 2004, 3 of 12' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Seen, film, 1 of 2, watched' })).toBeTruthy();
    expect(cardName({ title: 'X', label: 'Y', watched: false })).toBe('Y');
  });

  it('draws the progress bar as a picture only, so the time left in the note is said once', () => {
    render(() => <PosterCard title="Halfway" note="38 min left" progress={0.4} label="Halfway, film, 38 min left, 1 of 3" />);
    const card = screen.getByRole('button', { name: 'Halfway, film, 38 min left, 1 of 3' });
    const bar = card.querySelector('.ui-poster-card__progress')!;
    expect(bar.getAttribute('aria-hidden')).toBe('true');
    expect((bar.firstElementChild as HTMLElement).style.inlineSize).toBe('40%');
  });

  it('keeps the bar between empty and full, and draws none for a share that is not a number', () => {
    expect(progressShare(-1)).toBe(0);
    expect(progressShare(3)).toBe(1);
    expect(progressShare(Number.NaN)).toBeUndefined();
    expect(progressShare(undefined)).toBeUndefined();
    render(() => <PosterCard title="No bar" />);
    expect(screen.getByRole('button').querySelector('.ui-poster-card__progress')).toBeNull();
  });

  it('shows the artwork with no words of its own, and falls back to the title tile when it fails to load', () => {
    render(() => <PosterCard title="Harbour" art="/art/harbour.jpg" />);
    const card = screen.getByRole('button', { name: 'Harbour' });
    const img = card.querySelector('img')!;
    expect(img.getAttribute('alt')).toBe('');
    expect(card.dataset['art']).toBe('image');
    fireEvent.error(img);
    expect(card.querySelector('img')).toBeNull();
    expect(card.dataset['art']).toBe('none');
    expect(card.textContent).toBe('Harbour');
  });

  it('tries new artwork again after a failure, and shows the title tile when there is none', () => {
    const [art, setArt] = createSignal<string | undefined>('/art/bad.jpg');
    render(() => <PosterCard title="Harbour" art={art()} />);
    const card = screen.getByRole('button', { name: 'Harbour' });
    fireEvent.error(card.querySelector('img')!);
    expect(card.querySelector('img')).toBeNull();
    setArt('/art/good.jpg');
    expect(card.querySelector('img')?.getAttribute('src')).toBe('/art/good.jpg');
    setArt(undefined);
    expect(card.querySelector('img')).toBeNull();
    expect(card.dataset['art']).toBe('none');
  });

  it('shows "Untitled" for a blank title, so the card still has a name', () => {
    render(() => <PosterCard title="  " note="2001" />);
    expect(screen.getByRole('button', { name: 'Untitled, 2001' })).toBeTruthy();
  });

  it('keeps all of a very long title in the page and its name; only the look cuts it to two lines', () => {
    const long = 'A Very Long Title '.repeat(12).trim();
    render(() => <PosterCard title={long} />);
    const card = screen.getByRole('button', { name: long });
    expect(card.querySelector('.ui-poster-card__title')!.textContent).toBe(long);
  });

  it('is a button that never submits a form, opened with Enter and Space after Tab reaches it', async () => {
    const user = userEvent.setup();
    const opened = vi.fn();
    const submitted = vi.fn((e: SubmitEvent) => e.preventDefault());
    render(() => (
      <form onSubmit={submitted}>
        <PosterCard title="Lantern" onClick={opened} />
      </form>
    ));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Lantern' }));
    await user.keyboard('{Enter}');
    await user.keyboard(' ');
    expect(opened).toHaveBeenCalledTimes(2);
    expect(submitted).not.toHaveBeenCalled();
  });

  it('takes the tab stop and focus handlers its rail gives it', async () => {
    const user = userEvent.setup();
    const focused = vi.fn();
    render(() => (
      <>
        <PosterCard title="Skipped" tabIndex={-1} />
        <PosterCard title="Reached" tabIndex={0} onFocus={focused} />
      </>
    ));
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Reached' }));
    expect(focused).toHaveBeenCalledTimes(1);
  });
});
