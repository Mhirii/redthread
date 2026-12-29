/* A made-up stress test with everything that a result can say. */
import type { AnalysisResult } from "../src/generated/analysis/AnalysisResult";
import type { Figures } from "../src/generated/analysis/Figures";
import type { Incident } from "../src/generated/analysis/Incident";
import type { LimitCheck } from "../src/generated/analysis/LimitCheck";
import type { Phase } from "../src/generated/analysis/Phase";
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

const phases = PHASES.map(({ kind, from, to, users, figures: some }) => ({
  phase: { kind, window: { start: START + from * MINUTE, end: START + to * MINUTE }, users },
  figures: [...some],
}));

/** Two steps. Pay breaks two limits, Report hardly ran, and both groups have an Export. */
export const stressResult: AnalysisResult = {
  grouped_by: "script",
  source: "off_plan",
  phases,
  edges: "guessed",
  guess: phases.map(({ phase }) => phase),
  left_out: [],
  own_failures: 0,
  own_failures_decide: false,
  recorded: null,
  clues: [],
  time_split: [],
  load: null,
  capacity: {
    type: "up_to",
    kept: { users: 400, throughput: 46_200, unchecked: 0 },
    broke: { users: 800, how: "over_limit", of: [pay] },
    kept_again: null,
  },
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
    against: null,
  },
  scenarios: [],
  elements: [
    { id: "pay", names: ["Buyers", "Pay"], is_transaction: true },
    { id: "post", names: ["Buyers", "Pay", "POST /pay"], is_transaction: false },
    { id: "report", names: ["Buyers", "Report"], is_transaction: true },
    { id: "refund", names: ["Buyers", "Refund"], is_transaction: true },
    { id: "export-1", names: ["Buyers", "Export"], is_transaction: true },
    { id: "export-2", names: ["Sellers", "Export"], is_transaction: true },
  ],
};

const steady: Phase = {
  kind: "steady",
  window: { start: START, end: START + 20 * MINUTE },
  users: 800,
};

/** The same without a script, in one phase, by the active threads. */
export const labelResult: AnalysisResult = {
  ...stressResult,
  grouped_by: "label",
  source: "threads",
  phases: [{ phase: steady, figures: [figures({ label: "Pay" }, 1_800)] }],
  guess: [steady],
  figures: [
    figures({ label: "Pay" }, 1_800),
    figures({ label: "POST /pay" }, 400, { kind: "request" }),
  ],
  main: stressResult.main && { ...stressResult.main, of: { label: "Pay" } },
  capacity: { type: "unknown", why: "no_script" },
  // The limits have names, but nobody checked them.
  judged: {
    verdicts: { verdicts: [], without_samples: [], unknown: ["Pay"] },
    detected: { incidents: [], notes: [] },
    against: null,
  },
  elements: [],
};

/** The first run once more, against a baseline with another script and fewer users. */
export const comparedResult: AnalysisResult = {
  ...stressResult,
  judged: stressResult.judged && {
    ...stressResult.judged,
    detected: {
      incidents: [],
      notes: [
        {
          kind: "rises_with_users",
          window: { start: START + 8 * MINUTE, end: START + 20 * MINUTE },
          users: 400,
          signs: ([50, 90] as const).map((percentile) => ({
            of: pay,
            measure: { percentile },
            window: { start: START + 8 * MINUTE, end: START + 20 * MINUTE },
            normal: { type: "time", millis: 300 },
            worst: { type: "time", millis: 900 },
            whole_level: false,
            whole_test: false,
          })),
        },
      ],
    },
    against: {
      baseline: "0b0c1c5e-0000-4000-8000-000000000001",
      same_scripts: false,
      same_load: false,
      comparison: {
        users: 800,
        baseline_users: 400,
        noise: 6,
        as_a_whole: null,
        compared: 3,
        elements: 5,
        phases: [1, 3],
        differences: [
          {
            of: pay,
            kind: "user_action",
            measure: { percentile: 50 },
            phase: 1,
            before: { type: "time", millis: 300 },
            now: { type: "time", millis: 480 },
            is_better: false,
            moved_alone: null,
          },
          {
            of: pay,
            kind: "user_action",
            measure: "errors",
            phase: 3,
            before: { type: "share", ratio: 200 },
            now: { type: "share", ratio: 80_000 },
            is_better: false,
            moved_alone: null,
          },
          {
            of: { element: "export-2" },
            kind: "user_action",
            measure: { percentile: 50 },
            phase: 3,
            before: { type: "time", millis: 2_040 },
            now: { type: "time", millis: 700 },
            is_better: true,
            moved_alone: null,
          },
        ],
        incidents: [],
      },
    },
  },
};

const incident = (from: number, to: number, more: Partial<Incident>): Incident => ({
  signal: "errors",
  course: "burst",
  breaks: "run",
  window: { start: START + from * MINUTE, end: START + to * MINUTE },
  ramp: null,
  phases: [3],
  signs: [],
  timeouts: [],
  codes: [],
  consequences: {},
  began: null,
  samples: 100,
  ...more,
});
const allDay = { start: START + 11 * MINUTE, end: START + 15 * MINUTE };

/** Eight incidents, which are more than the chart has room for. */
export const wrongResult: AnalysisResult = {
  ...stressResult,
  scenarios: [
    {
      name: null,
      actions: 4,
      share: null,
      points: Array.from({ length: 120 }, (_, index) => ({
        at: START + index * BUCKET,
        users: index < 48 ? 400 : 800,
        average: 400,
        samples: 50,
        failures: index > 65 && index < 90 ? 12 : 0,
      })),
      all: null,
      rows: [],
    },
  ],
  judged: stressResult.judged && {
    ...stressResult.judged,
    detected: {
      notes: [],
      incidents: [
        incident(11, 15, {
          signs: [
            {
              of: pay,
              measure: { limit: { error_rate: 10_000 } },
              window: allDay,
              normal: { type: "share", ratio: 10_000 },
              worst: { type: "share", ratio: 240_000 },
              whole_level: false,
              whole_test: false,
            },
          ],
          codes: [
            { code: "503", message: "Service Unavailable", failures: 220, is_consequence: false },
          ],
          consequences: { report: 60, post: 40 },
          began: {
            request: "post",
            failures: 220,
            code: "503",
            message: "Service Unavailable",
            later: 40,
          },
        }),
        ...[1, 3, 5, 7, 12, 16, 18].map((from, index) =>
          incident(from, from + 1.5, {
            signal: "latency",
            breaks: "nothing",
            phases: [index < 4 ? 1 : 3],
            signs: ["export-1", "report"].slice(0, 1 + (index % 2)).map((element) => ({
              of: { element },
              measure: index === 6 ? ("throughput" as const) : { percentile: 90 as const },
              window: { start: START + from * MINUTE, end: START + (from + 1.5) * MINUTE },
              normal:
                index === 6
                  ? { type: "per_second" as const, thousandths: 900 }
                  : { type: "time" as const, millis: 700 },
              worst:
                index === 6
                  ? { type: "per_second" as const, thousandths: 300 }
                  : { type: "time" as const, millis: 4_000 },
              whole_level: false,
              whole_test: false,
            })),
          }),
        ),
      ],
    },
  },
};
