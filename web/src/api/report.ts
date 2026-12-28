/* The report of a campaign, as its editor sees it. Written by hand until the server has it. Times
   are in milliseconds, and shares go from 0 to 1. */
import type { CardKind } from "../board/look";
import type { FixStatus } from "../generated/board/FixStatus";
import type { NodeId } from "../generated/board/NodeId";
import type { Paragraph } from "../generated/board/Paragraph";
import type { RunId } from "../generated/board/RunId";
import type { Sla } from "./results";

/** A sentence or two. It only says what is measured or proven. */
export type Sentence = Pick<Paragraph, "id" | "text" | "rests_on"> & {
  /** It comes from the chart and the table, not from a card. */
  measured: boolean;
  /** A person wrote it, so an update leaves it alone. */
  edited: boolean;
  /** Cards behind it that changed since. */
  changed: NodeId[];
};

export type ResultRow = {
  name: string;
  /** Several of them together, which has no percentiles. */
  sum: boolean;
  requests: number;
  failed: number;
  average: number;
  p90: number | null;
  p95: number | null;
  p99: number | null;
  broken: (keyof Sla)[];
};

/** One run, or one scenario of it. */
export type View = {
  /** Null for the whole run. */
  scenario: string | null;
  ran: string;
  /** The same moments for every line. */
  at: number[];
  users: number[];
  time: number[];
  /** Each second. */
  hits: number[];
  errors: number[];
  /** What stands out. */
  observed: string[];
  rows: ResultRow[];
  /** What the table comes to. */
  verdict: string;
};

export type RunReport = {
  id: RunId;
  name: string;
  start: number;
  lasts: number;
  load: string;
  /** How many actions broke a limit. */
  over: number;
  /** Not in any number, because a confirmed card says so. */
  leftOut: { from: number; to: number } | null;
  views: View[];
};

/** A confirmed cause, with the way from what was seen to it. */
export type Finding = {
  card: NodeId;
  title: string;
  /** Not confirmed any more. An update takes it out. */
  reopened: boolean;
  /** As they were when it was written. */
  chain: { card: NodeId; kind: CardKind; title: string }[];
  /** Sentences, by their ID. */
  says: string[];
  files: { card: NodeId; file: NodeId; run: string }[];
};

export type Fix = {
  card: NodeId;
  title: string;
  status: FixStatus;
  effort: string;
  /** Null when its card only has a title. */
  says: string | null;
};

export type Compared = {
  names: [string, string];
  rows: { name: string; before: string; after: string }[];
  says: string | null;
};

/** Everything but the sentences themselves, which are listed by their ID. */
export type Written = {
  title: string;
  from: number;
  to: number;
  lead: string;
  stats: { value: string; name: string }[];
  summary: string[];
  how: {
    says: string;
    limits: string;
    scenarios: { name: string; steps: number; share: number }[];
  };
  runs: RunReport[];
  compared: Compared | null;
  findings: Finding[];
  fixes: Fix[];
  sentences: Record<string, Sentence>;
};

export type Report = {
  /** Null until someone lets it be written. */
  written: Written | null;
  /** What stands on the board now. */
  board: { causes: number; fixes: number; runs: number };
  /** Runs that came since it was written. */
  newRuns: string[];
  /** How many cards that count for it changed since. */
  changed: number;
  /** Limits that are broken, and the card that shows it. */
  withoutCause: { name: string; card: NodeId | null }[];
  /** What stays on the board. */
  left: { ideas: number; questions: number; ruledOut: number };
  /** Response times, one for each minute, from 0 to 1. */
  spokes: number[];
};

export type ReportApi = {
  load: () => Promise<Report>;
  /** The first time and for each update. */
  write: () => Promise<Report>;
  /** Null goes back to what was written. */
  edit: (sentence: string, text: string | null) => Promise<Report>;
  /** It is still true, although something behind it changed. */
  keep: (sentence: string) => Promise<Report>;
};
