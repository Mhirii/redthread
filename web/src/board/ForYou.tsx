import { Toggle } from "@base-ui/react/toggle";

import { text } from "../text/en";

type Props = { count: number; on: boolean; onChange: (on: boolean) => void };

/** Leaves only what waits for this person. With nothing waiting it isn't there. */
export function ForYou({ count, on, onChange }: Props) {
  if (count === 0 && !on) return null;
  const [before = "", after = ""] = text.board.forYou.split("{count}");
  return (
    <Toggle
      pressed={on}
      onPressedChange={onChange}
      className="min-h-(--control-m) cursor-pointer rounded-m border border-border-card px-3 font-medium whitespace-nowrap transition-colors duration-(--speed-fast) hover:tint-hover aria-pressed:bg-surface-selected aria-pressed:text-on-selected"
    >
      {before}
      <span className="font-semibold tabular-nums">{count}</span>
      {after}
    </Toggle>
  );
}
