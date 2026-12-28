/* Pulls a line from the dot of a card to another one. The line follows the mouse outside React. */
import { type PointerEvent, useEffect, useEffectEvent, useRef } from "react";

import { DRAG } from "../theme/sizes";
import type { Point } from "./arrange";

type Options = {
  onStart: (card: string) => void;
  /** Null when it was let go over no card. */
  onEnd: (card: string | null) => void;
};

const cardAt = ({ x, y }: Point) =>
  document.elementFromPoint(x, y)?.closest<HTMLElement>("[data-card]")?.dataset["card"] ?? null;

export function usePull({ onStart, onEnd }: Options) {
  const line = useRef<SVGPathElement>(null);
  const from = useRef<{ pointer: number; at: Point; pulled: boolean } | null>(null);

  const onMove = useEffectEvent((event: globalThis.PointerEvent) => {
    const now = from.current;
    if (!now || event.pointerId !== now.pointer) return;
    const { clientX: x, clientY: y } = event;
    if (!now.pulled && Math.hypot(x - now.at.x, y - now.at.y) < DRAG.starts) return;
    now.pulled = true;
    line.current?.setAttribute("d", `M${now.at.x} ${now.at.y}L${x} ${y}`);
  });
  const onUp = useEffectEvent((event: globalThis.PointerEvent) => {
    const now = from.current;
    if (!now || event.pointerId !== now.pointer) return;
    from.current = null;
    line.current?.removeAttribute("d");
    // A press alone leaves it waiting for the other card, which can then be pressed.
    if (now.pulled) onEnd(cardAt({ x: event.clientX, y: event.clientY }));
  });
  useEffect(() => {
    const move = (event: globalThis.PointerEvent) => {
      onMove(event);
    };
    const up = (event: globalThis.PointerEvent) => {
      onUp(event);
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
    addEventListener("pointercancel", up);
    return () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", up);
    };
  }, []);

  /** Says whether it was the dot that was pressed. */
  const onPress = (event: PointerEvent): boolean => {
    const { target, button, pointerId } = event;
    const dot = button === 0 && target instanceof Element ? target.closest(".link-dot") : null;
    const card = dot?.closest<HTMLElement>("[data-card]")?.dataset["card"];
    if (!dot || !card) return false;
    const { left, top, width, height } = dot.getBoundingClientRect();
    from.current = {
      pointer: pointerId,
      at: { x: left + width / 2, y: top + height / 2 },
      pulled: false,
    };
    // A finger that is held by the dot would never reach the other card.
    if (dot.hasPointerCapture(pointerId)) dot.releasePointerCapture(pointerId);
    onStart(card);
    return true;
  };
  return { line, onPress, pulling: () => from.current !== null };
}
