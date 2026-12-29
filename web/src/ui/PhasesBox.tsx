import { type ReactNode, useRef } from "react";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { LimitCheck } from "../generated/analysis/LimitCheck";
import type { MainAction } from "../generated/analysis/MainAction";
import { fill, text } from "../text/en";
import { hour, moment } from "../text/when";
import { exactTime, measuredText, shareInTable, timeText } from "./against";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice } from "./Notice";
import { PhaseEdges } from "./PhaseEdges";
import {
  isOf,
  isP90,
  namesIn,
  partsOf,
  phaseNames,
  shareOf,
  sourceOf,
  timeOf,
  verdictsOf,
  withoutConsequences,
} from "./readResult";
import { type ChartLine, type ChartSpan, RunChart } from "./RunChart";
import { RunNotes } from "./RunNotes";
import { type Cell, Table } from "./Table";

const words = text.results.phases;
const MINUTE = 60_000;

/** How far into the run, such as 7:12. */
function since(millis: number) {
  const seconds = Math.floor((millis % MINUTE) / 1000);
  return `${Math.floor(millis / MINUTE)}:${String(seconds).padStart(2, "0")}`;
}

/** How much of the run doesn't count, and when. */
function leftOutOf({ left_out: leftOut }: AnalysisResult, lasts: number) {
  const time = leftOut.reduce((all, { start, end }) => all + end - start, 0);
  const spans = leftOut.map(({ start, end }) =>
    fill(words.span, { start: moment(start), end: moment(end) }),
  );
  return fill(words.leftOut, { time: since(time), all: since(lasts), when: spans.join(", ") });
}

const isBroken = (check: LimitCheck | null | undefined) => check?.outcome === "broken";

type Part = { words: string; isOver: boolean };

/** One line for each, and in words what the colour says. */
const cellOf = (parts: readonly Part[]): Cell => ({
  value: parts.map(({ words: said, isOver }) => (
    <span key={said} className={`block ${isOver ? "font-semibold text-cause" : ""}`}>
      {said}
      {isOver ? <span className="sr-only">, {text.results.sla.over}</span> : null}
    </span>
  )),
});

export type MovableEdges = {
  /** Where the edges come from, one sentence each. */
  said: readonly string[];
  /** Someone moved them, also when that is set aside. */
  canGoBack: boolean;
  /** How far an edge moves at once in milliseconds, and how many of these stay between two. */
  step: number;
  apart: number;
  /** Why the last move wasn't kept. */
  error?: Error | null;
  /** In milliseconds since the start. */
  onMove: (edges: readonly number[]) => void;
  /** The edge stays there. */
  onLetGo?: (edges: readonly number[]) => void;
  onBack: () => void;
};

type Props = {
  result: AnalysisResult;
  main: MainAction;
  /** Only where they can be moved. */
  edges?: MovableEdges;
};

/** Where the edges come from, and the way back to the guess. */
function EdgesSaid({
  result,
  edges,
  onGone,
}: {
  result: AnalysisResult;
  edges: MovableEdges | undefined;
  /** The button went away. */
  onGone: () => void;
}) {
  return (
    <>
      <div className="flex min-h-(--control-s) flex-wrap items-center gap-x-3 text-sm text-ink-muted">
        {/* It changes without a reload, so a screen reader has to be told. */}
        <div aria-live="polite" className="flex flex-wrap gap-x-3">
          {(edges?.said ?? [sourceOf(result)]).map((line) => (
            <p key={line}>{line}</p>
          ))}
        </div>
        {edges?.canGoBack ? (
          <Button
            size="s"
            onClick={() => {
              edges.onBack();
              onGone();
            }}
          >
            {words.back}
          </Button>
        ) : null}
      </div>
      <ErrorNotice error={edges?.error ?? null} />
    </>
  );
}

type ChartProps = Props & {
  spans?: readonly ChartSpan[];
  /** In milliseconds since the epoch. */
  marked?: { start: number; end: number } | null;
  /** With the limit and the failures of all actions. */
  full?: boolean;
  /** Where there is little room. */
  low?: boolean;
  /** Makes each of the spans a button. */
  onSpan?: (id: string, how: { byKey: boolean }) => void;
};

/** Older results don't say when what failed. */
function failuresOf({ scenarios }: AnalysisResult, { points }: MainAction): ChartLine[] {
  const whole = scenarios[0];
  const all = whole?.points;
  if (!all?.some(({ failures }) => failures > 0)) return [];
  const failures = new Map(all.map((point) => [point.at, point.failures]));
  return [
    {
      what: "errors",
      // With user actions, a request outside of them isn't in these numbers.
      name: whole?.rows.some(({ kind }) => kind === "user_action")
        ? words.failedActions
        : words.failures,
      side: null,
      values: points.map(({ at }) => failures.get(at) ?? 0),
    },
  ];
}

/** Users and the p90 of the main action over the phases of a run. */
export function PhaseChart({
  result,
  main,
  edges,
  spans,
  marked,
  full = false,
  low = false,
  onSpan,
}: ChartProps) {
  const { phases, judged } = result;
  const { start, end } = timeOf(result);
  const lasts = end - start;
  const action = namesIn(result)(main.of);
  const limit = verdictsOf(judged, main.of).find((one) => isP90(one.limit))?.limit;
  const allowed = full && limit && "percentile" in limit ? limit.percentile[1] : null;
  return (
    <RunChart
      label={fill(words.chart, { action, start: hour(start), end: hour(end) })}
      start={start}
      lasts={lasts}
      at={main.points.map(({ at }) => at - start)}
      lines={[
        {
          what: "users",
          name: words.users,
          side: "left",
          values: main.points.map(({ users }) => users),
        },
        {
          what: "time",
          name: fill(words.p90, { action }),
          side: "right",
          values: main.points.map((point) => point.p90),
          limit:
            allowed === null
              ? null
              : { value: allowed, name: fill(words.allowed, { limit: exactTime(allowed) }) },
        },
        ...(full ? failuresOf(result, main) : []),
      ]}
      // What is left out has no name here. The line below says what it means.
      parts={partsOf(result)}
      spans={spans ?? []}
      onSpan={onSpan}
      low={low}
      lastEdge={edges ? (phases.at(-1)?.phase.window.start ?? start) - start : undefined}
      marked={marked ? { from: marked.start - start, to: marked.end - start } : null}
    >
      {edges && phases.length > 1 ? (
        <PhaseEdges
          start={start}
          lasts={lasts}
          edges={phases.slice(1).map(({ phase }) => phase.window.start - start)}
          names={phaseNames(phases).map(({ long }) => long)}
          step={edges.step}
          apart={edges.apart}
          onMove={edges.onMove}
          onLetGo={edges.onLetGo}
        />
      ) : null}
    </RunChart>
  );
}

const hasTime = (result: AnalysisResult) => {
  const { start, end } = timeOf(result);
  return end > start;
};

/** The whole test over the width of the page, with what went wrong under it. */
export function WholeTest(props: ChartProps & { children?: ReactNode }) {
  const title = useRef<HTMLHeadingElement>(null);
  const { result, edges, children } = props;
  if (!hasTime(result)) return null;
  const { start, end } = timeOf(result);
  return (
    <section aria-labelledby="whole" className={`flex flex-col gap-1 ${boxLook}`}>
      <div className="flex flex-wrap items-center justify-between gap-x-6">
        <h2 ref={title} id="whole" tabIndex={-1} className="title text-xl outline-none">
          {words.whole}
        </h2>
        <EdgesSaid result={result} edges={edges} onGone={() => title.current?.focus()} />
      </div>
      <PhaseChart {...props} full />
      {children}
      {result.left_out.length > 0 ? (
        <p className="text-sm">{leftOutOf(result, end - start)}</p>
      ) : null}
    </section>
  );
}

function PhaseRows({ result, main }: Props) {
  const { phases, judged } = result;
  const names = phaseNames(phases);
  const action = namesIn(result)(main.of);
  const verdicts = verdictsOf(judged, main.of);
  const { start } = timeOf(result);
  const cellsOf = (place: number): Cell[] => {
    const figures = phases[place]?.figures.find((one) => isOf(one.of, main.of));
    const checks = verdicts.map(({ limit, phases: all }) => ({ limit, check: all[place] }));
    if (checks.some(({ check }) => check?.outcome === "too_few")) {
      return [{ value: words.tooFew }, { value: words.tooFew }];
    }
    const [slowest, errors] = [
      checks.find(({ limit }) => isP90(limit)),
      checks.find(({ limit }) => "error_rate" in limit),
    ];
    const others = checks.flatMap(({ limit, check }) =>
      check && isBroken(check) && !isP90(limit) && !("error_rate" in limit)
        ? [{ words: measuredText(limit, check), isOver: true }]
        : [],
    );
    const slow = figures?.percentiles[90];
    if (!figures || slow === undefined) return [{ value: words.none }, { value: words.none }];
    const allowed = slowest && "percentile" in slowest.limit ? slowest.limit.percentile[1] : null;
    const most = errors && "error_rate" in errors.limit ? errors.limit.error_rate : null;
    const left = withoutConsequences(figures);
    const failed = shareInTable(shareOf(figures.failures, figures), {
      limit: most,
      isOver: isBroken(errors?.check),
    });
    return [
      cellOf([
        {
          words: timeText(slow, { limit: allowed, isOver: isBroken(slowest?.check) }),
          isOver: isBroken(slowest?.check),
        },
        ...others,
      ]),
      cellOf([
        { words: failed, isOver: isBroken(errors?.check) },
        ...(left === null
          ? []
          : [
              {
                words: fill(text.results.sla.left, {
                  failed: shareInTable(left, { limit: null, isOver: false }),
                }),
                isOver: false,
              },
            ]),
      ]),
    ];
  };
  return (
    <Table
      label={fill(words.title, { action })}
      columns={[
        words.columns.phase,
        words.columns.from,
        fill(words.p90, { action }),
        words.columns.failed,
      ]}
      rows={phases.map(({ phase }, place) => ({
        id: String(place),
        name: names[place]?.long ?? "",
        cells: [{ value: since(phase.window.start - start) }, ...cellsOf(place)],
      }))}
    />
  );
}

/** What the main action did in each phase, and with `chart` also the run over its time. */
export function PhasesBox({ result, main, edges, chart = true }: Props & { chart?: boolean }) {
  const title = useRef<HTMLHeadingElement>(null);
  if (!hasTime(result)) return null;
  const { start, end } = timeOf(result);
  return (
    <section aria-labelledby="phases" className={`flex flex-col gap-3 ${boxLook}`}>
      <h2
        ref={title}
        id="phases"
        tabIndex={-1}
        className="title text-xl wrap-anywhere outline-none"
      >
        {fill(words.title, { action: namesIn(result)(main.of) })}
      </h2>
      {chart ? (
        <>
          {/* Its button goes away. */}
          <EdgesSaid result={result} edges={edges} onGone={() => title.current?.focus()} />
          <PhaseChart result={result} main={main} {...(edges ? { edges } : {})} />
          {result.left_out.length > 0 ? (
            <p className="text-sm">{leftOutOf(result, end - start)}</p>
          ) : null}
        </>
      ) : null}
      <PhaseRows result={result} main={main} />
      <RunNotes result={result} />
    </section>
  );
}
