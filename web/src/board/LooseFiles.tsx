/* Files that belong to no card yet. */
import { useState } from "react";

import { fill, text } from "../text/en";
import { Button } from "../ui/Button";
import { ChooseFiles } from "../ui/DropArea";
import { Icon } from "../ui/Icon";
import { Tray } from "../ui/Tray";
import type { LooseFile } from "./adding";
import { guessOf } from "./FileDialog";
import { clockText } from "./look";

const words = text.board.adding.loose;

/** What a loose file is called while it is dragged onto a card. */
export const LOOSE_TYPE = "application/x-redthread-file";

function timeLine({ time }: LooseFile): string {
  if (!time) return words.noTime;
  const at = clockText(time.window.start);
  const from = guessOf(time);
  return from ? fill(words.time, { time: at, from }) : at;
}

type Props = {
  files: readonly LooseFile[];
  within: () => Element | null;
  /** It waits for the card that is pressed next. */
  onPick: (file: string) => void;
  /** Its card is known. */
  onOpen: (file: string, card: string) => void;
  onFiles: (files: File[]) => void;
};

export function LooseFiles({ files, within, onPick, onOpen, onFiles }: Props) {
  const [open, setOpen] = useState(false);
  const count = files.length;
  const name =
    count === 0 ? words.none : count === 1 ? words.one : fill(words.many, { count: String(count) });
  const closing = (action: () => void) => () => {
    setOpen(false);
    action();
  };
  return (
    <Tray
      title={count === 0 ? words.title : name}
      hint={count === 0 ? words.empty : words.how}
      close={words.close}
      open={open}
      onOpen={setOpen}
      within={within}
      content={
        <>
          <ul className="mt-2 min-h-0 overflow-y-auto">
            {files.map((file) => {
              const { id, maybe } = file;
              return (
                <li key={id} className="border-t border-border-soft py-1">
                  <button
                    type="button"
                    draggable
                    onDragStart={(event) => {
                      event.dataTransfer.setData(LOOSE_TYPE, id);
                      event.dataTransfer.effectAllowed = "move";
                    }}
                    onClick={closing(() => {
                      onPick(id);
                    })}
                    className="flex w-full cursor-grab gap-2 rounded-m px-2 py-1.5 text-left hover:tint-hover"
                  >
                    <span className="mt-0.5 flex-none">
                      <Icon name="file" />
                    </span>
                    <span className="min-w-0 wrap-anywhere">
                      <span className="block font-semibold">{file.name}</span>
                      <span className="block text-sm text-ink-muted">{timeLine(file)}</span>
                    </span>
                  </button>
                  {maybe ? (
                    <button
                      type="button"
                      onClick={closing(() => {
                        onOpen(id, maybe.id);
                      })}
                      className="ml-7 cursor-pointer rounded-s pb-1 pl-1 text-left text-sm font-medium wrap-anywhere text-info underline underline-offset-3"
                    >
                      {fill(words.maybe, { card: maybe.name })}
                    </button>
                  ) : null}
                </li>
              );
            })}
          </ul>
          <div className="mt-3 grid">
            <ChooseFiles
              onFiles={(chosen) => {
                closing(() => {
                  onFiles(chosen);
                })();
              }}
            >
              {words.choose}
            </ChooseFiles>
          </div>
        </>
      }
    >
      <Button look="quiet">{name}</Button>
    </Tray>
  );
}
