import { expect, test } from "vitest";

import { CARD_GAP, CARD_WIDTH, PROBLEM_GAP, PROBLEM_HEAD, PROBLEM_PADDING } from "../theme/sizes";
import { around, fit } from "./camera";
import { arrange, type ArrangedProblem, type Box, type Card, type Problem } from "./arrange";

/** The same numbers for the same seed, so that a board that fails can be built again. */
function randomFrom(seed: number) {
  let state = seed;
  const next = () => {
    state = (state * 48_271) % 2_147_483_647;
    return state / 2_147_483_647;
  };
  // Close seeds start with close numbers.
  for (let skipped = 0; skipped < 5; skipped += 1) next();
  return {
    chance: (share: number) => next() < share,
    between: (least: number, most: number) => least + Math.floor(next() * (most - least + 1)),
  };
}
type Random = ReturnType<typeof randomFrom>;

const LEFT = PROBLEM_PADDING;
const COLUMNS = [0, 1, 2, 3] as const;

function randomCard(random: Random, id: string, placed: number): Card {
  return {
    id,
    column: COLUMNS[random.between(0, 3)] ?? 0,
    // From one short line to a very long name with files under it.
    height: random.between(60, 900),
    place: random.chance(placed)
      ? { x: random.between(LEFT, 1400), y: random.between(PROBLEM_HEAD, 2500) }
      : null,
  };
}

function randomBoard(seed: number, problems = 0): Problem[] {
  const random = randomFrom(seed);
  const placed = random.between(0, 10) / 10;
  return Array.from({ length: problems || random.between(0, 14) }, (_, index) => ({
    id: `p${index}`,
    headHeight: random.between(40, 420),
    cards: Array.from({ length: random.between(0, 12) }, (__, card) =>
      randomCard(random, `p${index}c${card}`, placed),
    ),
    place: random.chance(placed / 2)
      ? { x: random.between(-3000, 6000), y: random.between(-3000, 6000) }
      : null,
  }));
}

const seeds = Array.from({ length: 500 }, (_, seed) => seed + 1);

function get<T>(map: Map<string, T>, id: string): T {
  const found = map.get(id);
  if (found === undefined) throw new Error(`${id} is missing`);
  return found;
}

const cardBoxes = (problem: Problem, { cards }: ArrangedProblem): Box[] =>
  problem.cards.map(({ id, height }) => ({ ...get(cards, id), width: CARD_WIDTH, height }));

const overlap = (a: Box, b: Box) =>
  a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height;

const overlaps = (boxes: Box[]) =>
  boxes.flatMap((a, index) => boxes.slice(index + 1).filter((b) => overlap(a, b)));

/** What is wrong with a board, by the number it was made from. */
function faults(seed: number, problems: Problem[]): string[] {
  const arranged = arrange(problems);
  const found: string[] = [];
  const check = (fine: boolean, what: string) => {
    if (!fine) found.push(`seed ${seed}: ${what}`);
  };
  check(arranged.size === problems.length, "a problem is missing");
  check(overlaps([...arranged.values()].map(({ box }) => box)).length === 0, "problems overlap");
  for (const problem of problems) {
    const here = get(arranged, problem.id);
    const boxes = cardBoxes(problem, here);
    const top = Math.max(PROBLEM_HEAD, problem.headHeight);
    const right = here.box.width - PROBLEM_PADDING;
    const bottom = here.box.height - PROBLEM_PADDING;
    check(overlaps(boxes).length === 0, `cards overlap in ${problem.id}`);
    check(here.box.height >= problem.headHeight, `the name of ${problem.id} doesn't fit`);
    for (const { x, y, width, height } of boxes) {
      check(y >= top, `a card covers the name of ${problem.id}`);
      const inside = x >= PROBLEM_PADDING && x + width <= right && y + height <= bottom;
      check(inside, `a card stands outside ${problem.id}`);
    }
  }
  return found;
}

test("nothing ever overlaps, stands outside its problem or covers a name", () => {
  expect(seeds.flatMap((seed) => faults(seed, randomBoard(seed)))).toEqual([]);
});

test("forty incidents with long names and many cards don't overlap", () => {
  expect(seeds.slice(0, 50).flatMap((seed) => faults(seed, randomBoard(seed, 40)))).toEqual([]);
});

test("the same board is always arranged the same way", () => {
  for (const seed of seeds.slice(0, 50)) {
    expect(arrange(randomBoard(seed))).toEqual(arrange(randomBoard(seed)));
  }
});

test("a placed card or problem never moves, unless it covers another placed one", () => {
  let checked = 0;
  for (const seed of seeds) {
    const problems = randomBoard(seed);
    const arranged = arrange(problems);
    for (const problem of problems) {
      const { cards } = get(arranged, problem.id);
      const top = Math.max(PROBLEM_HEAD, problem.headHeight);
      const placed = problem.cards.flatMap(({ id, height, place }) =>
        place ? [{ id, ...place, width: CARD_WIDTH, height }] : [],
      );
      for (const card of placed) {
        const alone = placed.every((other) => other === card || !overlap(card, other));
        if (!alone || card.y < top) continue;
        expect(get(cards, card.id)).toEqual({ x: card.x, y: card.y });
        checked += 1;
      }
    }
    const placed = problems.flatMap(({ id, place }) =>
      place ? [{ id, ...get(arranged, id).box, ...place }] : [],
    );
    for (const problem of placed) {
      if (placed.some((other) => other !== problem && overlap(problem, other))) continue;
      expect(get(arranged, problem.id).box).toMatchObject({
        x: problem.x,
        y: problem.y,
      });
      checked += 1;
    }
  }
  expect(checked).toBeGreaterThan(1000);
});

const card = (id: string, column: Card["column"], more: Partial<Card> = {}): Card => ({
  id,
  column,
  height: 100,
  place: null,
  ...more,
});
const problem = (id: string, cards: Card[], more: Partial<Problem> = {}): Problem => ({
  id,
  headHeight: 60,
  cards,
  place: null,
  ...more,
});
const cardsOf = (cards: Card[]) => get(arrange([problem("p", cards)]), "p").cards;
const step = CARD_WIDTH + CARD_GAP.x;

test("of two placed cards that overlap, the lower one is shown further down", () => {
  const placed = [
    card("low", 0, { place: { x: LEFT, y: 250 } }),
    card("high", 0, { place: { x: LEFT, y: 200 } }),
    // The place where the lower one would go is taken, and stays so.
    card("next", 0, { place: { x: LEFT, y: 340 } }),
  ];
  expect(Object.fromEntries(cardsOf(placed))).toEqual({
    high: { x: LEFT, y: 200 },
    next: { x: LEFT, y: 340 },
    low: { x: LEFT, y: 440 + CARD_GAP.y },
  });
});

test("ideas flow from left to right, without empty columns", () => {
  const cards = cardsOf([card("symptom", 0), card("cause", 2), card("fix", 3)]);
  expect(["symptom", "cause", "fix"].map((id) => get(cards, id).x)).toEqual([
    LEFT,
    LEFT + step,
    LEFT + 2 * step,
  ]);
});

const xs = (cards: Map<string, { x: number }>) =>
  ["a", "b", "c", "d"].map((id) => get(cards, id).x);

test("many cards of one kind stand in two columns when there is room", () => {
  const changes = ["a", "b", "c", "d"].map((id) => card(id, 0));
  expect(xs(cardsOf([...changes, card("note", 3)]))).toEqual([
    LEFT,
    LEFT,
    LEFT + step,
    LEFT + step,
  ]);
  expect(xs(cardsOf([...changes, card("idea", 1), card("note", 3)]))).toEqual([
    LEFT,
    LEFT,
    LEFT,
    LEFT,
  ]);
});

test("cards in the way of a placed one move down, and go back when it leaves", () => {
  const others = [card("a", 0), card("b", 0), card("c", 1)];
  const before = cardsOf([...others, card("moved", 1)]);
  const during = cardsOf([...others, card("moved", 1, { place: { x: LEFT, y: PROBLEM_HEAD } })]);
  expect(get(during, "a").y).toBe(PROBLEM_HEAD + 100 + CARD_GAP.y);
  expect(get(during, "b").y).toBe(get(during, "a").y + 100 + CARD_GAP.y);
  expect(get(during, "c")).toEqual(get(before, "c"));
  expect(cardsOf([...others, card("moved", 1)])).toEqual(before);
});

/** So many problems with this many columns of cards. */
const alike = (count: number, columns: number) =>
  Array.from({ length: count }, (_, index) =>
    problem(
      `p${index}`,
      COLUMNS.slice(0, columns).map((column) => card(`p${index}c${column}`, column)),
    ),
  );
const boxesOf = (problems: Problem[]) => [...arrange(problems).values()].map(({ box }) => box);
const SCREEN = { width: 1440, height: 850 };
const shownAt = (problems: Problem[]) => fit(around(boxesOf(problems)), SCREEN).zoom;

test("a problem is as wide as its columns of cards, one at least", () => {
  const widths = [1, 2, 3, 4].map((columns) => boxesOf(alike(1, columns))[0]?.width);
  const one = 2 * PROBLEM_PADDING + CARD_WIDTH;
  expect(widths).toEqual([one, one + step, one + 2 * step, one + 3 * step]);
  expect(boxesOf(alike(1, 0))[0]?.width).toBe(one);
});

test("the board fills a wide screen, so that much of it can be read", () => {
  expect(shownAt(alike(14, 1))).toBeGreaterThan(0.34);
  expect(shownAt(alike(40, 4))).toBeGreaterThanOrEqual(0.12);
});

test("problems stand in their order, each at the highest free place", () => {
  const [first, second, third] = boxesOf(alike(3, 1));
  expect([first?.y, second?.y, third?.y]).toEqual([0, 0, 0]);
  expect(second?.x).toBe((first?.width ?? 0) + PROBLEM_GAP);
  expect(third?.x).toBe(2 * (second?.x ?? 0));
});

test("problems that weren't placed make room for one that was", () => {
  const arranged = arrange([
    problem("free", [card("a", 0)]),
    problem("placed", [card("b", 0)], { place: { x: 100, y: 0 } }),
  ]);
  const placed = get(arranged, "placed");
  expect(placed.box).toMatchObject({ x: 100, y: 0 });
  expect(get(arranged, "free").box).toMatchObject({
    x: 100 + placed.box.width + PROBLEM_GAP,
    y: 0,
  });
});
