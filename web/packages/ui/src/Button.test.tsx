import { cleanup, render, screen } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Button } from './Button';
import { axeViolations } from './test-axe';

afterEach(cleanup);

describe('WEB-018: Button', () => {
  it('passes axe in every variant and state', async () => {
    render(() => (
      <main>
        <Button variant="primary">Save</Button>
        <Button>Cancel</Button>
        <Button variant="danger">Remove</Button>
        <Button loading>Adding</Button>
        <Button disabled>Off</Button>
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('marks its variant, secondary when none is given', () => {
    render(() => (
      <>
        <Button variant="primary">A</Button>
        <Button>B</Button>
        <Button variant="danger">C</Button>
      </>
    ));
    expect(screen.getAllByRole('button').map((b) => b.dataset['variant'])).toEqual(['primary', 'secondary', 'danger']);
  });

  it('is pressed from the keyboard with Enter and Space, after Tab reaches it', async () => {
    const user = userEvent.setup();
    const pressed = vi.fn();
    render(() => <Button onClick={pressed}>Save</Button>);
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Save' }));
    await user.keyboard('{Enter}');
    await user.keyboard(' ');
    expect(pressed).toHaveBeenCalledTimes(2);
  });

  it("never submits a form unless it's the submit button", async () => {
    const user = userEvent.setup();
    const submitted = vi.fn((e: SubmitEvent) => e.preventDefault());
    render(() => (
      <form onSubmit={submitted}>
        <Button>Other</Button>
        <Button type="submit">Send</Button>
      </form>
    ));
    await user.click(screen.getByRole('button', { name: 'Other' }));
    expect(submitted).not.toHaveBeenCalled();
    await user.click(screen.getByRole('button', { name: 'Send' }));
    expect(submitted).toHaveBeenCalledTimes(1);
  });

  it('while loading: says it is busy, and neither a click nor a key presses it, nor does Tab stop on it', async () => {
    const user = userEvent.setup();
    const pressed = vi.fn();
    const [loading, setLoading] = createSignal(true);
    render(() => (
      <>
        <Button loading={loading()} onClick={pressed}>
          Add library
        </Button>
        <Button>Next</Button>
      </>
    ));
    const button = screen.getByRole('button', { name: 'Add library' }) as HTMLButtonElement;
    expect(button.getAttribute('aria-busy')).toBe('true');
    expect(button.disabled).toBe(true);
    await user.click(button);
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Next' }));
    await user.keyboard('{Enter}');
    expect(pressed).not.toHaveBeenCalled();
    setLoading(false);
    expect(button.getAttribute('aria-busy')).toBeNull();
    expect(button.disabled).toBe(false);
  });
});
