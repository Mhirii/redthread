/* What a board page needs from the server. Until the server has it, only `fake/` gives it. */
import type { Board } from "../generated/board/Board";
import type { ElementId } from "../generated/board/ElementId";
import type { FileId } from "../generated/board/FileId";
import type { Message } from "../generated/board/Message";
import type { NodeId } from "../generated/board/NodeId";
import type { Op } from "../generated/board/Op";
import type { OpRecord } from "../generated/board/OpRecord";
import type { UserId } from "../generated/board/UserId";
import type { Project } from "../generated/Project";
import type { Run } from "../generated/Run";
import type { Reading } from "./evidence";

export type CampaignBoard = {
  project: Project;
  runs: Run[];
  board: Board;
  /** What the script calls the actions that failed. */
  elements: Record<ElementId, string>;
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
export type UndoRefusal = "nothing" | "public";
/** `changed` holds what is different now, a card first. */
export type Undone = { campaign: CampaignBoard; changed: string[] } | { refused: UndoRefusal };

export type BoardApi = {
  load: () => Promise<CampaignBoard>;
  /** One action of a person, taken back in one step. */
  change: (ops: readonly Op[]) => Promise<CampaignBoard>;
  /** What the AI filled in since goes with the person's change that it belongs to. */
  undo: () => Promise<Undone>;
  redo: () => Promise<Undone>;
  /** What a piece of evidence shows, read from its file. */
  read: (evidence: NodeId) => Promise<Reading>;
  /** Keeps a file, so that evidence can point at it. */
  upload: (file: File) => Promise<FileId>;
  /** Lets the AI read a file and fill in what was left open. `better` is a card that it fits
   *  better than where it is. Only a person moves it there. */
  fillIn: (evidence: NodeId) => Promise<{ campaign: CampaignBoard; better: NodeId | null }>;
  /** What was said about a card, from the oldest. */
  talk: (card: NodeId) => Promise<Message[]>;
  say: (card: NodeId, body: string) => Promise<Message[]>;
  /** What happened to a card, from the oldest. */
  history: (card: NodeId) => Promise<OpRecord[]>;
};
