/* Moves cards and problems with the mouse. What is held follows it outside React, because that is
   every frame. Only the place where it would land is state, and it changes far less often. */
import {
  type MouseEvent,
  type PointerEvent,
  useEffect,
  useEffectEvent,
  useLayoutEffect,
  useRef,
  useState,
} from "react";

import type { Home } from "../generated/board/Home";
import type { Place } from "../generated/board/Place";
import { DRAG } from "../theme/sizes";
import type { Box, Point } from "./arrange";
import { type Guide, landCard, landProblem } from "./landing";
import type { Placed } from "./layout";

/** `dropped`: it is where it landed and is being saved, since this version of the board. `walking`
 *  is still on its way, by keyboard. */
export type Held = { dropped: number | "walking" | null } & (
  | { type: "card"; id: string; from: Box; home: Home | null; guides: Guide[] }
  | { type: "problem"; id: string; from: Box; place: Place; guides: Guide[] }
);

type Press = {
  type: Held["type"];
  id: string;
  from: Box;
  pointer: number;
  start: Point;
  /** With the cards of a problem, which React Flow draws beside it. */
  elements: HTMLElement[];
  cards: string[];
  moved: Point;
  /** Null until it moved far enough. React may not have drawn yet when the mouse is let go. */
  landed: Held | null;
};

type Options = {
  placed: Placed;
  zoom: () => number;
  /** Follows every movement, in the board's own pixels. */
  onCarry: (cards: readonly string[], by: Point) => void;
  /** Counts up with every change, and so ends what is being saved. */
  version: number;
  /** Saves it, and says whether that worked. */
  onDrop: (held: Held) => Promise<boolean>;
};

/** In steps, so that where it lands doesn't change with every movement. */
const inSteps = (far: number) => Math.round(far / DRAG.step) * DRAG.step;

const same = (one: Held, other: Held) => JSON.stringify(one) === JSON.stringify(other);

/** A suggestion stands beside what it is about until someone accepts it. */
const isOnBoard = ({ card }: Placed["cards"][number]) => card.state !== "suggested";

export function useDrag({ placed, zoom, version, onCarry, onDrop }: Options) {
  const [last, setHeld] = useState<Held | null>(null);
  // Once the board has it, there is nothing left to hold.
  const isSaved = typeof last?.dropped === "number" && last.dropped !== version;
  const held = isSaved ? null : last;
  const press = useRef<Press | null>(null);
  /** By keyboard. It is saved once, when Alt is let go. */
  const walked = useRef<{ id: string; from: Box; by: Point } | null>(null);
  /** The click that ends a drag opens nothing. */
  const dragged = useRef(false);

  const landing = ({ type, id, from, moved }: Press): Held | null => {
    const at = { x: from.x + inSteps(moved.x), y: from.y + inSteps(moved.y) };
    if (type === "card") {
      const found = landCard(placed, id, at);
      const home = found?.home ?? null;
      return { type, id, from, dropped: null, home, guides: found?.guides ?? [] };
    }
    const found = landProblem(placed, id, at);
    return found && { type, id, from, dropped: null, ...found };
  };
  const letGo = () => {
    press.current = null;
    setHeld(null);
  };
  const save = async (landed: Held) => {
    const saving = { ...landed, dropped: version };
    setHeld(saving);
    // The next one can be on its way already.
    if (!(await onDrop(landed))) setHeld((now) => (now === saving ? null : now));
  };
  /** It moves back with what React draws, or it would jump for a frame. */
  const carried = useRef<Pick<Press, "cards" | "elements"> | null>(null);
  const following = held !== null && held.dropped === null;
  const putDown = useEffectEvent(() => {
    const now = carried.current;
    carried.current = null;
    if (!now) return;
    for (const element of now.elements) element.style.translate = "";
    onCarry(now.cards, { x: 0, y: 0 });
  });
  useLayoutEffect(() => {
    if (!following) putDown();
  });

  const onMove = useEffectEvent((event: globalThis.PointerEvent) => {
    const now = press.current;
    if (!now || event.pointerId !== now.pointer) return;
    const [x, y] = [event.clientX - now.start.x, event.clientY - now.start.y];
    if (!now.landed && Math.hypot(x, y) < DRAG.starts) return;
    now.moved = { x: x / zoom(), y: y / zoom() };
    carried.current = now;
    const by = `${now.moved.x}px ${now.moved.y}px`;
    for (const element of now.elements) element.style.translate = by;
    onCarry(now.cards, now.moved);
    const next = landing(now);
    if (!next || (now.landed && same(now.landed, next))) return;
    now.landed = next;
    setHeld(next);
  });
  /** The click comes right after the mouse is let go, if it comes at all. */
  const forgetDrag = () => {
    setTimeout(() => {
      dragged.current = false;
    });
  };
  const onUp = useEffectEvent(async (event: globalThis.PointerEvent) => {
    const now = press.current;
    if (!now || event.pointerId !== now.pointer) return;
    const { landed } = now;
    press.current = null;
    if (!landed) return;
    dragged.current = true;
    forgetDrag();
    await save(landed);
  });
  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (event.key !== "Escape" || !held || !(press.current ?? walked.current)) return;
    if (press.current) {
      // The mouse is still down, and letting it go opens nothing either.
      dragged.current = true;
      addEventListener("pointerup", forgetDrag, { once: true });
    }
    walked.current = null;
    event.preventDefault();
    event.stopPropagation();
    letGo();
  });
  const onCancel = useEffectEvent(letGo);

  const nudge = (id: string, by: Point) => {
    if (press.current) return;
    const from = placed.cards.find((spot) => spot.id === id && isOnBoard(spot))?.box;
    if (!from) return;
    const before = walked.current?.id === id ? walked.current.by : { x: 0, y: 0 };
    const now = { x: before.x + by.x, y: before.y + by.y };
    const found = landCard(placed, id, { x: from.x + now.x, y: from.y + now.y });
    // It stops at the edge of the board's problems.
    if (!found && by.y !== 0) return;
    walked.current = { id, from, by: now };
    if (found) setHeld({ type: "card", id, from, dropped: "walking", ...found });
  };
  const onKeyUp = useEffectEvent(async (event: KeyboardEvent) => {
    if (event.key !== "Alt" || !walked.current) return;
    walked.current = null;
    if (!held) return;
    await save(held);
  });
  useEffect(() => {
    const move = (event: globalThis.PointerEvent) => {
      onMove(event);
    };
    const up = (event: globalThis.PointerEvent) => {
      void onUp(event);
    };
    const key = (event: KeyboardEvent) => {
      onKey(event);
    };
    const keyUp = (event: KeyboardEvent) => {
      void onKeyUp(event);
    };
    const cancel = () => {
      onCancel();
    };
    addEventListener("pointermove", move);
    addEventListener("pointerup", up);
    addEventListener("pointercancel", cancel);
    addEventListener("keydown", key, true);
    addEventListener("keyup", keyUp);
    return () => {
      removeEventListener("pointermove", move);
      removeEventListener("pointerup", up);
      removeEventListener("pointercancel", cancel);
      removeEventListener("keydown", key, true);
      removeEventListener("keyup", keyUp);
    };
  }, []);

  const onPointerDown = (event: PointerEvent) => {
    const { target, button, pointerId, clientX, clientY, pointerType } = event;
    // A finger moves the board.
    if (button !== 0 || pointerType === "touch" || press.current) return;
    if (!(target instanceof Element) || target.closest(".stack, .link-dot")) return;
    const card = target.closest(".card")?.closest<HTMLElement>("[data-card]");
    const head = target.closest(".problem-head")?.closest<HTMLElement>("[data-problem]");
    const element = card ?? head;
    const id = card?.dataset["card"] ?? head?.dataset["problem"];
    const from = card
      ? placed.cards.find((spot) => spot.id === id && isOnBoard(spot))?.box
      : placed.problems.find(({ problem }) => problem.id === id)?.box;
    if (!element || !id || !from) return;
    const cards = card
      ? [id]
      : placed.cards.flatMap((spot) => (spot.problem === id ? [spot.id] : []));
    const board = element.closest(".board");
    const elements = card
      ? [element]
      : [element, ...(board?.querySelectorAll<HTMLElement>("[data-card]") ?? [])].filter(
          (one) => one === element || cards.includes(one.dataset["card"] ?? ""),
        );
    press.current = {
      type: card ? "card" : "problem",
      id,
      from,
      pointer: pointerId,
      start: { x: clientX, y: clientY },
      elements,
      cards,
      moved: { x: 0, y: 0 },
      landed: null,
    };
  };
  /** Or the board would move along. The browser sends this right after the other one. */
  const onMouseDownCapture = (event: MouseEvent) => {
    if (press.current) event.stopPropagation();
  };
  return { held, nudge, onPointerDown, onMouseDownCapture, wasDrag: () => dragged.current };
}
