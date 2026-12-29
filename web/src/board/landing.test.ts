import { expect, test } from "vitest";

import { checkout } from "../api/fake/checkout";
import { CARD_WIDTH, PROBLEM_HEAD, PROBLEM_PADDING } from "../theme/sizes";
import { landCard, landProblem, withCardAt } from "./landing";
import { keepInPlace, layOut } from "./layout";
import { lookAt } from "./look";

const problems = lookAt(checkout());
const heights = new Map(problems.flatMap(({ cards }) => cards.map(({ id }) => [id, 150] as const)));
const placed = layOut(problems, heights);
const [first, second] = placed.problems;
const [card, other] = placed.cards;
if (!first || !second || !card || !other) throw new Error("the demo board is empty");

test("a card lines up with another one that is near", () => {
  const landing = landCard(placed, card.id, { x: other.box.x + 7, y: other.box.y + 400 });
  expect(landing?.home.place?.x).toBe(other.inProblem.x);
  const [guide] = landing?.guides ?? [];
  expect(guide?.from.x).toBe(other.box.x);
  expect(guide?.to.x).toBe(other.box.x);
});

test("a card can go to another problem, but never over its name", () => {
  const { x, y } = second.box;
  const landing = landCard(placed, card.id, { x: x - CARD_WIDTH / 4, y });
  expect(landing?.home.problem).toBe(second.problem.id);
  expect(landing?.home.place?.x).toBeGreaterThanOrEqual(PROBLEM_PADDING);
  expect(landing?.home.place?.y).toBeGreaterThanOrEqual(PROBLEM_HEAD);
});

test("a card over no problem has nowhere to land", () => {
  expect(landCard(placed, card.id, { x: -5000, y: -5000 })).toBeNull();
});

test("where a card lands is where it stands afterwards", () => {
  const landing = landCard(placed, card.id, { x: other.box.x + 40, y: other.box.y + 60 });
  if (!landing) throw new Error("it has nowhere to land");
  const moved = withCardAt(problems, card.id, landing.home);
  const after = layOut(moved, heights).cards.find(({ id }) => id === card.id);
  expect(after?.inProblem).toMatchObject(landing.home.place ?? {});
});

test("a problem lines up with the others", () => {
  const landing = landProblem(placed, first.problem.id, { x: 9000, y: second.box.y + 5 });
  expect(landing).toMatchObject({ place: { x: 9000, y: second.box.y } });
});

test("a card that goes to another problem leaves its own", () => {
  const there = { problem: second.problem.id, place: { x: 400, y: 300 } };
  const [from, into] = withCardAt(problems, card.id, there);
  expect(from?.cards.some(({ id }) => id === card.id)).toBe(false);
  expect(into?.cards.at(-1)).toMatchObject({ id: card.id, place: there.place });
});

test("the problem that a card goes to stays where it stood", () => {
  // One card each, so a second column changes how they fill the board.
  const small = Array.from({ length: 14 }, (_, index) =>
    Object.assign({}, first.problem, {
      id: `problem ${index}`,
      cards: [Object.assign({}, card.card, { id: `card ${index}`, place: null })],
    }),
  );
  const tall = new Map(small.map((_, index) => [`card ${index}`, 150]));
  const before = layOut(small, tall);
  const boxIn = (all: typeof before, id: string) =>
    all.problems.find(({ problem }) => problem.id === id)?.box;
  let jumped = 0;
  for (const { id, cards } of small) {
    const place = { x: PROBLEM_PADDING + 2 * CARD_WIDTH, y: PROBLEM_HEAD };
    const moved = withCardAt(small, cards[0]?.id ?? "", { problem: id, place });
    const { x, y } = boxIn(before, id) ?? {};
    const loose = boxIn(layOut(moved, tall), id);
    if (loose?.x !== x || loose?.y !== y) jumped += 1;
    const kept = layOut(keepInPlace(moved, tall, id, before), tall);
    expect(boxIn(kept, id)).toMatchObject({ x, y });
  }
  expect(jumped).toBeGreaterThan(0);
});
