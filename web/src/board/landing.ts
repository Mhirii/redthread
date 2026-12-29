/* Where something that is dragged would land, and what it lines up with. Plain functions: they know
   nothing of the mouse. */
import type { Home } from "../generated/board/Home";
import { CARD_GAP, CARD_WIDTH, DRAG, PROBLEM_HEAD, PROBLEM_PADDING } from "../theme/sizes";
import type { Box, Point } from "./arrange";
import type { Placed } from "./layout";
import type { ProblemLook } from "./look";

/** A line through an edge that two of them share, on the board. */
export type Guide = { from: Point; to: Point };

export type Landing = { home: Home; guides: Guide[] };

type Edge = { at: number; box: Box };

/** The nearest one that is near enough to pull. */
function nearestEdge(at: number, edges: readonly Edge[]): Edge | null {
  let found: Edge | null = null;
  let least: number = DRAG.snap;
  for (const edge of edges) {
    const away = Math.abs(edge.at - at);
    if (away > least || (found && away === least)) continue;
    found = edge;
    least = away;
  }
  return found;
}

function snapTo(box: Box, others: readonly Box[]): { spot: Point; guides: Guide[] } {
  const beside = nearestEdge(
    box.x,
    others.map((other) => ({ at: other.x, box: other })),
  );
  const above = nearestEdge(
    box.y,
    others.map((other) => ({ at: other.y, box: other })),
  );
  const spot = { x: Math.round(beside?.at ?? box.x), y: Math.round(above?.at ?? box.y) };
  const guides: Guide[] = [];
  if (beside) {
    const top = Math.min(spot.y, beside.box.y);
    const bottom = Math.max(spot.y + box.height, beside.box.y + beside.box.height);
    guides.push({ from: { x: spot.x, y: top }, to: { x: spot.x, y: bottom } });
  }
  if (above) {
    const left = Math.min(spot.x, above.box.x);
    const right = Math.max(spot.x + box.width, above.box.x + above.box.width);
    guides.push({ from: { x: left, y: spot.y }, to: { x: right, y: spot.y } });
  }
  return { spot, guides };
}

const holds = (box: Box, { x, y }: Point) =>
  x >= box.x && x <= box.x + box.width && y >= box.y && y <= box.y + box.height;

/** A card with its corner at `at`, or null when it is over no problem. `placed` is the board as it
 *  was before the drag, so that what moves aside doesn't pull. */
export function landCard(placed: Placed, id: string, at: Point): Landing | null {
  const card = placed.cards.find((spot) => spot.id === id);
  if (!card) return null;
  const box = { ...card.box, ...at };
  const middle = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const { problems } = placed;
  // Beside the last card too, because a problem is only as wide as its cards.
  const into =
    problems.find((spot) => holds(spot.box, middle)) ??
    problems.find(({ box: { width, ...rest } }) =>
      holds({ ...rest, width: width + CARD_GAP.x + CARD_WIDTH }, middle),
    );
  if (!into) return null;
  const { x, y } = into.box;
  // Never over the problem's name or outside its edge.
  const inside = {
    ...box,
    x: Math.max(box.x, x + PROBLEM_PADDING),
    y: Math.max(box.y, y + PROBLEM_HEAD),
  };
  const others = placed.cards.flatMap((spot) =>
    spot.problem === into.problem.id && spot.id !== id ? [spot.box] : [],
  );
  const { spot, guides } = snapTo(inside, others);
  const place = { x: Math.max(spot.x - x, PROBLEM_PADDING), y: Math.max(spot.y - y, PROBLEM_HEAD) };
  return { home: { problem: into.problem.id, place }, guides };
}

/** A whole problem with its corner at `at`. */
export function landProblem(placed: Placed, id: string, at: Point) {
  const moved = placed.problems.find(({ problem }) => problem.id === id);
  if (!moved) return null;
  const others = placed.problems.flatMap(({ problem, box }) => (problem.id === id ? [] : [box]));
  const { spot, guides } = snapTo({ ...moved.box, ...at }, others);
  return { place: spot, guides };
}

/** The board as it would be, so that the others make room before anything is saved. */
export function withCardAt(problems: readonly ProblemLook[], id: string, home: Home) {
  const moved = problems.flatMap(({ cards }) => cards).find((card) => card.id === id);
  if (!moved) return [...problems];
  const card = { ...moved, place: home.place };
  return problems.map((problem) => {
    const here = problem.cards.some((one) => one.id === id);
    const goesHere = problem.id === home.problem;
    if (!here && !goesHere) return problem;
    // It keeps its turn in its own problem, and comes last in another one.
    const cards = here
      ? problem.cards.flatMap((one) => (one.id === id ? (goesHere ? [card] : []) : [one]))
      : [...problem.cards, card];
    return Object.assign({}, problem, { cards });
  });
}

export const withProblemAt = (problems: readonly ProblemLook[], id: string, place: Point) =>
  problems.map((problem) => (problem.id === id ? Object.assign({}, problem, { place }) : problem));
