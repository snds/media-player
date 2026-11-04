import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { Hello } from './Hello';

afterEach(cleanup);

describe('Hello', () => {
  it('renders its title as the page heading, inside a main landmark', () => {
    render(() => <Hello title="Hello" />);
    const heading = screen.getByRole('heading', { level: 1, name: 'Hello' });
    expect(screen.getByRole('main').contains(heading)).toBe(true);
  });

  it('renders children', () => {
    render(() => <Hello title="Hello">Body text</Hello>);
    expect(screen.getByText('Body text')).toBeTruthy();
  });

  it('updates when a signal changes, with no re-render of the component', () => {
    const [title, setTitle] = createSignal('Before');
    render(() => <Hello title={title()} />);
    const heading = screen.getByRole('heading');
    setTitle('After');
    expect(heading.textContent).toBe('After');
  });
});
