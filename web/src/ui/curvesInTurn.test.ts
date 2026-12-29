import { expect, test } from "vitest";

import type { MetricCurve } from "../generated/MetricCurve";
import { curvesInTurn } from "./curvesInTurn";

const fileOf = (file: string, count: number): MetricCurve[] =>
  Array.from({ length: count }, (_, nth) => ({
    file,
    name: `${file}${nth + 1}`,
    points: [[0, 1]],
  }));
const names = (curves: readonly MetricCurve[]) => curves.map(({ name }) => name);

test("each of four files gives one curve in turn, after those that moved", () => {
  const curves = [fileOf("a", 68), fileOf("b", 18), fileOf("c", 1), fileOf("d", 11)].flat();
  expect(names(curvesInTurn(curves, [], 8).shown)).toEqual([
    "a1",
    "b1",
    "c1",
    "d1",
    "a2",
    "b2",
    "d2",
    "a3",
  ]);
  const moved = curves.filter(({ name }) => name === "a50" || name === "d1");
  const { shown, others } = curvesInTurn(curves, moved, 8);
  expect(names(shown)).toEqual(["a50", "d1", "a1", "b1", "c1", "d2", "a2", "b2"]);
  expect(others.map(({ file, curves: own }) => [file, own.length])).toEqual([
    ["a", 65],
    ["b", 16],
    ["d", 9],
  ]);
});

test("one small file is shown whole, in its own order", () => {
  const curves = fileOf("a", 3);
  expect(curvesInTurn(curves, [], 8)).toEqual({ shown: curves, others: [] });
});
