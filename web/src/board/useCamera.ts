/* Moves the board. The camera changes every frame, so it stays in React Flow and out of React: only
   the level of detail is state, because it changes what is drawn. */
import type { ReactFlowInstance } from "@xyflow/react";
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from "react";

import { isStill, motionStore } from "../state/motion";
import { fill, text } from "../text/en";
import { CARD_GAP, ZOOM_TO_READ } from "../theme/sizes";
import { BOARD_MOVES } from "../theme/times";
import type { Box, Point } from "./arrange";
import {
  centreOn,
  fit,
  labelOf,
  type Level,
  levelOf,
  middleOf,
  onlyNames,
  onScreen,
  sees,
  type View,
  zoomAround,
} from "./camera";
import type { BoardNode } from "./nodes";

const calm = () => isStill(motionStore.getState());

/** `all` is the box around everything. `onLook` hears of every movement. */
export function useCamera(all: Box, onLook: (view: View) => void) {
  const frame = useRef<HTMLDivElement>(null);
  /** What has the focus and the keys. */
  const canvas = useRef<HTMLDivElement>(null);
  const percent = useRef<HTMLSpanElement>(null);
  const seen = useRef<SVGRectElement>(null);
  const flow = useRef<ReactFlowInstance<BoardNode> | null>(null);
  /** Where it is, and where it is on its way to. */
  const view = useRef<View | null>(null);
  const goal = useRef<View | null>(null);
  /** All of it is shown, and nobody moved it since. */
  const fitted = useRef(true);
  const [start, setStart] = useState<View | null>(null);
  const [level, setLevel] = useState<Level>("near");

  const screen = () => {
    // The React Compiler can't read defaults inside braces, and then skips all of this.
    const width = frame.current?.clientWidth ?? 0;
    const height = frame.current?.clientHeight ?? 0;
    return { width, height };
  };

  /** Everything outside React that follows the camera. */
  const draw = (now: View) => {
    onLook(now);
    const { width, height } = screen();
    frame.current?.style.setProperty("--label", labelOf(now.zoom).toFixed(3));
    frame.current?.style.setProperty("--pixel", (1 / now.zoom).toFixed(3));
    frame.current?.toggleAttribute("data-only-names", onlyNames(now.zoom));
    if (percent.current) {
      const share = String(Math.round(now.zoom * 100));
      percent.current.textContent = fill(text.board.percent, { percent: share });
    }
    const box = {
      x: -now.x / now.zoom,
      y: -now.y / now.zoom,
      width: width / now.zoom,
      height: height / now.zoom,
    };
    for (const [name, value] of Object.entries(box)) {
      seen.current?.setAttribute(name, value.toFixed(0));
    }
  };

  const show = (now: View, byHand = false) => {
    view.current = now;
    if (byHand) {
      goal.current = null;
      fitted.current = false;
    }
    draw(now);
    setLevel(levelOf(now.zoom));
  };

  /** Only the page knows how large the board may be, so it is drawn once that is known. */
  const place = (element: HTMLDivElement | null) => {
    frame.current = element;
    if (!element || view.current) return;
    const first = fit(all, screen());
    setStart(first);
    show(first);
  };
  // The map goes away far out, and comes back with nothing on it.
  useLayoutEffect(() => {
    if (view.current) draw(view.current);
  });

  const fly = (to: View, atOnce = false) => {
    goal.current = to;
    fitted.current = false;
    const duration = atOnce || calm() ? 0 : BOARD_MOVES;
    void flow.current?.setViewport(to, { duration }).then(() => {
      if (goal.current === to) goal.current = null;
    });
  };
  const now = () => goal.current ?? view.current;
  const showAll = (atOnce = false) => {
    fly(fit(all, screen()), atOnce);
    fitted.current = true;
  };

  const onResize = useEffectEvent(() => {
    if (fitted.current) showAll(true);
    else if (view.current) draw(view.current);
  });
  useEffect(() => {
    if (!frame.current) return undefined;
    const observer = new ResizeObserver(() => {
      onResize();
    });
    observer.observe(frame.current);
    return () => {
      observer.disconnect();
    };
  }, []);

  // The first problem on an empty board, which nobody has looked at yet.
  const isEmpty = all.width === 0;
  const onFirst = useEffectEvent(onResize);
  useEffect(() => {
    if (!isEmpty) onFirst();
  }, [isEmpty]);

  return {
    frame,
    canvas,
    place,
    percent,
    seen,
    start,
    level,
    show,
    ready: (instance: ReactFlowInstance<BoardNode>) => {
      flow.current = instance;
    },
    /** Where this point of the window is on the board. */
    pointAt: ({ x, y }: Point): Point | null => {
      const [box, seenNow] = [frame.current?.getBoundingClientRect(), view.current];
      if (!box || !seenNow) return null;
      const { x: left, y: top, zoom } = seenNow;
      return { x: (x - box.left - left) / zoom, y: (y - box.top - top) / zoom };
    },
    middle: (): Point | null => {
      const seenNow = view.current;
      const { width, height } = screen();
      if (!seenNow) return null;
      const { x, y, zoom } = seenNow;
      return { x: (width / 2 - x) / zoom, y: (height / 2 - y) / zoom };
    },
    zoomNow: () => view.current?.zoom ?? 1,
    showAll: () => {
      showAll();
    },
    /** A press stops a flight, so the second one of a double click lets it go on. */
    goOn: () => {
      if (goal.current) fly(goal.current);
    },
    showBox: (box: Box) => {
      fly(fit(box, screen()));
    },
    /** Close enough to read it, above whatever covers that much of the bottom. */
    read: (box: Box, covered = 0) => {
      const { width, height } = screen();
      const free = { width, height: Math.max(box.height, height - covered) };
      fly(centreOn(middleOf(box), Math.max(ZOOM_TO_READ, now()?.zoom ?? 0), free));
    },
    /** Close enough to read it, with room for the card it leads to. Moves only when it has to. */
    reveal: (box: Box) => {
      const from = now();
      const near = from && levelOf(from.zoom) === "near";
      fitted.current = false;
      const room = { ...box, width: 2 * box.width + CARD_GAP.x };
      if (near && sees(from, room, screen())) return;
      const zoom = near ? from.zoom : ZOOM_TO_READ;
      fly(centreOn(middleOf(near ? room : box), zoom, screen()));
    },
    /** Moves only when it can't be seen, and says whether it did. */
    follow: (box: Box, atOnce = false) => {
      const from = now();
      if (!from || sees(from, box, screen())) return false;
      fly(centreOn(middleOf(box), from.zoom, screen()), atOnce);
      return true;
    },
    lookAt: (point: Point) => {
      const from = now();
      if (from) fly(centreOn(point, from.zoom, screen()));
    },
    /** Around a box if it can be seen, or the middle of the screen. */
    zoom: (times: number, box: Box | undefined) => {
      const from = now();
      if (!from) return;
      const size = screen();
      if (!box || !sees(from, box, size)) {
        fly(zoomAround(from, { x: size.width / 2, y: size.height / 2 }, times));
        return;
      }
      const to = zoomAround(from, onScreen(from, middleOf(box)), times);
      // At the edge of the screen it would grow out of it.
      fly(sees(to, box, size) ? to : centreOn(middleOf(box), to.zoom, size));
    },
    /** By the wheel, which is a movement by itself. */
    zoomAt: (spot: Point, times: number) => {
      const from = now();
      if (from) fly(zoomAround(from, spot, times), true);
    },
  };
}
