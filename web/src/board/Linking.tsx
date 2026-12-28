/* What shows while two cards are connected: what to do next, and which way round it goes. */
import { Menu } from "@base-ui/react/menu";

import { useEffect, useRef, useState } from "react";

import { text } from "../text/en";
import { Button } from "../ui/Button";
import type { Way } from "./connect";
import { cardElementId } from "./nodes";

const words = text.board.connect;

export function LinkingBar({ line, onCancel }: { line: string; onCancel: () => void }) {
  return (
    <output className="absolute top-3 left-1/2 z-(--layer-tools) flex max-w-full -translate-x-1/2 items-center gap-3 rounded-l border border-border-control bg-surface-panel py-1.5 pr-1.5 pl-4 text-ink shadow-float">
      <span className="wrap-anywhere">{line}</span>
      <Button onClick={onCancel}>{words.cancel}</Button>
    </output>
  );
}

type WaysProps = {
  ways: readonly Way[];
  card: string;
  onPick: (way: Way) => void;
  onClose: () => void;
};

/** Both directions make sense, so a person says which one. */
export function WhichWay({ ways, card, onPick, onClose }: WaysProps) {
  const [anchor] = useState(() => document.getElementById(cardElementId(card)));
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Nothing opened it that Base UI knows of, so it would focus none of them.
    const frame = requestAnimationFrame(() => {
      list.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    });
    return () => {
      cancelAnimationFrame(frame);
    };
  }, []);
  return (
    <Menu.Root
      open
      modal={false}
      onOpenChange={(open) => {
        if (!open) onClose();
      }}
    >
      <Menu.Portal container={anchor?.closest("main") ?? null}>
        <Menu.Positioner anchor={anchor} sideOffset={6} className="z-(--layer-menu)">
          <Menu.Popup
            ref={list}
            finalFocus={false}
            className="w-90 rounded-l border border-border-control bg-surface-panel p-3 text-ink shadow-float outline-none"
          >
            <Menu.Group>
              <Menu.GroupLabel className="px-3 pb-1 text-sm text-ink-muted">
                {words.which}
              </Menu.GroupLabel>
              {ways.map((way) => (
                <Menu.Item
                  key={way.sentence}
                  onClick={() => {
                    onPick(way);
                  }}
                  className="flex min-h-(--control-m) cursor-pointer items-center rounded-m px-3 py-2 wrap-anywhere data-highlighted:tint-hover"
                >
                  {way.sentence}
                </Menu.Item>
              ))}
            </Menu.Group>
          </Menu.Popup>
        </Menu.Positioner>
      </Menu.Portal>
    </Menu.Root>
  );
}
