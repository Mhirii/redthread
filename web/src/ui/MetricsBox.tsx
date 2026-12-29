import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { MetricCurve } from "../generated/MetricCurve";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { measured } from "../text/size";
import { hour } from "../text/when";
import { boxLook } from "./box";
import { movedMetrics } from "./movedMetrics";
import { partsOf, timeOf } from "./readResult";
import { RunChart } from "./RunChart";

const words = text.results.metrics;
/** More would push the rest of the page out of sight. */
const SHOWN = 8;
/** How many that moved are named. */
const NAMED = 3;

type Props = {
  result: AnalysisResult;
  curves: readonly MetricCurve[];
  /** The files they come from, for their names. */
  files: readonly RunFile[];
};

/** Numbers of other tools, on the time of the run. */
export function MetricsBox({ result, curves, files }: Props) {
  if (curves.length === 0) return null;
  const { start, end } = timeOf(result);
  const moved = movedMetrics(result, curves) ?? [];
  const all = curves.filter(({ points }) => points.length > 0);
  // Those that moved come first.
  const first = moved.slice(0, NAMED).map(({ curve }) => curve);
  const drawn = [...first, ...all.filter((curve) => !first.includes(curve))];
  const nameOf = (file: string) => files.find(({ id }) => id === file)?.name ?? text.files.another;
  const outside = [...new Set(curves.map(({ file }) => file))].filter((file) =>
    drawn.every((curve) => curve.file !== file),
  );
  const isOneFile = new Set(drawn.map(({ file }) => file)).size < 2;
  const more = drawn.slice(SHOWN).map(({ name }) => name);
  return (
    <section aria-labelledby="metrics" className={`flex flex-col gap-4 ${boxLook}`}>
      <h2 id="metrics" className="title text-xl">
        {words.title}
      </h2>
      {moved.length > 0 ? (
        <div className="flex flex-col gap-1">
          <p>
            {fill(moved.length === 1 ? words.movedOne : words.moved, {
              count: String(moved.length),
              all: String(all.length),
            })}
          </p>
          <ul className="list-disc pl-5">
            {moved.slice(0, NAMED).map(({ curve: { file, name }, now, before }) => (
              <li key={`${file} ${name}`} className="wrap-anywhere">
                {fill(words.range, {
                  name: isOneFile ? name : fill(words.from, { name, file: nameOf(file) }),
                  now: measured(now),
                  least: measured(before.least),
                  most: measured(before.most),
                })}
              </li>
            ))}
          </ul>
          <p className="text-sm text-ink-muted">{words.byChance}</p>
        </div>
      ) : null}
      {drawn.slice(0, SHOWN).map(({ file, name, points }) => (
        <RunChart
          key={`${file} ${name}`}
          low
          label={fill(words.chart, { name, start: hour(start), end: hour(end) })}
          start={start}
          lasts={end - start}
          at={points.map(([at]) => at - start)}
          lines={[
            {
              what: "metric",
              name: isOneFile ? name : fill(words.from, { name, file: nameOf(file) }),
              side: "left",
              values: points.map(([, value]) => value),
            },
          ]}
          parts={partsOf(result)}
        />
      ))}
      {outside.map((file) => (
        <p key={file} className="text-sm">
          {fill(words.outside, { name: nameOf(file) })}
        </p>
      ))}
      {more.length > 0 ? (
        <p className="text-sm wrap-anywhere text-ink-muted">
          {fill(words.more, { count: String(more.length), names: more.join(", ") })}
        </p>
      ) : null}
    </section>
  );
}
