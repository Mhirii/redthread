import type { ReactNode } from "react";

import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted } from "../text/when";
import { shareText } from "./against";
import { boxLook } from "./box";
import { Notice } from "./Notice";
import { type MovableEdges, PhasesBox } from "./PhasesBox";
import { overOf, shareOf, totalsOf, withoutConsequences } from "./readResult";
import { Stats } from "./Stats";

const words = text.results;

const free = { limit: null, isOver: false };

function Numbers({ result }: { result: AnalysisResult }) {
  const totals = totalsOf(result);
  const { areActions, samples, failures, users } = totals;
  const { over, all, tooFew } = result.judged
    ? overOf(result.judged)
    : { over: 0, all: 0, tooFew: 0 };
  const left = withoutConsequences(totals);
  return (
    <section aria-label={words.numbers} className={boxLook}>
      <Stats
        stats={[
          { value: amount(samples), name: areActions ? words.stats.actions : words.stats.requests },
          { value: users > 0 ? amount(users) : words.stats.unknown, name: words.stats.users },
          {
            value: shareText(shareOf(failures, totals), free),
            name: words.stats.failed,
            note: left === null ? null : fill(words.sla.left, { failed: shareText(left, free) }),
          },
          {
            // Without any verdict, "0 of 0" would look as if every limit held.
            value:
              all > 0
                ? fill(words.stats.overOf, { over: amount(over), all: amount(all) })
                : words.stats.noSla,
            name: words.stats.over,
            note: tooFew > 0 ? counted(words.stats.tooFew, tooFew) : null,
          },
        ]}
      />
    </section>
  );
}

type Props = {
  /** Null until there is one. The limits can be said before. */
  result: AnalysisResult | null;
  /** The box with the limits. */
  limits: ReactNode;
  /** Nothing can be judged without them, so a page can ask for them first. */
  limitsFirst?: boolean;
  edges?: MovableEdges;
  /** What only one of the pages has, between the phases and the limits. */
  children?: ReactNode;
};

/** What a run measured, on the page of a real run and on the demo. */
export function RunResults({ result, limits, limitsFirst = false, edges, children }: Props) {
  return (
    <>
      {result && result.own_failures > 0 ? (
        <Notice tone="look" title={counted(words.ownFailures, result.own_failures)}>
          {words.ownFailures.why}
        </Notice>
      ) : null}
      {result ? <Numbers result={result} /> : null}
      {limitsFirst ? limits : null}
      {result?.main ? (
        <PhasesBox result={result} main={result.main} {...(edges ? { edges } : {})} />
      ) : null}
      {children}
      {limitsFirst ? null : limits}
    </>
  );
}
