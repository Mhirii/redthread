/* The edges between the phases of a real run, which a person can move. Times are in milliseconds
   since 1970, except where it says otherwise. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Edges } from "../generated/analysis/Edges";
import type { Phase } from "../generated/analysis/Phase";
import type { RunAnalysis } from "../generated/RunAnalysis";

export type Placed = { edges: readonly number[]; from: Edges };

export const edgesOf = (phases: readonly Phase[]) =>
  phases.slice(1).map(({ window }) => window.start);

export const areSame = (one: readonly number[], other: readonly number[]) =>
  one.length === other.length && one.every((edge, place) => edge === other[place]);

/** Whether the phases of a result can be drawn with these edges. */
export function fitsIn({ phases }: AnalysisResult, edges: readonly number[]): boolean {
  const start = phases[0]?.phase.window.start ?? 0;
  const end = phases.at(-1)?.phase.window.end ?? 0;
  const all = [start, ...edges, end];
  return (
    edges.length + 1 === phases.length && all.every((at, i) => i === 0 || at > (all[i - 1] ?? 0))
  );
}

/** Where the edges lie. While a new result is worked out, that is where it will have them. */
export function placedIn({ state, result, edges: kept }: RunAnalysis): Placed | null {
  if (!result) return null;
  const { phases, guess, edges: from } = result;
  const shown = { edges: edgesOf(phases.map(({ phase }) => phase)), from };
  if (state === "read") return shown;
  // Those that don't fit are for the phases of the new result.
  if (kept) return fitsIn(result, kept) ? { edges: kept, from: "moved" } : shown;
  // Someone went back to the guess, or changed the files.
  return from === "moved" ? { edges: edgesOf(guess), from: "guessed" } : shown;
}

/** The same figures with other edges. Only the server can work out those that belong to them. */
export function withEdges(result: AnalysisResult, edges: readonly number[]): AnalysisResult {
  const phases = result.phases.map(({ phase, figures }, place) => {
    const { start, end } = phase.window;
    const window = { start: edges[place - 1] ?? start, end: edges[place] ?? end };
    return { phase: { ...phase, window }, figures };
  });
  return { ...result, phases };
}

/** Every phase keeps a step, also the first and the last one. In milliseconds since the start. */
export const keepInside = (edges: readonly number[], step: number, lasts: number) =>
  edges.map((edge, place) =>
    Math.min(lasts - (edges.length - place) * step, Math.max((place + 1) * step, edge)),
  );
