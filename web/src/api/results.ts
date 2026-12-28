/* The made-up run of the demo. What it measured has the type that the server sends for real ones.
   Times are in milliseconds. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { Slas } from "../generated/analysis/Slas";

export type Difference = { sign: "better" | "changed" | "careful"; title: string; why: string };

export type ReadFile = {
  name: string;
  /** In bytes. */
  size: number;
  found?: string;
  also?: string;
  /** Too broken to trust, or nothing that can be read. */
  wrong?: "broken" | "unknown";
};

type Answer = {
  title: string;
  why: string;
  /** The button for the other answer. */ choose?: string;
};
/** What a file didn't say, and the other way to read it. */
export type Guess = Answer & { other?: Answer };

export type DemoRun = {
  name: string;
  start: number;
  lasts: number;
  /** Where one phase ends and the next one starts, as guessed. */
  edges: readonly number[];
  /** Stands in for the server, which doesn't know this run. */
  analyze: (sla: Slas | null, edges: readonly number[]) => AnalysisResult;
  files: readonly ReadFile[];
  /** Nothing to compare the first run of a campaign with, and no SLA yet. */
  compared: { run: string; differences: readonly Difference[] } | null;
  sla: Slas | null;
  guesses: readonly Guess[];
};
