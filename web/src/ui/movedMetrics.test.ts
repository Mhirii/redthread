import { expect, test } from "vitest";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { MetricCurve } from "../generated/MetricCurve";
import { movedMetrics } from "./movedMetrics";

const STEP = 10_000;
const MINUTE = 60_000;
const LONG = 20 * MINUTE;
const times = Array.from({ length: LONG / STEP }, (_, nth) => nth * STEP);

const curve = (name: string, value: (at: number) => number): MetricCurve => ({
  file: "metrics",
  name,
  points: times.map((at) => [at, value(at)]),
});

/** A run with one incident, or none. */
function run(begins: number | null, users: (at: number) => number = () => 30): AnalysisResult {
  const window = { start: begins ?? 0, end: LONG };
  const result = {
    main: { points: times.map((at) => ({ at, users: users(at), p90: 100 })) },
    judged: { detected: { incidents: begins === null ? [] : [{ window }], notes: [] } },
  };
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- only what it reads
  return result as unknown as AnalysisResult;
}

const START = 10 * MINUTE;
const wave = (at: number) => 45 + ((at / STEP) % 4);
const pool = curve("pool", (at) => (at < START - MINUTE ? 8 + ((at / STEP) % 2) : 20));
const cpu = curve("cpu", wave);
const queue = curve("queue", (at) => (at < START ? (at / STEP) % 5 : 9));

test("the ones that moved most come first, with their usual range", () => {
  const moved = movedMetrics(run(START), [cpu, queue, pool]);
  expect(moved?.map((one) => one.curve.name)).toEqual(["pool", "queue"]);
  expect(moved?.[0]).toMatchObject({ before: { least: 8, most: 9 }, now: 20 });
});

test("an incident in the ramp-up names none", () => {
  const climbing = (at: number) => Math.min(30, 1 + at / MINUTE);
  expect(movedMetrics(run(4 * MINUTE, climbing), [pool])).toBeNull();
});

test("a curve that follows the users isn't named", () => {
  const users = (at: number) => (at < START - MINUTE ? 30 : 60);
  const follows = curve("sessions", (at) => users(at) * 2);
  expect(movedMetrics(run(START, users), [follows]) ?? []).toEqual([]);
});

test("without an incident there is nothing to say", () => {
  expect(movedMetrics(run(null), [pool])).toBeNull();
});
