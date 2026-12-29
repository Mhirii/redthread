import { expect, test } from "vitest";

import { labelResult, stressResult } from "../../gallery/madeResult";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { SharedBy } from "../generated/analysis/SharedBy";
import type { RunLoad } from "../generated/analysis/RunLoad";
import type { SlaVerdict } from "../generated/analysis/SlaVerdict";
import type { LogReport } from "../generated/reading/LogReport";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { overOf } from "./readResult";
import { trustOf } from "./trustOf";

const words = text.results.trust;

const load: RunLoad = {
  generators: 1,
  counted_once: false,
  planned: { users: 500, by_property: false },
  most_users: 500,
  without_request: 400_000,
};
const judged = stressResult.judged;
if (!judged) throw new Error("The made-up run has limits");
const withOutcome = (outcome: "kept" | "too_few"): AnalysisResult["judged"] => {
  const change = (one: SlaVerdict): SlaVerdict => ({ ...one, run: { ...one.run, outcome } });
  const verdicts = judged.verdicts.verdicts.map(change);
  return { ...judged, verdicts: { ...judged.verdicts, verdicts } };
};
const clean = { ...stressResult, clues: [], own_failures: 0, judged: withOutcome("kept"), load };

const logged = (problems: LogReport["problems"], change: Partial<RunFile> = {}): RunFile => ({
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
    problems,
    messages: [],
    others: 0,
    entries: 1,
    zone_guessed: false,
    first: 0,
    last: 0,
  },
  ...change,
});
const ports = [{ problem: "out_of_ports", count: 1, first: 0, last: 0, line: 3 } as const];
const memory = [{ problem: "out_of_memory", count: 1, first: 0, last: 0, line: 3 } as const];
const ids = (...given: Parameters<typeof trustOf>) => trustOf(...given).reasons.map(({ id }) => id);

const ran = (most: number, byProperty = false) =>
  trustOf(
    {
      ...clean,
      load: { ...load, most_users: most, planned: { users: 500, by_property: byProperty } },
    },
    [],
  );

const seen = (by: SharedBy): AnalysisResult => ({
  ...clean,
  clues: [
    {
      seen: {
        type: "shared",
        by,
        of: { element: "pay" },
        window: { start: 0, end: 1 },
        failed: true,
        among_them: 900_000,
        among_all: 500_000,
      },
      window: null,
      confidence: "high",
    },
  ],
});

test("a clean test says that nothing was found, and what nobody checked", () => {
  const { says, isStrong, reasons, unchecked } = trustOf(clean, []);
  expect({ says, isStrong, reasons }).toEqual({ says: words.none, isStrong: false, reasons: [] });
  expect(unchecked).toEqual([words.unchecked.log]);
  expect(trustOf(clean, [logged([])]).unchecked).toEqual([]);
});

test("a problem in the log is a strong reason, as soon as the log is read and unless it is left out", () => {
  const found = trustOf(clean, [logged(memory)]);
  expect(found.says).toBe(fill(words.dont, { why: words.log.out_of_memory }));
  expect(found.reasons).toMatchObject([{ id: "out_of_memory", isStrong: true, isInLog: true }]);
  expect(ids(clean, [logged(memory, { left_out: true })])).toEqual([]);
  expect(ids(clean, [logged(memory, { state: "reading", outcome: null })])).toEqual([]);
});

test("failures of the load generator itself are a strong reason when they decide the verdict", () => {
  const own = { ...clean, own_failures: 37, own_failures_decide: true };
  expect(trustOf(own, [])).toMatchObject({
    isStrong: true,
    reasons: [{ id: "own", title: "37 failures come from the load generator itself" }],
  });
  // The run breaks its limits without them too.
  const found = trustOf({ ...own, own_failures_decide: false }, [logged(ports)]);
  expect(found.reasons).toMatchObject([
    { id: "own", isStrong: false },
    { id: "out_of_ports", isStrong: false },
  ]);
  expect(found.says).toBe(
    "Read these numbers with care: some failures come from the load generator itself. And 1 more reason.",
  );
});

test("too few users are a reason below 90% of the plan, and a strong one below half", () => {
  expect(ran(450).reasons).toEqual([]);
  expect(ran(449)).toMatchObject({ isStrong: false, reasons: [{ id: "users" }] });
  expect(ran(449).says).toBe("Read these numbers with care: 449 of 500 planned users.");
  expect(ran(250).isStrong).toBe(false);
  expect(ran(249).isStrong).toBe(true);
  // The tester can have wanted fewer.
  expect(ran(100, true).reasons).toEqual([]);
  expect(ran(100, true).notes).toHaveLength(1);
});

test("one load generator alone, no pauses, few requests and no script are reasons for care", () => {
  expect(ids(seen({ type: "load_generator", name: "load-a" }), [])).toEqual(["alone load-a"]);
  expect(ids(seen({ type: "file", number: 1 }), [])).toEqual([]);
  expect(ids({ ...clean, load: { ...load, without_request: 49_999 } }, [])).toEqual(["pauses"]);
  expect(ids({ ...clean, load: { ...load, without_request: 50_000 } }, [])).toEqual([]);
  expect(ids({ ...clean, judged: withOutcome("too_few") }, [])).toEqual(["few"]);
  // Each action once, however many limits it has.
  const rare = withOutcome("too_few");
  const verdicts = rare?.verdicts.verdicts ?? [];
  const { tooFew } = overOf({ ...judged, verdicts: { ...judged.verdicts, verdicts } });
  expect(verdicts.length).toBeGreaterThan(tooFew);
  expect(trustOf({ ...clean, judged: rare }, []).reasons).toMatchObject([
    { title: `${tooFew} actions have too few requests to judge their limits` },
  ]);
  expect(ids({ ...labelResult, own_failures: 0, clues: [], load }, [])).toContain("script");
});

test("the strong reason comes first, and the line counts the others", () => {
  const found = trustOf({ ...clean, load: { ...load, without_request: 0 } }, [logged(memory)]);
  expect(found.reasons.map(({ id }) => id)).toEqual(["out_of_memory", "pauses"]);
  expect(found.says).toBe(
    "Don't rely on these numbers: the load generator ran out of memory. And 1 more reason.",
  );
});

test("an older result says that users and pauses weren't checked", () => {
  expect(trustOf({ ...clean, load: null }, [logged([])]).unchecked).toEqual([words.unchecked.load]);
  const unknown = { ...clean, load: { ...load, planned: null, without_request: null } };
  expect(trustOf(unknown, [logged([])]).unchecked).toEqual([
    words.unchecked.planned,
    words.unchecked.pauses,
  ]);
});

test("totals that were counted once are a note and no reason", () => {
  const found = trustOf({ ...clean, load: { ...load, generators: 2, counted_once: true } }, []);
  expect(found.reasons).toEqual([]);
  expect(found.notes).toEqual([fill(words.once, { count: "2" })]);
});
