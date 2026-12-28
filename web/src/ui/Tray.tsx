import { Popover } from "@base-ui/react/popover";
import { type ReactElement, type ReactNode, useRef } from "react";

import { IconButton } from "./IconButton";

type Props = {
  title: string;
  hint: string;
  close: string;
  open: boolean;
  onOpen: (open: boolean) => void;
  /** The button that opens it. */
  children: ReactElement;
  content: ReactNode;
  /** Where it stands, at the top of this. */
  within: () => Element | null;
  /** At its left, or a wider one at its right. */
  side?: "left" | "right";
};

/** A list over the board that stays usable beside it. */
export function Tray({ title, hint, close, open, onOpen, children, content, within, side }: Props) {
  const right = side === "right";
  const list = useRef<HTMLDivElement>(null);
  const corner = {
    getBoundingClientRect: () => {
      const box = within()?.getBoundingClientRect();
      return new DOMRect(right ? box?.right : box?.left, box?.top, 0, 0);
    },
  };
  return (
    <Popover.Root open={open} onOpenChange={onOpen}>
      <Popover.Trigger render={children} />
      <Popover.Portal>
        <Popover.Positioner
          anchor={corner}
          side="bottom"
          align={right ? "end" : "start"}
          sideOffset={12}
          alignOffset={12}
          collisionAvoidance={{ side: "none", align: "none" }}
          className="z-(--layer-tray)"
        >
          <Popover.Popup
            ref={list}
            // On its close button, Esc would only close the button's tooltip.
            initialFocus={list}
            className={`flex below-bar flex-col ${right ? "w-93" : "w-75"} rounded-l border border-border-control bg-surface-panel p-4 text-ink shadow-float outline-none transition-opacity duration-(--speed-fast) data-ending-style:opacity-0 data-starting-style:opacity-0`}
          >
            <div className="flex items-center justify-between gap-2">
              <Popover.Title className="title text-xl">{title}</Popover.Title>
              <Popover.Close render={<IconButton icon="close" label={close} />} />
            </div>
            <Popover.Description className="text-sm text-ink-muted">{hint}</Popover.Description>
            {content}
          </Popover.Popup>
        </Popover.Positioner>
      </Popover.Portal>
    </Popover.Root>
  );
}
