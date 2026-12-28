import { type RefObject, useEffect, useEffectEvent } from "react";

import { WHEEL_NOTCH, WHEEL_ZOOM } from "../theme/sizes";
import { WHEEL_PAUSE } from "../theme/times";
import type { Point } from "./arrange";

/** A mouse's wheel zooms. A trackpad moves the board, which React Flow does. What it is shows in how
 *  a movement starts: a trackpad's first step is small. */
export function useMouseWheel(
  frame: RefObject<HTMLElement | null>,
  onZoom: (spot: Point, times: number) => void,
) {
  const zoom = useEffectEvent(onZoom);
  useEffect(() => {
    const element = frame.current;
    if (!element) return undefined;
    let last = 0;
    let mouse = false;
    const turn = (event: WheelEvent) => {
      // Firefox counts a mouse's wheel in lines.
      const lines = event.deltaMode === WheelEvent.DOM_DELTA_LINE;
      if (event.timeStamp - last > WHEEL_PAUSE) {
        mouse = lines || (Math.abs(event.deltaY) >= WHEEL_NOTCH && event.deltaX === 0);
      }
      last = event.timeStamp;
      // With Ctrl it is a pinch, which React Flow knows too.
      if (!mouse || event.ctrlKey) return;
      event.preventDefault();
      event.stopPropagation();
      const { left, top } = element.getBoundingClientRect();
      const turned = lines ? event.deltaY * WHEEL_NOTCH : event.deltaY;
      zoom({ x: event.clientX - left, y: event.clientY - top }, Math.exp(-turned * WHEEL_ZOOM));
    };
    element.addEventListener("wheel", turn, { capture: true, passive: false });
    return () => {
      element.removeEventListener("wheel", turn, { capture: true });
    };
  }, [frame]);
}
