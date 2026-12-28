import type { ResultRow, RunReport, View, Written } from "../api/report";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { hour } from "../text/when";
import { PickOne } from "../ui/PickOne";
import { RunChart } from "../ui/RunChart";
import { RunTimeline } from "../ui/RunTimeline";
import { Table } from "../ui/Table";
import { MeasuredTable } from "./MeasuredTable";
import { type Editing, ReportParagraph } from "./ReportParagraph";

const words = text.report.results;
const ALL = "0";

/** By their place in the lists. Null is what someone sees first. */
export type Looking = { run: number | null; scenario: number | null };

const seconds = (millis: number | null) =>
  millis === null ? words.none : (millis / 1000).toFixed(2);

function cellsOf(row: ResultRow) {
  const broken = (limit: ResultRow["broken"][number]) => row.broken.includes(limit);
  const strong = row.sum;
  return [
    { value: `${(row.failed * 100).toFixed(1)}%`, wrong: broken("failed"), strong },
    { value: amount(row.requests), strong },
    { value: seconds(row.average), wrong: broken("average"), strong },
    { value: seconds(row.p90), wrong: broken("p90") },
    { value: seconds(row.p95) },
    { value: seconds(row.p99) },
  ];
}

type ChartProps = { run: RunReport; view: View; still?: boolean };

export function ViewChart({ run, view, still }: ChartProps) {
  const { start, lasts, gaps } = run;
  const label = fill(words.chart, { start: hour(start), end: hour(start + lasts) });
  return (
    <RunChart
      label={label}
      start={start}
      lasts={lasts}
      at={view.at}
      lines={[
        { what: "time", name: words.time, side: "left", values: view.time },
        { what: "hits", name: words.hits, side: "left", values: view.hits },
        { what: "users", name: words.users, side: "right", values: view.users },
        { what: "errors", name: words.errors, side: "right", values: view.errors },
      ]}
      {...(still ? { still } : {})}
      parts={gaps.map(({ from, to }) => ({ from, to, name: words.leftOut, tint: "muted" }))}
    />
  );
}

type Props = {
  written: Written;
  looking: Looking;
  onLook: (looking: Looking) => void;
  editing: Editing;
};

/** One run at a time, as a whole or one scenario of it: the chart, what stands out, the table. */
export function Results({ written, looking, onLook, editing }: Props) {
  const { runs, sentences } = written;
  // The run that broke the most limits says the most.
  const worst = runs.reduce((most, { over }, index) => {
    return (over ?? 0) > (runs[most]?.over ?? 0) ? index : most;
  }, 0);
  const at = looking.run !== null && runs[looking.run] ? looking.run : worst;
  const run = runs[at];
  const place = run?.views[looking.scenario ?? 0] ? (looking.scenario ?? 0) : 0;
  const view = run?.views[place];
  if (!run || !view) return null;
  const said = `${at}.${place}`;
  const isWhole = view.scenario === null;
  const label = fill(words.table, { what: view.scenario ?? run.name });
  return (
    <>
      <RunTimeline runs={runs} />
      <div className="mt-4 flex flex-col gap-2">
        <PickOne
          label={words.run}
          options={runs.map(({ name }, index) => ({ value: String(index), name }))}
          chosen={String(at)}
          onChoose={(next) => {
            onLook({ ...looking, run: Number(next) });
          }}
        />
        <PickOne
          label={words.scenario}
          options={run.views.map(({ scenario }, index) => ({
            value: String(index),
            name: scenario ?? words.all,
          }))}
          chosen={String(place)}
          onChoose={(next) => {
            onLook({ ...looking, scenario: next === ALL ? null : Number(next) });
          }}
        />
      </div>
      {view.ran ? (
        <p aria-live="polite" className="mt-4 mb-3 text-ink-muted">
          {view.ran}
        </p>
      ) : (
        <div className="h-5" />
      )}
      {/* Each one starts without a moment that was looked at in another. */}
      {view.at.length > 0 ? <ViewChart key={said} run={run} view={view} /> : null}
      <div className="my-2">
        {view.says.map((id) => (
          <ReportParagraph key={id} sentence={sentences[id]} {...editing} />
        ))}
      </div>
      {view.rows.length > 0 ? (
        <Table
          label={label}
          columns={[
            isWhole ? words.action : words.step,
            words.failed,
            words.requests,
            words.average,
            words.p90,
            words.p95,
            words.p99,
          ]}
          rows={view.rows.map((row) => ({ id: row.name, name: row.name, cells: cellsOf(row) }))}
        />
      ) : null}
      {view.table ? <MeasuredTable label={label} table={view.table} /> : null}
      <div className="mt-2">
        {view.concludes ? (
          <ReportParagraph key={view.concludes} sentence={sentences[view.concludes]} {...editing} />
        ) : null}
      </div>
    </>
  );
}
