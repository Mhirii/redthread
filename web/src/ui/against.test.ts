import { expect, test } from "vitest";

import {
  exactShare,
  exactTime,
  measuredText,
  shareInTable,
  shareText,
  timeOfLimit,
} from "./against";

const over = (limit: number) => ({ limit, isOver: true });
const within = (limit: number) => ({ limit, isOver: false });

test("a bar never shows a value on the wrong side of its limit", () => {
  expect(timeOfLimit(2_004, 2_000, true)).toBe("2.004 of 2 s");
  expect(timeOfLimit(1_960, 2_000, false)).toBe("1.96 of 2 s");
  expect(timeOfLimit(1_940, 1_920, true)).toBe("1.94 of 1.92 s");
  expect(timeOfLimit(1_810, 2_000, false)).toBe("1.8 of 2 s");
});

test("small times are in milliseconds, and limits are never rounded", () => {
  expect(timeOfLimit(30, 800, false)).toBe("30 of 800 ms");
  expect(timeOfLimit(20, 50, false)).toBe("20 of 50 ms");
  expect(timeOfLimit(30, 2_000, false)).toBe("30 ms of 2 s");
  expect([exactTime(1_250), exactTime(999), exactShare(500)]).toEqual([
    "1.25 s",
    "999 ms",
    "0.05%",
  ]);
});

test("a share has as many digits as its verdict needs", () => {
  expect(shareText(10_400, over(10_000))).toBe("1.04%");
  expect(shareText(64_510, over(10_000))).toBe("6.5%");
  expect(shareText(100, { limit: null, isOver: false })).toBe("0.01%");
  expect(shareText(100, within(10_000))).toBe("0.01%");
  expect(shareInTable(10_040, over(10_000))).toBe("1.004%");
  expect(shareInTable(800, within(10_000))).toBe("0.08%");
});

test("what the server rounded down to its limit is just over it", () => {
  const check = { samples: 1_000, outcome: "broken" } as const;
  const time = { type: "time", millis: 2_000 } as const;
  const share = { type: "share", ratio: 10_000 } as const;
  const average = measuredText({ average: 2_000 }, { ...check, measured: time });
  expect(average).toBe("average just over 2 s");
  const failed = measuredText({ error_rate: 10_000 }, { ...check, measured: share });
  expect(failed).toBe("just over 1% errors");
});
