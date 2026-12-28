/* What happened to a card, in words. */
import type { CampaignBoard } from "../api/board";
import type { Happened } from "../generated/board/Happened";
import type { HistoryEntry } from "../generated/board/HistoryEntry";
import type { Timestamp } from "../generated/board/Timestamp";
import { fill, text } from "../text/en";
import { nameOf, titleOf } from "./detail";

const words = text.board.panel.history;

export type Event = {
  id: number;
  who: string;
  robot: boolean;
  at: Timestamp;
  what: string;
  facts: string[];
};

const wordsFor = (what: Happened) =>
  what.type === "ruled_out" ? fill(words.ruled_out, { reason: what.reason }) : words[what.type];

function whoIs(campaign: CampaignBoard, who: HistoryEntry["who"]): string {
  if (who.type === "person") return nameOf(campaign, who.user);
  return who.type === "agent" ? words.ai : words.redthread;
}

/** What an AI said about itself and its suggestion, and why someone said no. */
function factsOf(campaign: CampaignBoard, entry: HistoryEntry): string[] {
  const { who, confidence, rests_on = [], why_not } = entry;
  const cards = rests_on
    .map((id) => titleOf(campaign, id))
    .filter(Boolean)
    .map((name) => fill(words.card, { name }));
  return [
    who.type === "agent" && who.model ? fill(words.model, { model: who.model }) : "",
    confidence ? words.sure[confidence] : "",
    cards.length > 0 ? fill(words.restsOn, { cards: cards.join(", ") }) : "",
    why_not ? fill(words.whyNot, { why: why_not }) : "",
  ].filter(Boolean);
}

/** The newest first. */
export const eventsOf = (campaign: CampaignBoard, entries: readonly HistoryEntry[]): Event[] =>
  entries
    .map((entry) => ({
      id: entry.number,
      who: whoIs(campaign, entry.who),
      robot: entry.who.type !== "person",
      at: entry.at,
      what: wordsFor(entry.what),
      facts: factsOf(campaign, entry),
    }))
    .toReversed();
