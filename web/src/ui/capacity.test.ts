import { expect, test } from "vitest";

import { stressResult, wrongResult } from "../../gallery/madeResult";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Broke } from "../generated/analysis/Broke";
import type { Capacity } from "../generated/analysis/Capacity";
import type { LoadProblemKind } from "../generated/reading/LoadProblemKind";
import type { RunFile } from "../generated/RunFile";
import { capacityInShort, capacitySays } from "./capacity";

const says = (capacity: Capacity | null, more: Partial<AnalysisResult> = {}) => {
  const result = { ...stressResult, ...more, capacity };
  return [capacitySays(result, []), capacityInShort(result, [])];
};
const kept = { users: 800, throughput: 46_200, unchecked: 0 };
const broke = (how: Broke["how"], ...of: string[]): Broke => ({
  users: 1_000,
  how,
  of: of.map((element) => ({ element })),
});

const log = (problem: LoadProblemKind): RunFile[] => [
  {
    id: "log",
    run: "run",
    name: "jmeter.log",
    kind: "log",
    size: 1,
    injector: null,
    state: "read",
    part_size: 1,
    missing: [],
    bytes_read: 1,
    settings: { timezone: null, date_order: null, row_time: "start", accept_broken: false },
    left_out: false,
    main_script: false,
    outcome: {
      kind: "log",
      problems: [{ problem, count: 1, first: 0, last: 0, line: 3 }],
      messages: [],
      others: 0,
      entries: 1,
      zone_guessed: false,
      first: 0,
      last: 0,
    },
  },
];

test("each answer says what was measured, and the table only the load", () => {
  const upTo = { type: "up_to", kept, kept_again: null } as const;
  expect(says({ ...upTo, broke: broke("over_limit", "pay", "report", "refund") })).toEqual([
    "Kept its limits up to 800 users and 46 requests/s. At 1,000 users, Pay and 2 more went over.",
    "Up to 800 users",
  ]);
  expect(says({ ...upTo, broke: broke("until_the_end", "pay") })[0]).toMatch(
    /At 1,000 users, Pay was slow or failing until the end\.$/u,
  );
  expect(says({ ...upTo, broke: broke("drift", "pay") })[0]).toMatch(
    /At 1,000 users, Pay got slower until the end\.$/u,
  );
  expect(says({ type: "at_least", kept, is_highest: true })).toEqual([
    "Kept its limits at 800 users and 46 requests/s, the highest load that was held. It may take more.",
    "At least 800 users",
  ]);
  const notAt = { type: "not_at", broke: broke("over_limit", "pay") } as const;
  expect(says({ ...notAt, is_lowest: true, kept_again: 1_200 })).toEqual([
    "Not at 1,000 users: Pay went over. No lower load was held. At 1,200 users the limits were kept again, so it may not be the number of users.",
    "Not at 1,000 users",
  ]);
  expect(says({ type: "without_limits", highest: kept })).toEqual([
    "Without limits, nobody can say how much it takes. The highest load that was held was 800 users and 46 requests/s.",
    null,
  ]);
  expect(says({ type: "unknown", why: "no_level" })).toEqual([
    "Nobody can say how much it takes, because no load was held long enough.",
    null,
  ]);
  // An older result says nothing.
  expect(says(null)).toEqual([null, null]);
});

test("what else is known about the load of the answer is added", () => {
  const few = { users: 1, throughput: 2_460, unchecked: 2 };
  const seen = { type: "hidden_limit", throughput: 40_000, users: 600, most_users: 900 } as const;
  const clues = [{ seen, window: null, confidence: "medium" as const }];
  expect(says({ type: "at_least", kept: few, is_highest: false }, { clues })[0]).toBe(
    "Kept its limits at 1 user and 2.5 requests/s, the highest load that could be judged. It may take more. 2 limits couldn't be checked there.",
  );
  expect(says({ type: "at_least", kept, is_highest: true }, { clues })[0]).toMatch(
    /From 600 users on, more users only waited longer\.$/u,
  );
});

test("a problem of the load generator in its log takes the answer away", () => {
  const why = "Nobody can say how much it takes, because the load generator itself had problems.";
  expect(capacitySays(wrongResult, log("out_of_memory"))).toBe(why);
  expect(capacityInShort(wrongResult, log("out_of_memory"))).toBeNull();
  // Then only the failures in the results are wrong, and the limits are broken without them too.
  const ports = { ...wrongResult, own_failures: 5 };
  expect(capacityInShort(ports, log("out_of_ports"))).toBe("Up to 400 users");
});
