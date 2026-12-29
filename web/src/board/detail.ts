/* What the opened card shows, worked out from the board. The components only draw it. */
import type { CampaignBoard } from "../api/board";
import type { BeforeAfter } from "../generated/board/BeforeAfter";
import type { DrawingKind } from "../generated/board/DrawingKind";
import type { Filled } from "../generated/board/Filled";
import type { Level } from "../generated/board/Level";
import type { LinkKind } from "../generated/board/LinkKind";
import type { Node } from "../generated/board/Node";
import type { NodeContent } from "../generated/board/NodeContent";
import type { ObservedTime } from "../generated/board/ObservedTime";
import type { Op } from "../generated/board/Op";
import type { Proposal } from "../generated/board/Proposal";
import type { Stroke } from "../generated/board/Stroke";
import type { Timestamp } from "../generated/board/Timestamp";
import type { UserId } from "../generated/board/UserId";
import { fill, text } from "../text/en";
import type { Bar } from "../ui/Bars";
import { againstLimit, amountNumber, amountText } from "./amounts";
import { seesLink } from "./links";
import { type CardKind, clockText, newlyAgainst, runName, runsOf, suggestedBy } from "./look";
import { isStale } from "./proposals";
import { acceptedLinks, linksOf } from "./threads";

const words = text.board.panel;

export type Guess = "body" | "side" | "time";

export type FileLook = {
  id: string;
  title: string;
  body: string;
  side: "for" | "against" | null;
  /** Null when it isn't drawn. */
  drawn: DrawingKind | null;
  strokes: Stroke[];
  time: ObservedTime | null;
  /** The link that puts it on this card. */
  link: string;
  /** What nobody has checked yet. */
  guessed: Guess[];
  /** Changes when what it shows changes. */
  version: number;
};

export type ErrorLook = { code: string; message: string; failures: number };

export type Neighbour = {
  link: string;
  card: string;
  kind: CardKind;
  name: string;
  ruledOut: boolean;
  /** What it has to do with the opened card. */
  relation: string;
};

export type Detail = {
  id: string;
  kind: CardKind;
  suggested: boolean;
  /** The suggestion that puts it on the board. */
  proposal: string | null;
  /** That can only be denied. */
  stale: boolean;
  makers: string;
  /** An AI or an algorithm, and no person. */
  byRobot: boolean;
  amount: string | null;
  /** The number beside it, without the failures it explains. */
  without: string | null;
  title: string;
  body: string;
  /** The names of those it is about. */
  runs: string[];
  level: Level | "public";
  /** Only who made it can keep it to themselves. */
  mine: boolean;
  /** What stands in the way of showing it to the client. */
  blocked: "unconfirmed" | "unchecked" | null;
  /** The client sees something older. */
  outdated: "changed" | "reopened" | null;
  /** A file speaks against it that nobody knew of when it was confirmed. */
  checkAgain: string | null;
  decision: "open" | "decided" | null;
  why: string;
  ruledOut: string;
  answer: string;
  settle: string;
  /** `mark` is where the limit is beside them. */
  bars: { bars: Bar[]; limit: string | null; mark: number | null } | null;
  /** `skipped` is how many never ran. It is left out when all of them did. */
  failed: { id: string; name: string; count: number; skipped?: number }[];
  /** The names of the requests and actions it is about. */
  affected: readonly string[];
  /** What failed first, and what failed because of it. */
  codes: { first: ErrorLook[]; later: ErrorLook[] };
  /** When its requests gave up. */
  cutOff: string | null;
  phases: { id: string; name: string; from: string; to: string }[];
  values: BeforeAfter[];
  effort: string;
  files: FileLook[];
  neighbours: Neighbour[];
  /** What went wrong with the load generator while this did. */
  atOnce: { id: string; name: string }[];
  /** When it went wrong, for the drawings over time. */
  moment: Timestamp | null;
};

type Found = { content: NodeContent; node: Node | null; proposal: Proposal | null };

const proposalsOf = ({ board }: CampaignBoard) =>
  Object.values(board.proposals).filter((proposal) => proposal !== undefined);

const adds = (id: string) => (op: Op) => op.type === "add_node" && op.id === id;

function findCard(campaign: CampaignBoard, id: string): Found | null {
  // One that was denied or taken back no longer says what the card is.
  const some = proposalsOf(campaign).filter(({ ops }) => ops.some(adds(id)));
  const left = some.find(({ status }) => status === "pending" || status === "accepted");
  const proposal = left ?? some[0] ?? null;
  const node = campaign.board.nodes[id];
  if (node) return { content: node.content, node, proposal };
  const op = proposal?.status === "pending" ? proposal.ops.find(adds(id)) : undefined;
  return op?.type === "add_node" ? { content: op.content, node: null, proposal } : null;
}

export const nameOf = ({ me, people }: CampaignBoard, user: UserId) =>
  user === me ? words.you : (people[user] ?? text.board.card.someone);

const sideOf = (kind: LinkKind) =>
  kind === "supports" ? "for" : kind === "contradicts" ? "against" : null;

const isGuess = ({ type }: Filled) => type === "ai" || type === "algorithm";

/** What a card is called, also one that is only suggested. */
export function titleOf(campaign: CampaignBoard, id: string): string {
  const content = findCard(campaign, id)?.content;
  return content?.title || content?.body || "";
}

/** The files on a card, in the order of the stack under it. */
export function filesOf({ board, me }: CampaignBoard, card: string): FileLook[] {
  return Object.values(board.links).flatMap((link) => {
    if (link?.to !== card || !seesLink(board, me, link)) return [];
    const file = board.nodes[link.from];
    if (file?.content.kind.type !== "evidence") return [];
    const { id, content, content_seq: version } = file;
    const { content: shown, strokes, time, body_by } = file.content.kind;
    return [
      {
        id,
        title: content.title,
        body: content.body,
        side: sideOf(link.content.kind),
        drawn: shown.type === "drawing" ? shown.kind : null,
        strokes,
        time,
        link: link.id,
        guessed: [
          ...(content.body && isGuess(body_by) ? (["body"] as const) : []),
          ...(isGuess(link.content.side_by) ? (["side"] as const) : []),
          ...(time?.source === "ai" || time?.source === "file_name" ? (["time"] as const) : []),
        ],
        version,
      },
    ];
  });
}

/** Everyone who made it or put something on it. */
function makersOf(campaign: CampaignBoard, { node, proposal }: Found, files: FileLook[]) {
  if (!node) {
    const makers = proposal ? suggestedBy(proposal.actor) : text.board.states.suggested;
    return { byRobot: true, makers };
  }
  const by = node.suggested_by ?? proposal?.actor ?? node.added.by;
  if (by.type === "agent") return { byRobot: true, makers: words.foundByAi };
  if (by.type === "algorithm") return { byRobot: true, makers: words.foundByRedthread };
  const users = new Set([by.user]);
  for (const { id } of files) {
    const adder = campaign.board.nodes[id]?.added.by;
    if (adder?.type === "person") users.add(adder.user);
  }
  const names = [...users]
    .toSorted((a, b) => Number(b === campaign.me) - Number(a === campaign.me))
    .map((user) => nameOf(campaign, user));
  const last = names.at(-1) ?? "";
  if (names.length < 2) return { byRobot: false, makers: last };
  const people = names.slice(0, -1).join(", ");
  return { byRobot: false, makers: fill(words.and, { people, last }) };
}

type State = "confirmed" | "ruled_out" | "open" | null;

function stateOf({ kind }: NodeContent): State {
  if (kind.type === "hypothesis") return kind.status.type;
  if (kind.type === "root_cause") return kind.confirmed ? "confirmed" : "open";
  return null;
}

function relationOf(kind: LinkKind, outgoing: boolean, states: State[]): string {
  const { relation } = words;
  switch (kind) {
    case "causes": {
      if (states.includes("ruled_out")) return relation.notTheReason;
      const sure = !states.includes("open");
      if (outgoing) return sure ? relation.causedByThis : relation.maybeCausedByThis;
      return sure ? relation.causesThis : relation.maybeCausesThis;
    }
    case "fixes":
      return outgoing ? relation.fixedByThis : relation.fixesThis;
    case "affects":
      return outgoing ? relation.affectedByThis : relation.affectsThis;
    case "needs":
      return outgoing ? relation.neededForThis : relation.needsThis;
    case "recurs":
      return relation.sameProblem;
    default:
      return relation.related;
  }
}

function neighboursOf(campaign: CampaignBoard, id: string): Neighbour[] {
  const waiting = proposalsOf(campaign).flatMap(({ status, ops }) =>
    status === "pending" ? ops.filter((op) => op.type === "add_link") : [],
  );
  const own = findCard(campaign, id);
  const all = [
    ...acceptedLinks(campaign).map((link) => ({ link, suggested: false })),
    ...waiting.map((link) => ({ link, suggested: true })),
  ];
  return all.flatMap(({ link, suggested }) => {
    const outgoing = link.from === id;
    if (!outgoing && link.to !== id) return [];
    const card = outgoing ? link.to : link.from;
    const other = findCard(campaign, card);
    if (!own || !other || other.content.kind.type === "evidence") return [];
    const { content } = other;
    const kind = content.kind.type;
    if (kind === "evidence") return [];
    const states = [stateOf(own.content), stateOf(content)];
    const relation = relationOf(link.content.kind, outgoing, states);
    const amount =
      content.kind.type === "symptom" && content.kind.measured
        ? amountText(content.kind.measured.value)
        : "";
    return [
      {
        link: link.id,
        card,
        kind,
        name: [amount, content.title || content.body].filter(Boolean).join(" "),
        ruledOut: states[1] === "ruled_out",
        relation: suggested ? fill(words.relation.suggested, { relation }) : relation,
      },
    ];
  });
}

/** Only a problem of the load generator comes with evidence that an algorithm put there. */
function isLoadProblem({ board }: CampaignBoard, id: string) {
  return Object.values(board.links).some((link) => {
    const file = link?.to === id ? board.nodes[link.from] : undefined;
    return file?.content.kind.type === "evidence" && file.added.by.type === "algorithm";
  });
}

function atOnceWith(campaign: CampaignBoard, id: string): Detail["atOnce"] {
  const own = campaign.board.nodes[id]?.content.kind;
  if (own?.type !== "symptom" || !own.time || isLoadProblem(campaign, id)) return [];
  const { start, end } = own.time.window;
  return Object.values(campaign.board.nodes).flatMap((node) => {
    const kind = node?.content.kind;
    if (kind?.type !== "symptom" || kind.run !== own.run || !kind.time) return [];
    const { window } = kind.time;
    if (window.start > end || window.end < start || !isLoadProblem(campaign, node.id)) return [];
    return [{ id: node.id, name: node.content.title }];
  });
}

/** When the first of these symptoms started. */
function momentOf({ board }: CampaignBoard, cards: string[]): Timestamp | null {
  const starts = cards.flatMap((card) => {
    const kind = board.nodes[card]?.content.kind;
    return kind?.type === "symptom" && kind.time ? [kind.time.window.start] : [];
  });
  return starts.length > 0 ? Math.min(...starts) : null;
}

function barsOf({ runs }: CampaignBoard, { kind }: NodeContent): Detail["bars"] {
  if (kind.type !== "symptom" || !kind.measured || kind.measured.per_run.length === 0) return null;
  const { per_run, limit } = kind.measured;
  const allowed = limit ? amountNumber(limit) : 0;
  const most = Math.max(...per_run.map(([, amount]) => amountNumber(amount)), allowed, 1);
  const line = limit?.type === "per_second" ? words.expected : words.allowed;
  return {
    mark: limit ? allowed / most : null,
    limit: limit ? fill(line, { amount: amountText(limit) }) : null,
    bars: per_run.map(([id, amount]) => {
      const run = runs.find((one) => one.id === id);
      return {
        id,
        name: run ? runName(run) : "",
        value: amountText(amount),
        share: amountNumber(amount) / most,
        over: limit ? !againstLimit(amount, limit).within : false,
      };
    }),
  };
}

/** What only some kinds of card have. */
function extrasOf(content: NodeContent) {
  const none = { settle: "", ruledOut: "", answer: "", effort: "" };
  const lists = {
    values: [] as BeforeAfter[],
    failed: [] as Detail["failed"],
    affected: [] as Detail["affected"],
    phases: [] as Detail["phases"],
    codes: { first: [], later: [] } as Detail["codes"],
    cutOff: null as Detail["cutOff"],
  };
  const { kind } = content;
  switch (kind.type) {
    case "symptom": {
      const failed = kind.consequences.map((one, index) => {
        const { element, name, failed_samples: count, skipped_samples: skipped } = one;
        return {
          // Without a script there is no element, and two of them can have the same name.
          id: element ?? `${index}`,
          // An old card has no names.
          name: name || (element ?? ""),
          count,
          ...(skipped ? { skipped } : {}),
        };
      });
      const phases = (kind.phases ?? []).map(({ kind: phase, window: { start, end } }) => ({
        id: `${phase} ${start}`,
        name: text.board.phases[phase],
        from: clockText(start),
        to: clockText(end),
      }));
      const { affected = [], codes = [], cut_off: after = null } = kind;
      const errors = (later: boolean) =>
        codes.flatMap(({ code, message, failures, is_consequence }) =>
          is_consequence === later ? [{ code, message, failures }] : [],
        );
      const time = after === null ? null : amountText({ type: "time", millis: after });
      return {
        ...none,
        ...lists,
        failed,
        affected,
        phases,
        codes: { first: errors(false), later: errors(true) },
        cutOff: time && fill(words.codes.cutOff, { time }),
      };
    }
    case "hypothesis": {
      const { status } = kind;
      const settle = status.type === "open" ? kind.would_settle : "";
      const ruledOut = status.type === "ruled_out" ? status.reason : "";
      return { ...none, ...lists, settle, ruledOut };
    }
    case "recommendation":
      return { ...none, ...lists, values: kind.values, effort: kind.effort };
    case "change":
      return { ...none, ...lists, values: kind.values };
    case "open_question":
      return { ...none, ...lists, answer: kind.answer?.text ?? "" };
    default:
      return { ...none, ...lists };
  }
}

export function detailOf(campaign: CampaignBoard, id: string): Detail | null {
  const found = findCard(campaign, id);
  if (!found || found.content.kind.type === "evidence") return null;
  const { content, node, proposal } = found;
  const kind = content.kind.type;
  if (kind === "evidence") return null;
  const files = filesOf(campaign, id);
  const neighbours = neighboursOf(campaign, id);
  const state = stateOf(content);
  const proven = state === null || state === "confirmed";
  const level = node?.visibility.level ?? "internal";
  const checked = Boolean(node?.verified);
  const { measured } = content.kind.type === "symptom" ? content.kind : { measured: null };
  return {
    id,
    kind,
    suggested: !node,
    proposal: node ? null : (proposal?.id ?? null),
    stale: !node && proposal !== null && isStale(campaign.board, proposal),
    ...makersOf(campaign, found, files),
    amount: measured ? amountText(measured.value) : null,
    without: measured?.without_consequences
      ? fill(words.without, { amount: amountText(measured.without_consequences) })
      : null,
    title: content.title,
    body: content.body,
    level,
    mine: node?.added.by.type === "person" && node.added.by.user === campaign.me,
    blocked: proven ? (checked ? null : "unchecked") : "unconfirmed",
    outdated: level === "public" && !checked ? (proven ? "changed" : "reopened") : null,
    checkAgain: newlyAgainst(campaign.board, id),
    decision: state === null || !node ? null : state === "open" ? "open" : "decided",
    // The card of a rule says it itself.
    why: proposal && proposal.reason !== content.body ? proposal.reason : "",
    runs: campaign.runs.flatMap(({ id: run, name }) =>
      name && runsOf(content)?.includes(run) ? [name] : [],
    ),
    bars: barsOf(campaign, content),
    ...extrasOf(content),
    files,
    neighbours,
    atOnce: atOnceWith(campaign, id),
    moment: momentOf(campaign, [id, ...neighbours.map(({ card }) => card)]),
  };
}

/** The links that the client sees together with these cards. Some were shown before. */
export function shownWith(campaign: CampaignBoard, ...ids: readonly string[]) {
  const { board, me } = campaign;
  const threads = new Set(linksOf(campaign).threads.map((thread) => thread.id));
  const isShown = (id: string) =>
    ids.includes(id) || board.nodes[id]?.visibility.level === "public";
  return Object.values(board.links).flatMap((link) => {
    if (!link?.verified || !seesLink(board, me, link)) return [];
    if (!isShown(link.from) || !isShown(link.to)) return [];
    if (!ids.includes(link.from) && !ids.includes(link.to)) return [];
    const other = board.nodes[ids.includes(link.from) ? link.to : link.from];
    if (!other) return [];
    return [
      {
        link: link.id,
        card: other.content.title || other.content.body,
        thread: threads.has(link.id),
        known: link.visibility.level === "public",
      },
    ];
  });
}
