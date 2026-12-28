import { Dialog } from "@base-ui/react/dialog";
import { type FormEvent, type ReactNode, useRef } from "react";

import { Button } from "./Button";
import { KeyHint } from "./KeyHint";

type Props = {
  title: string;
  hint?: string;
  submit: string;
  cancel: string;
  /** The key that submits it at once. Then the button has the focus, and not the first field. */
  submitKey?: string;
  wide?: boolean;
  onSubmit: () => void;
  onClose: () => void;
  /** Says whether it moved the focus. If not, it goes back to where it was. */
  onClosed?: () => boolean;
  children: ReactNode;
};

/** A few fields over the page. It is open as long as it is there. */
export function FormDialog({ title, hint, submit, cancel, submitKey, wide, ...props }: Props) {
  const { onSubmit, onClose, onClosed, children } = props;
  const form = useRef<HTMLFormElement>(null);
  const send = (event: FormEvent) => {
    event.preventDefault();
    // Its dialog lies inside the page for React, but not for the person.
    event.stopPropagation();
    onSubmit();
  };
  return (
    <Dialog.Root
      open
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-(--layer-scrim) bg-scrim" />
        <Dialog.Viewport className="fixed inset-0 z-(--layer-dialog) grid place-items-center overflow-y-auto p-4">
          <Dialog.Popup
            initialFocus={() =>
              form.current?.querySelector<HTMLElement>(
                submitKey ? "[type=submit]" : "input, textarea",
              ) ?? true
            }
            finalFocus={() => !onClosed?.()}
            className={`w-full rounded-l border border-border-control bg-surface-panel px-6 py-5 text-ink shadow-float outline-none ${wide ? "max-w-195" : "max-w-120"}`}
          >
            <Dialog.Title className="title text-xl wrap-anywhere">{title}</Dialog.Title>
            {hint ? (
              <Dialog.Description className="mt-1 text-ink-muted">{hint}</Dialog.Description>
            ) : null}
            <form ref={form} noValidate onSubmit={send} className="mt-4">
              {children}
              <div className="mt-5 flex justify-end gap-2">
                <Dialog.Close render={<Button size={wide ? "l" : "m"} />}>{cancel}</Dialog.Close>
                <Button type="submit" look="main" size={wide ? "l" : "m"}>
                  {submit}
                  {submitKey ? <KeyHint>{submitKey}</KeyHint> : null}
                </Button>
              </div>
            </form>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
