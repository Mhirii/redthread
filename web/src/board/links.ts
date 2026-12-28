/* Which cards can be linked. Mirrors `rules.rs` in core, which has the last word. `cases.test.ts`
   checks that both give the same answers. */
import type { Board } from "../generated/board/Board";
import type { Link } from "../generated/board/Link";
import type { LinkKind } from "../generated/board/LinkKind";
import type { NodeId } from "../generated/board/NodeId";
import type { NodeKind } from "../generated/board/NodeKind";
import type { UserId } from "../generated/board/UserId";
import type { Visibility } from "../generated/board/Visibility";

export type Kind = NodeKind["type"];

const PAIRS: Record<LinkKind, { from: Kind[]; to: Kind[] }> = {
  supports: { from: ["evidence"], to: ["symptom", "hypothesis", "root_cause"] },
  contradicts: { from: ["evidence"], to: ["hypothesis", "root_cause"] },
  about: { from: ["evidence"], to: ["symptom", "hypothesis", "root_cause", "open_question"] },
  causes: { from: ["hypothesis", "root_cause"], to: ["symptom", "hypothesis"] },
  fixes: { from: ["recommendation"], to: ["root_cause"] },
  answers: { from: ["evidence"], to: ["open_question"] },
  recurs: { from: ["symptom"], to: ["symptom"] },
  affects: { from: ["change"], to: ["symptom", "evidence", "hypothesis"] },
  needs: { from: ["symptom", "hypothesis", "root_cause"], to: ["open_question"] },
};

/** Whether this link can join these two kinds of item, in this direction. */
export const joins = (link: LinkKind, from: Kind, to: Kind) =>
  PAIRS[link].from.includes(from) && PAIRS[link].to.includes(to);

const openTo = <T>(visibility: Visibility<T>, user: UserId) =>
  visibility.level !== "private" || visibility.owner === user;

/** A link is hidden with either of its cards. */
export function seesLink(board: Board, user: UserId, link: Link): boolean {
  const ends = [board.nodes[link.from], board.nodes[link.to]];
  return openTo(link.visibility, user) && ends.every((end) => end && openTo(end.visibility, user));
}

/** Equal for two links that say the same. The side is a choice on one link, and `recurs` has no
 *  direction. */
function sameness(kind: LinkKind, from: NodeId, to: NodeId): string {
  if (kind === "recurs" && from > to) return `${kind} ${to} ${from}`;
  const side = kind === "supports" || kind === "contradicts";
  return `${side ? "about" : kind} ${from} ${to}`;
}

function leadsTo(links: readonly Link[], from: NodeId, to: NodeId): boolean {
  const seen = new Set([from]);
  // A set also visits what is added on the way.
  for (const card of seen) {
    if (card === to) return true;
    for (const link of links) {
      if (link.content.kind === "causes" && link.from === card) seen.add(link.to);
    }
  }
  return false;
}

/** The other card of a link that a root cause can't have, among those this person sees. */
export function notForACause(board: Board, user: UserId, id: NodeId): NodeId | null {
  const role = (one: NodeId) =>
    one === id ? "root_cause" : (board.nodes[one]?.content.kind.type ?? "note");
  const wrong = Object.values(board.links).find(
    (link) =>
      (link.from === id || link.to === id) &&
      seesLink(board, user, link) &&
      !joins(link.content.kind, role(link.from), role(link.to)),
  );
  if (!wrong) return null;
  return wrong.from === id ? wrong.to : wrong.from;
}

export type LinkRefusal =
  | "not_found"
  | "link_to_itself"
  | "pair_not_allowed"
  | "same_run"
  | "duplicate_link"
  | "circle";

/** Why this person can't make this link, or null when they can. */
export function refuseLink(
  board: Board,
  user: UserId,
  link: { kind: LinkKind; from: NodeId; to: NodeId },
): LinkRefusal | null {
  const { kind, from, to } = link;
  const [start, end] = [board.nodes[from], board.nodes[to]];
  if (!start || !end) return "not_found";
  if (!openTo(start.visibility, user) || !openTo(end.visibility, user)) return "not_found";
  if (from === to) return "link_to_itself";
  const [a, b] = [start.content.kind, end.content.kind];
  if (!joins(kind, a.type, b.type)) return "pair_not_allowed";
  if (a.type === "symptom" && b.type === "symptom" && a.run === b.run) return "same_run";
  const seen = Object.values(board.links).filter((other) => seesLink(board, user, other));
  const same = sameness(kind, from, to);
  if (seen.some((other) => sameness(other.content.kind, other.from, other.to) === same)) {
    return "duplicate_link";
  }
  return kind === "causes" && leadsTo(seen, to, from) ? "circle" : null;
}
