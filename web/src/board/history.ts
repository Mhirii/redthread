/* What happened to a card, in words. */
import type { CampaignBoard } from "../api/board";
import type { Happened } from "../generated/board/Happened";
import type { HistoryEntry } from "../generated/board/HistoryEntry";
import type { Timestamp } from "../generated/board/Timestamp";
import { fill, text } from "../text/en";
import { nameOf } from "./detail";

const words = text.board.panel.history;

export type Event = { id: number; who: string; robot: boolean; at: Timestamp; what: string };

const wordsFor = (what: Happened) =>
  what.type === "ruled_out" ? fill(words.ruled_out, { reason: what.reason }) : words[what.type];

/** The newest first. */
export const eventsOf = (campaign: CampaignBoard, entries: readonly HistoryEntry[]): Event[] =>
  entries
    .map(({ number, who, at, what }) => ({
      id: number,
      who: who.type === "person" ? nameOf(campaign, who.user) : words.ai,
      robot: who.type !== "person",
      at,
      what: wordsFor(what),
    }))
    .toReversed();
