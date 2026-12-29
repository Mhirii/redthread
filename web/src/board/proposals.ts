/* What waits for a yes or a no: what it is about, what it would change, and whether it still fits. */
import type { CampaignBoard } from "../api/board";
import type { Board } from "../generated/board/Board";
import type { Op } from "../generated/board/Op";
import type { Proposal } from "../generated/board/Proposal";
import type { ProposalId } from "../generated/board/ProposalId";
import { fill, text } from "../text/en";
import { amountText } from "./amounts";
import { type CardKind, clockText, runName } from "./look";

const words = text.board.reconcile;
const { changes } = text.board.review;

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
  | "confirm"
  | "answer"
  | "remove"
  | "change";

/** One side of what a change would do. */
export type Sentence = { name: string; line: string };

export type Asked = {
  id: ProposalId;
  what: What;
  /** The card that the board goes to. Null when it is about none, or about a loose file. */
  card: string | null;
  kind: CardKind | null;
  /** The idea in a few words. */
  title: string;
  why: string;
  /** Null for an idea: it is on the board to read. */
  change: { before: Sentence; after: Sentence } | null;
  /** For showing something to the client: what that means for us, and what happens without it. */
  publish: { impact: string; ifHidden: string } | null;
  /** What it would show isn't checked, and isn't a card, which says so itself. */
  unchecked: boolean;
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

/** `there`: it only has to exist. `ifThere`: it may also be new. */
type Need = { id: string; only?: "there" | "ifThere" };

/** The items that have to be as its author read them. */
function needs(op: Op, rewrites: readonly string[]): Need[] {
  switch (op.type) {
    case "add_problem":
      return [];
    case "add_node":
      return op.home ? [{ id: op.home.problem, only: "there" }] : [];
    case "move_node":
      return [{ id: op.id }, { id: op.home.problem, only: "there" }];
    case "add_link":
      return [{ id: op.from }, { id: op.to }];
    case "merge_problems":
      return [{ id: op.from }, { id: op.into }];
    case "write_paragraph": {
      const { id, section, rests_on } = op;
      const subject =
        section.type === "finding"
          ? [section.cause]
          : section.type === "recommendation"
            ? [section.node]
            : [];
      const cards = [...rests_on, ...subject].map((card) => ({ id: card }));
      return [...cards, rewrites.includes(id) ? { id } : { id, only: "ifThere" }];
    }
    default:
      if ("item" in op) return [{ id: op.item.id }];
      return "id" in op ? [{ id: op.id }] : [];
  }
}

/** Mirrors `stale.rs` in core, which has the last word. */
export function isStale(board: Board, { ops, base_seq, rewrites }: Proposal): boolean {
  const added = new Set<string>();
  return ops.some((op) => {
    const bad = needs(op, rewrites).some(({ id, only }) => {
      if (added.has(id)) return false;
      const item = board.nodes[id] ?? board.links[id] ?? board.problems[id] ?? board.paragraphs[id];
      if (!item) return only !== "ifThere";
      return only !== "there" && item.content_seq > base_seq;
    });
    const adds = op.type === "add_node" || op.type === "add_problem" || op.type === "add_link";
    if (adds) added.add(op.id);
    return bad;
  });
}

function contentIn(board: Board, ops: readonly Op[], id: string) {
  const added = ops.find((op) => op.type === "add_node" && op.id === id);
  return added?.type === "add_node" ? added.content : board.nodes[id]?.content;
}
const nameIn = (board: Board, ops: readonly Op[], id: string) => {
  const content = contentIn(board, ops, id);
  return content?.title || content?.body || "";
};

/** A file is shown on the card it belongs to. */
function cardOf(board: Board, ops: readonly Op[], id: string): string | null {
  const content = contentIn(board, ops, id);
  if (!content) return null;
  if (content.kind.type !== "evidence") return id;
  const link = Object.values(board.links).find((one) => one?.from === id);
  return link?.to ?? null;
}

type About = {
  unchecked?: boolean;
  what: What;
  card: string | null;
  change: Asked["change"];
  /** What it is called, when that isn't the card's title. */
  name?: string;
};

/** The first change that says what this is about. */
function aboutOf(campaign: CampaignBoard, ops: readonly Op[]): About | null {
  const { board } = campaign;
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
        // What is no reason and no file has its own sentence.
        if (["fixes", "affects", "recurs", "needs"].includes(content.kind)) break;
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
          const what = content.kind === "contradicts" ? "weaker" : "stronger";
          return { what, card: to, change: from(to, says(count), says(count + 1)) };
        }
        const after = fill(words.explainedBy, { name: name(op.from) });
        return { what: "connect", card: to, change: from(to, words.apart, after) };
      }
      case "edit_node": {
        if (board.nodes[op.id]?.content.kind.type === "evidence") break;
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
  // None of them is one of the usual ones, so it says what the first one does.
  const [first] = ops;
  return first ? plainly(campaign, ops, first) : null;
}

const about = (
  title: string,
  card: string | null,
  before: string,
  after: string,
  what: What = "change",
): About => ({
  what,
  card,
  name: title,
  change: { before: { name: title, line: before }, after: { name: title, line: after } },
});

const during = ({ start, end }: { start: number; end: number }) => ({
  from: clockText(start),
  to: clockText(end),
});

const timed = (time: { window: { start: number; end: number } } | null) =>
  time ? fill(changes.time, during(time.window)) : changes.noTime;

/** What any other change does, in two sentences. */
function plainly(campaign: CampaignBoard, ops: readonly Op[], op: Op): About | null {
  const { board } = campaign;
  const { states, card: cardWords } = text.board;
  const { file: sides } = text.board.adding;
  const { level: levels } = text.board.panel;
  const name = (id: string) => nameIn(board, ops, id);
  const onCard = (id: string, before: string, after: string, what?: What) =>
    about(name(id), cardOf(board, ops, id), before, after, what);
  const problemName = (id: string) => {
    const added = ops.find((one) => one.type === "add_problem" && one.id === id);
    return (added?.type === "add_problem" ? added.name : board.problems[id]?.name.text) ?? "";
  };
  const inProblem = (id: string) => {
    const here = Object.values(board.nodes).find((node) => node?.home?.problem === id);
    const moved = ops.find((one) => one.type === "move_node" && one.home.problem === id);
    return here?.id ?? (moved?.type === "move_node" ? moved.id : null);
  };
  const runNamed = (id: string) => {
    const run = campaign.runs.find((one) => one.id === id);
    return run ? runName(run) : "";
  };
  const partOf = (home: { problem: string } | null | undefined) =>
    home ? fill(changes.part, { problem: problemName(home.problem) }) : changes.loose;
  const inRuns = (runs: readonly string[]) =>
    runs.length > 0 ? fill(changes.runs, { runs: runs.map(runNamed).join(", ") }) : changes.noRuns;
  const content = "id" in op ? board.nodes[op.id]?.content : undefined;
  const kind = content?.kind;
  /** A connection is named after both of its cards. */
  const onLink = (id: string, before: string, after: string): About => {
    const link = board.links[id];
    const both = { from: name(link?.from ?? ""), to: name(link?.to ?? "") };
    const card = link ? cardOf(board, ops, link.to) : null;
    return about(link ? fill(changes.link, both) : "", card, before, after);
  };
  switch (op.type) {
    case "add_problem":
      return about(op.name, inProblem(op.id), changes.notThere, words.apart);
    case "rename_problem": {
      const was = problemName(op.id);
      const change = { before: { name: was, line: "" }, after: { name: op.name, line: "" } };
      return { what: "change", card: inProblem(op.id), name: was, change };
    }
    case "place_problem":
      return about(problemName(op.id), inProblem(op.id), changes.place, changes.moved);
    case "merge_problems": {
      const [was, into] = [problemName(op.from), problemName(op.into)];
      const after = { name: into, line: fill(changes.together, { name: was }) };
      const change = { before: { name: was, line: words.apart }, after };
      return { what: "merge", card: inProblem(op.from), name: was, change };
    }
    case "add_node":
      return onCard(op.id, changes.notThere, op.content.body || changes.onBoard);
    case "edit_node": {
      const [title, body] = [content?.title ?? "", content?.body ?? ""];
      const after = { name: op.title ?? title, line: op.body ?? body };
      const change = { before: { name: title, line: body }, after };
      return { what: "change", card: cardOf(board, ops, op.id), name: title, change };
    }
    case "move_node": {
      const home = board.nodes[op.id]?.home;
      if (home?.problem === op.home.problem) return onCard(op.id, changes.place, changes.moved);
      return onCard(op.id, partOf(home), partOf(op.home));
    }
    case "remove_node":
      return onCard(op.id, content?.body || changes.onBoard, changes.takenOff, "remove");
    case "set_hypothesis":
    case "set_cause": {
      const says = {
        open: op.type === "set_cause" ? states.notConfirmed : states.open,
        confirmed: states.confirmed,
        ruled_out: states.ruledOut,
      };
      const was =
        kind?.type === "hypothesis"
          ? kind.status.type
          : kind?.type === "root_cause" && kind.confirmed
            ? "confirmed"
            : "open";
      const now = op.type === "set_cause" ? (op.confirmed ? "confirmed" : "open") : op.verdict.type;
      const what = now === "confirmed" ? "confirm" : "change";
      return onCard(op.id, says[was], says[now], what);
    }
    case "set_role": {
      const { kinds } = text.board;
      return onCard(
        op.id,
        kind && kind.type !== "evidence" ? kinds[kind.type] : "",
        kinds[op.role],
      );
    }
    case "set_runs": {
      const was = kind?.type === "hypothesis" || kind?.type === "root_cause" ? kind.runs : [];
      return onCard(op.id, inRuns(was), inRuns(op.runs));
    }
    case "set_would_settle": {
      const was = kind?.type === "hypothesis" ? kind.would_settle : "";
      return onCard(op.id, was || changes.none, op.text || changes.none);
    }
    case "set_left_out": {
      const says = (out: typeof op.left_out) =>
        out
          ? fill(changes.leftOut, { run: runNamed(out.run), ...during(out.window) })
          : changes.allCounts;
      const was = kind?.type === "hypothesis" || kind?.type === "root_cause" ? kind.left_out : null;
      return onCard(op.id, says(was), says(op.left_out));
    }
    case "set_time": {
      const was = kind?.type === "symptom" || kind?.type === "evidence" ? kind.time : null;
      return onCard(op.id, timed(was), timed(op.time));
    }
    case "set_findings": {
      const was = kind?.type === "symptom" ? kind : null;
      // What isn't sent stays, and so does a time that a person set.
      const time = was?.time?.source === "human" ? was.time : (op.time ?? was?.time ?? null);
      const says = (found: Pick<typeof op, "measured" | "phases" | "affected">, at: typeof time) =>
        [
          found.measured ? amountText(found.measured.value) : null,
          at ? timed(at) : null,
          ...new Set((found.phases ?? []).map((phase) => text.board.phases[phase.kind])),
          found.affected?.length
            ? fill(changes.affected, { names: found.affected.join(", ") })
            : null,
        ]
          .filter(Boolean)
          .join(". ") || changes.none;
      const after = {
        measured: op.measured,
        phases: op.phases ?? was?.phases ?? [],
        affected: op.affected ?? was?.affected ?? [],
      };
      return onCard(op.id, was ? says(was, was.time) : changes.none, says(after, time));
    }
    case "set_evidence": {
      const was = kind?.type === "evidence" ? kind.run : null;
      if (was === op.run) return onCard(op.id, changes.place, changes.otherPart);
      return onCard(op.id, inRuns(was ? [was] : []), inRuns(op.run ? [op.run] : []));
    }
    case "set_recommendation": {
      const was = kind?.type === "recommendation" ? kind : null;
      const effort = (line: string) =>
        line ? fill(text.board.panel.effort, { effort: line }) : states.open;
      return onCard(op.id, effort(was?.effort ?? ""), effort(op.effort));
    }
    case "set_change": {
      const was = kind?.type === "change" ? kind : null;
      const says = (runs: { before: string | null; after: string | null } | null) =>
        fill(changes.between, {
          before: runs?.before ? runNamed(runs.before) : changes.start,
          after: runs?.after ? runNamed(runs.after) : changes.now,
        });
      return onCard(op.id, says(was), says(op));
    }
    case "answer_question": {
      const says = (answer: string | null | undefined) =>
        answer ? fill(cardWords.answer, { answer }) : states.needsAnswer;
      const was = kind?.type === "open_question" ? kind.answer?.text : null;
      return onCard(op.id, says(was), says(op.text), op.text ? "answer" : "change");
    }
    case "add_link": {
      const { from, to } = op;
      const { connect } = text.board;
      const sentences = {
        causes: connect.explains,
        fixes: connect.fixes,
        affects: connect.affects,
        recurs: connect.recurs,
        needs: changes.needs,
        answers: changes.answers,
        supports: changes.supports,
        contradicts: changes.contradicts,
        about: changes.about,
      };
      // Both have the same title, so only the runs tell them apart.
      const called = (id: string) => {
        const card = board.nodes[id]?.content.kind;
        const run = card?.type === "symptom" && op.content.kind === "recurs" ? card.run : null;
        return run ? fill(connect.inRun, { name: name(id), run: runNamed(run) }) : name(id);
      };
      const after = fill(sentences[op.content.kind], { from: called(from), to: called(to) });
      return onCard(to, changes.apart, after, "connect");
    }
    case "edit_link": {
      const was = board.links[op.id]?.content.rationale;
      return onLink(op.id, was || changes.none, op.rationale || changes.none);
    }
    case "set_side": {
      const was = board.links[op.id]?.content.kind;
      const side = was === "supports" ? "for" : was === "contradicts" ? "against" : "neither";
      return onLink(op.id, sides[side], sides[op.side]);
    }
    case "remove_link":
      return onLink(op.id, text.board.panel.connected, changes.apart);
    case "publish":
    case "set_level": {
      const { type, id } = op.item;
      const item =
        type === "node" ? board.nodes[id] : type === "link" ? board.links[id] : board.problems[id];
      const names = { private: levels.private, internal: levels.internal, public: levels.client };
      const was = names[item?.visibility.level ?? "internal"];
      if (op.type === "publish" && item?.visibility.level === "public") return null;
      const now = op.type === "publish" ? changes.client : names[op.level];
      const found =
        type === "node"
          ? onCard(id, was, now)
          : type === "link"
            ? onLink(id, was, now)
            : about(problemName(id), inProblem(id), was, now);
      return op.type === "publish"
        ? { ...found, what: "publish", unchecked: !item?.verified }
        : found;
    }
    case "write_paragraph":
    case "remove_paragraph": {
      const was = board.paragraphs[op.id];
      const section = op.type === "write_paragraph" ? op.section : was?.section;
      const { parts } = text.report;
      const [title, card] =
        section?.type === "finding"
          ? [parts.findings, section.cause]
          : section?.type === "recommendation"
            ? [parts.fixes, section.node]
            : section?.type === "how_we_tested"
              ? [parts.how, null]
              : section?.type === "results"
                ? [parts.results, null]
                : [parts.summary, null];
      const after = op.type === "write_paragraph" ? op.text : changes.outOfReport;
      const place = card ? cardOf(board, ops, card) : null;
      const what = op.type === "remove_paragraph" ? "remove" : "change";
      return about(title, place, was?.text ?? changes.noReport, after, what);
    }
    default:
      // The rest is never part of a suggestion.
      return null;
  }
}

/** An AI may put a headline on a line of its own above its reason. */
function headline(reason: string, name: string): { title: string; why: string } {
  const [first = "", ...rest] = reason.trim().split("\n");
  const why = rest.join("\n").trim();
  if (why) return { title: first, why };
  // Its card can be gone by now.
  return name ? { title: name, why: first } : { title: first, why: "" };
}

function hasItsCards(board: Board, ops: readonly Op[]): boolean {
  const added = new Set(ops.flatMap((op) => (op.type === "add_node" ? [op.id] : [])));
  return ops.every(
    (op) =>
      op.type !== "add_link" || [op.from, op.to].every((id) => added.has(id) || board.nodes[id]),
  );
}

/** What a suggestion asks for, or null when nobody has to decide on it here. */
export function askedBy(campaign: CampaignBoard, id: ProposalId): Asked | null {
  const { board } = campaign;
  const proposal = board.proposals[id];
  if (!proposal || !asksInFull(proposal)) return null;
  const { ops, reason, publish_case, actor } = proposal;
  // What a rule linked is gone, such as after an undo of the step that also suggested it.
  if (actor.type === "algorithm" && !hasItsCards(board, ops)) return null;
  const found = aboutOf(campaign, ops);
  if (!found) return null;
  const { what, card, change, name, unchecked = false } = found;
  const kind = card ? contentIn(board, ops, card)?.kind.type : null;
  if (kind === "evidence") return null;
  return {
    id,
    what,
    card,
    change,
    unchecked,
    kind: kind ?? null,
    ...headline(reason, name ?? (card ? nameIn(board, ops, card) : "")),
    publish: publish_case && { impact: publish_case.impact, ifHidden: publish_case.if_hidden },
    stale: proposal.status === "pending" && isStale(board, proposal),
  };
}

/** Everything that waits, in the order of the board. What the client would see comes last. */
export function waitingOf(campaign: CampaignBoard, order: readonly string[]): Asked[] {
  const place = new Map(order.map((card, index) => [card, index]));
  const at = ({ what, card }: Asked) =>
    (what === "publish" ? order.length : 0) + (place.get(card ?? "") ?? 0);
  return Object.values(campaign.board.proposals)
    .flatMap((proposal) =>
      proposal?.status === "pending" ? (askedBy(campaign, proposal.id) ?? []) : [],
    )
    .toSorted((a, b) => at(a) - at(b));
}
