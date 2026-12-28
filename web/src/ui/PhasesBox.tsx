import { useRef } from "react";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { LimitCheck } from "../generated/analysis/LimitCheck";
import type { MainAction } from "../generated/analysis/MainAction";
import { fill, text } from "../text/en";
import { hour, moment } from "../text/when";
import { measuredText, shareInTable, timeText } from "./against";
import { boxLook } from "./box";
import { Button } from "./Button";
import { ErrorNotice } from "./Notice";
import { PhaseEdges } from "./PhaseEdges";
import {
  isOf,
  isP90,
  namesIn,
  phaseNames,
  shareOf,
  sourceOf,
  verdictsOf,
  withoutConsequences,
} from "./readResult";
import { RunChart } from "./RunChart";
import { RunNotes } from "./RunNotes";
import { type Cell, Table } from "./Table";

const words = text.results.phases;
const MINUTE = 60_000;
const TINTS = {
  ramp_up: "change",
  steady: "good",
  step: "good",
  climb: "change",
  ramp_down: "muted",
} as const;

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

/** The run over its time, and what its main action did in each phase. */
export function PhasesBox({ result, main, edges }: Props) {
  const { phases, judged, left_out: leftOut } = result;
  const title = useRef<HTMLHeadingElement>(null);
  const start = phases[0]?.phase.window.start ?? 0;
  const end = phases.at(-1)?.phase.window.end ?? start;
  if (end <= start) return null;
  const lasts = end - start;
  const names = phaseNames(phases);
  const action = namesIn(result)(main.of);
  const verdicts = verdictsOf(judged, main.of);
  const p90 = fill(words.p90, { action });
  const heading = fill(words.title, { action });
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
    <section aria-labelledby="phases" className={`flex flex-col gap-3 ${boxLook}`}>
      <h2
        ref={title}
        id="phases"
        tabIndex={-1}
        className="title text-xl wrap-anywhere outline-none"
      >
        {heading}
      </h2>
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
              // This button goes away.
              title.current?.focus();
            }}
          >
            {words.back}
          </Button>
        ) : null}
      </div>
      <ErrorNotice error={edges?.error ?? null} />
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
            name: p90,
            side: "right",
            values: main.points.map((point) => point.p90),
          },
        ]}
        parts={[
          ...phases.map(({ phase: { kind, window } }, place) => ({
            from: window.start - start,
            to: window.end - start,
            name: names[place]?.short ?? "",
            tint: TINTS[kind],
          })),
          // Over the phases. The line below says what it means.
          ...leftOut.map((window) => ({
            from: window.start - start,
            to: window.end - start,
            name: "",
            tint: "muted" as const,
          })),
        ]}
      >
        {edges && phases.length > 1 ? (
          <PhaseEdges
            start={start}
            lasts={lasts}
            edges={phases.slice(1).map(({ phase }) => phase.window.start - start)}
            names={names.map(({ long }) => long)}
            step={edges.step}
            apart={edges.apart}
            onMove={edges.onMove}
            onLetGo={edges.onLetGo}
          />
        ) : null}
      </RunChart>
      {leftOut.length > 0 ? <p className="text-sm">{leftOutOf(result, lasts)}</p> : null}
      <Table
        label={heading}
        columns={[words.columns.phase, words.columns.from, p90, words.columns.failed]}
        rows={phases.map(({ phase }, place) => ({
          id: String(place),
          name: names[place]?.long ?? "",
          cells: [{ value: since(phase.window.start - start) }, ...cellsOf(place)],
        }))}
      />
      <RunNotes result={result} />
    </section>
  );
}
