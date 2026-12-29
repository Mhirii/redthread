import { expect, test } from "vitest";

import type { Detail, FileLook } from "./detail";
import { dealt, inOrder } from "./hands";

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
  const hand = dealt({ files: files(allFiles), failed: failed(allFailed) }, []);
  expect(ids(hand.files)).toEqual(ids(files(shownFiles)));
  expect(hand.failed).toHaveLength(shownFailed);
  expect(hand.rest).toEqual(rest);
});

test("the most failures come first, and then what never ran the most", () => {
  const some = failed(9).map(({ id, name, count }) => ({ id, name, count: 0, skipped: count }));
  const hand = dealt({ files: [], failed: [...some, ...failed(12)] }, []);
  expect(hand.failed.map(({ count, skipped = 0 }) => [count, skipped]).slice(0, 2)).toEqual([
    [11, 0],
    [10, 0],
  ]);
  const never = dealt({ files: files(3), failed: some }, []);
  expect(never.failed[0]?.skipped).toBe(8);
  // Up to ten, nothing moves.
  expect(ids(dealt({ files: [], failed: failed(10) }, []).failed)).toEqual(ids(failed(10)));
});

/** Two user actions in one thread group. The first has 14 requests, and the second has one. */
const elements = [
  { id: "order", names: ["Users", "Submit order"], is_transaction: true },
  ...Array.from({ length: 14 }, (_, index) => ({
    id: `failed ${index}`,
    names: ["Users", "Submit order", `Request ${index}`],
    is_transaction: false,
  })),
  { id: "search", names: ["Users", "Search"], is_transaction: true },
  { id: "failed 14", names: ["Users", "Search", "Find"], is_transaction: false },
  { id: "pay", names: ["Users", "Pay"], is_transaction: true },
];
const own = (id: string, count: number) => ({ id, name: id, count });

test("the requests of one user action are one card, without its own failures", () => {
  // The first 14 failed 0 to 13 times, and the last one 14 times.
  const all = [...failed(15), own("order", 91), own("pay", 7)];
  const hand = dealt({ files: [], failed: all }, elements);
  expect(hand.rest).toBeNull();
  expect(hand.failed.map(({ id, count, requests }) => [id, count, requests])).toEqual([
    ["order", 91, 14],
    // One request alone stays one, and so does an action without any in the list.
    ["failed 14", 14, undefined],
    ["pay", 7, undefined],
  ]);
  expect(hand.failed[0]?.name).toBe("Submit order");
  // In the table they stand together, and the user action goes first.
  const rows = ids(inOrder(all, elements));
  expect(rows.slice(0, 3)).toEqual(["order", "failed 13", "failed 12"]);
  expect(rows.slice(-2)).toEqual(["failed 14", "pay"]);
  expect(rows).toHaveLength(all.length);
});

test("what is left counts those that no card stands for", () => {
  const others = Array.from({ length: 20 }, (_, index) => own(`other ${index}`, 1));
  const hand = dealt({ files: [], failed: [...failed(14), own("order", 91), ...others] }, elements);
  expect(hand.failed).toHaveLength(9);
  // The group stands for 15 of them, and eight others for themselves.
  expect(hand.rest).toEqual({ count: 12, at: "failed" });
});

test("ten or fewer are never grouped", () => {
  const hand = dealt({ files: [], failed: failed(10) }, elements);
  expect(hand.failed.every(({ requests }) => requests === undefined)).toBe(true);
  expect(ids(inOrder(failed(10), elements))).toEqual(ids(failed(10)));
});
