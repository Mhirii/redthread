import { type ReactNode, useState } from "react";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { text } from "../text/en";
import { boxLook } from "./box";
import type { IncidentLook } from "./incident";
import { barsOf, Incidents } from "./Incidents";
import { type MovableEdges, WholeTest } from "./PhasesBox";
import { OwnFailures } from "./RunResults";
import { SlaBars } from "./SlaBars";
import { TimeSplit } from "./TimeSplit";

/** The numbers of each action while there is no verdict that shows them. */
function Actions({ result }: { result: AnalysisResult }) {
  const isByLabel = result.grouped_by === "label";
  return (
    <section aria-labelledby="actions" className={`flex flex-col gap-3 ${boxLook}`}>
      <h2 id="actions" className="title text-xl">
        {isByLabel ? text.results.sla.labels : text.results.sla.actions}
      </h2>
      <SlaBars result={result} />
    </section>
  );
}

/** The chart, with what went wrong on the same time and in a list beside the limits. */
export function Happened({
  result,
  edges,
  children,
}: {
  result: AnalysisResult;
  edges: MovableEdges | null;
  children: ReactNode;
}) {
  const [marked, setMarked] = useState<IncidentLook | null>(null);
  const { spans, more } = barsOf(result);
  const isJudged = (result.judged?.verdicts.verdicts.length ?? 0) > 0;
  return (
    <div className="flex flex-col gap-4">
      <OwnFailures result={result} />
      {result.main ? (
        <WholeTest
          result={result}
          main={result.main}
          spans={spans}
          marked={marked?.window ?? null}
          {...(edges ? { edges } : {})}
        >
          {more ? <p className="text-sm text-ink-muted">{more}</p> : null}
        </WholeTest>
      ) : null}
      <div className="grid items-start gap-4 lg:grid-cols-5">
        <div className="flex min-w-0 flex-col gap-4 lg:col-span-3">
          <Incidents result={result} marked={marked?.id ?? null} onMark={setMarked} />
          {children}
        </div>
        <div className="flex min-w-0 flex-col gap-4 lg:col-span-2">
          {isJudged ? (
            <section aria-labelledby="against-limits" className={`flex flex-col gap-3 ${boxLook}`}>
              <h2 id="against-limits" className="title text-xl">
                {text.results.againstLimits}
              </h2>
              <SlaBars result={result} worstFirst />
            </section>
          ) : (
            <Actions result={result} />
          )}
          <TimeSplit result={result} />
        </div>
      </div>
    </div>
  );
}
