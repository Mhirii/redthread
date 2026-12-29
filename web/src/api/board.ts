/* What a board page needs from the server. `boardApi.ts` has it for a campaign, as far as `Parts`
   says, and `fake/` for the demo. */
import type { AnalysisResult } from "../generated/analysis/AnalysisResult";
import type { TimeWindow } from "../generated/board/TimeWindow";
import type { AgentRequest } from "../generated/board/AgentRequest";
import type { Amount } from "../generated/board/Amount";
import type { Board } from "../generated/board/Board";
import type { CausePair } from "../generated/board/CausePair";
import type { FileId } from "../generated/board/FileId";
import type { Message } from "../generated/board/Message";
import type { NodeId } from "../generated/board/NodeId";
import type { Op } from "../generated/board/Op";
import type { HistoryEntry } from "../generated/board/HistoryEntry";
import type { ProposalId } from "../generated/board/ProposalId";
import type { RequestId } from "../generated/board/RequestId";
import type { Timestamp } from "../generated/board/Timestamp";
import type { UserId } from "../generated/board/UserId";
import type { Project } from "../generated/Project";
import type { InTheWay } from "../generated/InTheWay";
import type { Run } from "../generated/Run";
import type { Reading } from "./evidence";

export type CampaignBoard = {
  project: Project;
  runs: Run[];
  board: Board;
  /** What causes what, for a client. Their board has no such links. Null for the team. */
  causes: readonly CausePair[] | null;
  /** The person who looks at it. */
  me: UserId;
  /** Which card a loose file may belong to. */
  maybe: Record<NodeId, NodeId>;
  /** What everyone else is called. */
  people: Record<UserId, string>;
  /** Whether this person has something to take back, or to do again. */
  canUndo: boolean;
  canRedo: boolean;
};

/** Why something can't be taken back. */
export type UndoRefusal = "nothing" | "public" | "changed" | "needed" | "hidden";
/** `changed` holds what is different now, a card first. */
export type Undone =
  | { campaign: CampaignBoard; changed: string[] }
  | {
      refused: UndoRefusal;
      /** What stops it, if this person can see that. */
      inTheWay?: InTheWay | null;
    };

/** Something the AI was asked to do. */
export type Job = {
  request: AgentRequest;
  /** Null while it waits in line. */
  started: Timestamp | null;
  /** What it did, and last what it does now. */
  steps: string[];
  /** What it found, or why it failed, once it is over. */
  result: string | null;
};

/** What a new run showed. It is on the board without asking, because it was measured. */
export type Fact =
  | { type: "run"; name: string; number: number }
  /** Inside the limit now. The amounts are those of the first card. */
  | { type: "gone"; cards: NodeId[]; before: Amount; after: Amount }
  | { type: "again"; card: NodeId; at: Timestamp }
  | { type: "new"; card: NodeId; amount: Amount };

/** What the last Reconcile came to. */
export type Reconciled = {
  facts: Fact[];
  proposals: ProposalId[];
  /** The server knows of cards that are gone. */
  undone?: boolean;
};

/** What the AI and Reconcile are doing. */
export type Work = {
  connected: boolean;
  /** An agent waits for what is asked. */
  listening: boolean;
  /** When an agent last called. */
  last_call: Timestamp | null;
  /** The newest first. */
  jobs: Job[];
  /** When this was so. */
  at: Timestamp;
  /** How far the board has come. */
  seq: number;
  /** The runs with something new since the last Reconcile. */
  news: Pick<Run, "id" | "name" | "number">[];
  reconciled: Reconciled | null;
};

export type Question = Pick<AgentRequest, "kind" | "prompt"> & {
  /** Null for the whole board. */
  card: NodeId | null;
};

/** What can be done on a board. For the rest there is no button and no key. */
export type Parts = {
  /** Everything that changes the board, with undo. */
  change: boolean;
  /** Showing what is in the files. */
  read: boolean;
  /** Adding files. */
  files: boolean;
  /** The AI reads a file that is added, and fills in what was left open. The real one doesn't yet,
   *  so there only pictures can be added. */
  fills: boolean;
  /** Asking the AI. */
  ai: boolean;
  reconcile: boolean;
  /** Taking back a Reconcile with every decision on it. */
  takeBackReconcile: boolean;
  /** Switching the AI off and on. */
  connect: boolean;
  /** The discussion of a card. */
  talk: boolean;
  /** What happened to a card. */
  history: boolean;
};

/** One column of a file with metrics, and the part of it to show. */
export type CurveChoice = {
  file: FileId;
  /** The name of the file. */
  from: string;
  column: string;
  window: TimeWindow;
};

export type BoardApi = {
  load: () => Promise<CampaignBoard>;
  /** One action of a person, taken back in one step. */
  change: (ops: readonly Op[]) => Promise<CampaignBoard>;
  /** What the AI filled in since goes with the person's change that it belongs to. */
  undo: () => Promise<Undone>;
  /** Whoever accepts a suggestion makes its changes. All of them happen, or none. */
  accept: (proposals: readonly ProposalId[]) => Promise<CampaignBoard>;
  work: () => Promise<Work>;
  /** Waits in line while no AI is connected. */
  ask: (question: Question) => Promise<Work>;
  stop: (request: RequestId) => Promise<Work>;
  /** Takes back a Reconcile and every decision on it. Its files wait again. */
  takeBackReconcile: () => Promise<Undone>;
  /** Only the demo can switch its AI off. */
  connect: (connected: boolean) => Promise<Work>;
  redo: () => Promise<Undone>;
  /** What a piece of evidence shows, read from its file. */
  read: (evidence: NodeId) => Promise<Reading>;
  /** Keeps a file, so that evidence can point at it. Without a run, it goes to the newest one. */
  upload: (file: File, run: string | null) => Promise<FileId>;
  /** The curves in the metrics of a run, for a card that has this time. */
  curves: (run: string, time: TimeWindow | null) => Promise<CurveChoice[]>;
  /** What the script calls everything in the result of a run. Empty without one. */
  elements: (run: string) => Promise<AnalysisResult["elements"]>;
  /** What evidence with this curve would show. */
  curve: (run: string, choice: CurveChoice) => Promise<Reading>;
  /** Lets the AI read a file and fill in what was left open. `better` is a card that it fits
   *  better than where it is. Only a person moves it there. */
  fillIn: (evidence: NodeId) => Promise<{ campaign: CampaignBoard; better: NodeId | null }>;
  /** What was said about a card, from the oldest. */
  talk: (card: NodeId) => Promise<Message[]>;
  say: (card: NodeId, body: string) => Promise<Message[]>;
  /** What happened to a card, from the oldest. */
  history: (card: NodeId) => Promise<HistoryEntry[]>;
};
