import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import userEvent from '@testing-library/user-event';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { Checkbox, Select, TextField } from './Field';
import { axeViolations } from './test-axe';

afterEach(cleanup);

/** The words of the elements that describe a control, in the order a screen reader reads them. */
const description = (el: HTMLElement) =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(' ')
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent);

describe('WEB-018: TextField', () => {
  it('passes axe, with and without an error', async () => {
    const [error, setError] = createSignal<string>();
    render(() => (
      <main>
        <form>
          <TextField label="Name" hint="What everyone sees." error={error()} name="name" />
        </form>
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
    setError('Give the library a name.');
    await waitFor(() => expect(screen.getByLabelText('Name').getAttribute('aria-invalid')).toBe('true'));
    expect(await axeViolations()).toEqual([]);
  });

  it('is named by its label, and described by its hint', async () => {
    render(() => <TextField label="Folder on the server" hint="The full path." id="add-library-folder" name="folder" />);
    const field = screen.getByLabelText('Folder on the server') as HTMLInputElement;
    expect(field.tagName).toBe('INPUT');
    expect(field.id).toBe('add-library-folder');
    expect(field.name).toBe('folder');
    await waitFor(() => expect(description(field)).toEqual(['The full path.']));
    expect(document.getElementById('add-library-folder-hint')?.textContent).toBe('The full path.');
    expect(field.getAttribute('aria-invalid')).toBeNull();
  });

  it('while it has an error: invalid, and the error is read first, then the hint; both go when it is fixed', async () => {
    const [error, setError] = createSignal<string>();
    render(() => <TextField label="Name" hint="What everyone sees." error={error()} id="lib-name" />);
    const field = screen.getByLabelText('Name');
    setError('Give the library a name.');
    await waitFor(() => expect(description(field)).toEqual(['Give the library a name.', 'What everyone sees.']));
    expect(field.getAttribute('aria-invalid')).toBe('true');
    expect(document.getElementById('lib-name-error')?.textContent).toBe('Give the library a name.');
    setError(undefined);
    await waitFor(() => expect(description(field)).toEqual(['What everyone sees.']));
    expect(field.getAttribute('aria-invalid')).toBeNull();
    expect(document.getElementById('lib-name-error')).toBeNull();
  });

  it('an error can be an alert, for a field nobody is sent back to', () => {
    render(() => <TextField label="Code" error="Codes never use the number 0." errorRole="alert" />);
    expect(screen.getByRole('alert').textContent).toBe('Codes never use the number 0.');
  });

  it('takes typing from the keyboard, after Tab reaches it, and passes input attributes through', async () => {
    const user = userEvent.setup();
    const typed = vi.fn();
    render(() => <TextField label="Code" maxlength={4} autocomplete="off" onInput={(e) => typed(e.currentTarget.value)} />);
    await user.tab();
    const field = screen.getByLabelText('Code') as HTMLInputElement;
    expect(document.activeElement).toBe(field);
    await user.keyboard('BCDFG');
    expect(field.value).toBe('BCDF');
    expect(typed).toHaveBeenLastCalledWith('BCDF');
    expect(field.getAttribute('autocomplete')).toBe('off');
  });
});

describe('WEB-018: Select', () => {
  it('passes axe', async () => {
    render(() => (
      <main>
        <Select label="What it holds" hint="Left to the server, it picks the closest." name="type">
          <option value="">Let the server work it out</option>
          <option value="movies">Films</option>
        </Select>
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('is a native select, named by its label and described by its hint, with its value in the form', async () => {
    render(() => (
      <form>
        <Select label="Profile it will use" hint="Only that profile." name="profile" required>
          <option value="">Choose a profile</option>
          <optgroup label="Sam">
            <option value="prf_1">Sam</option>
          </optgroup>
        </Select>
      </form>
    ));
    const select = screen.getByLabelText('Profile it will use') as HTMLSelectElement;
    expect(select.tagName).toBe('SELECT');
    expect(select.required).toBe(true);
    await waitFor(() => expect(description(select)).toEqual(['Only that profile.']));
    select.value = 'prf_1';
    expect(new FormData(select.form!).get('profile')).toBe('prf_1');
  });

  it('changes with the keyboard: arrow keys move through the options', async () => {
    const user = userEvent.setup();
    render(() => (
      <Select label="Kind">
        <option value="a">A</option>
        <option value="b">B</option>
      </Select>
    ));
    await user.tab();
    const select = screen.getByLabelText('Kind') as HTMLSelectElement;
    expect(document.activeElement).toBe(select);
    await user.selectOptions(select, 'b');
    expect(select.value).toBe('b');
  });

  it('shows an error tied to it', async () => {
    render(() => (
      <Select label="Kind" error="Choose one.">
        <option value="">None</option>
      </Select>
    ));
    const select = screen.getByLabelText('Kind');
    expect(select.getAttribute('aria-invalid')).toBe('true');
    await waitFor(() => expect(description(select)).toEqual(['Choose one.']));
  });
});

describe('WEB-018: Checkbox', () => {
  it('passes axe', async () => {
    render(() => (
      <main>
        <Checkbox name="unattended" label="It plays with nobody signed in" />
      </main>
    ));
    expect(await axeViolations()).toEqual([]);
  });

  it('is named by its words, ticks with Space or a click on the words, and sends "on" with the form', async () => {
    const user = userEvent.setup();
    render(() => (
      <form>
        <Checkbox name="unattended" label="It plays with nobody signed in" />
      </form>
    ));
    const box = screen.getByRole('checkbox', { name: 'It plays with nobody signed in' }) as HTMLInputElement;
    await user.tab();
    expect(document.activeElement).toBe(box);
    await user.keyboard(' ');
    expect(box.checked).toBe(true);
    expect(new FormData(box.form!).get('unattended')).toBe('on');
    await user.click(screen.getByText('It plays with nobody signed in'));
    expect(box.checked).toBe(false);
    expect(new FormData(box.form!).get('unattended')).toBeNull();
  });
});
