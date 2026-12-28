/* The two demo boards: what their cards say, and that keys reach all of them. */
import { expect, test } from "vitest";

import { checkout } from "../api/fake/checkout";
import { incidents } from "../api/fake/incidents";
import type { Amount } from "../generated/board/Amount";
import { againstLimit, amountText } from "./amounts";
import type { Box } from "./arrange";
import { fit, labelOf, levelOf, middleOf, onScreen, sees, zoomAround } from "./camera";
import { detailOf } from "./detail";
import { layOut } from "./layout";
import { fadedBy, lookAt } from "./look";
import { type Direction, nearest, nextProblem } from "./move";

const demos = { checkout: checkout(), incidents: incidents() };

/** Heights like those a browser finds, a little different for each card. */
function placed(name: keyof typeof demos) {
  const looks = lookAt(demos[name]);
  const cards = looks.flatMap((problem) => problem.cards);
  const heights = new Map(
    cards.map(({ id, value, kind, title }, index) => {
      const least = value ? 170 : kind === "note" ? 66 : 110;
      return [id, least + Math.ceil(title.length / 28) * 22 + (index % 5) * 18];
    }),
  );
  return { looks, cards: layOut(looks, heights).cards };
}

test("the demo boards have what they are meant to show", () => {
  const { looks, cards } = placed("checkout");
  expect(looks).toHaveLength(10);
  expect(cards.filter(({ card }) => card.forYou)).toHaveLength(10);
  const lines = Object.fromEntries(looks.map(({ name, line }) => [name, line]));
  expect(lines).toMatchObject({
    "Checkout is slow": "1 for you. Explained: Missing index on orders.customer_id",
    "Search slows above 800 users": "3 for you. 1 idea open",
    "Everything else that changed": "Nothing to do",
  });

  const big = placed("incidents");
  expect(big.looks).toHaveLength(40);
  expect(big.cards).toHaveLength(200);
});

test("a card reads as one sentence", () => {
  const sentences = placed("checkout").cards.map(({ card }) => card.sentence);
  expect(sentences).toContain("Hypothesis: Connection pool exhausted. Confirmed. 8 files.");
  expect(sentences).toContain("Symptom: 4.2 s Checkout p90. Stress, 14:31. 3 actions.");
  expect(sentences).toContain(
    "Open question: Which pool size runs in production. Needs an answer.",
  );
});

test("what failed because of a symptom is named by its card", () => {
  const campaign = demos.checkout;
  const names = () =>
    Object.keys(campaign.board.nodes).flatMap((id) => detailOf(campaign, id)?.failed ?? []);
  const elements = Object.values(campaign.board.nodes).flatMap((node) => {
    const kind = node?.content.kind;
    return kind?.type === "symptom" ? kind.consequences.map((it) => it.element) : [];
  });
  expect(names().map(({ id }) => id)).toEqual(elements);
  expect(names().some(({ id, name }) => name === "" || name === id)).toBe(false);
});

test("a request without a script has its own row, and an old card shows what it has", () => {
  const campaign = structuredClone(demos.checkout);
  const symptom = Object.values(campaign.board.nodes).find(
    (node) => node?.content.kind.type === "symptom",
  );
  if (symptom?.content.kind.type !== "symptom") throw new Error("no symptom");
  const failed = { failed_samples: 2, via: [] };
  symptom.content.kind.consequences = [
    { ...failed, element: null, name: "Pay" },
    { ...failed, element: null, name: "Pay" },
    { ...failed, element: "an-element" },
  ];
  expect(detailOf(campaign, symptom.id)?.failed).toEqual([
    { id: "0", name: "Pay", count: 2 },
    { id: "1", name: "Pay", count: 2 },
    { id: "an-element", name: "an-element", count: 2 },
  ]);
});

const time = (millis: number): Amount => ({ type: "time", millis });
const share = (ratio: number): Amount => ({ type: "share", ratio });
const rate = (thousandths: number): Amount => ({ type: "per_second", thousandths });

test("a value is written with its unit, and next to its limit", () => {
  expect([900, 4200, 720_000, 5_400_000].map((millis) => amountText(time(millis)))).toEqual([
    "900 ms",
    "4.2 s",
    "12 min",
    "1.5 h",
  ]);
  expect(againstLimit(time(4200), time(2000))).toEqual({
    line: "2.2 s over the SLA",
    within: false,
  });
  expect(againstLimit(time(1900), time(2000))).toEqual({ line: "100 ms left", within: true });
  expect(againstLimit(share(24_000), share(10_000))).toEqual({ line: "1% allowed", within: false });
  expect(againstLimit(rate(412_000), rate(600_000))).toEqual({
    line: "600/s expected",
    within: false,
  });
});

type Filter = Parameters<typeof fadedBy>[1];

const DIRECTIONS: Direction[] = ["left", "right", "up", "down"];

test.each(["checkout", "incidents"] as const)("arrow keys reach every card of %s", (name) => {
  const { cards } = placed(name);
  const boxes = new Map(cards.map(({ id, box }) => [id, box]));
  const start = cards[0]?.id ?? "";
  const reached = new Set([start]);
  // A set also visits what is added on the way.
  for (const id of reached) {
    const from = boxes.get(id);
    if (!from) continue;
    for (const direction of DIRECTIONS) {
      const next = nearest(from, direction, cards);
      if (next) reached.add(next);
    }
  }
  expect(reached.size).toBe(cards.length);
});

test("page keys visit every problem, and skip one where everything is faded", () => {
  const { looks, cards } = placed("incidents");
  const order = looks.map(({ id }) => id);
  const problemOf = new Map(cards.map(({ id, problem }) => [id, problem]));
  const visit = (step: 1 | -1, spots: typeof cards) => {
    const visited: (string | undefined)[] = [];
    let at: string | undefined;
    for (let index = 0; index < order.length; index += 1) {
      at = problemOf.get(nextProblem(order, at, step, spots) ?? "");
      visited.push(at);
    }
    return visited;
  };
  expect(visit(1, cards)).toEqual(order);
  expect(visit(-1, cards)).toEqual(order.toReversed());

  const without = cards.filter(({ problem }) => problem !== order[1]);
  expect(visit(1, without).slice(0, 2)).toEqual([order[0], order[2]]);
  expect(nextProblem(order, order[0], 1, [])).toBeUndefined();
});

test("a filter fades cards, and one without a run goes with its problem", () => {
  const { looks, cards } = placed("checkout");
  const all: Filter = { run: null, forYou: false, search: "" };
  const shown = (filter: Partial<Filter>) => {
    const faded = fadedBy(looks, { ...all, ...filter });
    return cards.flatMap(({ id, card }) => (faded.has(id) ? [] : [card.title || card.body]));
  };
  expect(shown({})).toHaveLength(cards.length);
  expect(shown({ forYou: true })).toHaveLength(10);
  expect(shown({ search: " INDEX " })).toContain("Missing index on orders.customer_id");
  expect(shown({ search: "no such words" })).toEqual([]);

  const peak = demos.checkout.runs.find(({ name }) => name === "Peak")?.id ?? null;
  const inPeak = shown({ run: peak });
  expect(inPeak).toContain("503 on checkout");
  expect(inPeak).toContain("Wait 10 s and never resend a checkout");
  expect(inPeak).not.toContain("Login fails for 40 s");
  expect(inPeak).not.toContain("Limit the token cache, and give it 1 GB");
});

test("the camera shows all of a box, and zooms around a spot", () => {
  const screen = { width: 1440, height: 846 };
  const box: Box = { x: -200, y: 50, width: 4420, height: 2500 };
  const view = fit(box, screen);
  expect(sees(view, box, screen)).toBe(true);
  expect(fit({ ...box, width: 100, height: 100 }, screen).zoom).toBe(1);

  const spot = { x: 300, y: 200 };
  const closer = zoomAround(view, spot, 1.3);
  const under = { x: (spot.x - view.x) / view.zoom, y: (spot.y - view.y) / view.zoom };
  expect(onScreen(closer, under).x).toBeCloseTo(spot.x);
  expect(onScreen(closer, under).y).toBeCloseTo(spot.y);
  expect(zoomAround(view, middleOf(box), 1000).zoom).toBe(1.6);
});

test("there are three levels, and a name keeps its size on the screen in the last", () => {
  expect([1, 0.63, 0.62, 0.34, 0.33].map(levelOf)).toEqual(["near", "near", "mid", "mid", "far"]);
  expect(labelOf(0.3) * 0.3).toBeCloseTo(labelOf(0.15) * 0.15);
});
