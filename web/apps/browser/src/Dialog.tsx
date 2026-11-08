import { onCleanup, onMount, type JSX } from 'solid-js';

/**
 * A modal dialog: the browser's own, so focus stays inside it and Escape closes it. Focus starts on the
 * element marked `data-autofocus`, or the first control. Where `showModal` is missing (jsdom), it's shown
 * open, and Escape still closes it. Shared by the pairing queue and the code page (WEB-039).
 */
export function Dialog(props: { onClose: () => void; labelledBy: string; children: JSX.Element }): JSX.Element {
  let el: HTMLDialogElement | undefined;
  onMount(() => {
    if (!el) return;
    if (typeof el.showModal === 'function') {
      if (!el.open) el.showModal();
    } else {
      el.setAttribute('open', '');
    }
    const first = el.querySelector<HTMLElement>('[data-autofocus]') ?? el.querySelector<HTMLElement>('select, input, button');
    first?.focus();
  });
  onCleanup(() => {
    if (el?.open && typeof el.close === 'function') el.close();
  });
  return (
    <dialog
      class="app__dialog"
      aria-labelledby={props.labelledBy}
      ref={(d) => (el = d)}
      onCancel={(e) => {
        e.preventDefault();
        props.onClose();
      }}
      onKeyDown={(e) => {
        if (e.key === 'Escape') {
          e.preventDefault();
          props.onClose();
        }
      }}
    >
      {props.children}
    </dialog>
  );
}
