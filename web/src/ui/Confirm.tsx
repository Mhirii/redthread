import { useRef, useState } from "react";

import { ConfirmDialog, type Question } from "./ConfirmDialog";

type Asked = { question: Question; onConfirm: () => void; focusAfter: HTMLElement | null };

/** `ask` opens the dialog, and `dialog` has to be on the page. The focus goes back to `by`, or to
 *  `focusAfter` once confirmed, for when `by` won't be there any more. */
export function useConfirm() {
  const [asked, setAsked] = useState<Asked | null>(null);
  const [open, setOpen] = useState(false);
  const focus = useRef<(HTMLElement | null)[]>([]);
  return {
    ask: (
      by: HTMLElement,
      question: Question,
      onConfirm: () => void,
      focusAfter: HTMLElement | null = by,
    ) => {
      focus.current = [by, focusAfter];
      setAsked({ question, onConfirm, focusAfter });
      setOpen(true);
    },
    // It stays after closing, so that it can fade out.
    dialog: asked ? (
      <ConfirmDialog
        question={asked.question}
        open={open}
        onClosed={() => {
          // While it was open, `by` can have gone by itself.
          focus.current.find((element) => element?.isConnected)?.focus();
        }}
        onKeep={() => {
          setOpen(false);
        }}
        onConfirm={() => {
          // Enter pressed twice, while it fades out.
          if (!open) return;
          focus.current = [asked.focusAfter];
          setOpen(false);
          asked.onConfirm();
        }}
      />
    ) : null,
  };
}
