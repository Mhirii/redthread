/* What the table of a campaign's runs shows. Each number is the one on the page of its run. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { SlaVerdict } from "../generated/analysis/SlaVerdict";
import type { ListedRun } from "../generated/ListedRun";
import type { RunAnalysis } from "../generated/RunAnalysis";
import type { RunWithFiles } from "../generated/RunWithFiles";
import { fill, text } from "../text/en";
import { counted } from "../text/when";
import { exactTime, measuredText, shareText, timeBesideLimit } from "./against";
import { actionsOf, isP90, type MeasuredAction, overOf, shareOf, totalsOf } from "./readResult";

const words = text.runs.table;
/** More columns wouldn't fit beside each other. */
const COLUMNS = 6;

const hasFiles = ({ files: { working, read, stopped } }: ListedRun) => working + read + stopped > 0;

/** The newest runs with files are compared, the oldest of them first. The others are only listed. */
export function comparedRuns(runs: readonly ListedRun[]) {
  const inOrder = runs.toSorted((a, b) => a.run.number - b.run.number);
  const compared = inOrder.filter(hasFiles).slice(-COLUMNS);
  return { compared, others: inOrder.filter((one) => !compared.includes(one)).toReversed() };
}

/** The test had several scripts, and nobody said yet which one it ran. */
export const isWaitingForScript = (script: RunWithFiles["script"] | undefined) =>
  script?.state === "refused" && script.refusal?.code === "choose_main";

/** In how many phases a limit isn't kept, when the whole run keeps all of these. */
function phasesOver(verdicts: readonly SlaVerdict[]): number {
  if (verdicts.some(({ run }) => run.outcome === "broken")) return 0;
  const kept = verdicts.filter(({ run }) => run.outcome === "kept");
  const over = kept.flatMap(({ phases }) =>
    phases.flatMap((check, at) => (check?.outcome === "broken" ? [at] : [])),
  );
  return new Set(over).size;
}

export type Verdict = { says: string; tone: "good" | "look" | "quiet" };

/** What a run came to. Only the server judges, and "kept" is only said when it could. */
export function verdictOf({ state, result }: RunAnalysis, waitsForScript = false): Verdict {
  if (state === "waiting" || state === "reading") {
    // It doesn't end by itself.
    if (waitsForScript) return { says: words.whichScript, tone: "look" };
    return { says: result ? words.again : words.working, tone: "quiet" };
  }
  if (state === "refused") return { says: words.refused, tone: "look" };
  if (state === "failed") return { says: words.failed, tone: "look" };
  if (!result) return { says: words.noResults, tone: "quiet" };
  if (result.grouped_by === "label") return { says: words.noScript, tone: "quiet" };
  if (!result.judged) return { says: words.noLimits, tone: "quiet" };
  const { over, all, tooFew } = overOf(result.judged);
  if (over > 0) {
    return { says: fill(words.over, { over: String(over), all: String(all) }), tone: "look" };
  }
  const { verdicts, without_samples: never, unknown } = result.judged.verdicts;
  const inPhases = phasesOver(verdicts);
  if (inPhases > 0) return { says: counted(words.inPhase, inPhases), tone: "look" };
  if (all === 0) return { says: tooFew > 0 ? words.tooFew : words.noLimits, tone: "quiet" };
  const unjudged = tooFew + never.length + unknown.length;
  if (unjudged > 0) return { says: counted(words.partly, unjudged), tone: "quiet" };
  return { says: words.kept, tone: "good" };
}

export type MeasuredCell = {
  value: string;
  /** It breaks a limit, which can be another one than that of the p90. */
  isOver: boolean;
  /** The other limits that it breaks, or that nobody can tell. */
  besides: string[];
};

type Row = {
  name: string;
  /** What the p90 may be. Missing without such a limit. */
  allowed: string | null;
  /** One for each run. Null when the run doesn't have the action. */
  cells: (MeasuredCell | null)[];
};

const allowedOf = ({ verdicts }: MeasuredAction) => {
  const limit = verdicts.find((one) => isP90(one.limit))?.limit;
  return limit && "percentile" in limit ? limit.percentile[1] : null;
};

function cellOf(action: MeasuredAction): MeasuredCell {
  const { figures, verdicts } = action;
  const p90 = verdicts.find(({ limit }) => isP90(limit));
  const against = { limit: allowedOf(action), isOver: p90?.run.outcome === "broken" };
  const broken = verdicts.filter(({ run }) => run.outcome === "broken");
  const isUnsure = verdicts.some(({ run }) => run.outcome === "too_few");
  const besides = broken
    .filter((one) => one !== p90)
    .map(({ limit, run }) => measuredText(limit, run));
  const inPhases = phasesOver(verdicts);
  if (inPhases > 0) besides.push(counted(words.isOverInPhase, inPhases));
  return {
    value: timeBesideLimit(figures.percentiles[90] ?? 0, against),
    isOver: broken.length > 0,
    besides: isUnsure ? [counted(words.samples, figures.samples)] : besides,
  };
}

/** The user actions. Without a script the requests are there too, and only count when they are all
 *  that there is. */
function rowsOf(result: AnalysisResult): Map<string, MeasuredAction> {
  const all = actionsOf(result);
  const actions = all.filter(({ figures }) => figures.kind === "user_action");
  const shown = result.grouped_by === "label" && actions.length > 0 ? actions : all;
  return new Map(shown.map((action) => [action.name, action]));
}

/** One row for each name, in the order in which the runs bring them. */
export function actionRows(results: readonly (AnalysisResult | null)[]): Row[] {
  const runs = results.map((result) => (result ? rowsOf(result) : new Map<string, never>()));
  const names = new Set(runs.flatMap((actions) => [...actions.keys()]));
  return [...names].map((name) => {
    const limits = runs.flatMap((actions) => {
      const action = actions.get(name);
      return action ? [allowedOf(action)] : [];
    });
    const limit = limits.findLast((one) => one !== null) ?? null;
    return {
      name,
      allowed: limit === null ? null : fill(words.allowed, { limit: exactTime(limit) }),
      cells: runs.map((actions) => {
        const action = actions.get(name);
        return action ? cellOf(action) : null;
      }),
    };
  });
}

/** How many of all requests failed, and whether that is too many for one of the actions. */
export function failedOf(result: AnalysisResult): MeasuredCell {
  const totals = totalsOf(result);
  const share = shareOf(totals.failures, totals);
  return {
    value: shareText(share, { limit: null, isOver: false }),
    isOver: Boolean(
      result.judged?.verdicts.verdicts.some(
        ({ limit, run }) => "error_rate" in limit && run.outcome === "broken",
      ),
    ),
    besides: [],
  };
}

/** The users and the p90 of the main action, over the time of the run. */
export function curvesOf(result: AnalysisResult | null) {
  const points = result?.main?.points ?? [];
  const start = points[0]?.at ?? 0;
  return {
    at: points.map(({ at }) => at - start),
    users: points.map(({ users }) => users),
    time: points.map(({ p90 }) => p90),
  };
}
