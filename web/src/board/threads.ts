/* Which red threads a board has, and which other links. Both are worked out from the board and never
   stored. `threads.rs` in core does the same, and `cases.test.ts` checks that both agree. */
import type { CampaignBoard } from "../api/board";
import type { LinkContent } from "../generated/board/LinkContent";
import type { NodeKind } from "../generated/board/NodeKind";
import { seesLink } from "./links";

export type Thread = {
  id: string;
  cause: string;
  effect: string;
  /** How many threads lie between it and a symptom. The one at the symptom is drawn first. */
  step: number;
};

export type QuietLink = {
  id: string;
  from: string;
  to: string;
  tone: "plain" | "good" | "muted";
  line: "solid" | "suggested" | "ruled_out";
};

export type Links = { threads: Thread[]; quiet: QuietLink[] };

const isConfirmed = (kind: NodeKind | undefined) =>
  (kind?.type === "hypothesis" && kind.status.type === "confirmed") ||
  (kind?.type === "root_cause" && kind.confirmed !== null);

const isRuledOut = (kind: NodeKind | undefined) =>
  kind?.type === "hypothesis" && kind.status.type === "ruled_out";

type KindOf = (id: string) => NodeKind | undefined;
type Causes = { id: string; from: string; to: string }[];

/** The cards that these lead to, one link after another. A private link can close a circle. */
function reach(start: readonly string[], next: ReadonlyMap<string, string[]>): Set<string> {
  const reached = new Set(start);
  // A set also visits what is added on the way.
  for (const card of reached) for (const other of next.get(card) ?? []) reached.add(other);
  return reached;
}

function group(causes: Causes, key: "from" | "to", value: "from" | "to") {
  const groups = new Map<string, string[]>();
  for (const cause of causes) {
    groups.set(cause[key], [...(groups.get(cause[key]) ?? []), cause[value]]);
  }
  return groups;
}

/** A thread runs from a root cause to a symptom, with everything on the way confirmed. */
function threadsAmong(causes: Causes, kindOf: KindOf): Thread[] {
  const isSymptom = (id: string) => kindOf(id)?.type === "symptom";
  const solid = causes.filter(
    ({ from, to }) => isConfirmed(kindOf(from)) && (isSymptom(to) || isConfirmed(kindOf(to))),
  );
  const roots = solid.filter(({ from }) => kindOf(from)?.type === "root_cause");
  const symptoms = solid.filter(({ to }) => isSymptom(to));
  const explained = reach(
    roots.map(({ from }) => from),
    group(solid, "from", "to"),
  );
  const causesOf = group(solid, "to", "from");
  const explains = reach(
    symptoms.map(({ to }) => to),
    causesOf,
  );
  const threads = solid.filter(({ from, to }) => explained.has(from) && explains.has(to));

  const steps = new Map<string, number>();
  let cards = new Set(threads.flatMap(({ to }) => (isSymptom(to) ? [to] : [])));
  for (let step = 0; cards.size > 0; step += 1) {
    for (const card of cards) steps.set(card, step);
    const further = [...cards].flatMap((card) => causesOf.get(card) ?? []);
    cards = new Set(further.filter((card) => !steps.has(card)));
  }
  return threads.map(({ id, from, to }) => ({
    id,
    cause: from,
    effect: to,
    step: steps.get(to) ?? 0,
  }));
}

type AnyLink = { id: string; from: string; to: string; content: Pick<LinkContent, "kind"> };

/** The links that this person sees. What causes what comes beside the board of a client. */
export function acceptedLinks({ board, me, causes }: CampaignBoard): AnyLink[] {
  const pairs = causes ?? [];
  return [
    ...Object.values(board.links).flatMap((link) =>
      link && seesLink(board, me, link) ? [link] : [],
    ),
    ...pairs.map(({ from, to }) => ({
      id: `${from} ${to}`,
      from,
      to,
      content: { kind: "causes" } as const,
    })),
  ];
}

function quietLink(link: AnyLink, kindOf: KindOf, suggested: boolean): QuietLink {
  const { id, from, to, content } = link;
  const tone = content.kind === "fixes" ? "good" : "plain";
  if (suggested) return { id, from, to, tone, line: "suggested" };
  const gone = isRuledOut(kindOf(from)) || isRuledOut(kindOf(to));
  return gone
    ? { id, from, to, tone: "muted", line: "ruled_out" }
    : { id, from, to, tone, line: "solid" };
}

export function linksOf(campaign: CampaignBoard): Links {
  const { board } = campaign;
  const suggested = new Map<string, NodeKind>();
  const waiting: AnyLink[] = [];
  for (const proposal of Object.values(board.proposals)) {
    if (proposal?.status !== "pending") continue;
    for (const op of proposal.ops) {
      if (op.type === "add_node") suggested.set(op.id, op.content.kind);
      if (op.type === "add_link") waiting.push(op);
    }
  }
  const kindOf = (id: string) => board.nodes[id]?.content.kind ?? suggested.get(id);
  const isCard = (id: string) => (kindOf(id)?.type ?? "evidence") !== "evidence";

  const accepted = acceptedLinks(campaign).filter(({ from, to }) => isCard(from) && isCard(to));
  const threads = threadsAmong(
    accepted.filter(({ content }) => content.kind === "causes"),
    kindOf,
  );
  const red = new Set(threads.map(({ id }) => id));
  const quiet = [
    ...accepted.flatMap((link) => (red.has(link.id) ? [] : [quietLink(link, kindOf, false)])),
    ...waiting.flatMap((link) =>
      isCard(link.from) && isCard(link.to) ? [quietLink(link, kindOf, true)] : [],
    ),
  ];
  return { threads, quiet };
}

/** The cards beside one of them, and itself. */
export function connectedTo(card: string, { threads, quiet }: Links): Set<string> {
  const connected = new Set([card]);
  const pairs = [
    ...threads.map(({ cause, effect }) => [cause, effect] as const),
    ...quiet.map(({ from, to }) => [from, to] as const),
  ];
  for (const [one, other] of pairs) {
    if (one === card) connected.add(other);
    if (other === card) connected.add(one);
  }
  return connected;
}
