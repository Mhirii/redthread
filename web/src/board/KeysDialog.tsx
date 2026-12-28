import { Dialog } from "@base-ui/react/dialog";

import { useRef } from "react";

import { text } from "../text/en";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { KeyHint } from "../ui/KeyHint";

const words = text.board.keysList;

const KEYS = [
  { does: words.move, keys: ["←", "↑", "→", "↓"] },
  { does: words.problem, keys: [words.pageDown, words.pageUp] },
  { does: words.find, keys: ["/"] },
  { does: words.zoom, keys: ["+", "-", "0"] },
  { does: words.list, keys: ["?"] },
  { does: words.closes, keys: [words.escape] },
];

type Props = { open: boolean; onOpen: (open: boolean) => void };

/** The button that lists all keys, and the list. */
export function KeysDialog({ open, onOpen }: Props) {
  const list = useRef<HTMLDivElement>(null);
  return (
    <Dialog.Root open={open} onOpenChange={onOpen}>
      <Dialog.Trigger render={<Button />}>{words.open}</Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-(--layer-scrim) bg-scrim transition-opacity duration-(--speed-base) data-ending-style:opacity-0 data-starting-style:opacity-0" />
        <Dialog.Viewport className="fixed inset-0 z-(--layer-dialog) grid place-items-center overflow-y-auto p-4">
          <Dialog.Popup
            ref={list}
            // On its close button, Esc would only close the button's tooltip.
            initialFocus={list}
            className="outline-none w-full max-w-120 rounded-l border border-border-control bg-surface-panel px-6 py-5 text-ink shadow-float transition-opacity duration-(--speed-base) data-ending-style:opacity-0 data-starting-style:opacity-0"
          >
            <div className="flex items-center justify-between">
              <Dialog.Title className="title text-xl">{words.title}</Dialog.Title>
              <Dialog.Close render={<IconButton icon="close" label={words.close} />} />
            </div>
            <dl className="mt-3 grid gap-3">
              {KEYS.map(({ does, keys }) => (
                <div key={does} className="flex items-center gap-4">
                  <dt className="flex w-44 flex-none gap-1.5">
                    {keys.map((key) => (
                      <KeyHint key={key}>{key}</KeyHint>
                    ))}
                  </dt>
                  <dd>{does}</dd>
                </div>
              ))}
            </dl>
          </Dialog.Popup>
        </Dialog.Viewport>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
