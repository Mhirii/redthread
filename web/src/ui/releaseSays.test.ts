import { expect, test } from "vitest";

import { madeRelease } from "../../gallery/releases";
import type { Release } from "../generated/analysis/Release";
import { releaseSays } from "./releaseSays";

const says = (more: Partial<Release> = {}) =>
  releaseSays({ ...madeRelease, ...more }, (names) => names.at(-1) ?? "");
const [checkout] = madeRelease.slower;

test("what gets slower step by step is said with its times, and without a reason", () => {
  expect(says()).toEqual([
    expect.stringMatching(
      /^Checkout gets slower step by step: 410, 440, 480, 520, 570 ms\. That is 39% since .*Mar.*\. The script changed in between\.$/u,
    ),
    "No step from one run to the next was both 20% and 20 ms or more.",
  ]);
  expect(says({ slower: [] })).toEqual([]);
});

test("a new script, an unknown noise and what isn't named are said too", () => {
  if (!checkout) throw new Error("Nothing gets slower");
  const lines = says({
    slower: [{ ...checkout, has_new_script: true, is_noise_known: false }],
    more_slower: 4,
  });
  expect(lines[0]).toMatch(
    / The script changed in between\. How far it moves on its own isn't known\.$/u,
  );
  expect(lines[1]).toBe("4 more actions get slower too.");
});

test("one sentence stands for nearly every action", () => {
  const all = {
    percent: 24,
    since: madeRelease.runs[0]?.at ?? 0,
    has_new_script: false,
    is_noise_known: true,
  };
  expect(says({ nearly_all: all })).toEqual([
    expect.stringMatching(
      /^Nearly every action gets slower step by step, a typical one by 24% since/u,
    ),
  ]);
});
