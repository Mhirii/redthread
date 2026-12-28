import { expect, test } from "vitest";

import type { Slas } from "../../generated/analysis/Slas";
import { overOf } from "../../ui/readResult";
import { against, measured, newRun, numbersOf } from "./newRun";

const run = newRun(false);
const points = measured();
const mean = (values: readonly number[]) =>
  values.reduce((sum, value) => sum + value, 0) / values.length;

test("the phases together hold every point of the chart once", () => {
  const edges = [600_000, 3_000_000];
  const numbers = numbersOf(points, edges, run.lasts);
  const counts = numbers.map(
    ({ from, to }, index) =>
      points.at.filter((at) => at >= from && (at < to || (index === 2 && at === to))).length,
  );
  expect(counts.reduce((sum, count) => sum + count, 0)).toBe(points.at.length);
  const all = numbers.reduce((sum, { p90 }, index) => sum + (p90 ?? 0) * (counts[index] ?? 0), 0);
  expect(all / points.at.length).toBeCloseTo(mean(points.p90), 6);
});

test("the numbers of a phase are the averages of its points", () => {
  const [, steady] = numbersOf(points, run.edges, run.lasts);
  const [from = 0, to = 0] = run.edges;
  const inside = points.p90.filter((_, index) => {
    const at = points.at[index] ?? 0;
    return at >= from && at < to;
  });
  expect(steady?.p90).toBeCloseTo(mean(inside), 6);
});

test("a phase without time has no numbers", () => {
  const [first] = numbersOf(points, [0, 3_000_000], run.lasts);
  expect(first).toMatchObject({ p90: null, failed: null });
});

test("an action is over any of its limits, and its own limits count first", () => {
  const sla: Slas = {
    default: { average: 1_000, percentiles: { 90: 2_000 }, error_rate: 10_000 },
    overrides: { Export: { average: 5_000, percentiles: { 90: 10_000 }, error_rate: null } },
  };
  const fine = { name: "Login", average: 900, p90: 1_900, failed: 0.01 };
  expect(against(fine, sla).over).toBe(false);
  expect(against({ ...fine, average: 1_001 }, sla).over).toBe(true);
  expect(against({ ...fine, failed: 0.011 }, sla).over).toBe(true);
  expect(against({ ...fine, name: "Export", p90: 6_000 }, sla).over).toBe(false);
  const { judged } = run.analyze(sla, run.edges);
  expect(judged && overOf(judged)).toEqual({ over: 2, all: 7, tooFew: 0 });
});

test("a limit that isn't set isn't checked", () => {
  const slow = { name: "Login", average: 9_000, p90: 9_000, failed: 0.02 };
  const none = { average: null, percentiles: {}, error_rate: null };
  expect(against(slow, { default: none, overrides: {} }).over).toBe(false);
  const { broken } = against(slow, { default: { ...none, error_rate: 10_000 }, overrides: {} });
  expect(broken).toEqual(["failed"]);
});
