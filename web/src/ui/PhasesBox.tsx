import { useRef, useState } from "react";

import type { RunResults } from "../api/results";
import { amountText } from "../board/amounts";
import type { Slas } from "../generated/analysis/Slas";
import { fill, text } from "../text/en";
import { hour } from "../text/when";
import { boxLook } from "./box";
import { Button } from "./Button";
import { isOver, limitsOf, numbersOf } from "./measured";
import { PhaseEdges } from "./PhaseEdges";
import { RunChart } from "./RunChart";
import { Table } from "./Table";

const words = text.results.phases;
const MINUTE = 60_000;
const TINTS = { ramp_up: "change", steady: "good", ramp_down: "muted" } as const;

/** How far into the run, such as 7:12. */
function since(millis: number) {
  const seconds = Math.floor((millis % MINUTE) / 1000);
  return `${Math.floor(millis / MINUTE)}:${String(seconds).padStart(2, "0")}`;
}

/** The run over its time, and its numbers in each phase. Both come from the same points. */
export function PhasesBox({ run, sla }: { run: RunResults; sla: Slas | null }) {
  const { start, lasts, main, points, phases } = run;
  const title = useRef<HTMLHeadingElement>(null);
  const [moved, setMoved] = useState<readonly number[] | null>(null);
  const edges = moved ?? run.edges;
  const numbers = numbersOf(points, edges, lasts);
  const names = phases.map((kind) => words.kinds[kind]);
  const limits = sla ? limitsOf(main, sla) : null;
  const p90 = fill(words.p90, { action: main });
  return (
    <section aria-labelledby="phases" className={`flex flex-col gap-3 ${boxLook}`}>
      <h2 ref={title} id="phases" tabIndex={-1} className="title text-xl outline-none">
        {words.title}
      </h2>
      <div className="flex min-h-(--control-s) flex-wrap items-center gap-x-3 text-sm text-ink-muted">
        <p>{moved ? words.moved : words.guessed}</p>
        {moved ? (
          <Button
            size="s"
            onClick={() => {
              setMoved(null);
              // This button goes away.
              title.current?.focus();
            }}
          >
            {words.back}
          </Button>
        ) : null}
      </div>
      <RunChart
        label={fill(words.chart, { action: main, start: hour(start), end: hour(start + lasts) })}
        start={start}
        lasts={lasts}
        at={points.at}
        lines={[
          { what: "users", name: words.users, side: "left", values: points.users },
          { what: "time", name: p90, side: "right", values: points.p90 },
        ]}
        parts={numbers.map(({ from, to }, index) => ({
          from,
          to,
          name: names[index] ?? "",
          tint: TINTS[phases[index] ?? "steady"],
        }))}
      >
        <PhaseEdges start={start} lasts={lasts} edges={edges} names={names} onMove={setMoved} />
      </RunChart>
      <Table
        label={words.title}
        columns={[words.columns.phase, words.columns.from, p90, words.columns.failed]}
        rows={numbers.map(({ from, p90: slow, failed }, index) => ({
          id: names[index] ?? "",
          name: names[index] ?? "",
          cells: [
            { value: since(from) },
            {
              value:
                slow === null
                  ? words.none
                  : amountText({ type: "time", millis: Math.round(slow / 10) * 10 }),
              wrong: limits !== null && slow !== null && isOver(slow, limits.p90),
            },
            {
              value:
                failed === null
                  ? words.none
                  : fill(text.board.values.share, { number: (failed * 100).toFixed(2) }),
              wrong: limits !== null && failed !== null && isOver(failed, limits.failed),
            },
          ],
        }))}
      />
    </section>
  );
}
