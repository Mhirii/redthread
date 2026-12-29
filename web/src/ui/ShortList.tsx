import { type ReactNode, useEffect, useRef, useState } from "react";

import { text } from "../text/en";
import { counted } from "../text/when";
import { Button } from "./Button";
import { List } from "./List";

/** How many rows come at once. */
const STEP = 20;

/** A list that can be very long, and starts short. */
export function ShortList<T>({
  label,
  rows,
  children,
  step = STEP,
}: {
  label: string;
  rows: readonly T[];
  children: (row: T, at: number) => ReactNode;
  /** How many come at once. */
  step?: number;
}) {
  const [shown, setShown] = useState(step);
  const list = useRef<HTMLDivElement>(null);
  const before = useRef(step);
  useEffect(() => {
    if (shown === before.current) return;
    // The button moved or went away, so the focus goes on with the first new row.
    list.current?.querySelectorAll<HTMLElement>("li")[before.current]?.focus();
    before.current = shown;
  }, [shown]);
  const left = rows.length - shown;
  return (
    <div ref={list} className="flex flex-col gap-3">
      <List label={label}>{rows.slice(0, shown).map((row, at) => children(row, at))}</List>
      {left > 0 ? (
        <div>
          <Button
            size="s"
            onClick={() => {
              setShown(shown + step);
            }}
          >
            {counted(text.parsed.more, Math.min(left, step))}
          </Button>
        </div>
      ) : null}
    </div>
  );
}
