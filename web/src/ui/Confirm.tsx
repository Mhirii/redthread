import { type ComponentType, lazy, type RefObject, Suspense, useRef, useState } from "react";

import { text } from "../text/en";
import type { Props, Question } from "./ConfirmDialog";
import { Notice } from "./Notice";

// Few visits need it, and it weighs as much as the page itself. A failed download is no reason to
// replace the page.
const ConfirmDialog = lazy((): Promise<{ default: ComponentType<Props> }> =>
  import("./ConfirmDialog").catch(() => ({
    default: () => <Notice tone="stopped" title={text.broken} />,
  })),
);

type Asked = {
  question: Question;
  onConfirm: () => void;
  focusAfter: RefObject<HTMLElement | null> | undefined;
};

/** `ask` opens the dialog, and `dialog` has to be on the page. The focus goes back to `by`, or to
 *  `focusAfter` once confirmed, for when `by` won't be there any more. */
export function useConfirm() {
  const [asked, setAsked] = useState<Asked | null>(null);
  const [open, setOpen] = useState(false);
  const focus: RefObject<HTMLElement | null> = useRef(null);
  return {
    ask: (
      by: HTMLElement,
      question: Question,
      onConfirm: () => void,
      focusAfter?: RefObject<HTMLElement | null>,
    ) => {
      focus.current = by;
      setAsked({ question, onConfirm, focusAfter });
      setOpen(true);
    },
    // It stays after closing, so that it can fade out.
    dialog: asked ? (
      <Suspense fallback={null}>
        <ConfirmDialog
          question={asked.question}
          open={open}
          focusAfter={focus}
          onKeep={() => {
            setOpen(false);
          }}
          onConfirm={() => {
            // Enter pressed twice, while it fades out.
            if (!open) return;
            if (asked.focusAfter) focus.current = asked.focusAfter.current;
            setOpen(false);
            asked.onConfirm();
          }}
        />
      </Suspense>
    ) : null,
  };
}
