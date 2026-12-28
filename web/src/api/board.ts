/* What a board page needs from the server. Until the server has it, only `fake/` gives it. */
import type { Board } from "../generated/board/Board";
import type { ElementId } from "../generated/board/ElementId";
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
  undo: () => Promise<Undone>;
  redo: () => Promise<Undone>;
  /** What a piece of evidence shows, read from its file. */
  read: (evidence: NodeId) => Promise<Reading>;
  /** What was said about a card, from the oldest. */
  talk: (card: NodeId) => Promise<Message[]>;
  say: (card: NodeId, body: string) => Promise<Message[]>;
  /** What happened to a card, from the oldest. */
  history: (card: NodeId) => Promise<OpRecord[]>;
};
