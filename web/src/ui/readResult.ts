/* What the page of a run takes from its result. The server worked it all out: percentiles can't be
   averaged here, and only the server judges. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Figures } from "../generated/analysis/Figures";
import type { Judged } from "../generated/analysis/Judged";
import type { Limit } from "../generated/analysis/Limit";
import type { MeasuredPhase } from "../generated/analysis/MeasuredPhase";
import type { SampleOf } from "../generated/analysis/SampleOf";
import type { SlaVerdict } from "../generated/analysis/SlaVerdict";
import type { ChartPart } from "./RunChart";
import { fill, text } from "../text/en";
import { counted } from "../text/when";

const words = text.results.phases;

export const keyOf = (of: SampleOf) => ("element" in of ? of.element : of.label);
export const isOf = (of: SampleOf, other: SampleOf) =>
  "element" in of === "element" in other && keyOf(of) === keyOf(other);

export const verdictsOf = (judged: Judged | null, of: SampleOf): readonly SlaVerdict[] =>
  "element" in of
    ? (judged?.verdicts.verdicts.filter(({ element }) => element === of.element) ?? [])
    : [];

export const isP90 = (limit: Limit) => "percentile" in limit && limit.percentile[0] === 90;

/** How each element is called. Several can have the same name, and then say where they are. */
export function namesIn({ elements }: AnalysisResult): (of: SampleOf) => string {
  const own = elements.map(({ names }) => names.at(-1) ?? "");
  const known = new Map(
    elements.map(({ id, names }, index) => {
      const name = own[index] ?? "";
      return [id, own.indexOf(name) === own.lastIndexOf(name) ? name : names.join(" > ")];
    }),
  );
  return (of) => ("element" in of ? (known.get(of.element) ?? "") : of.label);
}

/** Of the whole run. */
export function totalsOf({ figures, main, phases }: AnalysisResult) {
  // The row of a user action holds its requests, so they would count twice.
  const requests = figures.filter(({ kind }) => kind !== "user_action");
  // Some tests only save the rows of user actions.
  const areActions = requests.length === 0;
  const counts = areActions ? figures : requests;
  const sum = (what: "samples" | "failures" | "consequences") =>
    counts.reduce((all, one) => all + one[what], 0);
  // One after the other, because a long run has more points than one call can take.
  const inPhases = phases.reduce((most, { phase }) => Math.max(most, phase.users), 0);
  const users = (main?.points ?? []).reduce(
    (most, one) => Math.max(most, one.users ?? 0),
    inPhases,
  );
  return {
    areActions,
    samples: sum("samples"),
    failures: sum("failures"),
    consequences: sum("consequences"),
    users,
  };
}

const elementsOf = (verdicts: readonly SlaVerdict[]) =>
  new Set(verdicts.map(({ element }) => element)).size;

/** How many could be judged, how many of them break a limit, and how many had too few samples. */
export function overOf({ verdicts: { verdicts } }: Judged) {
  const broken = verdicts.filter(({ run }) => run.outcome === "broken");
  const judged = verdicts.filter(({ run }) => run.outcome !== "too_few");
  const all = elementsOf(judged);
  return { over: elementsOf(broken), all, tooFew: elementsOf(verdicts) - all };
}

export type MeasuredAction = {
  id: string;
  name: string;
  figures: Figures;
  verdicts: readonly SlaVerdict[];
};

/** The user actions and requests that limits are for. Without a script, what has a label. */
export function actionsOf(result: AnalysisResult): MeasuredAction[] {
  const { grouped_by: groupedBy, figures, elements, judged } = result;
  const nameOf = namesIn(result);
  if (groupedBy === "label") {
    return figures.map((one) => ({
      id: `${one.kind} ${keyOf(one.of)}`,
      name: nameOf(one.of),
      figures: one,
      verdicts: [],
    }));
  }
  return elements.flatMap(({ id, is_transaction: isTransaction }) => {
    const of = { element: id };
    const measured = figures.find((one) => isOf(one.of, of));
    const verdicts = verdictsOf(judged, of);
    if (!measured || (!isTransaction && verdicts.length === 0)) return [];
    return [{ id, name: nameOf(of), figures: measured, verdicts }];
  });
}

type Counts = Pick<Figures, "samples" | "failures" | "consequences">;

/** In millionths. */
export const shareOf = (count: number, { samples }: Pick<Counts, "samples">) =>
  samples > 0 ? (count / samples) * 1_000_000 : 0;

/** The share of failures that is left without the consequences. Null when there are none. */
export const withoutConsequences = (counts: Counts) =>
  counts.consequences > 0
    ? shareOf(Math.max(0, counts.failures - counts.consequences), counts)
    : null;

/** For the chart, which has little room, and for the table. Several steps get numbers. */
export function phaseNames(phases: readonly MeasuredPhase[]): { short: string; long: string }[] {
  let steps = 0;
  return phases.map(({ phase: { kind, users } }) => {
    if (kind === "step") steps += 1;
    const short = fill(words.kinds[kind], { number: String(steps) });
    const isSaid = users > 0 && (kind === "step" || kind === "climb");
    const line = kind === "climb" ? words.upTo : words.with;
    const long = isSaid ? fill(line, { phase: short, users: counted(words.count, users) }) : short;
    return { short, long };
  });
}

/** What the phases go by. Without a script, it can't be the script that says too little. */
export function sourceOf({ grouped_by: groupedBy, source }: AnalysisResult): string {
  if (groupedBy === "script") return words.sources[source];
  return source === "unknown" ? words.noScript.unknown : words.noScript.threads;
}

const TINTS = {
  ramp_up: "change",
  steady: "good",
  step: "good",
  climb: "change",
  ramp_down: "muted",
} as const;

/** When the first phase starts and the last one ends. Both are 0 without any. */
export function timeOf({ phases }: AnalysisResult) {
  const start = phases[0]?.phase.window.start ?? 0;
  return { start, end: phases.at(-1)?.phase.window.end ?? start };
}

/** What lies behind a chart of the run: its phases, and over them what is left out. */
export function partsOf(result: AnalysisResult): ChartPart[] {
  const { start } = timeOf(result);
  const names = phaseNames(result.phases);
  return [
    ...result.phases.map(({ phase: { kind, window } }, place) => ({
      from: window.start - start,
      to: window.end - start,
      name: names[place]?.short ?? "",
      tint: TINTS[kind],
    })),
    ...result.left_out.map((window) => ({
      from: window.start - start,
      to: window.end - start,
      name: "",
      tint: "muted" as const,
    })),
  ];
}
