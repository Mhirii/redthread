/* Where the files of a stack go when they fan out. */
import { FAN } from "../theme/sizes";

type Rect = { left: number; top: number; right: number; bottom: number };

export type Hand = {
  /** The left edge and the top of every card, before it turns. */
  left: number;
  top: number;
  /** In degrees, one for each. */
  turns: number[];
  /** From there back to the middle of the stack. */
  from: { x: number; y: number };
};

const RADIANS = Math.PI / 180;

/** Below the stack, or above it when there is no room, and always inside the board. */
export function deal(stack: Rect, board: Rect, count: number, height: number): Hand {
  const { width, radius, step, most, below, edge } = FAN;
  const wide = board.right - board.left;
  const room = Math.max(30, wide / 2 - width / 2 - 2 * edge);
  const wished = (Math.min(step * (count - 1), most) / 2) * RADIANS;
  const half = Math.min(wished, Math.asin(Math.min(1, room / radius)));
  const reach = radius * Math.sin(half) + width / 2 + edge;
  // The outer ones stand lower, and turned.
  const drop = radius * (1 - Math.cos(half)) + (width / 2) * Math.sin(half);
  const middle = (stack.left + stack.right) / 2;
  const x = Math.max(board.left + reach, Math.min(board.right - reach, middle));
  const under = stack.bottom + below;
  const fits = under + height + drop + edge < board.bottom;
  // The lifted one also needs room above it.
  const top = fits ? under : Math.max(board.top + 3 * edge, stack.top - height - drop - below);
  const each = count > 1 ? (half * 2) / (count - 1) / RADIANS : 0;
  return {
    left: x - width / 2,
    top,
    turns: Array.from({ length: count }, (_, index) => (index - (count - 1) / 2) * each),
    from: { x: middle - x, y: stack.top - top },
  };
}
