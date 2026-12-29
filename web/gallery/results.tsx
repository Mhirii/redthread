import { useState } from "react";

import { measured, newRun } from "../src/api/fake/newRun";
import { ApiFailure } from "../src/api/client";
import type { AnalysisResult } from "../src/generated/analysis/AnalysisResult";
import type { Compared } from "../src/generated/analysis/Compared";
import type { ReadSla } from "../src/generated/ReadSla";
import type { Slas as Rules } from "../src/generated/analysis/Slas";
import type { RunReport } from "../src/api/report";
import { RunStrip } from "../src/report/RunStrip";
import { text } from "../src/text/en";
import { Choice } from "../src/ui/Choice";
import { AgainstBaseline } from "../src/ui/AgainstBaseline";
import { AnalysisState } from "../src/ui/AnalysisState";
import { CluesBox } from "../src/ui/CluesBox";
import { Happened } from "../src/ui/Happened";
import { MetricsBox } from "../src/ui/MetricsBox";
import type { MovableEdges } from "../src/ui/PhasesBox";
import { PutOnBoard } from "../src/ui/PutOnBoard";
import { RunChart } from "../src/ui/RunChart";
import { RunResults } from "../src/ui/RunResults";
import { type ComparedRun, RunsTable } from "../src/ui/RunsTable";
import { type PastRun, RunTimeline } from "../src/ui/RunTimeline";
import { SlaBars } from "../src/ui/SlaBars";
import { SlaBox } from "../src/ui/SlaBox";
import { Trust } from "../src/ui/Trust";
import { Stats } from "../src/ui/Stats";
import { TimeSplit } from "../src/ui/TimeSplit";
import { timeOf } from "../src/ui/readResult";
import { files } from "./run";
import { comparedResult, labelResult, stressResult, wrongResult } from "./madeResult";
import { toast } from "../src/ui/toast";

const run = newRun(false);
const { at, users, p90, failed } = measured();
const start = run.start;
const DAY = 86_400_000;

const past: PastRun[] = [
  { id: "1", name: "Baseline", start: start - 7 * DAY, load: "50 users", over: 0 },
  { id: "2", name: "Average 1", start: start - 6 * DAY, load: "400 users", over: 0 },
  { id: "3", name: "Average 2", start: start - 5 * DAY, load: "800 users", over: 2 },
  { id: "4", name: "Stress", start: start - 4 * DAY, load: "1,500 users", over: 5 },
  { id: "5", name: "Endurance", start: start - 2 * DAY, load: "400 users, 8 h", over: 0 },
  { id: "6", name: "Stress 2", start, load: "1,500 users", over: null },
];

const reported = (one: PastRun): RunReport => ({
  ...one,
  lasts: run.lasts,
  leftOut: null,
  gaps: [],
  views: [
    {
      scenario: null,
      ran: "",
      at: [...at],
      users: [...users],
      time: [...p90],
      hits: [],
      errors: [],
      observed: [],
      says: [],
      concludes: null,
      rows: [],
      table: null,
      verdict: "",
    },
  ],
});

const column = (
  number: number,
  name: string | null,
  {
    files: counts = {},
    ...more
  }: Omit<ComparedRun, "listed" | "files"> & {
    files?: Partial<ComparedRun["listed"]["files"]>;
  },
): ComparedRun => ({
  listed: {
    run: {
      id: `compared-${number}`,
      campaign: "campaign",
      number,
      name,
      kind: null,
      created_at: new Date(start).toISOString(),
    },
    files: { working: 0, read: 2, stopped: 0, ...counts },
  },
  ...more,
});

/** Runs beside each other: without limits, over a limit, without a script, and analyzed again. */
export const ComparedRuns = () => (
  <RunsTable
    runs={[
      column(1, "Baseline", {
        analysis: { state: "read", result: { ...stressResult, judged: null }, edges: null },
      }),
      column(2, "Stress", { analysis: { state: "read", result: stressResult, edges: null } }),
      column(3, null, { analysis: { state: "read", result: labelResult, edges: null } }),
      column(4, "After the fix", {
        analysis: { state: "reading", result: comparedResult, edges: null },
        files: { stopped: 1 },
      }),
    ]}
  />
);

/** A chart with every line, and with a time that is left out of the numbers. */
export const Charts = () => (
  <>
    <Stats
      stats={[
        { value: "3,214,880", name: "requests" },
        { value: "1,500", name: "users at most" },
        { value: "0.3%", name: "failed" },
      ]}
    />
    <RunTimeline runs={past} />
    <RunStrip runs={past.map(reported)} />
    <RunChart
      label="Users, response time, hits and errors from 14:00 to 15:00"
      start={start}
      lasts={run.lasts}
      at={at}
      lines={[
        { what: "time", name: "Average response time", side: "left", values: p90 },
        { what: "hits", name: "Hits", side: "left", values: users.map((count) => count * 0.6) },
        { what: "users", name: "Users", side: "right", values: users },
        { what: "errors", name: "Errors", side: "right", values: failed.map((one) => one * 900) },
      ]}
      parts={[{ from: 2_400_000, to: 3_000_000, name: "left out", tint: "muted" }]}
    />
    <RunChart
      label="Users and response time from 14:00 to 15:00, above a board"
      start={start}
      lasts={run.lasts}
      at={at}
      lines={[
        { what: "users", name: "Users", side: "left", values: users },
        { what: "time", name: "p90", side: "right", values: p90 },
      ]}
      low
      spans={[
        { id: "a", number: null, name: "Pay fails", from: 600_000, to: 900_000, tone: "cause" },
        { id: "b", number: null, name: "Search is slow", from: 3e6, to: 3.5e6, tone: "symptom" },
      ]}
      onSpan={() => {
        // It opens a card on the board.
      }}
    />
  </>
);

const NOTICED: AnalysisResult = {
  ...stressResult,
  clues: [
    {
      seen: { type: "hidden_limit", throughput: 9_620, users: 800, most_users: 1_500 },
      window: null,
      confidence: "medium",
    },
    {
      seen: { type: "rhythm", shortest: 110_000, longest: 130_000, times: 9, first: run.start },
      window: null,
      confidence: "medium",
    },
    {
      seen: {
        type: "failure_rhythm",
        of: { element: "post" },
        shortest: 410_000,
        longest: 430_000,
        at: [2, 9, 16].map((minutes) => run.start + minutes * 60_000),
        failures: 36,
        codes: [
          { code: "503", message: "Service Unavailable", failures: 36, is_consequence: false },
        ],
      },
      window: null,
      confidence: "low",
    },
    {
      seen: {
        type: "drift",
        of: { element: "post" },
        from: 210,
        to: 270,
        window: stressResult.phases[0]?.phase.window ?? { start: 0, end: 0 },
        others: 3,
      },
      window: null,
      confidence: "low",
    },
    ...[
      { type: "load_generator" as const, name: "load-a" },
      { type: "file" as const, number: 1 },
      { type: "recorded" as const, column: "pod", value: "app-7f" },
      { type: "users" as const, names: ["Shoppers 1-1", "Shoppers 1-2", "Shoppers 1-3"] },
    ].map((by) => ({
      seen: {
        type: "shared" as const,
        by,
        of: { element: "post" },
        window: stressResult.phases[0]?.phase.window ?? { start: 0, end: 0 },
        failed: by.type === "file",
        among_them: 940_000,
        among_all: 480_000,
      },
      window: null,
      confidence:
        by.type === "users" || by.type === "recorded" ? ("medium" as const) : ("high" as const),
    })),
  ],
  time_split: [
    { of: { element: "post" }, samples: 5_000, connecting: 0, waiting: 380, receiving: 20 },
    { of: { element: "pay" }, samples: 1_920, connecting: 60, waiting: 540, receiving: 1_200 },
  ],
};

/** Only one thing stands out, and the results don't say which pod answered. */
const WITHOUT_PODS: AnalysisResult = { ...NOTICED, clues: NOTICED.clues.slice(0, 1) };

const ANALYSES = [
  { value: "done", name: "Judged", analysis: { state: "read", result: stressResult, edges: null } },
  {
    value: "compared",
    name: "Compared",
    analysis: { state: "read", result: comparedResult, edges: null },
  },
  {
    value: "metrics",
    name: "With metrics",
    analysis: { state: "read", result: stressResult, edges: null },
  },
  {
    value: "manyMetrics",
    name: "With many metrics",
    analysis: { state: "read", result: stressResult, edges: null },
  },
  {
    value: "noticed",
    name: "Worth a look",
    analysis: { state: "read", result: NOTICED, edges: null },
  },
  {
    value: "pods",
    name: "Without pods",
    analysis: { state: "read", result: WITHOUT_PODS, edges: null },
  },
  {
    value: "wrong",
    name: "What happened",
    analysis: { state: "read", result: wrongResult, edges: null },
  },
  {
    value: "faster",
    name: "Faster as a whole",
    analysis: { state: "read", result: comparedResult, edges: null },
  },
  { value: "moved", name: "Moved", analysis: { state: "read", result: stressResult, edges: null } },
  {
    value: "limits",
    name: "Without limits",
    analysis: { state: "read", result: { ...stressResult, judged: null }, edges: null },
  },
  {
    value: "labels",
    name: "Without a script",
    analysis: { state: "read", result: labelResult, edges: null },
  },
  {
    value: "working",
    name: "Analyzing",
    analysis: { state: "reading", result: null, edges: null },
  },
  {
    value: "again",
    name: "Again",
    analysis: { state: "waiting", result: stressResult, edges: null },
  },
  { value: "refused", name: "Refused", analysis: { state: "refused", result: null, edges: null } },
  {
    value: "failed",
    name: "Failed",
    analysis: { state: "failed", result: stressResult, edges: null },
  },
] as const;

const NAMES = ["cpu", "heap_mb", "db_pool", "threads", "gc_ms", "disk", "net_in", "net_out"];
/** More than fit, and a file that was measured on another day. */
const CURVES = [...NAMES, "sockets", "swap"].map((name, index) => {
  const { start: from, end } = timeOf(stressResult);
  const points = Array.from({ length: 60 }, (_, step): [number, number] => [
    from + ((end - from) * step) / 60,
    (index + 1) * Math.min(20, 3 + step / 2 + ((step * 7) % 4)),
  ]);
  return { file: "metrics.csv", name, points };
});
const METRICS = [...CURVES, { file: "words.csv", name: "cpu", points: [] }];
/** As a monitoring tool exports them: a file for each thing, and a curve for each machine. */
const MANY_METRICS = [
  { file: "cpu.csv", count: 24, of: "CPU usage" },
  { file: "threads.csv", count: 9, of: "Live threads" },
  { file: "gc.csv", count: 5, of: "Garbage collection suspension time" },
].flatMap(({ file, count, of }) =>
  Array.from({ length: count }, (_, index) => {
    const { points = [] } = CURVES[index % CURVES.length] ?? {};
    return { file, name: `${of}, shop-backend-${index + 1}.example`, points };
  }),
);

const METRIC_FILES = ["cpu.csv", "threads.csv", "gc.csv"].flatMap((name) =>
  files.slice(0, 1).map((file) => Object.assign({}, file, { id: name, name })),
);

/** They stay where they are here. */
const MOVED: MovableEdges = {
  said: [text.results.phases.byHand],
  canGoBack: true,
  step: 10_000,
  apart: 1,
  error: new ApiFailure("phases_changed"),
  onMove: () => {},
  onBack: () => {},
};

/** The last request also moved within the baseline, by more than it differs. */
const restless = (compared: Compared): Compared => {
  const { comparison } = compared;
  const [last, ...others] = comparison.differences.toReversed();
  const moved = last ? [...others.toReversed(), { ...last, moved_alone: 210 }] : [];
  return { ...compared, comparison: { ...comparison, differences: moved } };
};

/** Almost every request got faster, so nothing is noise. */
const faster = (compared: Compared): Compared => ({
  ...compared,
  comparison: { ...compared.comparison, noise: null, as_a_whole: "faster" },
});

type ResultProps = { state: string; result: AnalysisResult | null };

function AllResults({ state, result }: ResultProps) {
  const compared = result?.judged?.against;
  return (
    <RunResults
      result={result}
      limits={result ? <SlaBars result={result} /> : null}
      {...(state === "moved" ? { edges: MOVED } : {})}
    >
      {result ? <CluesBox result={result} files={files} /> : null}
      {result ? <TimeSplit result={result} /> : null}
      {result && (state === "metrics" || state === "manyMetrics") ? (
        <MetricsBox
          key={state}
          result={result}
          curves={state === "metrics" ? METRICS : MANY_METRICS}
          files={state === "metrics" ? files : METRIC_FILES}
        />
      ) : null}
      {result && compared ? (
        <AgainstBaseline
          result={result}
          compared={state === "faster" ? faster(compared) : restless(compared)}
          baseline="Average 1"
        />
      ) : null}
    </RunResults>
  );
}

const ResultOf = (props: ResultProps) =>
  props.state === "wrong" && props.result ? (
    <Happened result={props.result} edges={MOVED}>
      <CluesBox result={props.result} files={files} />
    </Happened>
  ) : (
    <AllResults {...props} />
  );

/** The results of a real run in one state at a time, because they have the same headings. */
export function Results() {
  const [state, setState] = useState("done");
  const analysis = ANALYSES.find(({ value }) => value === state)?.analysis ?? ANALYSES[0].analysis;
  const { result } = analysis;
  return (
    <>
      <Choice label="State of the analysis" options={ANALYSES} chosen={state} onChoose={setState} />
      <AnalysisState
        analysis={analysis}
        hasLimits={state !== "limits"}
        waitsForScript={false}
        hasResults
      />
      <ResultOf state={state} result={result} />
    </>
  );
}

const STATES = [
  { value: "known", name: "Known" },
  { value: "first", name: "First run" },
  { value: "last", name: "From the last campaign" },
];
const LAST: { campaign: string; sla: Rules } = {
  campaign: "Checkout Q2",
  sla: {
    default: { average: 800, percentiles: { 90: 1_500, 99: 4_000 }, error_rate: 5_000 },
    overrides: { Export: { average: null, percentiles: { 90: 9_000 }, error_rate: null } },
  },
};
const REFUSED: ReadSla = { code: "unknown_limit", line: 3, name: "max_ms" };

/** The SLA in one state at a time, because their fields have the same names. */
export function Slas() {
  const [state, setState] = useState("known");
  const [sla, setSla] = useState<Rules | null>(run.sla);
  return (
    <>
      <Choice
        label="State of the SLA"
        options={STATES}
        chosen={state}
        onChoose={(next) => {
          setState(next);
          setSla(next === "known" ? run.sla : null);
        }}
      />
      <SlaBox
        key={state}
        sla={sla}
        onChange={setSla}
        onRead={async () => Promise.resolve(REFUSED)}
        {...(state === "last" ? { last: LAST } : {})}
      >
        {sla ? <SlaBars result={run.analyze(sla, run.edges)} /> : null}
      </SlaBox>
    </>
  );
}

const BARS = {
  file: { undecided: "results-old.jtl" },
  missing: { analysis: "missing" },
  running: { analysis: "running" },
  failed: { analysis: "failed" },
  limits: { limits: false },
  ready: {},
  working: { put: async () => new Promise<never>(() => {}) },
  refused: { put: async () => Promise.reject(new ApiFailure("unreachable")) },
} as const;

/** What the button waits for, and pressing it: it adds three cards, works forever, or fails. */
const JUDGED_LOAD = {
  generators: 2,
  counted_once: true,
  planned: { users: 500, by_property: false },
  most_users: 200,
  without_request: 20_000,
};

/** Nothing against the test, and a test that nobody should rely on. */
export const Trusting = () => (
  <>
    {[
      { ...stressResult, clues: [], own_failures: 0, judged: null },
      { ...stressResult, own_failures: 37, own_failures_decide: true, load: JUDGED_LOAD },
    ].map((result) => (
      <Trust
        key={result.own_failures}
        result={result}
        files={[]}
        onLog={() => {
          // There is no log here.
        }}
      />
    ))}
  </>
);

export const Putting = () => (
  <>
    {Object.entries(BARS).map(([state, more]) => (
      <div key={state}>
        <PutOnBoard
          analysis="done"
          limits
          undecided={null}
          script={false}
          put={async () => Promise.resolve({ cards: 3 })}
          onDone={() => {
            toast({ message: "The board opens" });
          }}
          {...more}
        />
      </div>
    ))}
  </>
);
