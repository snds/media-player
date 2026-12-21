import { cleanup, fireEvent, render, screen, waitFor, within } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal, Show, type JSX } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Button } from './Button';
import { Dialog } from './Dialog';
import { TextField } from './Field';
import { axeViolations } from './test-axe';

afterEach(cleanup);

/** A page with a button that opens a dialog, and a Cancel in it that closes it. */
function Page(props: { autofocusCancel?: boolean; finalFocus?: () => HTMLElement | undefined; onClose?: () => void; extra?: JSX.Element }) {
  const [open, setOpen] = createSignal(false);
  const close = () => {
    props.onClose?.();
    setOpen(false);
  };
  return (
    <main>
      <h1>Devices</h1>
      <Button onClick={() => setOpen(true)}>Turn away…</Button>
      <Button>Elsewhere</Button>
      {props.extra}
      <Show when={open()}>
        <Dialog title="Turn away “Living Room TV”?" onClose={close} {...(props.finalFocus ? { finalFocus: props.finalFocus } : {})}>
          <p>It can ask again.</p>
          <TextField label="Reason" name="reason" />
          <div>
            <Button variant="primary">Turn away</Button>
            <Button data-autofocus={props.autofocusCancel ? '' : undefined} onClick={close}>
              Cancel
            </Button>
          </div>
        </Dialog>
      </Show>
    </main>
  );
}

const openIt = async (user: ReturnType<typeof userEvent.setup>) => {
  await user.click(screen.getByRole('button', { name: 'Turn away…' }));
  return screen.findByRole('dialog', { name: 'Turn away “Living Room TV”?' });
};

describe('WEB-018: Dialog', () => {
  it('passes axe while open', async () => {
    const user = userEvent.setup();
    render(() => <Page />);
    await openIt(user);
    expect(await axeViolations()).toEqual([]);
  });

  it('is a FocusTrap for the arrows (WEB-016): they move among its controls and never out to the page', async () => {
    const user = userEvent.setup();
    render(() => <Page />);
    const dialog = await openIt(user);
    expect(dialog.hasAttribute('data-focus-trap')).toBe(true);
    within(dialog).getByRole('button', { name: 'Turn away' }).focus();
    await user.keyboard('{ArrowRight}');
    expect(document.activeElement?.textContent).toBe('Cancel');
    await user.keyboard('{ArrowDown}');
    expect(document.activeElement?.textContent).toBe('Cancel');
    await user.keyboard('{ArrowLeft}{ArrowUp}');
    expect(document.activeElement?.getAttribute('name')).toBe('reason');
    // The field keeps its own arrows; Up from it is the caret's.
    await user.keyboard('{ArrowUp}');
    expect(document.activeElement?.getAttribute('name')).toBe('reason');
    expect(dialog.contains(document.activeElement)).toBe(true);
  });

  it('is a modal dialog named by its title', async () => {
    const user = userEvent.setup();
    render(() => <Page />);
    const dialog = await openIt(user);
    expect(dialog.getAttribute('aria-modal')).toBe('true');
    expect(within(dialog).getByRole('heading', { level: 2, name: 'Turn away “Living Room TV”?' })).toBeTruthy();
  });

  it('a fixed title ID, when a screen asks for one, names it', async () => {
    render(() => (
      <Dialog title="Approve?" titleId="pairing-dialog-heading" onClose={() => {}}>
        <Button>OK</Button>
      </Dialog>
    ));
    const dialog = await screen.findByRole('dialog', { name: 'Approve?' });
    expect(dialog.getAttribute('aria-labelledby')).toBe('pairing-dialog-heading');
    expect(document.getElementById('pairing-dialog-heading')?.textContent).toBe('Approve?');
  });

  it('puts focus on the element marked data-autofocus, or else the first control', async () => {
    const user = userEvent.setup();
    render(() => <Page autofocusCancel />);
    let dialog = await openIt(user);
    await waitFor(() => expect(document.activeElement).toBe(within(dialog).getByRole('button', { name: 'Cancel' })));
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    cleanup();

    render(() => <Page />);
    dialog = await openIt(user);
    await waitFor(() => expect(document.activeElement).toBe(within(dialog).getByLabelText('Reason')));
  });

  it('has focus inside the moment it appears, and Escape pressed at once closes it, once', async () => {
    const closed = vi.fn();
    const [open, setOpen] = createSignal(true);
    render(() => (
      <Show when={open()}>
        <Dialog
          title="Approve?"
          onClose={() => {
            closed();
            setOpen(false);
          }}
        >
          <TextField label="Profile" />
        </Dialog>
      </Show>
    ));
    const field = screen.getByLabelText('Profile');
    expect(document.activeElement).toBe(field);
    fireEvent.keyDown(field, { key: 'Escape' });
    expect(closed).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it("focus moved inside before Ark is ready (its next frame) isn't undone when it is", async () => {
    render(() => (
      <Dialog title="Approve?" onClose={() => {}}>
        <TextField label="Profile" />
        <Button>Approve</Button>
      </Dialog>
    ));
    expect(document.activeElement).toBe(screen.getByLabelText('Profile'));
    // As a quick Tab would, in the same frame the dialog appeared in.
    const approve = screen.getByRole('button', { name: 'Approve' });
    approve.focus();
    await new Promise((r) => setTimeout(r, 50));
    expect(document.activeElement).toBe(approve);
  });

  it('Escape once Ark is listening closes it once, not twice', async () => {
    const user = userEvent.setup();
    const closed = vi.fn();
    render(() => <Page onClose={closed} />);
    await openIt(user);
    await new Promise((r) => setTimeout(r, 50));
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(closed).toHaveBeenCalledTimes(1);
  });

  it('keeps focus inside: Tab and Shift+Tab go round its controls only', async () => {
    const user = userEvent.setup();
    render(() => <Page />);
    const dialog = await openIt(user);
    const field = within(dialog).getByLabelText('Reason');
    const turnAway = within(dialog).getByRole('button', { name: 'Turn away' });
    const cancel = within(dialog).getByRole('button', { name: 'Cancel' });
    await waitFor(() => expect(document.activeElement).toBe(field));
    await user.tab();
    expect(document.activeElement).toBe(turnAway);
    await user.tab();
    expect(document.activeElement).toBe(cancel);
    await user.tab();
    expect(document.activeElement).toBe(field);
    await user.tab({ shift: true });
    expect(document.activeElement).toBe(cancel);
  });

  it('hides the page behind it from screen readers while open, and shows it again after', async () => {
    const user = userEvent.setup();
    render(() => <Page />);
    await openIt(user);
    await waitFor(() => expect(screen.queryByRole('heading', { level: 1, name: 'Devices' })).toBeNull());
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.getByRole('heading', { level: 1, name: 'Devices' })).toBeTruthy());
  });

  it('Escape asks to close it, and focus goes back to the button that opened it', async () => {
    const user = userEvent.setup();
    const closed = vi.fn();
    render(() => <Page onClose={closed} />);
    await openIt(user);
    await user.keyboard('{Escape}');
    expect(closed).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Turn away…' })));
  });

  it('a Cancel that takes it away also puts focus back', async () => {
    const user = userEvent.setup();
    render(() => <Page />);
    const dialog = await openIt(user);
    await user.click(within(dialog).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Turn away…' })));
  });

  it('sends focus where finalFocus says, and to the opener when that element has gone', async () => {
    const user = userEvent.setup();
    const [target, setTarget] = createSignal<HTMLElement>();
    const [shown, setShown] = createSignal(true);
    render(() => (
      <Page
        finalFocus={() => target()}
        extra={
          <Show when={shown()}>
            <h2 tabindex="-1" ref={(el) => setTarget(el)}>
              Requests
            </h2>
          </Show>
        }
      />
    ));
    await openIt(user);
    await user.keyboard('{Escape}');
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('heading', { level: 2, name: 'Requests' })));

    await openIt(user);
    setShown(false);
    await user.keyboard('{Escape}');
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Turn away…' })));
  });

  it("doesn't close on a click outside it, so a half-filled form isn't lost", async () => {
    // The page behind takes no pointer while the dialog is open; click it anyway, as a stray tap would.
    const user = userEvent.setup({ pointerEventsCheck: 0 });
    const closed = vi.fn();
    render(() => <Page onClose={closed} />);
    await openIt(user);
    // Wait until Ark listens for clicks outside: it hides the page behind at the same time.
    await waitFor(() => expect(screen.queryByRole('heading', { level: 1, name: 'Devices' })).toBeNull());
    await new Promise((r) => setTimeout(r, 50));
    // A full click (press, release, click) on a real button behind the dialog.
    await user.click(screen.getByRole('button', { name: 'Elsewhere', hidden: true }));
    // Ark decides on an outside click in its next frame.
    await new Promise((r) => setTimeout(r, 50));
    expect(closed).not.toHaveBeenCalled();
    expect(screen.getByRole('dialog')).toBeTruthy();
  });
});
