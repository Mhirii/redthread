import { expect, test } from "vitest";

import { shortAnswer } from "./jobs";

test("a small message has the first sentence of an answer, without its files", () => {
  const answer = "Since 14:31.5, when p90 went to 2.4 s [2]. The pool was full. Nothing else was.";
  expect(shortAnswer(answer)).toBe("Since 14:31.5, when p90 went to 2.4 s.");
  expect(shortAnswer("Yes")).toBe("Yes");
});

test("a long sentence ends between two words", () => {
  const short = shortAnswer(`${"The pool was full ".repeat(20)}.`);
  expect(short.length).toBeLessThanOrEqual(141);
  expect(short).toMatch(/(The|pool|was|full)…$/u);
});
