import { useState } from "react";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { MetricCurve } from "../generated/MetricCurve";
import type { RunFile } from "../generated/RunFile";
import { fill, text } from "../text/en";
import { measured } from "../text/size";
import { hour } from "../text/when";
import { boxLook } from "./box";
import { curvesInTurn } from "./curvesInTurn";
import { MoreCurves } from "./MoreCurves";
import { movedMetrics } from "./movedMetrics";
import { partsOf, timeOf } from "./readResult";
import { RunChart } from "./RunChart";

const words = text.results.metrics;
/** More would push the rest of the page out of sight. */
const SHOWN = 8;
/** How many that moved are named. */
const NAMED = 3;

const keyOf = ({ file, name }: MetricCurve) => `${file} ${name}`;

type Props = {
  result: AnalysisResult;
  curves: readonly MetricCurve[];
  /** The files they come from, for their names. */
  files: readonly RunFile[];
};

/** Numbers of other tools, on the time of the run. */
export function MetricsBox({ result, curves, files }: Props) {
  /** In the order in which they were picked. */
  const [picked, setPicked] = useState<readonly string[]>([]);
  if (curves.length === 0) return null;
  const { start, end } = timeOf(result);
  const moved = movedMetrics(result, curves) ?? [];
  const all = curves.filter(({ points }) => points.length > 0);
  // Those that moved come first.
  const first = moved.slice(0, NAMED).map(({ curve }) => curve);
  const { shown, others } = curvesInTurn(all, first, SHOWN);
  const nameOf = (file: string) => files.find(({ id }) => id === file)?.name ?? text.files.another;
  const outside = [...new Set(curves.map(({ file }) => file))].filter((file) =>
    all.every((curve) => curve.file !== file),
  );
  const isOneFile = new Set(all.map(({ file }) => file)).size < 2;
  const other = others.flatMap(({ curves: own }) => own);
  const added = picked.flatMap((key) => other.find((curve) => keyOf(curve) === key) ?? []);
  const chart = (curve: MetricCurve) => {
    const { file, name, points } = curve;
    return (
      <RunChart
        key={keyOf(curve)}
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
    );
  };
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
      {shown.map(chart)}
      {outside.map((file) => (
        <p key={file} className="text-sm">
          {fill(words.outside, { name: nameOf(file) })}
        </p>
      ))}
      {others.length > 0 ? (
        <MoreCurves
          files={others}
          nameOf={nameOf}
          isPicked={(curve) => added.includes(curve)}
          onPick={(curve) => {
            const key = keyOf(curve);
            setPicked((before) =>
              before.includes(key) ? before.filter((one) => one !== key) : [...before, key],
            );
          }}
        />
      ) : null}
      {added.map(chart)}
    </section>
  );
}
