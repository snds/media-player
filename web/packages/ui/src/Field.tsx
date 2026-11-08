// WEB-018: labelled form fields on Ark UI's Field. Ark ties the parts together: the label names the control,
// the hint and the error describe it (aria-describedby, the error first, and only while there is one), and
// the control says it's invalid (aria-invalid) while there's an error. The controls stay the browser's own
// <input> and <select>, which already do the keyboard; a drawn select (Ark's Select) waits for its design
// (DS-005).
import { Field as ArkField } from '@ark-ui/solid/field';
import { createUniqueId, Show, splitProps, untrack, type JSX } from 'solid-js';
import './field.css';

interface FieldParts {
  /** What the field is for. Required: every field has a visible label. */
  label: JSX.Element;
  /** Help that always shows under the field. */
  hint?: JSX.Element | undefined;
  /** What's wrong. While set, the field is invalid and this is read with it. */
  error?: string | false | null | undefined;
  /**
   * 'alert' announces the error at once, for a field the person isn't sent back to. Without it the error is
   * read politely, and when focus goes to the field.
   */
  errorRole?: 'alert' | undefined;
  /** The control's ID. The hint and the error get this with `-hint` and `-error` after it. */
  id?: string | undefined;
  required?: boolean | undefined;
  disabled?: boolean | undefined;
}

const PART_KEYS = ['label', 'hint', 'error', 'errorRole', 'id', 'required', 'disabled'] as const;

/** Root, label and control box, hint and error, shared by the text field and the select. */
function FieldFrame(props: FieldParts & { control: JSX.Element }): JSX.Element {
  // Read once: the parts are tied together by these IDs for as long as the field is on screen.
  const id = untrack(() => props.id) ?? `field-${createUniqueId()}`;
  return (
    <ArkField.Root
      class="ui-field"
      id={id}
      ids={{ helperText: `${id}-hint`, errorText: `${id}-error` }}
      invalid={!!props.error}
      required={!!props.required}
      disabled={!!props.disabled}
    >
      <div class="ui-field__control">
        <ArkField.Label>{props.label}</ArkField.Label>
        {props.control}
      </div>
      <Show when={props.hint}>
        <ArkField.HelperText asChild={(p) => <p {...p()} class="ui-field__hint" />}>{props.hint}</ArkField.HelperText>
      </Show>
      <ArkField.ErrorText asChild={(p) => <p {...p()} class="ui-field__error" role={props.errorRole} />}>{props.error}</ArkField.ErrorText>
    </ArkField.Root>
  );
}

export type TextFieldProps = FieldParts & Omit<JSX.InputHTMLAttributes<HTMLInputElement>, 'id' | 'required' | 'disabled' | 'aria-invalid' | 'aria-describedby'>;

/** A labelled text input. Every other attribute (name, value, onInput, ref…) goes to the <input>. */
export function TextField(props: TextFieldProps): JSX.Element {
  const [parts, rest] = splitProps(props, PART_KEYS);
  return (
    <FieldFrame {...parts} control={<ArkField.Input {...rest} class={rest.class ? `ui-field__input ${rest.class}` : 'ui-field__input'} />} />
  );
}

export type SelectProps = FieldParts &
  Omit<JSX.SelectHTMLAttributes<HTMLSelectElement>, 'id' | 'required' | 'disabled' | 'aria-invalid' | 'aria-describedby'> & {
    /** The <option> and <optgroup> elements. */
    children: JSX.Element;
  };

/** A labelled native <select>. Every other attribute (name, onChange, ref…) goes to the <select>. */
export function Select(props: SelectProps): JSX.Element {
  const [parts, rest] = splitProps(props, PART_KEYS);
  return (
    <FieldFrame
      {...parts}
      control={<ArkField.Select {...rest} class={rest.class ? `ui-field__input ${rest.class}` : 'ui-field__input'} />}
    />
  );
}

export interface CheckboxProps extends Omit<JSX.InputHTMLAttributes<HTMLInputElement>, 'type' | 'children'> {
  /** What ticking it means. */
  label: JSX.Element;
}

/**
 * A native checkbox inside its label: Space ticks it, a click on the words ticks it, and its value goes with
 * the form ("on" when ticked). Ark's drawn checkbox waits for its design (DS-005); this keeps today's look.
 */
export function Checkbox(props: CheckboxProps): JSX.Element {
  const [own, rest] = splitProps(props, ['label', 'class']);
  return (
    <label class={own.class ? `ui-check ${own.class}` : 'ui-check'}>
      <input {...rest} type="checkbox" class="ui-check__input" />
      <span>{own.label}</span>
    </label>
  );
}
