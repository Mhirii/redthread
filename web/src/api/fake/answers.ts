/* What the AI of the demo says. Nothing thinks here, so it only says what is on the card: it points
   at its files, or says which one it would need. */
import { filesOf } from "../../board/detail";
import type { CampaignBoard, Question } from "../board";
import type { Plan } from "./agent";

const FIRST_FILES = 3;

export function planToRead(look: () => CampaignBoard, { kind, card }: Question): Plan {
  const files = card ? filesOf(look(), card) : [];
  const reading = files.slice(0, FIRST_FILES).map(({ title }) => ({ says: `Reading ${title}` }));
  const steps = [
    ...(reading.length > 0 ? reading : [{ says: "Looking for files that mention it" }]),
    { says: "Comparing with the other runs" },
    ...(kind === "reverify" ? [{ says: "Looking for anything against it" }] : []),
  ];
  return { steps, end: () => (card ? answer(look(), kind, card) : "") };
}

function answer(campaign: CampaignBoard, kind: Question["kind"], card: string): string {
  const files = filesOf(campaign, card);
  const cite = (side: "for" | "against") =>
    files.flatMap((file, index) => (file.side === side ? [`[${index + 1}]`] : [])).join(" ");
  const [good, bad] = [cite("for"), cite("against")];
  const content = campaign.board.nodes[card]?.content.kind;
  const isOut = content?.type === "hypothesis" && content.status.type === "ruled_out";
  if (kind === "reverify" && isOut) {
    return bad
      ? `Still ruled out. Nothing new speaks for it, and this speaks against it: ${bad}`
      : "Still ruled out. Nothing new speaks for it.";
  }
  if (!good && !bad) {
    const settles = content?.type === "hypothesis" ? content.would_settle : "";
    const needs = settles || "a log or a measurement from the same minutes";
    return `No file on the board can prove this yet. I would need: ${needs}`;
  }
  const start = kind === "reverify" ? "Nothing new on the board changes this. " : "";
  const parts = [
    good ? `These files speak for it: ${good}` : "Nothing speaks for it",
    bad ? `These speak against it: ${bad}` : "",
  ];
  return start + parts.filter(Boolean).join(". ");
}
