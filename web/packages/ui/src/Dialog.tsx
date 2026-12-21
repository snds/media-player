// WEB-018: a modal dialog on Ark UI's Dialog (Zag.js state machine). Ark gives the behaviour: role="dialog"
// with aria-modal, named by its title, focus kept inside while it's open, Escape closes it, everything
// behind it hidden from screen readers and the page behind it not scrolling, and focus put back when it
// closes. Our part is the look, from tokens, and one rule: it's open for as long as it's on screen, so a
// screen shows it with <Show> and closes it by taking it away in `onClose`.
//
// It is also a FocusTrap (WEB-016) for the arrows only, so a TV remote's D-pad moves among the dialog's
// controls and never out to the page behind it. Tab and the hand-back of focus stay Ark's and ours below.
import { Dialog as ArkDialog } from '@ark-ui/solid/dialog';
import { createFocusTrap } from '@web/focus';
import { onCleanup, onMount, type JSX } from 'solid-js';
import { Portal } from 'solid-js/web';
import './dialog.css';

export interface DialogProps {
  /** The heading that names the dialog. */
  title: JSX.Element;
  /** An ID for the heading, when a screen needs a fixed one. */
  titleId?: string;
  /** Escape, or a Cancel button in `children`, asks for this. Take the dialog away here. */
  onClose: () => void;
  /**
   * Where focus goes when the dialog goes. Without it, or when it gives an element that's no longer on the
   * page, focus goes back to what had it when the dialog opened.
   */
  finalFocus?: () => HTMLElement | null | undefined;
  children: JSX.Element;
}

/**
 * Focus starts on the element marked `data-autofocus`, or else the first control. Clicking outside doesn't
 * close it, so a half-filled form isn't lost to a stray click.
 */
export function Dialog(props: DialogProps): JSX.Element {
  let content: HTMLDivElement | undefined;
  // What had focus as the dialog opened (usually the button that opened it), kept here because focus is
  // inside the dialog by the time Ark would note it.
  const opener = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : undefined;
  createFocusTrap(() => content, { tab: false, restore: false, initial: false });
  // Ark moves focus in a moment, after it has measured the page. Focus goes in now, as the dialog appears,
  // so a key pressed straight away lands inside it; Ark then finds focus already where it would put it.
  onMount(() => {
    const first =
      content?.querySelector<HTMLElement>('[data-autofocus]') ??
      content?.querySelector<HTMLElement>('input:not(:disabled), select:not(:disabled), textarea:not(:disabled), button:not(:disabled)');
    first?.focus();
  });
  // Focus goes back here rather than in Ark, because Ark only puts it back if it was ready before the dialog
  // went, and a dialog closed in its first frame would leave focus on the page itself. Once the dialog has
  // gone, if focus was left nowhere (on the page, or on something that went with the dialog), it goes to
  // `finalFocus`, or else the opener. A screen that already moved focus somewhere is left alone.
  onCleanup(() => {
    queueMicrotask(() => {
      const active = document.activeElement;
      const lost = !active || active === document.body || !active.isConnected || !!content?.contains(active);
      if (!lost) return;
      const target = props.finalFocus?.();
      if (target?.isConnected) target.focus();
      else if (opener?.isConnected) opener.focus();
    });
  });
  return (
    <ArkDialog.Root
      open
      onOpenChange={(details) => {
        if (!details.open) props.onClose();
      }}
      closeOnInteractOutside={false}
      restoreFocus={false}
      // When Ark is ready, focus stays where it is if it's inside already: someone may have tabbed on.
      initialFocusEl={() => {
        const active = document.activeElement;
        return active instanceof HTMLElement && content?.contains(active) ? active : null;
      }}
      ids={props.titleId ? { title: props.titleId } : undefined}
    >
      <Portal>
        <ArkDialog.Backdrop class="ui-dialog__backdrop" />
        <ArkDialog.Positioner class="ui-dialog__positioner">
          <ArkDialog.Content
            class="ui-dialog"
            ref={(el: HTMLDivElement) => (content = el)}
            // Ark hears Escape from its first frame on. One pressed before that still closes the dialog;
            // after it, Ark has handled it and marked it handled, so it isn't closed twice.
            onKeyDown={(event) => {
              if (event.key !== 'Escape' || event.defaultPrevented) return;
              event.preventDefault();
              props.onClose();
            }}
          >
            <ArkDialog.Title class="ui-dialog__title">{props.title}</ArkDialog.Title>
            {props.children}
          </ArkDialog.Content>
        </ArkDialog.Positioner>
      </Portal>
    </ArkDialog.Root>
  );
}
