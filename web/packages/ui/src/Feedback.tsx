// WEB-018: ProgressBar, Meter and Status. All three are the browser's own elements, which already carry the
// right role and values for screen readers (progressbar, meter, status). Ark's Progress draws its own bar,
// which waits for its design (DS-005), so these keep today's look.
import { createRenderEffect, splitProps, type JSX } from 'solid-js';
import './feedback.css';

/** Every bar or meter needs a name: a label, or the ID of the element that names it. */
type Named = { label: string; labelledBy?: undefined } | { label?: undefined; labelledBy: string };

export type ProgressBarProps = Named & {
  /** How far along. Leave it out while that isn't known, and the bar shows it's busy. */
  value?: number | undefined;
  max?: number | undefined;
  class?: string | undefined;
};

/** How far through something, such as a film. */
export function ProgressBar(props: ProgressBarProps): JSX.Element {
  // The value is set by hand: without one the attribute must go, which makes the bar indeterminate, and the
  // `value` property can't be unset.
  const track = (el: HTMLProgressElement) =>
    createRenderEffect(() => {
      const value = props.value;
      if (value === undefined) el.removeAttribute('value');
      else el.value = value;
    });
  return (
    <progress
      ref={track}
      class={props.class ? `ui-progress ${props.class}` : 'ui-progress'}
      max={props.max ?? 1}
      aria-label={props.label}
      aria-labelledby={props.labelledBy}
    />
  );
}

export type MeterProps = Named & {
  /** A level in a known range, such as how full a disk is. */
  value: number;
  min?: number | undefined;
  max?: number | undefined;
  class?: string | undefined;
};

/** A level within a range: processor use, space used. */
export function Meter(props: MeterProps): JSX.Element {
  return (
    <meter
      class={props.class ? `ui-meter ${props.class}` : 'ui-meter'}
      min={props.min ?? 0}
      max={props.max ?? 100}
      value={props.value}
      aria-label={props.label}
      aria-labelledby={props.labelledBy}
    />
  );
}

export interface StatusProps extends Omit<JSX.HTMLAttributes<HTMLParagraphElement>, 'role'> {
  /** Read by screen readers only, and not drawn. */
  visuallyHidden?: boolean;
}

/**
 * A polite line (role="status"): a screen reader says it when its words change, after what it's saying now.
 * Keep it on the page and change its words; one that appears with words already in it may not be read.
 */
export function Status(props: StatusProps): JSX.Element {
  const [own, rest] = splitProps(props, ['visuallyHidden', 'class', 'children']);
  const classes = () => ['ui-status', own.visuallyHidden ? 'ui-visually-hidden' : '', own.class ?? ''].filter(Boolean).join(' ');
  return (
    <p {...rest} role="status" class={classes()}>
      {own.children}
    </p>
  );
}
