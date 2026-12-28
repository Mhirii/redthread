/* What a board page needs from the server. Until the server has it, only `fake/` gives it. */
import type { Board } from "../generated/board/Board";
import type { ElementId } from "../generated/board/ElementId";
import type { UserId } from "../generated/board/UserId";
import type { Project } from "../generated/Project";
import type { Run } from "../generated/Run";

export type CampaignBoard = {
  project: Project;
  runs: Run[];
  board: Board;
  /** What the script calls the actions that failed. */
  elements: Record<ElementId, string>;
  /** The person who looks at it. */
  me: UserId;
};

export type BoardApi = { load: () => Promise<CampaignBoard> };
