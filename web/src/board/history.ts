/* What happened to a card, in words. */
import type { CampaignBoard } from "../api/board";
import type { Op } from "../generated/board/Op";
import type { OpRecord } from "../generated/board/OpRecord";
import type { Timestamp } from "../generated/board/Timestamp";
import { fill, text } from "../text/en";
import { nameOf } from "./detail";

const words = text.board.panel.history;

export type Event = { id: string; who: string; robot: boolean; at: Timestamp; what: string };

function wordsFor(op: Op): string {
  switch (op.type) {
    case "add_node":
      return words.added;
    case "propose":
      return words.suggested;
    case "decide_proposal":
      return words.denied;
    case "edit_node":
      return words.edited;
    case "set_hypothesis":
      if (op.verdict.type === "ruled_out")
        return fill(words.ruledOut, { reason: op.verdict.reason });
      return op.verdict.type === "confirmed" ? words.confirmed : words.reopened;
    case "set_cause":
      return op.confirmed ? words.confirmed : words.reopened;
    case "verify":
      return words.checked;
    case "publish":
      return words.published;
    case "set_level":
      return op.level === "private" ? words.madePrivate : words.madeInternal;
    case "move_node":
      return words.moved;
    case "add_link":
      return words.linked;
    case "remove_link":
      return words.unlinked;
    case "answer_question":
      return words.answered;
    case "set_would_settle":
      return words.settled;
    case "set_findings":
      return words.findings;
    default:
      return words.other;
  }
}

/** The newest first. One action is one entry, although it can hold several changes. */
export function eventsOf(campaign: CampaignBoard, records: readonly OpRecord[]): Event[] {
  const events: Event[] = [];
  let before: OpRecord | null = null;
  for (const record of records) {
    const { op, actor, at, seq, batch, batch_kind, from_proposal } = record;
    const decided = op.type === "add_node" && from_proposal !== null;
    const same = before?.batch === batch && before.op.type !== "propose";
    const { type: last } = before?.op ?? {};
    // Confirming also checks, and a file brings its own link.
    const follows = same && (op.type === "verify" || (op.type === "add_link" && last === op.type));
    before = record;
    if (follows) continue;
    const isPerson = actor.type === "person";
    const taken = batch_kind.type === "undo" ? words.undid : words.redid;
    events.push({
      id: String(seq),
      who: isPerson ? nameOf(campaign, actor.user) : text.board.panel.history.ai,
      robot: !isPerson,
      at,
      what: op.type === "restore" ? taken : decided ? words.accepted : wordsFor(op),
    });
  }
  return events.toReversed();
}
