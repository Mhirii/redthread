/* The one sentence that says how a run went. It never sounds like a pass when nothing was checked. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Incident } from "../generated/analysis/Incident";
import type { Sign } from "../generated/analysis/Sign";
import type { RunAnalysis } from "../generated/RunAnalysis";
import { fill, text } from "../text/en";
import { amount } from "../text/size";
import { counted, hour } from "../text/when";
import { shortName } from "./incident";
import { namesIn, overOf, phaseNames } from "./readResult";

const words = text.results.says;

/** "Checkout", "Checkout and Payment", or "Checkout and 3 more". */
export function listed(names: readonly string[]): string {
  const [first = "", second] = names;
  if (second === undefined) return first;
  if (names.length === 2) return fill(words.two, { first, second });
  return fill(words.more, { first, count: amount(names.length - 1) });
}

/** How many users there were when it began. Null when nobody knows. */
function usersAt({ main }: AnalysisResult, at: number): number | null {
  const users = main?.points.findLast((point) => point.at <= at)?.users ?? 0;
  return users > 0 ? users : null;
}

const isLimitOf = ({ of, measure }: Sign, element: string) =>
  "element" in of && of.element === element && typeof measure === "object" && "limit" in measure;

const breaks = (incident: Incident, element: string) =>
  incident.signs.some((sign) => isLimitOf(sign, element));

/** `state` is how far the newest analysis is. An older result stays until it is done. */
export function runSays(result: AnalysisResult | null, state: RunAnalysis["state"]): string {
  if (state === "waiting" || state === "reading") return result ? words.again : words.now;
  if (state !== "read") {
    if (result) return words.before;
    return state === "failed" ? words.failed : words.notYet;
  }
  if (!result) return words.notYet;
  if (result.grouped_by === "label") return words.noScript;
  if (!result.judged) return words.noLimits;
  const { verdicts, detected } = result.judged;
  const { incidents } = detected;
  const nameOf = namesIn(result);
  const lookAt = incidents.length > 0 ? ` ${counted(words.look, incidents.length)}` : "";
  // As the figure below it counts. A phase alone only matters when the whole run keeps all limits.
  const overall = verdicts.verdicts.filter(({ run }) => run.outcome === "broken");
  const over =
    overall.length > 0
      ? overall
      : verdicts.verdicts.filter(({ phases }) =>
          phases.some((check) => check?.outcome === "broken"),
        );
  if (over.length === 0) {
    if (overOf(result.judged).all === 0) return words.nothingChecked + lookAt;
    const isPartial =
      verdicts.verdicts.some(({ run }) => run.outcome === "too_few") ||
      verdicts.without_samples.length > 0 ||
      verdicts.unknown.length > 0;
    return (isPartial ? words.keptSome : words.kept) + lookAt;
  }
  const elements = [...new Set(over.map(({ element }) => element))];
  const inIncident = elements.filter((element) => incidents.some((one) => breaks(one, element)));
  const isPartly = overall.length === 0 && inIncident.length > 0;
  const named = isPartly ? inIncident : [...new Set([...inIncident, ...elements])];
  const names = listed(named.map((element) => shortName(nameOf({ element }))));
  const isOne = named.length === 1;
  // Something else can have begun the incident.
  const own = incidents
    .flatMap(({ signs }) => signs)
    .filter((sign) => inIncident.some((element) => isLimitOf(sign, element)));
  // The time is only that of all of them when each has one.
  if (inIncident.length === named.length && !own.some((sign) => sign.whole_test)) {
    const begins = Math.min(...own.map(({ window }) => window.start));
    const users = usersAt(result, begins);
    const time = hour(begins);
    return users === null
      ? fill(isOne ? words.breaks : words.break, { names, time })
      : fill(isOne ? words.breaksAt : words.breakAt, { names, time, users: amount(users) });
  }
  if (overall.length > 0) {
    return fill(isOne ? words.isOver : words.areOver, { names });
  }
  const phases = phaseNames(result.phases);
  const broken = over.map((one) => one.phases.findIndex((check) => check?.outcome === "broken"));
  const place = Math.min(...broken);
  return fill(isOne ? words.isOverIn : words.areOverIn, {
    names,
    phase: phases[place]?.short ?? "",
  });
}
