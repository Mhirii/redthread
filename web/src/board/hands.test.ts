import { expect, test } from "vitest";

import type { Detail, FileLook } from "./detail";
import { dealt } from "./hands";

const file = (id: string): FileLook => ({
  id,
  title: id,
  body: "",
  side: null,
  drawn: null,
  strokes: [],
  time: null,
  link: id,
  guessed: [],
  version: 1,
});
const files = (count: number) => Array.from({ length: count }, (_, index) => file(`file ${index}`));
/** Each failed as often as its place says, so the worst is the last. */
const failed = (count: number): Detail["failed"] =>
  Array.from({ length: count }, (_, index) => ({
    id: `failed ${index}`,
    name: `failed ${index}`,
    count: index,
  }));
const ids = (all: readonly { id: string }[]) => all.map(({ id }) => id);

test.each([
  // Files, failures, then how many of each show, and what is left.
  [0, 3, 0, 3, null],
  [4, 6, 4, 6, null],
  [0, 200, 0, 9, { count: 191, at: "failed" }],
  [12, 30, 6, 3, { count: 33, at: "failed" }],
  [2, 30, 2, 7, { count: 23, at: "failed" }],
  [12, 1, 8, 1, { count: 4, at: "files" }],
  [12, 0, 9, 0, { count: 3, at: "files" }],
])("%i files and %i failures", (allFiles, allFailed, shownFiles, shownFailed, rest) => {
  const hand = dealt({ files: files(allFiles), failed: failed(allFailed) });
  expect(ids(hand.files)).toEqual(ids(files(shownFiles)));
  expect(hand.failed).toHaveLength(shownFailed);
  expect(hand.rest).toEqual(rest);
});

test("the most failures come first, and then what never ran the most", () => {
  const some = failed(9).map(({ id, name, count }) => ({ id, name, count: 0, skipped: count }));
  const hand = dealt({ files: [], failed: [...some, ...failed(12)] });
  expect(hand.failed.map(({ count, skipped = 0 }) => [count, skipped]).slice(0, 2)).toEqual([
    [11, 0],
    [10, 0],
  ]);
  const never = dealt({ files: files(3), failed: some });
  expect(never.failed[0]?.skipped).toBe(8);
  // Up to ten, nothing moves.
  expect(ids(dealt({ files: [], failed: failed(10) }).failed)).toEqual(ids(failed(10)));
});
