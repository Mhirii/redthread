/* Which card a key goes to. */
import type { Box } from "./arrange";
import { middleOf } from "./camera";

export type Direction = "left" | "right" | "up" | "down";
export type Spot = { id: string; problem: string; box: Box };

/** The nearest card in a direction. What it is out of line counts double. */
export function nearest(
  from: Box,
  direction: Direction,
  spots: readonly Spot[],
): string | undefined {
  const start = middleOf(from);
  const upright = direction === "up" || direction === "down";
  const sign = direction === "right" || direction === "down" ? 1 : -1;
  let best: string | undefined;
  let least = Infinity;
  for (const { id, box } of spots) {
    const { x, y } = middleOf(box);
    const along = sign * (upright ? y - start.y : x - start.x);
    const far = along + 2 * Math.abs(upright ? x - start.x : y - start.y);
    if (along >= 1 && far < least) {
      least = far;
      best = id;
    }
  }
  return best;
}

/** The first card of the next problem that has one, or of the one before. After the last comes the
 *  first. */
export function nextProblem(
  problems: readonly string[],
  from: string | undefined,
  step: 1 | -1,
  spots: readonly Spot[],
): string | undefined {
  const count = problems.length;
  let index = from === undefined ? (step === 1 ? -1 : 0) : problems.indexOf(from);
  for (let tried = 0; tried < count; tried += 1) {
    index = (index + step + count) % count;
    const first = spots.find(({ problem }) => problem === problems[index]);
    if (first) return first.id;
  }
  return undefined;
}
