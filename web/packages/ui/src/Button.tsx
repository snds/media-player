// WEB-018: the app's one button. Ark UI has no button part, because the browser's own <button> already does
// everything a button must (Enter and Space press it, it's in the tab order, it says it's a button), so this
// is a native <button> with our tokens. It defaults to type="button", so a button in a form never submits it
// by accident; pass type="submit" for the one that should.
import { splitProps, type JSX } from 'solid-js';
import './button.css';

export type ButtonVariant = 'primary' | 'secondary' | 'danger';

export interface ButtonProps extends Omit<JSX.ButtonHTMLAttributes<HTMLButtonElement>, 'class'> {
  /**
   * primary: the one main action (accent fill). secondary: everything else. danger: an action that can't be
   * undone. Until the design system has an error colour (DS-005, DS-006), danger looks like secondary; the
   * variant is there so screens mark it now and get the look when the token arrives.
   */
  variant?: ButtonVariant;
  /** Waiting on the server: the button can't be pressed again, and says it's busy. */
  loading?: boolean;
  /** Extra classes, for layout only. */
  class?: string;
}

export function Button(props: ButtonProps): JSX.Element {
  const [own, rest] = splitProps(props, ['variant', 'loading', 'disabled', 'class', 'type', 'children']);
  return (
    <button
      {...rest}
      type={own.type ?? 'button'}
      class={own.class ? `ui-button ${own.class}` : 'ui-button'}
      data-variant={own.variant ?? 'secondary'}
      disabled={own.disabled || own.loading}
      aria-busy={own.loading ? 'true' : undefined}
    >
      {own.children}
    </button>
  );
}
