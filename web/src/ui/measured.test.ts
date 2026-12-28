import { expect, test } from "vitest";

import { newRun } from "../api/fake/newRun";
import type { Slas } from "../generated/analysis/Slas";
import { against, numbersOf, overIn, roundUp, typedNumber } from "./measured";

const run = newRun(false);
const mean = (values: readonly number[]) =>
  values.reduce((sum, value) => sum + value, 0) / values.length;

test("the phases together hold every point of the chart once", () => {
  const edges = [600_000, 3_000_000];
  const numbers = numbersOf(run.points, edges, run.lasts);
  const counts = numbers.map(
    ({ from, to }, index) =>
      run.points.at.filter((at) => at >= from && (at < to || (index === 2 && at === to))).length,
  );
  expect(counts.reduce((sum, count) => sum + count, 0)).toBe(run.points.at.length);
  const all = numbers.reduce((sum, { p90 }, index) => sum + (p90 ?? 0) * (counts[index] ?? 0), 0);
  expect(all / run.points.at.length).toBeCloseTo(mean(run.points.p90), 6);
});

test("the numbers of a phase are the averages of its points", () => {
  const [, steady] = numbersOf(run.points, run.edges, run.lasts);
  const [from = 0, to = 0] = run.edges;
  const inside = run.points.p90.filter((_, index) => {
    const at = run.points.at[index] ?? 0;
    return at >= from && at < to;
  });
  expect(steady?.p90).toBeCloseTo(mean(inside), 6);
});

test("a phase without time has no numbers", () => {
  const [first] = numbersOf(run.points, [0, 3_000_000], run.lasts);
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
  expect(overIn(run.actions, sla)).toBe(2);
});

test("a limit that isn't set isn't checked", () => {
  const slow = { name: "Login", average: 9_000, p90: 9_000, failed: 0.02 };
  const none = { average: null, percentiles: {}, error_rate: null };
  expect(against(slow, { default: none, overrides: {} }).over).toBe(false);
  const { broken } = against(slow, { default: { ...none, error_rate: 10_000 }, overrides: {} });
  expect(broken).toEqual(["failed"]);
});

test("an axis ends on a number whose half is round too", () => {
  expect([0, 0.13, 1, 1_500, 3_100, 8_200].map(roundUp)).toEqual([1, 0.2, 1, 2_000, 4_000, 10_000]);
});

test("in a field for whole numbers, a comma can part the thousands", () => {
  expect(["1,000", "1.500", "12,000", "0,5"].map((typed) => typedNumber(typed, true))).toEqual([
    1_000, 1_500, 12_000, 0.5,
  ]);
});

test("a number may be typed with a comma", () => {
  expect(
    ["1000", " 0,5 ", "1.5", "", "2s", "-1", "1e3"].map((typed) => typedNumber(typed)),
  ).toEqual([1_000, 0.5, 1.5, null, null, null, null]);
});
