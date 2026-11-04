import type { JSX } from 'solid-js';
import { Hello, type DSMode } from '@web/ui';

/** A hello screen only. Real screens start with later WEB tickets. */
export function App(props: { mode: DSMode }): JSX.Element {
  return (
    <Hello title="Hello">
      Placeholder screen with placeholder design tokens. Mode: {props.mode.form}, {props.mode.theme}, {props.mode.motion}.
    </Hello>
  );
}
