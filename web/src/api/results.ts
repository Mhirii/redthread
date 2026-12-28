/* What a run measured, as the page of a read run shows it. Written by hand until the server has it.
   Times are in milliseconds, and shares go from 0 to 1. */

export type Sla = { average: number; p90: number; failed: number };

export type Action = {
  name: string;
  average: number;
  p90: number;
  failed: number;
  /** Where this one has a limit of its own. */
  own?: Partial<Sla>;
};

export type PhaseKind = "ramp_up" | "steady" | "ramp_down";

/** The same moments for every line. */
export type Points = {
  /** Since the start of the run. */
  at: readonly number[];
  users: readonly number[];
  p90: readonly number[];
  failed: readonly number[];
};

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

export type RunResults = {
  name: string;
  start: number;
  lasts: number;
  requests: number;
  /** The action whose response time is drawn. */
  main: string;
  points: Points;
  phases: readonly PhaseKind[];
  /** Where one phase ends and the next one starts, as guessed. */
  edges: readonly number[];
  actions: readonly Action[];
  files: readonly ReadFile[];
  /** Nothing to compare the first run of a campaign with, and no SLA yet. */
  compared: { run: string; differences: readonly Difference[] } | null;
  sla: Sla | null;
  guesses: readonly Guess[];
};
