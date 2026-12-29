import { Link } from "@tanstack/react-router";

import type { ListedRun } from "../generated/ListedRun";
import type { RunAnalysis } from "../generated/RunAnalysis";
import type { RunFile } from "../generated/RunFile";
import { text } from "../text/en";
import { counted, dayAndMonth } from "../text/when";
import { boxLook } from "./box";
import { capacityInShort } from "./capacity";
import { Icon } from "./Icon";
import { timeOf, totalsOf } from "./readResult";
import { runName } from "./runName";
import {
  actionRows,
  curvesOf,
  failedOf,
  type MeasuredCell,
  type Verdict,
  verdictOf,
} from "./compareRuns";
import { SmallChart } from "./SmallChart";

const words = text.runs.table;

export type ComparedRun = {
  listed: ListedRun;
  /** With numbers. A run without any would only be an empty column. */
  analysis: RunAnalysis;
  /** It can't start before someone says which script the test ran. */
  waitsForScript?: boolean;
  /** The log of the load generator can say that its numbers don't count. */
  files?: readonly RunFile[] | undefined;
};

const TONES = {
  good: { ink: "text-good", icon: "check" },
  look: { ink: "text-symptom", icon: "warning" },
  quiet: { ink: "text-ink-muted", icon: null },
} as const;

export function Said({ says, tone }: Verdict) {
  const { ink, icon } = TONES[tone];
  return (
    <span className={`flex items-center gap-1.5 text-sm font-semibold ${ink}`}>
      {icon ? <Icon name={icon} /> : null}
      {says}
    </span>
  );
}

/** When the test ran, or when the run was made, and how many users it had. */
function aboutTest({ listed: { run }, analysis }: ComparedRun): string {
  const { result } = analysis;
  const ran = result ? timeOf(result).start : 0;
  const date = dayAndMonth(ran > 0 ? ran : Date.parse(run.created_at));
  const users = result ? totalsOf(result).users : 0;
  return users > 0 ? [date, counted(words.users, users)].join(", ") : date;
}

function Measured({ cell }: { cell: MeasuredCell | null }) {
  if (!cell) return <span className="px-2.5 text-ink-muted">{words.none}</span>;
  const { value, isOver, besides } = cell;
  return (
    <div
      className={`flex min-h-9 items-center justify-between gap-2 rounded-s px-2.5 py-1 ${isOver ? "bg-cause/20 font-semibold" : ""}`}
    >
      <div>
        {value}
        {besides.map((one) => (
          <div key={one} className={`text-sm ${isOver ? "" : "text-ink-muted"}`}>
            {one}
          </div>
        ))}
      </div>
      {isOver ? (
        <>
          <span className="text-cause">
            <Icon name="warning" />
          </span>
          <span className="sr-only">{words.isOver}</span>
        </>
      ) : null}
    </div>
  );
}

const largest = (values: readonly (number | null)[]) =>
  values.reduce<number>((most, value) => Math.max(most, value ?? 0), 0);

/** Which run broke what: a column for each run, and a row for each action with its p90. */
export function RunsTable({ runs }: { runs: readonly ComparedRun[] }) {
  const results = runs.map(({ analysis }) => analysis.result);
  const curves = results.map(curvesOf);
  const most = {
    users: largest(curves.map(({ users }) => largest(users))),
    time: largest(curves.map(({ time }) => largest(time))),
  };
  return (
    <div className={boxLook}>
      {/* Only the table moves to the side, or it would take the space at the edge with it. */}
      <div className="overflow-x-auto">
        <table
          aria-label={words.label}
          className={`table-fixed border-collapse tabular-nums ${runs.length < 4 ? "" : "w-full"}`}
        >
          <thead>
            <tr>
              <th
                scope="col"
                className="w-48 pr-4 pb-2 text-left align-bottom text-sm font-medium text-ink-muted"
              >
                {words.p90}
              </th>
              {runs.map((one, index) => {
                const { listed, analysis, waitsForScript } = one;
                const { run } = listed;
                const curve = curves[index];
                return (
                  <th
                    key={run.id}
                    scope="col"
                    className="w-52 px-2.5 pb-2 text-left align-bottom font-normal"
                  >
                    {curve ? <SmallChart {...curve} most={most} /> : null}
                    <Link
                      to="/runs/$run"
                      params={{ run: run.id }}
                      // Or Safari's Tab key skips it.
                      tabIndex={0}
                      className="mt-2 block rounded-s title text-lg wrap-anywhere hover:underline"
                    >
                      {runName(run)}
                    </Link>
                    <span className="block text-sm text-ink-muted">{aboutTest(one)}</span>
                    <Said {...verdictOf(analysis, waitsForScript)} />
                    {/* Without them, the numbers may be only half of the test. */}
                    {listed.files.stopped > 0 ? (
                      <Said
                        says={counted(text.runs.filesStopped, listed.files.stopped)}
                        tone="look"
                      />
                    ) : null}
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            <tr className="border-t border-border-soft">
              <th scope="row" className="py-1 pr-4 text-left font-semibold">
                {text.results.capacity.table.title}
              </th>
              {runs.map(({ listed, analysis: { result }, files }) => (
                <td key={listed.run.id} className="px-2.5 py-1">
                  {(result && capacityInShort(result, files ?? [])) ?? (
                    <span className="text-ink-muted">{words.none}</span>
                  )}
                </td>
              ))}
            </tr>
            {actionRows(results).map(({ name, allowed, cells }) => (
              <tr key={name} className="border-t border-border-soft">
                <th scope="row" className="py-1 pr-4 text-left font-semibold wrap-anywhere">
                  {name}
                  {allowed ? (
                    <span className="block text-sm font-normal text-ink-muted">{allowed}</span>
                  ) : null}
                </th>
                {cells.map((cell, index) => (
                  <td key={runs[index]?.listed.run.id} className="py-1 pr-1">
                    <Measured cell={cell} />
                  </td>
                ))}
              </tr>
            ))}
            <tr className="border-t border-border-soft">
              <th scope="row" className="py-1 pr-4 text-left font-semibold">
                {words.failedRequests}
              </th>
              {results.map((result, index) => (
                <td key={runs[index]?.listed.run.id} className="py-1 pr-1">
                  <Measured cell={result ? failedOf(result) : null} />
                </td>
              ))}
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  );
}
