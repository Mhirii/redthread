/* Where everything on the board stands. A plain function: the same sizes and places always give the
   same board, and what a person placed is where they put it. It writes nothing. */
import {
  BOARD_SHAPE,
  CARD_GAP,
  CARD_GAP_LEAST,
  CARD_WIDTH,
  COLUMN_DROP,
  PROBLEM_GAP,
  PROBLEM_HEAD,
  PROBLEM_LEAST_HEIGHT,
  PROBLEM_PADDING,
} from "../theme/sizes";

export type Point = { x: number; y: number };
export type Box = Point & { width: number; height: number };

export type Card = {
  id: string;
  /** From left to right, as ideas flow: 0 for symptoms and changes, up to 3 for recommendations. */
  column: 0 | 1 | 2 | 3;
  /** With the files under it. */
  height: number;
  /** Inside its problem, when a person placed it. */
  place: Point | null;
};

export type Problem = {
  id: string;
  /** Of its name and the line below, which can wrap. */
  headHeight: number;
  cards: readonly Card[];
  /** On the board, when a person placed it. */
  place: Point | null;
};

export type ArrangedProblem = {
  box: Box;
  /** Inside the problem, by card. */
  cards: Map<string, Point>;
};

type Item = { id: string; box: Box };
type Gap = { x: number; y: number };

/** Touching isn't overlapping. */
function overlap(a: Box, b: Box, gap: Gap): boolean {
  return (
    a.x < b.x + b.width + gap.x &&
    b.x < a.x + a.width + gap.x &&
    a.y < b.y + b.height + gap.y &&
    b.y < a.y + a.height + gap.y
  );
}

/** The same box, moved down until it is clear of the others. */
function below(box: Box, others: readonly Box[], gap: Gap): Box {
  let { y } = box;
  for (;;) {
    const here = { x: box.x, y, width: box.width, height: box.height };
    const inTheWay = others.find((other) => overlap(here, other, gap));
    if (!inTheWay) return here;
    y = inTheWay.y + inTheWay.height + gap.y;
  }
}

const NO_GAP: Gap = { x: 0, y: 0 };

/** What people placed stays there. Where two overlap, because a text or a typeface changed, the
 *  lower one is shown further down. So is one that would stand outside `least`. */
function keepPlaced(placed: readonly Item[], gap: Gap, least: Point | null): Map<string, Box> {
  const inOrder = placed.toSorted(
    (a, b) => a.box.y - b.box.y || a.box.x - b.box.x || (a.id < b.id ? -1 : 1),
  );
  const kept = new Map<string, Box>();
  const aside: Item[] = [];
  for (const { id, box } of inOrder) {
    const inside = !least || (box.x >= least.x && box.y >= least.y);
    if (inside && ![...kept.values()].some((other) => overlap(box, other, NO_GAP))) {
      kept.set(id, box);
    } else if (least) {
      const moved = { ...box, x: Math.max(box.x, least.x), y: Math.max(box.y, least.y) };
      aside.push({ id, box: moved });
    } else aside.push({ id, box });
  }
  // Only now, so that none of them takes the place of one that can stay.
  for (const { id, box } of aside) kept.set(id, below(box, [...kept.values()], gap));
  return kept;
}

/** The cards in columns, without the empty ones. */
function columnsOf(cards: readonly Card[]): Card[][] {
  const columns = [0, 1, 2, 3]
    .map((column) => cards.filter((card) => card.column === column))
    .filter((column) => column.length > 0);
  const [first, ...rest] = columns;
  // Many changes and little else would be one tall column beside an empty half.
  if (first && first.length > 3 && rest.length < 2) {
    const half = Math.ceil(first.length / 2);
    return [first.slice(0, half), first.slice(half), ...rest];
  }
  return columns;
}

const cardBox = (card: Card, { x, y }: Point): Box => ({
  x,
  y,
  width: CARD_WIDTH,
  height: card.height,
});

function arrangeCards(cards: readonly Card[], top: number): Map<string, Box> {
  const placed: Item[] = [];
  for (const card of cards) {
    if (card.place) placed.push({ id: card.id, box: cardBox(card, card.place) });
  }
  const done = keepPlaced(placed, CARD_GAP, { x: PROBLEM_PADDING, y: top });
  const inTheWay = [...done.values()];

  const columns = columnsOf(cards);
  // Placed cards count, so that the other columns stay where they are when one is picked up.
  const heights = columns.map((column) =>
    column.reduce((sum, card) => sum + card.height + CARD_GAP.y, -CARD_GAP.y),
  );
  const tallest = Math.max(0, ...heights);
  for (const [index, column] of columns.entries()) {
    const x = PROBLEM_PADDING + index * (CARD_WIDTH + CARD_GAP.x);
    let y = top + Math.min(COLUMN_DROP, (tallest - (heights[index] ?? 0)) / 2);
    for (const card of column) {
      if (card.place) continue;
      const box = below(cardBox(card, { x, y }), inTheWay, { x: CARD_GAP_LEAST, y: CARD_GAP.y });
      done.set(card.id, box);
      y = box.y + box.height + CARD_GAP.y;
    }
  }
  return done;
}

const ONE_COLUMN = 2 * PROBLEM_PADDING + CARD_WIDTH;
const GAP: Gap = { x: PROBLEM_GAP, y: PROBLEM_GAP };

type Sized = { id: string; width: number; height: number };

/** Each at the highest free place, and there as far left as it goes, on a board this wide. */
function fill(
  problems: readonly Sized[],
  placed: readonly Box[],
  across: number,
): Map<string, Box> {
  const taken = [...placed];
  const boxes = new Map<string, Box>();
  const starts = new Set([0]);
  for (const { x, width } of placed) if (x + width >= 0) starts.add(x + width + GAP.x);
  for (const { id, width, height } of problems) {
    let best: Box | null = null;
    for (const x of starts) {
      if (x > 0 && x + width > across) continue;
      const box = below({ x, y: 0, width, height }, taken, GAP);
      if (!best || box.y < best.y || (box.y === best.y && box.x < best.x)) best = box;
    }
    if (!best) continue;
    boxes.set(id, best);
    taken.push(best);
    starts.add(best.x + width + GAP.x);
  }
  return boxes;
}

/** How large it can be shown on a screen of the board's shape. */
function sizeOnScreen(boxes: readonly Box[]): number {
  const left = Math.min(...boxes.map(({ x }) => x));
  const top = Math.min(...boxes.map(({ y }) => y));
  const right = Math.max(...boxes.map(({ x, width }) => x + width));
  const bottom = Math.max(...boxes.map(({ y, height }) => y + height));
  return Math.min(BOARD_SHAPE.width / (right - left), BOARD_SHAPE.height / (bottom - top));
}

/** As wide as shows all of it largest. */
function fillBest(problems: readonly Sized[], placed: readonly Box[]): Map<string, Box> {
  const widest = Math.max(ONE_COLUMN, ...problems.map(({ width }) => width));
  // Behind all that is placed, too.
  const right = Math.max(0, ...placed.map(({ x, width }) => x + width + GAP.x));
  const inOneRow = problems.reduce((sum, { width }) => sum + width + GAP.x, right - GAP.x);
  const all = [...problems, ...placed];
  const area = all.reduce((sum, one) => sum + (one.width + GAP.x) * (one.height + GAP.y), 0);
  // No gaps at all would make it this wide. With gaps it is never twice that.
  const least = Math.sqrt((area * BOARD_SHAPE.width) / BOARD_SHAPE.height);
  let best = new Map<string, Box>();
  let size = 0;
  for (let across = widest; ; across += ONE_COLUMN + GAP.x) {
    if (across >= least / 2 || across >= inOneRow) {
      const boxes = fill(problems, placed, across);
      const now = sizeOnScreen([...placed, ...boxes.values()]);
      if (now > size) [best, size] = [boxes, now];
    }
    if (across >= inOneRow || across > right + 2 * least) return best;
  }
}

/** Every problem and every card. The order of the lists is the order on the board. */
export function arrange(problems: readonly Problem[]): Map<string, ArrangedProblem> {
  const filled = problems.map((problem) => {
    const cards = arrangeCards(problem.cards, Math.max(PROBLEM_HEAD, problem.headHeight));
    let width = ONE_COLUMN;
    let height = Math.max(PROBLEM_LEAST_HEIGHT, problem.headHeight);
    for (const card of cards.values()) {
      width = Math.max(width, card.x + card.width + PROBLEM_PADDING);
      height = Math.max(height, card.y + card.height + PROBLEM_PADDING);
    }
    return { id: problem.id, place: problem.place, cards, width, height };
  });

  const placed: Item[] = [];
  for (const { id, place, width, height } of filled) {
    if (place) placed.push({ id, box: { ...place, width, height } });
  }
  const kept = keepPlaced(placed, GAP, null);
  const free = filled.filter(({ place }) => !place);
  const boxes = new Map([...kept, ...(free.length > 0 ? fillBest(free, [...kept.values()]) : [])]);

  const arranged = new Map<string, ArrangedProblem>();
  for (const { id, cards } of filled) {
    const box = boxes.get(id);
    if (!box) continue;
    const points = new Map([...cards].map(([card, { x, y }]) => [card, { x, y }]));
    arranged.set(id, { box, cards: points });
  }
  return arranged;
}
