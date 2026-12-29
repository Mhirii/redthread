/* The report of a campaign, as its editor sees it. `report/real.ts` makes it from what the server
   has, and `fake/` for the demo. Times are in milliseconds, and shares go from 0 to 1. */
import type { CardKind } from "../board/look";
import type { FixStatus } from "../generated/board/FixStatus";
import type { NodeId } from "../generated/board/NodeId";
import type { Paragraph } from "../generated/board/Paragraph";
import type { RunId } from "../generated/board/RunId";
import type { ReportTable } from "../generated/ReportTable";

export type Sla = { average: number; p90: number; failed: number };

/** A sentence or two. It only says what is measured or proven. */
export type Sentence = Pick<Paragraph, "id" | "text" | "rests_on"> & {
  /** It comes from the chart and the table, not from a card. */
  measured: boolean;
  /** A person wrote it, so an update leaves it alone. */
  edited: boolean;
  /** Cards behind it that changed since. */
  changed: NodeId[];
  /** What it would say now, when that is something else than back then. */
  instead: string | null;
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
  users: (number | null)[];
  time: (number | null)[];
  /** Each second. */
  hits: number[];
  errors: number[];
  /** What stands out. */
  observed: string[];
  /** Its sentences, by their ID: what stands out, and what the table comes to. */
  says: string[];
  concludes: string | null;
  rows: ResultRow[];
  /** The same as in the file, instead of the rows. */
  table: ReportTable | null;
  /** What the table comes to. */
  verdict: string;
};

export type RunReport = {
  id: RunId;
  name: string;
  start: number;
  lasts: number;
  load: string;
  /** How many actions broke a limit. Null without limits. */
  over: number | null;
  cannotBeJudged?: boolean;
  /** Not in any number, because a confirmed card says so. */
  leftOut: { from: number; to: number } | null;
  /** All of the time that is left out, which the chart shades. */
  gaps: { from: number; to: number }[];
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
  /** Sentences, by their ID. None when its card only has a title. */
  says: string[];
};

export type Compared = {
  /** It may say that something was fixed in between. */
  fixed: boolean;
  names: [string, string];
  rows: { name: string; before: string; after: string }[];
  says: string | null;
};

/** Everything but the sentences themselves, which are listed by their ID. */
export type Written = {
  title: string;
  /** Null when nothing ran. */
  from: number | null;
  to: number | null;
  lead: string;
  stats: { value: string; name: string }[];
  summary: string[];
  how: {
    says: string[];
    limits: string[];
    scenarios: { name: string; steps: number; share: number }[];
    /** The same as in the file, instead of the scenarios. */
    tables: ReportTable[];
  };
  runs: RunReport[];
  compared: Compared | null;
  findings: Finding[];
  fixes: Fix[];
  /** Limits that are broken in the last of these runs, and that nothing here explains. */
  unexplained: string[];
  sentences: Record<string, Sentence>;
};

/** The client version is made only from what the client may see. */
export type Version = "internal" | "client";

/** A finding or a recommendation that can be shown to the client. */
export type Choosable = {
  card: NodeId;
  title: string;
  kind: "root_cause" | "recommendation";
  shown: boolean;
  /** Only what a person checked can be shown. */
  checked: boolean;
  /** What the client sees with it: also the way to a cause from what was seen. */
  shows: NodeId[];
};

/** A sentence that the client reads as soon as all of these are shown. */
export type Unsaid = { text: string; needs: NodeId[] };

/** What should be looked at before it goes out. */
export type Doubt =
  /** Some time is left out, and nothing says why. `run` is its place in the list. */
  | { type: "gap"; run: number; name: string; from: number; to: number }
  /** A recommendation without the cause that it is for. */
  | { type: "alone"; card: NodeId; title: string }
  /** It changed since the client last saw it. */
  | { type: "old"; card: NodeId; title: string }
  /** Someone's own words name a hidden card or a number of one, or rest on one. */
  | { type: "named"; sentence: string; title: string };

/** What the editor has to know about the client version. The client gets none of it. */
export type ForClient = {
  /** The board decides what they see, so there is nothing to choose here. */
  onBoard?: boolean;
  choices: Choosable[];
  unsaid: Unsaid[];
  /** What is left out, and where: in the summary, the findings, the fixes or one finding. */
  hidden: { at: string; name: string }[];
  doubts: Doubt[];
  /** The time that is left out is mentioned, without the reason. */
  gapNamed: boolean;
};

export type Report = {
  /** Null until someone lets it be written. */
  written: Written | null;
  /** What stands on the board now, and is or would be in the report. */
  board: { causes: number; fixes: number; runs: number };
  /** Runs that came since it was written. */
  newRuns: string[];
  /** How many cards that count for it changed since. */
  changed: number;
  /** Limits that are broken, and the card that shows it. */
  withoutCause: { name: string; card: NodeId | null }[];
  /** Recommendations that no confirmed cause is connected to. Always 0 in the client's version. */
  unconnected: number;
  /** What stays on the board. */
  left: { ideas: number; questions: number; ruledOut: number };
  /** Response times, one for each minute, from 0 to 1. */
  spokes: number[];
  /** Null for the internal version. */
  client: ForClient | null;
};

/** What someone changes in one version stays in that version. */
export type ReportApi = {
  load: (version: Version) => Promise<Report>;
  /** The first time and for each update. Both versions are written. */
  write: (version: Version) => Promise<Report>;
  /** Null goes back to what was written. */
  edit: (version: Version, sentence: string, text: string | null) => Promise<Report>;
  /** It is still true, although something behind it changed. */
  keep: (version: Version, sentence: string) => Promise<Report>;
  /** Mentions the time that is left out in the client version, without the reason, or no more. */
  nameGap: (named: boolean) => Promise<Report>;
};
