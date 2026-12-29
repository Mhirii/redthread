import { expect, test } from "vitest";

import { labelResult, stressResult } from "../../gallery/madeResult";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { ListedRun } from "../generated/ListedRun";
import type { RunFileCounts } from "../generated/RunFileCounts";
import { text } from "../text/en";
import { actionRows, comparedRuns, failedOf, verdictOf } from "./compareRuns";

const words = text.runs.table;
const listed = (number: number, files: Partial<RunFileCounts> = { read: 1 }): ListedRun => ({
  run: {
    id: String(number),
    campaign: "c",
    number,
    name: null,
    kind: null,
    created_at: "2026-09-21T12:00:00Z",
  },
  files: { working: 0, read: 0, stopped: 0, ...files },
});
const only = (result: AnalysisResult, ...ids: string[]): AnalysisResult => ({
  ...result,
  elements: result.elements.filter(({ id }) => ids.includes(id)),
});
const numbers = (runs: ListedRun[]) => runs.map(({ run }) => run.number);

test("the newest six runs with files are compared, the oldest first", () => {
  const runs = [8, 7, 6, 5, 4, 3, 2, 1].map((number) =>
    listed(number, number === 7 ? {} : { read: 1 }),
  );
  const { compared, others } = comparedRuns(runs);
  expect(numbers(compared)).toEqual([2, 3, 4, 5, 6, 8]);
  expect(numbers(others)).toEqual([7, 1]);
});

test("rows are matched by the name, and an action that a run doesn't have is empty", () => {
  const rows = actionRows([
    only(stressResult, "report"),
    null,
    only(stressResult, "pay", "report"),
  ]);
  expect(rows.map(({ name }) => name)).toEqual(["Report", "Pay"]);
  expect(rows[1]?.cells.map((cell) => cell?.value ?? null)).toEqual([null, null, "1.8 s"]);
  expect(rows[1]?.allowed).toBe("2 s allowed");
});

test("a cell is over by any limit, and says which when it isn't the p90", () => {
  const [pay, report] = actionRows([only(stressResult, "pay", "report")]);
  expect(pay?.cells[0]).toEqual({
    value: "1.8 s",
    isOver: true,
    besides: ["p95 2 s", "4% errors"],
  });
  // Only what the whole run keeps is over in a phase.
  const { judged } = stressResult;
  const [p90] = judged?.verdicts.verdicts ?? [];
  if (!judged || !p90) throw new Error("the made-up result has verdicts");
  const besides = (phases: typeof p90.phases) => {
    const verdicts = { ...judged.verdicts, verdicts: [{ ...p90, phases }] };
    return actionRows([{ ...only(stressResult, "pay"), judged: { ...judged, verdicts } }])[0]
      ?.cells[0]?.besides;
  };
  const broken = { ...p90.run, outcome: "broken" as const };
  expect(besides([null, broken, null, p90.run])).toEqual(["over in one phase"]);
  expect(besides([null, broken, null, broken])).toEqual(["over in 2 phases"]);
  expect(report?.cells[0]?.isOver).toBe(false);
  expect(report?.cells[0]?.besides).toEqual(["12 samples, too few to say"]);
});

test("without a script only the user actions are rows", () => {
  expect(actionRows([labelResult]).map(({ name }) => name)).toEqual(["Pay"]);
});

const says = (state: "read" | "reading" | "refused", result: AnalysisResult | null) =>
  verdictOf({ state, result, edges: null }).says;

test("a run only keeps its limits when the server could say so", () => {
  expect(says("read", stressResult)).toBe("1 of 1 over a limit");
  expect(says("read", { ...stressResult, judged: null })).toBe(words.noLimits);
  expect(says("read", labelResult)).toBe(words.noScript);
  expect(says("reading", null)).toBe(words.working);
  expect(says("reading", stressResult)).toBe(words.again);
  expect(says("refused", null)).toBe(words.refused);
  expect(verdictOf({ state: null, result: null, edges: null }).says).toBe(words.noResults);
  const verdicts = stressResult.judged?.verdicts.verdicts ?? [];
  const withVerdicts = (kept: typeof verdicts): AnalysisResult => ({
    ...stressResult,
    judged: stressResult.judged && {
      ...stressResult.judged,
      verdicts: { ...stressResult.judged.verdicts, verdicts: kept },
    },
  });
  const [p90] = verdicts;
  if (!p90) throw new Error("the made-up result has verdicts");
  expect(says("read", withVerdicts([p90]))).toBe(words.inPhase.one);
  const inAll = { ...p90, phases: [] };
  // An action that never ran and a name that nothing has are in the made-up result.
  expect(says("read", withVerdicts([inAll]))).toBe("None over, 2 can't be judged");
  const { judged } = withVerdicts([inAll]);
  const whole = judged && { ...judged.verdicts, without_samples: [], unknown: [] };
  expect(
    says("read", { ...stressResult, judged: judged && whole && { ...judged, verdicts: whole } }),
  ).toBe(words.kept);
  expect(says("read", withVerdicts(verdicts.slice(3)))).toBe(words.tooFew);
  expect(verdictOf({ state: "waiting", result: null, edges: null }, true)).toEqual({
    says: words.whichScript,
    tone: "look",
  });
});

test("the failed requests are marked when an action fails too often", () => {
  expect(failedOf(stressResult)).toEqual({ value: "1%", isOver: true, besides: [] });
  expect(failedOf({ ...stressResult, judged: null }).isOver).toBe(false);
});
