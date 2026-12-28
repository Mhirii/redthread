import { expect, test } from "vitest";

import { stressResult } from "../../gallery/madeResult";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { areSame, edgesOf, keepInside, placedIn, withEdges } from "./movedEdges";

const MINUTE = 60_000;
const guess = edgesOf(stressResult.guess);
const start = stressResult.phases[0]?.phase.window.start ?? 0;
const other = [3, 8, 10].map((minute) => start + minute * MINUTE);
const movedResult: AnalysisResult = { ...withEdges(stressResult, other), edges: "moved" };

const figures = ({ phases }: AnalysisResult) => phases.map((one) => one.figures);

test("a finished result says itself where its edges are", () => {
  const now = { state: "read", edges: null } as const;
  expect(placedIn({ ...now, result: stressResult })).toEqual({ edges: guess, from: "guessed" });
  expect(placedIn({ ...now, result: movedResult })).toEqual({ edges: other, from: "moved" });
  const result: AnalysisResult = { ...stressResult, edges: "set_aside" };
  expect(placedIn({ ...now, result })).toEqual({ edges: guess, from: "set_aside" });
  expect(placedIn({ ...now, result: null })).toBeNull();
});

test("while a new result is worked out, the edges are already where it will have them", () => {
  const now = { state: "waiting", result: stressResult } as const;
  expect(placedIn({ ...now, edges: other })).toEqual({ edges: other, from: "moved" });
  // Something else changed, such as the limits.
  expect(placedIn({ ...now, edges: null })).toEqual({ edges: guess, from: "guessed" });
  // On the way back to the guess.
  const back = placedIn({ state: "waiting", result: movedResult, edges: null });
  expect(back).toEqual({ edges: guess, from: "guessed" });
  // For other phases than those of the last result.
  expect(placedIn({ ...now, edges: other.slice(1) })?.edges).toEqual(guess);
  // Or for a longer run, so the ones from before stay, also when they were moved.
  const longer = [3, 8, 20].map((minute) => start + minute * MINUTE);
  expect(placedIn({ ...now, edges: longer })).toEqual({ edges: guess, from: "guessed" });
  const moved = placedIn({ state: "waiting", result: movedResult, edges: longer });
  expect(moved).toEqual({ edges: other, from: "moved" });
});

test("edges are only the same when each of them is", () => {
  expect(areSame(guess, [...guess])).toBe(true);
  expect(areSame(guess, other)).toBe(false);
  expect(areSame(guess, guess.slice(1))).toBe(false);
});

test("other edges leave the figures and both ends of the run alone", () => {
  const windows = movedResult.phases.map(({ phase }) => phase.window);
  expect(windows.map((one) => (one.start - start) / MINUTE)).toEqual([0, 3, 8, 10]);
  expect(windows.map((one) => (one.end - start) / MINUTE)).toEqual([3, 8, 10, 20]);
  expect(figures(movedResult)).toEqual(figures(stressResult));
});

test("every phase keeps a step, also at both ends", () => {
  expect(keepInside([0, 10], 10, 100)).toEqual([10, 20]);
  expect(keepInside([90, 100], 10, 100)).toEqual([80, 90]);
  expect(keepInside([30, 60], 10, 100)).toEqual([30, 60]);
});
