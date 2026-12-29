/* Where threads and links run: from which spot of a card to which. */
import {
  CARD_WIDTH,
  LINK_BULGE,
  PIN,
  PROBLEM_HEAD,
  PROBLEM_PADDING,
  SAME_COLUMN,
  THREAD_SAG,
} from "../theme/sizes";
import type { Box, Point } from "./arrange";
import { labelMost } from "./camera";

/** A card that something is tied to. Its height is without the files under it. */
export type Stand = { box: Point; height: number; inProblem: Point; problem: Box };

/** Where a card is drawn, and how much smaller than at 100%. */
export type Spot = Point & { scale: number; height: number };

const near = ({ box, height }: Stand): Spot => ({ x: box.x, y: box.y, scale: 1, height });

/** Far out the cards of a problem make room for its name. The same sums as in board.css. */
export function spotOf(stand: Stand, label: number | null): Spot {
  if (label === null) return near(stand);
  const { height, inProblem, problem } = stand;
  const grow = Math.min(label, labelMost(problem), (problem.height * 0.6 + 5.6) / 63);
  const room = Math.max(PROBLEM_HEAD, 44 + 63 * grow);
  const scale =
    (problem.height - PROBLEM_PADDING - room) / (problem.height - PROBLEM_PADDING - PROBLEM_HEAD);
  return {
    x: problem.x + PROBLEM_PADDING + (inProblem.x - PROBLEM_PADDING) * scale,
    y: problem.y + room + (inProblem.y - PROBLEM_HEAD) * scale,
    scale,
    height: height * scale,
  };
}

export type Side = "left" | "right";
export type Ends = [Side, Side];

/** Two cards in one column are tied together at their right edges. */
function sidesOf(from: Spot, to: Spot): Ends {
  if (Math.abs(from.x - to.x) < SAME_COLUMN) return ["right", "right"];
  return from.x < to.x ? ["right", "left"] : ["left", "right"];
}

const pinOf = ({ x, y }: Spot, side: Side): Point =>
  side === "left"
    ? { x: x + PIN.inset, y: y + PIN.top }
    : { x: x + CARD_WIDTH - PIN.inset, y: y + PIN.top };

export type Hanging = { start: Point; end: Point; sides: Ends };

/** From pin to pin. */
export function hanging(from: Spot, to: Spot): Hanging {
  const sides = sidesOf(from, to);
  return { start: pinOf(from, sides[0]), end: pinOf(to, sides[1]), sides };
}

/** The lowest that a hanging thread is pulled to, and how far out when both pins are on one side. */
function pull({ start, end, sides }: Hanging): Point {
  const out = sides[0] === sides[1] ? THREAD_SAG : 0;
  return { x: (start.x + end.x) / 2 + out, y: Math.max(start.y, end.y) + THREAD_SAG };
}

const at = ({ x, y }: Point) => `${x.toFixed(1)} ${y.toFixed(1)}`;

export const hangingPath = (thread: Hanging) =>
  `M${at(thread.start)}Q${at(pull(thread))} ${at(thread.end)}`;

/** How long a thread is, so that it hangs like the curve. */
export function lengthOf(thread: Hanging): number {
  const { start, end } = thread;
  const middle = pull(thread);
  const pieces = 24;
  let length = 0;
  let last = start;
  for (let piece = 1; piece <= pieces; piece += 1) {
    const t = piece / pieces;
    const along = (a: number, b: number, c: number) =>
      (1 - t) * (1 - t) * a + 2 * t * (1 - t) * b + t * t * c;
    const next = { x: along(start.x, middle.x, end.x), y: along(start.y, middle.y, end.y) };
    length += Math.hypot(next.x - last.x, next.y - last.y);
    last = next;
  }
  return length;
}

/** From the middle of one edge to the middle of another. */
export function flatPath(from: Spot, to: Spot): string {
  const edge = ({ x, y, scale, height }: Spot, side: Side) => ({
    x: side === "left" ? x : x + CARD_WIDTH * scale,
    y: y + height / 2,
  });
  const same = Math.abs(from.x - to.x) < SAME_COLUMN;
  const [one, other]: Ends = same ? ["left", "left"] : sidesOf(from, to);
  const [start, end] = [edge(from, one), edge(to, other)];
  const middle = same ? Math.min(start.x, end.x) - LINK_BULGE : (start.x + end.x) / 2;
  return `M${at(start)}C${at({ x: middle, y: start.y })} ${at({ x: middle, y: end.y })} ${at(end)}`;
}

/** The pins of all threads, and the string over each card that has one on both sides. */
export function pinsOf(threads: readonly { ends: [string, string]; hanging: Hanging }[]) {
  const cards = new Map<string, Partial<Record<Side, Point>>>();
  for (const { ends, hanging: thread } of threads) {
    const places = [thread.start, thread.end];
    for (const [index, card] of ends.entries()) {
      const side = thread.sides[index];
      const place = places[index];
      if (side && place) cards.set(card, { ...cards.get(card), [side]: place });
    }
  }
  return cards;
}
