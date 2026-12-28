/* Forty incidents with 200 cards and long names, written by `testgen`. */
import type { Board } from "../../generated/board/Board";
import type { Run } from "../../generated/Run";
import generated from "../../generated/forty-incidents.json";
import type { CampaignBoard } from "../board";
import { idOf } from "./ids";

type Generated = {
  project: string;
  me: string;
  runs: { id: string; name: string; kind: Run["kind"] }[];
  elements: Record<string, string>;
  board: Board;
};

export function incidents(): CampaignBoard {
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- `testgen` writes it from core's own types, and TypeScript only sees strings
  const { project, me, runs, elements, board } = generated as unknown as Generated;
  return {
    project: {
      id: idOf(1),
      name: project,
      role: "edit",
      workspace: null,
      campaigns: 1,
      last_run: null,
    },
    runs: runs.map(({ id, name, kind }, index) => ({
      id,
      name,
      kind,
      campaign: idOf(2),
      number: index + 1,
      created_at: new Date(0).toISOString(),
    })),
    board,
    elements,
    me,
    people: {},
    maybe: {},
    canUndo: false,
    canRedo: false,
  };
}
