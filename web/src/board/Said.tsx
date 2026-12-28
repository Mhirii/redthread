/* What a board says about itself, in one line over it. */
import { text } from "../text/en";

export function EmptyBoard() {
  return (
    <p className="pointer-events-none absolute inset-x-0 top-1/3 px-6 text-center text-lg on-board">
      {text.board.empty}
    </p>
  );
}

export function NotLive() {
  return (
    <output className="absolute top-3 left-1/2 z-(--layer-tools) max-w-full -translate-x-1/2 rounded-l border border-border-control bg-surface-panel px-4 py-2 wrap-anywhere text-ink shadow-float">
      {text.board.notLive}
    </output>
  );
}
