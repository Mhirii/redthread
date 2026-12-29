import { expect, test } from "vitest";

import { labelResult, stressResult, wrongResult } from "../../gallery/madeResult";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { SlaVerdict } from "../generated/analysis/SlaVerdict";
import { barsOf } from "./Incidents";
import { incidentsOf } from "./incident";
import { overOf } from "./readResult";
import { runSays as saysWith } from "./runSays";

const runSays = (result: AnalysisResult | null) => saysWith(result, "read");

const judgedOf = ({ judged }: AnalysisResult) => {
  if (!judged) throw new Error("The made-up run has limits");
  return judged;
};
const withVerdicts = (
  result: AnalysisResult,
  change: (one: SlaVerdict) => SlaVerdict,
): AnalysisResult => {
  const judged = judgedOf(result);
  const verdicts = judged.verdicts.verdicts.map(change);
  return { ...result, judged: { ...judged, verdicts: { ...judged.verdicts, verdicts } } };
};
const kept = (one: SlaVerdict): SlaVerdict => ({
  ...one,
  run: { ...one.run, outcome: "kept" },
  phases: [],
});

/** Every limit could be checked, and is kept. */
const allKept = (result: AnalysisResult): AnalysisResult => {
  const one = withVerdicts(result, kept);
  const judged = judgedOf(one);
  const verdicts = { ...judged.verdicts, without_samples: [], unknown: [] };
  return { ...one, judged: { ...judged, verdicts } };
};

test("a limit broken in an incident says since when, and at how many users", () => {
  expect(runSays(wrongResult)).toBe("Pay breaks its limits from 14:11, at 800 users.");
  const { main } = wrongResult;
  const points = (main?.points ?? []).map(({ at, p90 }) => ({ at, p90, users: null }));
  const unknown = { ...wrongResult, main: main && { ...main, points } };
  expect(runSays(unknown)).toBe("Pay breaks its limits from 14:11.");
});

test("the headline has as many as the figure below it, and only a time that all of them have", () => {
  const alsoBroken = withVerdicts(wrongResult, (one) => ({
    ...one,
    run: { ...one.run, outcome: "broken" },
  }));
  expect(overOf(judgedOf(alsoBroken)).over).toBe(2);
  expect(runSays(alsoBroken)).toBe(
    "Pay and Report are over their limits when the whole run is counted.",
  );
  // What is only over in a phase is no part of either.
  const inPhase = withVerdicts(wrongResult, (one) =>
    one.element === "report"
      ? {
          ...one,
          run: { ...one.run, outcome: "kept" },
          phases: [{ ...one.run, outcome: "broken" }],
        }
      : one,
  );
  expect(overOf(judgedOf(inPhase)).over).toBe(1);
  expect(runSays(inPhase)).toBe("Pay breaks its limits from 14:11, at 800 users.");
});

test("a limit broken during the whole test has no time", () => {
  const judged = judgedOf(wrongResult);
  const incidents = judged.detected.incidents.map((one) => ({
    ...one,
    signs: one.signs.map((sign) => ({ ...sign, whole_test: true })),
  }));
  const detected = { ...judged.detected, incidents };
  const always = { ...wrongResult, judged: { ...judged, detected } };
  expect(runSays(always)).toBe("Pay is over its limit when the whole run is counted.");
  expect(incidentsOf(always)[0]?.detail).toBe(
    "During the whole test. POST /pay failed 220 times with 503 Service Unavailable, and 40 later requests that need it failed too.",
  );
});

test("a limit broken without an incident is over it in the whole run, or in a phase", () => {
  expect(runSays(stressResult)).toBe("Pay is over its limit when the whole run is counted.");
  const inPhase = withVerdicts(stressResult, (one) => ({
    ...one,
    run: { ...one.run, outcome: "kept" },
  }));
  expect(runSays(inPhase)).toBe("Pay is over its limit in Step 2.");
  const both = withVerdicts(stressResult, (one) => ({
    ...one,
    run: { ...one.run, outcome: "broken" },
  }));
  expect(runSays(both)).toBe("Pay and Report are over their limits when the whole run is counted.");
});

test("kept limits say so, and what is left to look at", () => {
  expect(runSays(allKept(stressResult))).toBe("All limits kept.");
  expect(runSays(allKept(wrongResult))).toBe("All limits kept. 8 things to look at.");
  const some = withVerdicts(stressResult, (one) =>
    one.element === "report" ? { ...one, phases: [] } : kept(one),
  );
  expect(runSays(some)).toBe("The limits that could be checked are kept.");
});

test("what wasn't checked never sounds like a pass", () => {
  const tooFew = withVerdicts(stressResult, (one) => ({
    ...one,
    run: { ...one.run, outcome: "too_few" },
    phases: [],
  }));
  const said = [
    runSays(null),
    runSays(labelResult),
    runSays({ ...stressResult, judged: null }),
    runSays(tooFew),
  ];
  expect(new Set(said).size).toBe(4);
  for (const line of said) expect(line).not.toMatch(/kept/iu);
});

test("a limit without results isn't kept, and a part of one that couldn't be checked isn't either", () => {
  const all = allKept(stressResult);
  const judged = judgedOf(all);
  const { verdicts } = judged;
  const partly = (change: Partial<typeof verdicts>) =>
    runSays({ ...all, judged: { ...judged, verdicts: { ...verdicts, ...change } } });
  const only = "The limits that could be checked are kept.";
  expect(partly({})).toBe("All limits kept.");
  expect(partly({ without_samples: ["login"] })).toBe(only);
  const [first] = verdicts.verdicts;
  if (!first) throw new Error("It has limits");
  const tooFew: SlaVerdict = { ...first, run: { ...first.run, outcome: "too_few" } };
  expect(partly({ verdicts: [...verdicts.verdicts, tooFew] })).toBe(only);
});

test("an older result isn't said to be the newest", () => {
  const all = allKept(stressResult);
  expect(saysWith(all, "reading")).toBe("Being analyzed again. These numbers are from before.");
  expect(saysWith(all, "failed")).toBe("The last analysis failed. These numbers are from before.");
  expect(saysWith(null, "waiting")).toBe("Being analyzed now.");
  expect(saysWith(null, "failed")).toBe("The analysis failed, so nothing is known.");
});

test("an incident has its number, its worst value, its time and what came after", () => {
  const [first, , third] = incidentsOf(wrongResult);
  expect(first).toMatchObject({
    number: 1,
    title: "Pay fails",
    worst: "24%",
    measure: "errors, 1% allowed",
    detail:
      "14:11 to 14:15, Step 2. POST /pay failed 220 times with 503 Service Unavailable, and 40 later requests that need it failed too.",
    tone: "cause",
  });
  expect(third).toMatchObject({ title: "Buyers > Export and 1 more are slow", tone: "symptom" });
});

const share = (ratio: number) => ({ type: "share" as const, ratio });

test("a problem with a broken limit has the number of its card", () => {
  const judged = judgedOf(wrongResult);
  const [first] = judged.detected.incidents;
  const [sign] = first?.signs ?? [];
  if (!first || !sign) throw new Error("It has an incident");
  const errors = { ...sign, measure: "errors" as const, normal: share(0), worst: share(688_000) };
  const limit = { limit: { error_rate: 10_000 } };
  const broken = { ...sign, measure: limit, normal: share(10_000), worst: share(608_000) };
  const looks = (signs: (typeof first)["signs"]) => {
    const incidents = [{ ...first, signal: "errors" as const, signs }];
    const detected = { ...judged.detected, incidents };
    return incidentsOf({ ...wrongResult, judged: { ...judged, detected } })[0];
  };
  expect(looks([errors, broken])).toMatchObject({ worst: "60.8%", measure: "errors, 1% allowed" });
  const other = { ...broken, of: { element: "report" } };
  expect(looks([errors, other])).toMatchObject({ worst: "68.8%", measure: "errors, usually 0%" });
});

test("the chart has six bars at most, and says how many more there are", () => {
  const { spans, more } = barsOf(wrongResult);
  expect(spans).toHaveLength(6);
  expect(spans[0]).toMatchObject({ number: 1, from: 660_000, to: 900_000 });
  expect(more).toBe("And 2 more, in the list.");
  expect(barsOf(stressResult)).toEqual({ spans: [], more: null });
});

test("a failure of JMeter itself is only called by its name", () => {
  const judged = judgedOf(wrongResult);
  const [first] = judged.detected.incidents;
  const [code] = first?.codes ?? [];
  if (!first || !code) throw new Error("It has an incident");
  const bind = {
    ...code,
    code: "Non HTTP response code: java.net.BindException",
    message: "Non HTTP response message: Can't assign requested address",
  };
  const incident = { ...first, codes: [bind], began: null };
  const detected = { ...judged.detected, incidents: [incident] };
  const [look] = incidentsOf({ ...wrongResult, judged: { ...judged, detected } });
  // Without a request behind most later failures, there is no number of them.
  expect(look?.detail).toBe("14:11 to 14:15, Step 2. 220 times BindException.");
});
