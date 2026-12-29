import { type ComponentProps, useEffect, useRef, useState } from "react";

import { text } from "../text/en";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";

type Props = ComponentProps<typeof Checkbox> & {
  /** Only for a card that nobody has checked. */
  onCheck?: (() => Promise<unknown>) | undefined;
};

/** A card that can be shown to the client. One that nobody has checked can be checked right here. */
export function CheckRow({ onCheck, ...box }: Props) {
  const row = useRef<HTMLDivElement>(null);
  const [isChecking, setChecking] = useState(false);
  const wasPressed = useRef(false);
  const isOpen = onCheck !== undefined;
  // The button is gone then, and the box can be ticked.
  useEffect(() => {
    if (isOpen || !wasPressed.current) return;
    wasPressed.current = false;
    row.current?.querySelector<HTMLElement>("[role=checkbox]")?.focus();
  }, [isOpen]);
  return (
    <div ref={row}>
      <Checkbox {...box} />
      {onCheck ? (
        <div className="pb-2.5 pl-6.5">
          <Button
            size="s"
            aria-description={box.label}
            working={isChecking}
            onClick={() => {
              wasPressed.current = true;
              setChecking(true);
              void onCheck().finally(() => {
                setChecking(false);
              });
            }}
          >
            {text.board.panel.check.done}
          </Button>
        </div>
      ) : null}
    </div>
  );
}
