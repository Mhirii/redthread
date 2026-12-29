/* What a board says about itself, in one line over it. */
import type { Motion } from "../state/motion";
import { text } from "../text/en";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";

/** Someone who can't add anything is a client. */
export function EmptyBoard({ canAdd }: { canAdd: boolean }) {
  return (
    <div className="pointer-events-none absolute inset-x-0 top-1/3 px-6 text-center text-lg on-board">
      <p>{canAdd ? text.board.empty : text.board.nothingShared}</p>
      {canAdd ? <p>{text.board.addFirst}</p> : null}
    </div>
  );
}

export function NotLive() {
  return (
    <output className="absolute top-3 left-1/2 z-(--layer-tools) max-w-full -translate-x-1/2 rounded-l border border-border-control bg-surface-panel px-4 py-2 wrap-anywhere text-ink shadow-float">
      {text.board.notLive}
    </output>
  );
}

/** The computer turned off what the board is made to show. */
export function StandsStill({ onAnswer }: { onAnswer: (motion: Motion) => void }) {
  const { still, turnOn, leave } = text.motion;
  return (
    <div className="absolute right-3 bottom-17 z-(--layer-tools) flex max-w-full items-center gap-2 rounded-l border border-border-control bg-surface-panel py-1 pr-1 pl-4 text-sm text-ink shadow-float">
      <p>{still}</p>
      <Button
        onClick={() => {
          onAnswer("always");
        }}
      >
        {turnOn}
      </Button>
      <IconButton
        icon="close"
        label={leave}
        onClick={() => {
          onAnswer("system");
        }}
      />
    </div>
  );
}
