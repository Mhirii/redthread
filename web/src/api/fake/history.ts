/* The history of a card on the demo, as the server would give it to the one person there, who sees
   everything. */
import type { Board } from "../../generated/board/Board";
import type { Happened } from "../../generated/board/Happened";
import type { HistoryEntry } from "../../generated/board/HistoryEntry";
import type { Op } from "../../generated/board/Op";
import type { OpRecord } from "../../generated/board/OpRecord";

function whatOf({ op, batch_kind, from_proposal }: OpRecord): Happened {
  switch (op.type) {
    case "add_node":
      return { type: from_proposal === null ? "added" : "accepted" };
    case "propose":
      return { type: "suggested" };
    case "decide_proposal":
      return { type: "denied" };
    case "withdraw_proposal":
      return { type: "withdrawn" };
    case "edit_node":
      return { type: "edited" };
    case "set_hypothesis": {
      const { verdict } = op;
      return verdict.type === "open" ? { type: "reopened" } : verdict;
    }
    case "set_cause":
      return { type: op.confirmed ? "confirmed" : "reopened" };
    case "verify":
      return { type: "checked" };
    case "publish":
      return { type: "published" };
    case "set_level":
      return { type: op.level === "private" ? "made_private" : "made_internal" };
    case "move_node":
    case "merge_problems":
      return { type: "moved" };
    case "add_link":
      return { type: "linked" };
    case "remove_link":
      return { type: "unlinked" };
    case "answer_question":
      return { type: "answered" };
    case "set_would_settle":
      return { type: "settled" };
    case "set_findings":
      return { type: "measured" };
    case "restore":
      return { type: batch_kind.type === "redo" ? "redone" : "undone" };
    default:
      return { type: "changed" };
  }
}

const FOLLOWS = new Set<Op["type"]>(["verify", "add_link"]);

/** How sure it was and what led to it, or why someone said no. As the board has it now. */
function factsOf({ proposals, nodes }: Board, { op }: OpRecord): Partial<HistoryEntry> {
  if (op.type === "propose") {
    const { confidence, rests_on = [] } = proposals[op.id] ?? {};
    const left = rests_on.filter((id) => nodes[id]);
    return {
      ...(confidence ? { confidence } : {}),
      ...(left.length > 0 ? { rests_on: left } : {}),
    };
  }
  if (op.type !== "decide_proposal") return {};
  const { why_not, decided } = proposals[op.id] ?? {};
  // One that was taken back and said again has another position.
  return why_not && decided?.seq === op.position ? { why_not } : {};
}

/** One action is one entry, although it can hold several changes. `came` says whether one of them
    brought the card back. */
export function historyOf(
  records: readonly OpRecord[],
  board: Board,
  came: (record: OpRecord) => boolean,
): HistoryEntry[] {
  const entries: HistoryEntry[] = [];
  let before: OpRecord | null = null;
  for (const record of records) {
    const { op, actor, at, batch } = record;
    const same = before?.batch === batch && before.op.type !== "propose";
    // Confirming also checks, and a file brings its own link.
    const again = op.type === "verify" || before?.op.type === op.type;
    before = record;
    if (same && again && FOLLOWS.has(op.type)) continue;
    const what: Happened = came(record) ? { type: "appeared" } : whatOf(record);
    entries.push({ number: entries.length + 1, who: actor, at, what, ...factsOf(board, record) });
  }
  return entries;
}
