/* What waits for a yes or a no: what it is about, what it would change, and whether it still fits. */
import type { CampaignBoard } from "../api/board";
import type { Board } from "../generated/board/Board";
import type { Op } from "../generated/board/Op";
import type { Proposal } from "../generated/board/Proposal";
import type { ProposalId } from "../generated/board/ProposalId";
import { fill, text } from "../text/en";
import type { CardKind } from "./look";

const words = text.board.reconcile;

export type What =
  | "idea"
  | "publish"
  | "worked"
  | "weaker"
  | "stronger"
  | "connect"
  | "merge"
  | "file"
  | "reminder"
  | "change";

/** One side of what a change would do. */
export type Sentence = { name: string; line: string };

export type Asked = {
  id: ProposalId;
  what: What;
  /** The card that the board goes to. */
  card: string;
  kind: CardKind;
  /** The idea in a few words. */
  title: string;
  why: string;
  /** Null for an idea: it is on the board to read. */
  change: { before: Sentence; after: Sentence } | null;
  /** For showing something to the client: what that means for us, and what happens without it. */
  publish: { impact: string; ifHidden: string } | null;
  /** What it is about has changed since, so it can only be denied. */
  stale: boolean;
};

const isFilled = (part: string | undefined) => Boolean(part?.trim());

/** All four parts have to be there. The first is the item itself. */
export function asksInFull({
  ops,
  reason,
  publish_case,
}: Pick<Proposal, "ops" | "reason" | "publish_case">): boolean {
  if (!ops.some(({ type }) => type === "publish")) return true;
  return [reason, publish_case?.impact, publish_case?.if_hidden].every(isFilled);
}

/** The items that have to be as its author read them. */
function needs(op: Op): string[] {
  if (op.type === "add_link") return [op.from, op.to];
  if (op.type === "merge_problems") return [op.from, op.into];
  if ("item" in op) return [op.item.id];
  const adds = op.type === "add_node" || op.type === "add_problem";
  return "id" in op && !adds && op.type !== "write_paragraph" ? [op.id] : [];
}

/** Mirrors `stale.rs` in core, which has the last word. */
export function isStale(board: Board, { ops, base_seq }: Proposal): boolean {
  const added = new Set<string>();
  return ops.some((op) => {
    const gone = op.type === "add_node" && op.home && !board.problems[op.home.problem];
    const bad = needs(op).some((id) => {
      if (added.has(id)) return false;
      const item = board.nodes[id] ?? board.links[id] ?? board.problems[id];
      return !item || item.content_seq > base_seq;
    });
    if ((op.type === "add_node" || op.type === "add_problem") && "id" in op) added.add(op.id);
    return gone || bad;
  });
}

const nameIn = (board: Board, ops: readonly Op[], id: string) => {
  const added = ops.find((op) => op.type === "add_node" && op.id === id);
  const content = added?.type === "add_node" ? added.content : board.nodes[id]?.content;
  return content?.title || content?.body || "";
};

type About = { what: What; card: string; change: Asked["change"] };

/** The first change that says what this is about. */
function aboutOf(board: Board, ops: readonly Op[]): About | null {
  const name = (id: string) => nameIn(board, ops, id);
  const from = (id: string, before: string, after: string) => ({
    before: { name: name(id), line: before },
    after: { name: name(id), line: after },
  });
  const removed = ops.find((op) => op.type === "remove_node");
  for (const op of ops) {
    switch (op.type) {
      case "publish":
        if (op.item.type !== "node") break;
        // Someone showed it already.
        if (board.nodes[op.item.id]?.visibility.level === "public") return null;
        return { what: "publish", card: op.item.id, change: null };
      case "add_node":
        if (op.content.kind.type === "evidence") break;
        return { what: "idea", card: op.id, change: null };
      case "set_recommendation": {
        if (op.status === "open") break;
        const [value] = op.values;
        const after = value ? fill(words.worked, value) : words.workedPlain;
        return { what: "worked", card: op.id, change: from(op.id, words.notTried, after) };
      }
      case "set_hypothesis":
        if (op.verdict.type !== "ruled_out") break;
        return {
          what: "weaker",
          card: op.id,
          change: from(op.id, text.board.states.open, text.board.states.ruledOut),
        };
      case "add_link": {
        const { content, to } = op;
        const file = ops.some((one) => one.type === "add_node" && one.id === op.from);
        if (!file && board.nodes[op.from]?.content.kind.type === "evidence") {
          const before = { name: name(op.from), line: words.loose };
          const after = { name: name(to), line: fill(words.moreFile, { file: name(op.from) }) };
          return { what: "file", card: to, change: { before, after } };
        }
        if (file) {
          const count = Object.values(board.links).filter(
            (link) => link?.to === to && link.content.kind === content.kind,
          ).length;
          const says = (many: number) =>
            fill(many === 1 ? words.oneFile : words.manyFiles, { count: String(many) });
          return { what: "stronger", card: to, change: from(to, says(count), says(count + 1)) };
        }
        const after = fill(words.explainedBy, { name: name(op.from) });
        return { what: "connect", card: to, change: from(to, words.apart, after) };
      }
      case "edit_node": {
        const was = board.nodes[op.id]?.content;
        const now = { name: op.title ?? was?.title ?? "", line: op.body ?? was?.body ?? "" };
        if (removed?.type === "remove_node") {
          const line = fill(words.andAlso, { name: name(removed.id) });
          return {
            what: "merge",
            card: op.id,
            change: { before: { name: name(op.id), line }, after: now },
          };
        }
        const before = { name: was?.title ?? "", line: was?.body ?? "" };
        const what = was?.kind.type === "recommendation" ? "reminder" : "change";
        return { what, card: op.id, change: { before, after: now } };
      }
      default:
        break;
    }
  }
  return null;
}

/** An AI may put a headline on a line of its own above its reason. */
function headline(reason: string, name: string): { title: string; why: string } {
  const [first = "", ...rest] = reason.trim().split("\n");
  const why = rest.join("\n").trim();
  return why ? { title: first, why } : { title: name, why: first };
}

/** What a suggestion asks for, or null when nobody has to decide on it here. */
export function askedBy(campaign: CampaignBoard, id: ProposalId): Asked | null {
  const { board } = campaign;
  const proposal = board.proposals[id];
  if (!proposal || !asksInFull(proposal)) return null;
  const { ops, reason, publish_case } = proposal;
  const about = aboutOf(board, ops);
  if (!about) return null;
  const { card } = about;
  const added = ops.find((op) => op.type === "add_node" && op.id === card);
  const kind = (added?.type === "add_node" ? added.content : board.nodes[card]?.content)?.kind.type;
  if (!kind || kind === "evidence") return null;
  return {
    id,
    ...about,
    kind,
    ...headline(reason, nameIn(board, ops, card)),
    publish: publish_case && { impact: publish_case.impact, ifHidden: publish_case.if_hidden },
    stale: proposal.status === "pending" && isStale(board, proposal),
  };
}

/** Everything that waits, in the order of the board. What the client would see comes last. */
export function waitingOf(campaign: CampaignBoard, order: readonly string[]): Asked[] {
  const place = new Map(order.map((card, index) => [card, index]));
  const at = ({ what, card }: Asked) =>
    (what === "publish" ? order.length : 0) + (place.get(card) ?? 0);
  return Object.values(campaign.board.proposals)
    .flatMap((proposal) =>
      proposal?.status === "pending" ? (askedBy(campaign, proposal.id) ?? []) : [],
    )
    .toSorted((a, b) => at(a) - at(b));
}
