import { expect, test } from "vitest";

import { steadyEnd } from "./steadyEnd";

test("the last seconds with few requests don't end the line with a jump", () => {
  expect(steadyEnd([100, 110, 100, 105, 900], [50, 52, 51, 50, 36])).toEqual([100, 110, 100, 105]);
  expect(steadyEnd([100, 110, 900], [50, 52, 51])).toEqual([100, 110, 900]);
  expect(steadyEnd([], [])).toEqual([]);
});

test("a long end with little load stays, as it is part of the test", () => {
  const hits = [50, 50, 50, 50, 50, 50, 2, 2, 2, 2];
  expect(steadyEnd(hits, hits)).toHaveLength(7);
});
