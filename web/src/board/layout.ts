/* From how tall the cards are to where everything stands. */
import { CARD_WIDTH, PROBLEM_HEAD, STACK_HEIGHT } from "../theme/sizes";
import { arrange, type Box } from "./arrange";
import { type CardLook, columnOf, type ProblemLook } from "./look";
import type { Spot } from "./move";
import type { Links } from "./threads";
import type { Scene } from "./wires";

export type Heights = ReadonlyMap<string, number>;

/** With the files under it. */
const fullHeight = (card: CardLook, heights: Heights) =>
  (heights.get(card.id) ?? 0) + (card.stack ? STACK_HEIGHT : 0);

export type Placed = {
  problems: { problem: ProblemLook; box: Box }[];
  cards: (Spot & { card: CardLook; height: number; inProblem: Box; problemHeight: number })[];
};

export function layOut(problems: readonly ProblemLook[], heights: Heights): Placed {
  const arranged = arrange(
    problems.map(({ id, place, cards }) => ({
      id,
      place,
      headHeight: PROBLEM_HEAD,
      cards: cards.map((card) => ({
        id: card.id,
        column: columnOf(card.kind),
        height: fullHeight(card, heights),
        place: card.place,
      })),
    })),
  );
  const placed: Placed = { problems: [], cards: [] };
  for (const problem of problems) {
    const stands = arranged.get(problem.id);
    if (!stands) continue;
    const { box, cards } = stands;
    placed.problems.push({ problem, box });
    for (const card of problem.cards) {
      const { x, y } = cards.get(card.id) ?? { x: 0, y: 0 };
      const size = { width: CARD_WIDTH, height: fullHeight(card, heights) };
      placed.cards.push({
        id: card.id,
        problem: problem.id,
        card,
        height: heights.get(card.id) ?? 0,
        inProblem: { x, y, ...size },
        box: { x: box.x + x, y: box.y + y, ...size },
        problemHeight: box.height,
      });
    }
  }
  return placed;
}

/** What the threads and links need of it. */
export function sceneOf(placed: Placed, links: Links, current: string | null): Scene {
  const problems = new Map(placed.problems.map(({ problem, box }) => [problem.id, box]));
  const cards = new Map(placed.cards.map((spot) => [spot.id, spot]));
  const stands = placed.cards.flatMap(({ id, box, height, inProblem, problem }) => {
    const around = problems.get(problem);
    return around ? [[id, { box, height, inProblem, problem: around }] as const] : [];
  });
  return {
    ...links,
    stands: new Map(stands),
    problemOf: (card) => cards.get(card)?.problem,
    current,
  };
}
