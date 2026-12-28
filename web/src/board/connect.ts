/* Which links two cards can have, in full sentences, or why they can't have any. */
import type { CampaignBoard } from "../api/board";
import type { Level } from "../generated/board/Level";
import type { LinkKind } from "../generated/board/LinkKind";
import type { NodeKind } from "../generated/board/NodeKind";
import type { Op } from "../generated/board/Op";
import { fill, text } from "../text/en";
import { type LinkRefusal, refuseLink } from "./links";

const words = text.board.connect;

export type Way = { kind: LinkKind; from: string; to: string; sentence: string };

const SENTENCES: Partial<Record<LinkKind, string>> = {
  causes: words.explains,
  fixes: words.fixes,
  affects: words.affects,
  recurs: words.recurs,
};
const KINDS = ["causes", "fixes", "affects", "recurs"] as const satisfies LinkKind[];

const isRuledOut = (kind: NodeKind) =>
  kind.type === "hypothesis" && kind.status.type === "ruled_out";

/** What a person would have to know, from the most helpful one. */
function reasonFor(kinds: [NodeKind, NodeKind], refusals: ReadonlySet<LinkRefusal>): string {
  const has = (type: NodeKind["type"]) => kinds.some((kind) => kind.type === type);
  if (refusals.has("duplicate_link")) return words.there;
  if (refusals.has("circle")) return words.circle;
  if (refusals.has("same_run")) return words.sameRun;
  if (has("note")) return words.note;
  if (has("recommendation")) return has("hypothesis") ? words.notYetCause : words.recommendation;
  if (has("open_question")) return words.question;
  if (has("change")) return words.change;
  return words.never;
}

export function waysBetween(
  { board, me }: CampaignBoard,
  one: string,
  other: string,
): { ways: Way[] } | { refused: string } {
  if (one === other) return { refused: words.itself };
  const [a, b] = [board.nodes[one], board.nodes[other]];
  if (!a || !b) return { refused: words.suggested };
  const kinds: [NodeKind, NodeKind] = [a.content.kind, b.content.kind];
  if (kinds.some(isRuledOut)) return { refused: words.ruledOut };
  const nameOf = (id: string) => {
    const content = board.nodes[id]?.content;
    return content?.title || content?.body || "";
  };
  const ways: Way[] = [];
  const refusals = new Set<LinkRefusal>();
  for (const kind of KINDS) {
    for (const [from, to] of [
      [one, other],
      [other, one],
    ] as const) {
      const refusal = refuseLink(board, me, { kind, from, to });
      if (refusal) refusals.add(refusal);
      // It says the same both ways.
      else if (kind !== "recurs" || from === one) {
        const sentence = fill(SENTENCES[kind] ?? "", { from: nameOf(from), to: nameOf(to) });
        ways.push({ kind, from, to, sentence });
      }
    }
  }
  // Two that are joined already don't also need it the other way round.
  if (refusals.has("duplicate_link")) return { refused: words.there };
  return ways.length > 0 ? { ways } : { refused: reasonFor(kinds, refusals) };
}

/** Nobody has to say why. That stays open. */
export function linkOp({ kind, from, to }: Way, id: string): Op {
  const level: Level = "internal";
  const content = {
    kind,
    rationale: "",
    rationale_by: { type: "open" },
    side_by: { type: "person" },
  } as const;
  return { type: "add_link", id, from, to, level, content };
}
