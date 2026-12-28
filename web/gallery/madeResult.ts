/* A made-up stress test with everything that a result can say. */
import type { AnalysisResult } from "../src/generated/analysis/AnalysisResult";
import type { Figures } from "../src/generated/analysis/Figures";
import type { LimitCheck } from "../src/generated/analysis/LimitCheck";
import type { SampleOf } from "../src/generated/analysis/SampleOf";

const START = new Date(2026, 8, 21, 14).getTime();
const MINUTE = 60_000;
const BUCKET = 10_000;

const figures = (of: SampleOf, p90: number, more: Partial<Figures> = {}): Figures => ({
  of,
  kind: "user_action",
  samples: 1_000,
  failures: 0,
  consequences: 0,
  total: 500_000,
  length: 20 * MINUTE,
  percentiles: { 90: p90, 95: p90 + 200 },
  ...more,
});
const failed = (samples: number, ratio: number, outcome: LimitCheck["outcome"]): LimitCheck => ({
  samples,
  measured: { type: "share", ratio },
  outcome,
});
const slow = (samples: number, millis: number, outcome: LimitCheck["outcome"]): LimitCheck => ({
  samples,
  measured: { type: "time", millis },
  outcome,
});

const pay = { element: "pay" };
const PHASES = [
  { kind: "ramp_up", from: 0, to: 2, users: 400, figures: [figures(pay, 300, { samples: 12 })] },
  { kind: "step", from: 2, to: 8, users: 400, figures: [figures(pay, 900)] },
  { kind: "climb", from: 8, to: 10, users: 800, figures: [] },
  {
    kind: "step",
    from: 10,
    to: 20,
    users: 800,
    figures: [figures(pay, 2_400, { failures: 80, consequences: 60 })],
  },
] as const;

/** Two steps. Pay breaks two limits, Report hardly ran, and both groups have an Export. */
export const stressResult: AnalysisResult = {
  grouped_by: "script",
  source: "off_plan",
  phases: PHASES.map(({ kind, from, to, users, figures: some }) => ({
    phase: {
      kind,
      window: { start: START + from * MINUTE, end: START + to * MINUTE },
      users,
    },
    figures: [...some],
  })),
  figures: [
    figures(pay, 1_800, { samples: 2_000, failures: 80, consequences: 60 }),
    figures({ element: "report" }, 7_000, { samples: 12 }),
    figures({ element: "export-1" }, 700),
    figures({ element: "export-2" }, 800),
    figures({ element: "post" }, 400, { kind: "request", samples: 5_000, failures: 50 }),
  ],
  main: {
    of: pay,
    kind: "user_action",
    points: Array.from({ length: 120 }, (_, index) => ({
      at: START + index * BUCKET,
      users: index < 48 ? 400 : 800,
      // Nothing ran for a while.
      p90: index > 50 && index < 58 ? null : 900 + (index % 7) * 60 + (index > 60 ? 1_300 : 0),
    })),
  },
  judged: {
    verdicts: {
      verdicts: [
        {
          element: "pay",
          limit: { percentile: [90, 2_000] },
          run: slow(2_000, 1_800, "kept"),
          phases: [
            slow(12, 300, "too_few"),
            slow(1_000, 900, "kept"),
            null,
            slow(1_000, 2_400, "broken"),
          ],
        },
        {
          element: "pay",
          limit: { percentile: [95, 1_900] },
          run: slow(2_000, 2_000, "broken"),
          phases: [null, null, null, null],
        },
        {
          element: "pay",
          limit: { error_rate: 10_000 },
          run: failed(2_000, 40_000, "broken"),
          phases: [
            failed(12, 0, "too_few"),
            failed(1_000, 0, "kept"),
            null,
            failed(1_000, 80_000, "broken"),
          ],
        },
        {
          element: "report",
          limit: { percentile: [90, 2_000] },
          run: slow(12, 7_000, "too_few"),
          phases: [null, null, null, null],
        },
      ],
      without_samples: ["refund"],
      unknown: ["Chekout"],
    },
    detected: { incidents: [], notes: [] },
  },
  elements: [
    { id: "pay", names: ["Buyers", "Pay"], is_transaction: true },
    { id: "post", names: ["Buyers", "Pay", "POST /pay"], is_transaction: false },
    { id: "report", names: ["Buyers", "Report"], is_transaction: true },
    { id: "refund", names: ["Buyers", "Refund"], is_transaction: true },
    { id: "export-1", names: ["Buyers", "Export"], is_transaction: true },
    { id: "export-2", names: ["Sellers", "Export"], is_transaction: true },
  ],
};

/** The same without a script, in one phase, by the active threads. */
export const labelResult: AnalysisResult = {
  ...stressResult,
  grouped_by: "label",
  source: "threads",
  phases: [
    {
      phase: {
        kind: "steady",
        window: { start: START, end: START + 20 * MINUTE },
        users: 800,
      },
      figures: [figures({ label: "Pay" }, 1_800)],
    },
  ],
  figures: [
    figures({ label: "Pay" }, 1_800),
    figures({ label: "POST /pay" }, 400, { kind: "request" }),
  ],
  main: stressResult.main && { ...stressResult.main, of: { label: "Pay" } },
  // The limits have names, but nobody checked them.
  judged: {
    verdicts: { verdicts: [], without_samples: [], unknown: ["Pay"] },
    detected: { incidents: [], notes: [] },
  },
  elements: [],
};
