import { expect, test } from "vitest";

import { checkoutStart } from "../api/fake/checkout";
import { inMemory } from "../api/fake/memory";
import { fill, text } from "../text/en";
import { linkOp, waysBetween } from "./connect";
import { newId } from "./ids";

const words = text.board.connect;
const { campaign } = checkoutStart();
const named = (title: string) => {
  const node = Object.values(campaign.board.nodes).find((one) => one?.content.title === title);
  if (!node) throw new Error(`no card is called ${title}`);
  return node.id;
};
const locks = named("Locks on the orders table");
const index = named("Missing index on orders.customer_id");
const pool = named("Connection pool exhausted");
const change = named("Pool raised from 20 to 50");
const ruledOut = named("Garbage collection pauses");

test("both ways round are offered when both make sense", () => {
  const found = waysBetween(campaign, locks, pool);
  const names = { from: "Locks on the orders table", to: "Connection pool exhausted" };
  expect(found).toMatchObject({
    ways: [
      { kind: "causes", sentence: fill(words.explains, names) },
      { kind: "causes", sentence: fill(words.explains, { from: names.to, to: names.from }) },
    ],
  });
});

test("the order of the two cards doesn't matter", () => {
  const found = waysBetween(campaign, locks, index);
  expect(found).toMatchObject({ ways: [{ kind: "causes", from: index, to: locks }] });
});

test("what can't be connected says why", () => {
  expect(waysBetween(campaign, pool, pool)).toEqual({ refused: words.itself });
  expect(waysBetween(campaign, pool, index)).toEqual({ refused: words.there });
  expect(waysBetween(campaign, pool, ruledOut)).toEqual({ refused: words.ruledOut });
  expect(waysBetween(campaign, change, index)).toEqual({ refused: words.change });
});

test("every way that is offered works", async () => {
  const ids = Object.keys(campaign.board.nodes);
  const card = (id: string) => campaign.board.nodes[id]?.content.kind.type !== "evidence";
  const cards = ids.filter(card).slice(0, 24);
  const ways = cards.flatMap((one) =>
    cards.flatMap((other) => {
      const found = waysBetween(campaign, one, other);
      return "ways" in found ? found.ways : [];
    }),
  );
  expect(ways.length).toBeGreaterThan(20);
  await Promise.all(
    ways.map(async (way) => {
      await inMemory(checkoutStart()).change([linkOp(way, newId())]);
    }),
  );
});
