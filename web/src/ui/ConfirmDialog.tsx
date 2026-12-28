import { AlertDialog } from "@base-ui/react/alert-dialog";
import { type ReactNode, useRef } from "react";

import { Button } from "./Button";

const fade =
  "transition-opacity duration-(--speed-base) data-ending-style:opacity-0 data-starting-style:opacity-0";

export type Question = {
  title: string;
  /** What will happen, in one sentence. */
  consequence: string;
  /** What it is about, when that needs more than a sentence. */
  details?: ReactNode;
  keep: string;
  confirm: string;
};

type Props = {
  question: Question;
  open: boolean;
  /** Has to move the focus. Safari doesn't focus a button that is clicked, so it can't be guessed. */
  onClosed: () => void;
  onKeep: () => void;
  onConfirm: () => void;
};

/** Asks before something that can't be undone. */
export function ConfirmDialog({ question, open, onClosed, onKeep, onConfirm }: Props) {
  const safest = useRef<HTMLButtonElement>(null);
  return (
    <AlertDialog.Root
      open={open}
      onOpenChange={(next) => {
        if (!next) onKeep();
      }}
    >
      <AlertDialog.Portal>
        <AlertDialog.Backdrop className={`fixed inset-0 z-(--layer-scrim) bg-scrim ${fade}`} />
        <AlertDialog.Viewport className="fixed inset-0 z-(--layer-dialog) grid place-items-center overflow-y-auto p-4">
          <AlertDialog.Popup
            initialFocus={safest}
            finalFocus={() => {
              onClosed();
              return false;
            }}
            className={`w-full max-w-140 rounded-l border border-border-control bg-surface-panel px-6 py-5 text-ink shadow-float ${fade}`}
          >
            <AlertDialog.Title className="title text-xl wrap-anywhere">
              {question.title}
            </AlertDialog.Title>
            <AlertDialog.Description className="mt-2 wrap-anywhere">
              {question.consequence}
            </AlertDialog.Description>
            {question.details}
            <div className="mt-5 flex justify-end gap-2">
              <AlertDialog.Close ref={safest} render={<Button />}>
                {question.keep}
              </AlertDialog.Close>
              <Button look="danger" onClick={onConfirm}>
                {question.confirm}
              </Button>
            </div>
          </AlertDialog.Popup>
        </AlertDialog.Viewport>
      </AlertDialog.Portal>
    </AlertDialog.Root>
  );
}
