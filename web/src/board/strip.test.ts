import { expect, test } from "vitest";

import { checkoutStart } from "../api/fake/checkout";
import { barsUnder, timedSymptoms } from "./strip";

const { campaign } = checkoutStart();
const symptoms = Object.values(campaign.board.nodes).flatMap((node) =>
  node?.content.kind.type === "symptom" ? [{ node, kind: node.content.kind }] : [],
);

const at = (id: string, start: number, end: number) =>
  ({ id, name: id, start, end, tone: "cause" }) as const;

test("every symptom of the run with a time is there, in its order, and none of another run", () => {
  for (const run of campaign.runs) {
    const own = symptoms.filter(({ kind }) => kind.run === run.id && kind.time);
    const found = timedSymptoms(campaign, run.id);
    expect(new Set(found.map(({ id }) => id))).toEqual(new Set(own.map(({ node }) => node.id)));
    const starts = found.map(({ start }) => start);
    expect(starts).toEqual(starts.toSorted((a, b) => a - b));
  }
  expect(symptoms.some(({ kind }) => kind.time)).toBe(true);
});

test("a card is there under its own title, and a suggested one isn't", () => {
  const one = symptoms.find(({ kind }) => kind.time);
  if (!one) throw new Error("The demo has symptoms with a time");
  const { node, kind } = one;
  const content = { ...node.content, title: "Renamed by hand" };
  const nodes = { ...campaign.board.nodes, [node.id]: { ...node, content } };
  const renamed = { ...campaign, board: { ...campaign.board, nodes } };
  const names = timedSymptoms(renamed, kind.run).map(({ name }) => name);
  expect(names).toContain("Renamed by hand");
  const none = { ...campaign, board: { ...campaign.board, nodes: {} } };
  expect(timedSymptoms(none, kind.run)).toEqual([]);
});

test("three get a bar, and the others are counted, also those outside the run", () => {
  const run = { start: 1000, end: 2000 };
  const all = [at("before", 100, 200), at("a", 900, 1100), at("b", 1200, 1300)];
  const { spans, more } = barsUnder([...all, at("c", 1900, 2500), at("d", 1950, 1960)], run);
  expect(spans).toMatchObject([
    { id: "a", from: 0, to: 100 },
    { id: "b", from: 200, to: 300 },
    { id: "c", from: 900, to: 1000 },
  ]);
  expect(more).toBe(2);
  expect(barsUnder(all, run).more).toBe(1);
});
