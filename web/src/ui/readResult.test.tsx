import type { ReactNode } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import { comparedResult, labelResult, stressResult } from "../../gallery/madeResult";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Limit } from "../generated/analysis/Limit";
import type { LimitCheck } from "../generated/analysis/LimitCheck";
import type { SlaVerdict } from "../generated/analysis/SlaVerdict";
import type { RunAnalysis } from "../generated/RunAnalysis";
import { asksAfter } from "../api/queries";
import { text } from "../text/en";
import { PROGRESS_ASKS, RESULT_ASKS } from "../theme/times";
import { AgainstBaseline } from "./AgainstBaseline";
import { AnalysisState } from "./AnalysisState";
import { actionsOf, overOf, phaseNames, totalsOf } from "./readResult";
import { RunResults } from "./RunResults";
import { SlaBars } from "./SlaBars";

/** The words of a part, one line for each element. */
const lines = (part: ReactNode) =>
  renderToStaticMarkup(part)
    .replaceAll(/<[^>]+>/g, "\n")
    .split(/\s*\n\s*/)
    .filter((line) => line !== "");

test("a user action and its requests don't count twice", () => {
  expect(totalsOf(stressResult)).toMatchObject({
    areActions: false,
    samples: 5_000,
    failures: 50,
    users: 800,
  });
});

test("results with user actions alone count those, and call them that", () => {
  const figures = stressResult.figures.filter(({ kind }) => kind === "user_action");
  const shown = lines(<RunResults result={{ ...stressResult, figures }} limits={null} />);
  // 2,000 of Pay, 12 of Report and 1,000 of each Export.
  expect(shown.slice(0, 2)).toEqual(["user actions", "4,012"]);
  expect(shown).toContain("0.5% without consequences");
});

test("only what could be judged counts as over or not", () => {
  const { judged } = stressResult;
  if (!judged) throw new Error("The made-up run has limits");
  // Report has too few samples.
  expect(overOf(judged)).toEqual({ over: 1, all: 1, tooFew: 1 });
  const verdicts = judged.verdicts.verdicts.filter(({ element }) => element === "report");
  const none = { ...judged, verdicts: { ...judged.verdicts, verdicts } };
  const shown = lines(<RunResults result={{ ...stressResult, judged: none }} limits={null} />);
  expect(shown.join(" ")).not.toContain("0 of");
  expect(shown).toContain("1 more has too few samples to say");
});

test("steps get numbers, and a phase without known users only its name", () => {
  expect(phaseNames(stressResult.phases).map(({ long }) => long)).toEqual([
    "Ramp-up",
    "Step 1, 400 users",
    "Climb, up to 800 users",
    "Step 2, 800 users",
  ]);
  const [, step] = stressResult.phases;
  const unknown = step && { ...step, phase: { ...step.phase, users: 0 } };
  expect(phaseNames(unknown ? [unknown] : [])).toEqual([{ short: "Step 1", long: "Step 1" }]);
  expect(phaseNames(labelResult.phases)).toEqual([{ short: "Steady load", long: "Steady load" }]);
});

test("actions with the same name say where they are", () => {
  expect(actionsOf(stressResult).map(({ name }) => name)).toEqual([
    "Pay",
    "Report",
    "Buyers > Export",
    "Sellers > Export",
  ]);
});

test("the numbers of a phase are those of the server", () => {
  const shown = lines(<RunResults result={stressResult} limits={null} />);
  const [rampUp, second] = ["Ramp-up", "Step 2, 800 users"].map((name) => shown.lastIndexOf(name));
  expect(shown.slice(rampUp, (rampUp ?? 0) + 4)).toEqual([
    "Ramp-up",
    "0:00",
    "too few to say",
    "too few to say",
  ]);
  expect(shown.slice(second)).toEqual([
    "Step 2, 800 users",
    "10:00",
    "2.4 s",
    ", over the SLA",
    "8.00%",
    ", over the SLA",
    "2.00% without consequences",
  ]);
  expect(shown).toContain(text.results.phases.sources.off_plan);
  expect(shown).toContain("1 of 1");
});

test("time that is left out is shaded, and the page says how much", () => {
  const start = stressResult.guess[0]?.window.start ?? 0;
  const minute = 60_000;
  const leftOut = [{ start: start + 4 * minute, end: start + 5 * minute + 30_000 }];
  const page = <RunResults result={{ ...stressResult, left_out: leftOut }} limits={null} />;
  const said = lines(page).find((line) => line.includes("count in these numbers"));
  expect(said).toContain("1:30 of 20:00");
  expect(said).toContain("14:04:00 to 14:05:30");
  // 4 of 20 minutes in.
  const shade = /bg-ink-muted[^>]*left:20.00%;width:7.50%/u;
  expect(renderToStaticMarkup(page)).toMatch(shade);
  const whole = <RunResults result={stressResult} limits={null} />;
  expect(renderToStaticMarkup(whole)).not.toMatch(shade);
  expect(lines(whole).join(" ")).not.toContain("count in these numbers");
});

test("every broken limit is said, and what couldn't be checked", () => {
  const shown = lines(<SlaBars result={stressResult} />);
  expect(shown).toContain(
    "Pay, p95 2 s, 4% errors, 1% without consequences, p90 2.4 s is over the SLA in Step 2",
  );
  expect(shown).toContain("1.8 of 2 s");
  expect(shown).toContain("Report, too few to say, 12 samples");
  expect(shown).toContain("1 step with limits never ran: Buyers &gt; Refund.");
  expect(shown.join(" ")).toContain("The limits for Chekout aren&#x27;t checked");
});

test("many steps that never ran are one line", () => {
  const names = ["Refund", "Cancel", "Return", "Rate", "Share", "Print", "Send", "Log out"];
  const elements = names.map((name) => ({
    id: name,
    names: ["Buyers", name],
    is_transaction: true,
  }));
  const { judged } = stressResult;
  const verdicts = judged && { ...judged.verdicts, without_samples: names };
  const result: AnalysisResult = {
    ...stressResult,
    elements: [...stressResult.elements, ...elements],
    judged: judged && verdicts ? { ...judged, verdicts } : null,
  };
  const said = lines(<SlaBars result={result} />).filter((line) => line.includes("never ran"));
  expect(said).toEqual([
    "8 steps with limits never ran: Buyers &gt; Refund, Buyers &gt; Cancel, Buyers &gt; Return and 5 more.",
  ]);
});

const check = (millis: number, isOver: boolean): LimitCheck => ({
  samples: 1_000,
  measured: { type: "time", millis },
  outcome: isOver ? "broken" : "kept",
});

const verdict = (limit: Limit, inStep: number): SlaVerdict => ({
  element: "pay",
  limit,
  run: check(900, false),
  phases: [null, check(800, false), null, check(inStep, true)],
});

test("a limit that only a phase breaks is said, and marked in that phase", () => {
  const result: AnalysisResult = {
    ...stressResult,
    judged: {
      verdicts: {
        verdicts: [verdict({ average: 1_000 }, 1_200), verdict({ percentile: [95, 2_500] }, 2_600)],
        without_samples: [],
        unknown: [],
      },
      detected: { incidents: [], notes: [] },
      against: null,
    },
  };
  expect(lines(<SlaBars result={result} />)[0]).toBe(
    "Pay, 4% errors, 1% without consequences, average 1.2 s is over the SLA in Step 2, p95 2.6 s is over the SLA in Step 2",
  );
  const shown = lines(<RunResults result={result} limits={null} />);
  // The p90 has no limit here, so it isn't marked.
  expect(shown.slice(shown.lastIndexOf("2.4 s"))).toEqual([
    "2.4 s",
    "average 1.2 s",
    ", over the SLA",
    "p95 2.6 s",
    ", over the SLA",
    "8.00%",
    "2.00% without consequences",
  ]);
});

test("labels that fit no step are only mentioned when there are some", () => {
  const { noStep } = text.results.sla;
  expect(lines(<SlaBars result={stressResult} />)).not.toContain(noStep);
  const [first] = labelResult.figures;
  const figures = first ? [...stressResult.figures, first] : [];
  const mixed = renderToStaticMarkup(<SlaBars result={{ ...stressResult, figures }} />);
  expect(mixed.replaceAll("&#x27;", "'")).toContain(noStep);
});

const state = (analysis: Omit<RunAnalysis, "edges">, more = {}) =>
  lines(
    <AnalysisState
      analysis={{ ...analysis, edges: null }}
      hasLimits
      waitsForScript={false}
      hasResults
      {...more}
    />,
  );
const words = text.results.state;

test("each state of the analysis has its own words", () => {
  expect(state({ state: null, result: null })).toEqual([]);
  expect(state({ state: "waiting", result: null })).toEqual([words.working]);
  expect(state({ state: "reading", result: stressResult })).toEqual([words.again]);
  const waits = state({ state: "waiting", result: null }, { waitsForScript: true });
  expect(waits).toEqual([words.waitsForScript]);
  const old = state({ state: "waiting", result: stressResult }, { waitsForScript: true });
  expect(old).toEqual([words.waitsForScript, words.before]);
  expect(state({ state: "refused", result: null })).toEqual([words.refused]);
  const leftOut = state({ state: "refused", result: null }, { hasResults: false });
  expect(leftOut).toEqual([words.noResults]);
  expect(state({ state: "failed", result: stressResult }).slice(1)).toEqual([words.before]);
  expect(state({ state: "read", result: stressResult })).toEqual([words.done]);
  const asks = state({ state: "read", result: stressResult }, { hasLimits: false });
  expect(asks).toEqual([words.noLimits, words.noLimitsWhy, words.done]);
});

test("without a script, nothing looks as if the limits held", () => {
  for (const now of ["read", "reading", "failed"] as const) {
    expect(state({ state: now, result: labelResult })).toContain(words.noScript);
  }
  const shown = lines(<RunResults result={labelResult} limits={null} />);
  expect(shown.slice(shown.indexOf("failed"))).toContain(text.results.stats.noSla);
  expect(shown.join(" ")).not.toMatch(/\d+ of \d+/u);
  // Neither does it say that the script has no such name.
  expect(lines(<SlaBars result={labelResult} />)).toEqual(["Pay", "1.8 s", "POST /pay", "400 ms"]);
  expect(shown).toContain(text.results.phases.noScript.threads);
});

const against = comparedResult.judged?.against;
if (!against) throw new Error("The made-up run has a baseline");
const compared = (more: Partial<typeof against> = {}) =>
  lines(
    <AgainstBaseline
      result={comparedResult}
      compared={{ ...against, ...more }}
      baseline="Average 1"
    />,
  );

test("what got better or worse says where, with before and now", () => {
  const shown = compared();
  expect(shown).toContain("Average 1 is the baseline of this campaign.");
  expect(shown).toContain(
    "3 of 5 requests and user actions had enough samples in both runs to be compared.",
  );
  expect(shown.slice(-9)).toEqual([
    "Pay, Step 1, 400 users",
    "Median 480 ms, 300 ms in the baseline",
    "Slower",
    "Pay, Step 2, 800 users",
    // Rounded to one digit, a few errors would look like none.
    "8% errors without consequences, 0.02% in the baseline",
    "More errors",
    "Sellers &gt; Export, Step 2, 800 users",
    "Median 700 ms, 2 s in the baseline",
    "Faster",
  ]);
});

test("a difference below what the baseline does alone may not be real", () => {
  const differences = against.comparison.differences.map((one) => ({ ...one, moved_alone: 210 }));
  const shown = compared({ comparison: { ...against.comparison, differences } });
  expect(shown).toContain(
    "Median 700 ms, 2 s in the baseline. May not be real: it moved by 210% within the baseline.",
  );
  expect(shown.join(" ")).toContain("a typical request moved by 6%");
  // An older version stored neither.
  const { noise: _, ...older } = against.comparison;
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- what is really stored
  const before = compared({ comparison: older as typeof against.comparison });
  expect(before.join(" ")).not.toContain("typical request");
});

test("runs that differ as a whole say so, and nothing about noise", () => {
  const comparison = { ...against.comparison, noise: null, as_a_whole: "faster" as const };
  const shown = compared({ comparison }).join(" ");
  expect(shown).toContain("Almost every request got faster, so the runs differ as a whole.");
  expect(shown).not.toContain("typical request");
});

test("other scripts and another load are said, each when it is so", () => {
  const { otherScripts } = text.results.against;
  const load = "This run had 800 users at most, and the baseline 400.";
  expect(compared()).toContain(otherScripts);
  expect(compared().join(" ")).toContain(load);
  expect(compared({ same_scripts: true })).not.toContain(otherScripts);
  expect(compared({ same_load: true }).join(" ")).not.toContain(load);
});

test("nothing better or worse is only said when something could be compared", () => {
  const { none, same } = text.results.against;
  const comparison = { ...against.comparison, differences: [] };
  expect(compared({ comparison })).toContain(same);
  const nothing = compared({ comparison: { ...comparison, compared: 0, phases: [] } });
  expect(nothing.at(-1)).toBe(none);
  expect(nothing).not.toContain(same);
});

test("phases that couldn't be compared are named", () => {
  const start = "Not compared, because of too few samples or no counterpart:";
  const shown = compared().filter((line) => line.startsWith(start));
  expect(shown).toHaveLength(1);
  expect(shown[0]).toContain("Climb, up to 800 users");
  expect(shown[0]).not.toContain("Step");
  const phases = comparedResult.phases.map((_, at) => at);
  const all = compared({ comparison: { ...against.comparison, phases } });
  expect(all.join(" ")).not.toContain(start);
});

test("notes stand under the phases", () => {
  const shown = lines(<RunResults result={comparedResult} limits={null} />);
  const { kinds } = text.results.phases.notes;
  expect(shown.indexOf(kinds.rises_with_users)).toBeGreaterThan(
    shown.lastIndexOf("Step 2, 800 users"),
  );
  expect(shown.join(" ")).toContain("beginning at 400 users");
  expect(lines(<RunResults result={stressResult} limits={null} />)).not.toContain(
    kinds.rises_with_users,
  );
});

const asks = (now: RunAnalysis["state"], result = stressResult, waits = false) =>
  asksAfter({ state: now, result, edges: null }, waits);

test("a finished result is asked for again, because another run can change it", () => {
  expect(asks("reading")).toBe(PROGRESS_ASKS);
  expect(asks("read", comparedResult)).toBe(RESULT_ASKS);
  // The baseline itself, or a campaign without one.
  expect(asks("read")).toBe(false);
  expect(asks("waiting", stressResult, true)).toBe(false);
});
