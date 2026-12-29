import { amountText } from "../board/amounts";
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { measuredText, shareText, timeOfLimit } from "./against";
import { Bars } from "./Bars";
import {
  actionsOf,
  isP90,
  type MeasuredAction,
  phaseNames,
  shareOf,
  withoutConsequences,
} from "./readResult";

const words = text.results.sla;

/** The bar shows the p90, so everything else that is wrong is said beside the name. */
function besides({ figures, verdicts }: MeasuredAction, phases: readonly string[]): string[] {
  if (verdicts.some(({ run }) => run.outcome === "too_few")) {
    return [counted(words.tooFew, figures.samples)];
  }
  const errors = verdicts.find(({ limit }) => "error_rate" in limit);
  const said = verdicts
    .filter(
      ({ limit, run }) => run.outcome === "broken" && !isP90(limit) && !("error_rate" in limit),
    )
    .map(({ limit, run }) => measuredText(limit, run));
  // What failed is said even when it is allowed.
  if (figures.failures > 0) {
    said.push(
      errors
        ? measuredText(errors.limit, errors.run)
        : fill(words.brokenFailed, {
            failed: shareText(shareOf(figures.failures, figures), { limit: null, isOver: false }),
          }),
    );
    const left = withoutConsequences(figures);
    if (left !== null) {
      said.push(fill(words.left, { failed: shareText(left, { limit: null, isOver: false }) }));
    }
  }
  // Limits that hold for the whole run, but not in one of its phases.
  for (const { limit, run, phases: checks } of verdicts) {
    for (const [place, check] of checks.entries()) {
      if (run.outcome !== "broken" && check?.outcome === "broken") {
        const measured = measuredText(limit, check);
        said.push(fill(words.inPhase, { measured, phase: phases[place] ?? "" }));
      }
    }
  }
  return said;
}

const p90Of = ({ figures }: MeasuredAction) => figures.percentiles[90] ?? 0;

const limitOf = ({ verdicts }: MeasuredAction): number | null => {
  const limit = verdicts.find((one) => isP90(one.limit))?.limit;
  return limit && "percentile" in limit ? limit.percentile[1] : null;
};

const NAMED = 3;

/** The first ones by name, and how many more there are. */
function someOf(elements: AnalysisResult["elements"]): string {
  const names = elements.slice(0, NAMED).map((one) => one.names.join(" > "));
  const more = elements.length - names.length;
  const said = names.join(", ");
  return more > 0 ? fill(words.neverRanMore, { names: said, count: String(more) }) : said;
}

/** What breaks a limit comes first, and then what is closest to one. */
function badness(action: MeasuredAction): number {
  const isOver = action.verdicts.some(({ run }) => run.outcome === "broken");
  const limit = limitOf(action);
  return (isOver ? 1_000_000 : 0) + (limit ? p90Of(action) / limit : 0);
}

/** The p90 of each action, and whether the server found it over a limit. */
export function SlaBars({
  result,
  worstFirst = false,
}: {
  result: AnalysisResult;
  /** With a mark at each limit. Otherwise in the order of the script. */
  worstFirst?: boolean;
}) {
  const all = actionsOf(result);
  const actions = worstFirst ? all.toSorted((a, b) => badness(b) - badness(a)) : all;
  const longest = Math.max(1, ...actions.map(p90Of));
  const phases = phaseNames(result.phases).map(({ short }) => short);
  const verdicts = result.judged?.verdicts;
  const never = result.elements.filter(({ id }) => verdicts?.without_samples.includes(id));
  // Without a script, no limit is checked, whatever its name is.
  const unknown = result.grouped_by === "script" ? (verdicts?.unknown ?? []) : [];
  const hasOthers =
    result.grouped_by === "script" && result.figures.some(({ of }) => "label" in of);
  return (
    <>
      <Bars
        label={result.grouped_by === "label" ? words.labels : words.actions}
        overWords={words.over}
        bars={actions.map((action) => {
          const p90 = p90Of(action);
          const verdict = action.verdicts.find((one) => isP90(one.limit));
          const limit = limitOf(action);
          return {
            id: action.id,
            name: [action.name, ...besides(action, phases)].join(", "),
            value:
              limit === null
                ? amountText({ type: "time", millis: p90 })
                : timeOfLimit(p90, limit, verdict?.run.outcome === "broken"),
            share: p90 / longest,
            // One that is further away than the longest bar has no place.
            mark: worstFirst && limit !== null && limit <= longest ? limit / longest : null,
            over: action.verdicts.some(({ run }) => run.outcome === "broken"),
          };
        })}
      />
      {hasOthers ? <p className="text-sm text-ink-muted">{words.noStep}</p> : null}
      {never.length > 0 ? (
        <p className="text-sm wrap-anywhere text-ink-muted">
          {fill(counted(words.neverRan, never.length), { names: someOf(never) })}
        </p>
      ) : null}
      {unknown.map((name) => (
        <p key={name} className="text-sm wrap-anywhere text-ink-muted">
          {fill(words.unknown, { name })}
        </p>
      ))}
    </>
  );
}
