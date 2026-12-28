import { expect, test } from "vitest";

import { roundUp, typedNumber } from "./measured";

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
