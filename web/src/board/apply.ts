/* What each change does to a board, so that a page can show it before the server answers. Mirrors
   `apply.rs` in core, which has the last word. `cases.test.ts` checks that both give the same
   boards. No rule is checked here. */
import type { Actor } from "../generated/board/Actor";
import type { Board } from "../generated/board/Board";
import type { Field } from "../generated/board/Field";
import type { Filled } from "../generated/board/Filled";
import type { Level } from "../generated/board/Level";
import type { LinkContent } from "../generated/board/LinkContent";
import type { LinkKind } from "../generated/board/LinkKind";
import type { NodeContent } from "../generated/board/NodeContent";
import type { NodeKind } from "../generated/board/NodeKind";
import type { Op } from "../generated/board/Op";
import type { OpRecord } from "../generated/board/OpRecord";
import type { Side } from "../generated/board/Side";
import type { Stamp } from "../generated/board/Stamp";
import type { Verification } from "../generated/board/Verification";
import type { Visibility } from "../generated/board/Visibility";
import { equal } from "./equal";
import { joins } from "./links";

/** The order in which core lists them. */
const FIELDS: Field[] = [
  "role",
  "title",
  "body",
  "runs",
  "would_settle",
  "left_out",
  "measured",
  "consequences",
  "run",
  "shown",
  "strokes",
  "status",
  "answer",
  "effort",
  "values",
  "after",
  "before",
];

const SIDES: Record<Side, LinkKind> = { for: "supports", against: "contradicts", neither: "about" };

/** A record that doesn't fit the board. The board has to be loaded again. */
export class OutOfStep extends Error {}

function there<T>(item: T | undefined): T {
  if (item === undefined) throw new OutOfStep("it changes something that isn't there");
  return item;
}

function mark(actor: Actor): Filled {
  if (actor.type === "person") return { type: "person" };
  if (actor.type === "agent") return { type: "ai", agent: actor.name };
  return { type: "algorithm", name: actor.name };
}

/** The mark on a text it wrote over another one. The same text stays the person's. */
function markOver(author: Actor, was: Filled, same: boolean, words: string): Filled {
  if (same && was.type === "person") return was;
  return words === "" ? { type: "open" } : mark(author);
}

const filled = (value: string | unknown[]) => (value.length > 0 ? value : null);

/** Null when the field is empty, or when this kind of card has no such field. */
function valueOf(content: NodeContent, field: Field): unknown {
  const { kind } = content;
  if (field === "title") return filled(content.title);
  // Evidence has its own mark for this.
  if (field === "body") return kind.type === "evidence" ? null : filled(content.body);
  switch (kind.type) {
    case "symptom":
      if (field === "measured") return kind.measured;
      return field === "consequences" ? filled(kind.consequences) : null;
    case "evidence":
      if (field === "run") return kind.run;
      if (field === "shown") return kind.content;
      return field === "strokes" ? filled(kind.strokes) : null;
    case "hypothesis":
      if (field === "role") return kind.type;
      if (field === "runs") return kind.runs;
      if (field === "would_settle") return filled(kind.would_settle);
      if (field === "left_out") return kind.left_out;
      if (field !== "status") return null;
      // The same in both roles, so that a person's decision stays theirs when the role changes.
      return [kind.status.type, kind.status.type === "ruled_out" ? kind.status.reason : ""];
    case "root_cause":
      if (field === "role") return kind.type;
      if (field === "runs") return kind.runs;
      if (field === "left_out") return kind.left_out;
      return field === "status" ? [kind.confirmed ? "confirmed" : "open", ""] : null;
    case "recommendation":
      if (field === "status") return kind.status;
      if (field === "effort") return filled(kind.effort);
      return field === "values" ? filled(kind.values) : null;
    case "change":
      if (field === "after") return kind.after;
      if (field === "before") return kind.before;
      return field === "values" ? filled(kind.values) : null;
    case "open_question":
      return field === "answer" && kind.answer ? filled(kind.answer.text) : null;
    default:
      return null;
  }
}

/** The fields of a card that a change writes, except those with a mark of their own. */
function fieldsOf(op: Op): Field[] {
  switch (op.type) {
    case "edit_node": {
      const title: Field[] = op.title === null ? [] : ["title"];
      return op.body === null ? title : [...title, "body"];
    }
    case "set_role":
      return ["role"];
    case "set_hypothesis":
    case "set_cause":
      return ["status"];
    case "answer_question":
      return ["answer"];
    case "set_runs":
      return ["runs"];
    case "set_would_settle":
      return ["would_settle"];
    case "set_left_out":
      return ["left_out"];
    case "set_findings":
      return ["measured", "consequences"];
    case "set_evidence":
      return ["run", "shown", "strokes"];
    case "set_recommendation":
      return ["status", "effort", "values"];
    case "set_change":
      return ["after", "before", "values"];
    default:
      return [];
  }
}

/** What a person wrote or confirmed, after a change. A person who saves the values that are there
 *  confirms them. If they changed one of several that go together, only that one is theirs. */
function marksAfter(was: NodeContent, now: NodeContent, author: Actor, op: Op): Field[] {
  const same = (field: Field) => equal(valueOf(was, field), valueOf(now, field));
  const marks = new Set(was.by_person.filter(same));
  if (author.type === "person") {
    const sent = fieldsOf(op);
    const together = op.type !== "edit_node" && !sent.every(same);
    for (const field of sent) {
      if (!(together && same(field)) && valueOf(now, field) !== null) marks.add(field);
    }
  }
  return FIELDS.filter((field) => marks.has(field));
}

function editedKind(content: NodeContent, op: Op, by: Stamp, author: Actor): NodeKind {
  const { kind } = content;
  switch (op.type) {
    case "edit_node":
      if (kind.type !== "evidence" || op.body === null) return kind;
      return {
        ...kind,
        body_by: markOver(author, kind.body_by, content.body === op.body, op.body),
      };
    case "set_hypothesis":
      if (kind.type !== "hypothesis") break;
      return { ...kind, status: op.verdict.type === "open" ? op.verdict : { ...op.verdict, by } };
    case "set_cause":
      if (kind.type !== "root_cause") break;
      return { ...kind, confirmed: op.confirmed ? by : null };
    case "set_role":
      return otherRole(kind, op.role);
    case "set_runs":
      if (kind.type !== "hypothesis" && kind.type !== "root_cause") break;
      return { ...kind, runs: op.runs };
    case "set_would_settle":
      if (kind.type !== "hypothesis") break;
      return { ...kind, would_settle: op.text };
    case "set_left_out":
      if (kind.type !== "hypothesis" && kind.type !== "root_cause") break;
      return { ...kind, left_out: op.left_out };
    case "set_time": {
      if (kind.type !== "symptom" && kind.type !== "evidence") break;
      const keep =
        author.type !== "person" &&
        kind.time?.source === "human" &&
        equal(kind.time.window, op.time?.window);
      return keep ? kind : { ...kind, time: op.time };
    }
    case "set_findings":
      if (kind.type !== "symptom") break;
      return found(kind, op);
    case "set_evidence":
      if (kind.type !== "evidence") break;
      return { ...kind, run: op.run, content: op.content, strokes: op.strokes };
    case "set_recommendation":
      if (kind.type !== "recommendation") break;
      return { ...kind, status: op.status, effort: op.effort, values: op.values };
    case "set_change":
      if (kind.type !== "change") break;
      return { ...kind, after: op.after, before: op.before, values: op.values };
    case "answer_question":
      if (kind.type !== "open_question") break;
      return { ...kind, answer: op.text === null ? null : { text: op.text, by } };
    default:
      break;
  }
  throw new OutOfStep(`${op.type} doesn't fit a ${kind.type}`);
}

type Symptom = Extract<NodeKind, { type: "symptom" }>;
type Findings = Extract<Op, { type: "set_findings" }>;

/** What isn't sent stays. A time that a person set always does. */
function found(kind: Symptom, op: Findings): Symptom {
  const { phases: old_phases, affected: old_affected, ...rest } = kind;
  const phases = op.phases ?? old_phases ?? [];
  const affected = op.affected ?? old_affected ?? [];
  return {
    ...rest,
    measured: op.measured,
    consequences: op.consequences,
    time: kind.time?.source === "human" ? kind.time : (op.time ?? kind.time),
    // Empty ones are left out, as in core.
    ...(phases.length > 0 ? { phases } : {}),
    ...(affected.length > 0 ? { affected } : {}),
  };
}

/** The card in its other role, open again. */
function otherRole(kind: NodeKind, role: "hypothesis" | "root_cause"): NodeKind {
  if (kind.type === "hypothesis" && role === "root_cause") {
    return { type: role, runs: kind.runs, confirmed: null, left_out: kind.left_out };
  }
  if (kind.type === "root_cause" && role === "hypothesis") {
    const { runs, left_out } = kind;
    return { type: role, runs, status: { type: "open" }, would_settle: "", left_out };
  }
  throw new OutOfStep(`a ${kind.type} can't become a ${role}`);
}

function editedLink(content: LinkContent, op: Op, author: Actor): LinkContent {
  if (op.type === "edit_link") {
    const { rationale } = op;
    const same = content.rationale === rationale;
    const by = markOver(author, content.rationale_by, same, rationale);
    return { ...content, rationale, rationale_by: by };
  }
  if (op.type !== "set_side") throw new OutOfStep(`${op.type} doesn't fit a link`);
  const kind = SIDES[op.side];
  const kept = content.kind === kind && content.side_by.type === "person";
  return { ...content, kind, side_by: kept ? content.side_by : mark(author) };
}

const without = <T>(items: { [id in string]: T }, gone: (item: T) => boolean) =>
  Object.fromEntries(Object.entries(items).filter(([, item]) => !gone(item)));

function visibility<T>(level: Level, adder: Actor): Visibility<T> {
  if (level === "internal") return { level };
  const owner = adder.type === "person" ? adder.user : null;
  const started = adder.type === "agent" ? adder.on_behalf_of : owner;
  const user = adder.type === "algorithm" ? adder.started_by : started;
  if (user === null) throw new OutOfStep("something private needs an owner");
  return { level, owner: user };
}

type Checked<T> = { visibility: Visibility<T>; verified: Verification | null };

/** What viewers see of a public item follows its content once a person checked it. */
function verify<T>(item: Checked<T>, content: T, verified: Verification) {
  const { visibility: seen } = item;
  const shown: Visibility<T> =
    seen.level === "public" ? { level: "public", shown: content, verified } : seen;
  return { visibility: shown, verified, was_checked: true };
}

function publish<T>(item: Checked<T>, content: T): { visibility: Visibility<T> } {
  if (!item.verified) throw new OutOfStep("nobody checked it");
  return { visibility: { level: "public", shown: content, verified: item.verified } };
}

/** The board after one change. Null for an undo: only the server knows what was there before. */
export function apply(board: Board, record: OpRecord): Board | null {
  const { op, seq, at, actor } = record;
  if (seq !== board.seq + 1) throw new OutOfStep("a change is missing");
  if (op.type === "restore") return null;
  return { ...board, ...changed(board, op, record), seq };

  function changed(now: Board, change: Op, { from_proposal }: OpRecord): Partial<Board> {
    const suggestion = from_proposal === null ? undefined : now.proposals[from_proposal];
    const suggested_by = suggestion?.actor ?? null;
    const author = suggested_by ?? actor;
    const stamp: Stamp = { by: actor, at, seq };
    const check: Verification | null = actor.type === "person" ? { by: actor.user, at } : null;
    const { problems, nodes, links, paragraphs, proposals } = now;
    switch (change.type) {
      case "add_problem": {
        const { id, name, place } = change;
        const problem = {
          id,
          name: { text: name, by: mark(author) },
          place,
          visibility: { level: "internal" as const },
          verified: null,
          was_checked: false,
          content_seq: seq,
        };
        return { problems: { ...problems, [id]: problem } };
      }
      case "rename_problem": {
        const was = there(problems[change.id]);
        const by = markOver(author, was.name.by, was.name.text === change.name, change.name);
        const name = { text: change.name, by };
        const problem = { ...was, name, verified: null, content_seq: seq };
        return { problems: { ...problems, [was.id]: problem } };
      }
      case "place_problem": {
        const was = there(problems[change.id]);
        return { problems: { ...problems, [was.id]: { ...was, place: change.place } } };
      }
      case "merge_problems": {
        const { from, into } = change;
        const moved = { ...nodes };
        for (const node of Object.values(nodes)) {
          if (node?.home?.problem === from) {
            moved[node.id] = { ...node, home: { problem: into, place: null } };
          }
        }
        return { problems: without(problems, (problem) => problem?.id === from), nodes: moved };
      }
      case "add_node": {
        const { id, home, level, content } = change;
        const node = {
          id,
          added: stamp,
          suggested_by,
          home,
          visibility: visibility<NodeContent>(level ?? "internal", actor),
          verified: null,
          was_checked: false,
          content,
          content_seq: seq,
        };
        return { nodes: { ...nodes, [id]: node } };
      }
      case "move_node": {
        const was = there(nodes[change.id]);
        return { nodes: { ...nodes, [was.id]: { ...was, home: change.home } } };
      }
      case "remove_node": {
        const { id } = change;
        return {
          nodes: without(nodes, (node) => node?.id === id),
          links: without(links, (link) => link?.from === id || link?.to === id),
        };
      }
      case "set_role":
      case "edit_node":
      case "set_hypothesis":
      case "set_cause":
      case "set_runs":
      case "set_would_settle":
      case "set_left_out":
      case "set_time":
      case "set_findings":
      case "set_evidence":
      case "set_recommendation":
      case "set_change":
      case "answer_question": {
        const was = there(nodes[change.id]);
        const words = change.type === "edit_node" ? change : { title: null, body: null };
        const edited: NodeContent = {
          title: words.title ?? was.content.title,
          body: words.body ?? was.content.body,
          kind: editedKind(was.content, change, stamp, author),
          by_person: [],
        };
        edited.by_person = marksAfter(was.content, edited, author, change);
        const node = { ...was, content: edited, verified: null, content_seq: seq };
        const all = { ...nodes, [was.id]: node };
        if (change.type !== "set_role") return { nodes: all };
        // Links that don't fit the new role go. Those the person could see were refused before.
        const fits = (id: string) => there(all[id]).content.kind.type;
        const bad = (link: (typeof links)[string]) =>
          link !== undefined && !joins(link.content.kind, fits(link.from), fits(link.to));
        return { nodes: all, links: without(links, bad) };
      }
      case "add_link": {
        const { id, from, to, level, content } = change;
        const link = {
          id,
          added: stamp,
          suggested_by,
          from,
          to,
          visibility: visibility<LinkContent>(level, actor),
          verified: check,
          was_checked: check !== null,
          content,
          content_seq: seq,
        };
        return { links: { ...links, [id]: link } };
      }
      case "edit_link":
      case "set_side": {
        const was = there(links[change.id]);
        const content = editedLink(was.content, change, author);
        const link = { ...was, content, verified: null, content_seq: seq };
        return { links: { ...links, [was.id]: link } };
      }
      case "remove_link":
        return { links: without(links, (link) => link?.id === change.id) };
      case "verify": {
        const { type, id } = change.item;
        if (!check) throw new OutOfStep("only a person can check it");
        if (type === "problem") {
          const was = there(problems[id]);
          return { problems: { ...problems, [id]: { ...was, ...verify(was, was.name, check) } } };
        }
        if (type === "node") {
          const was = there(nodes[id]);
          return { nodes: { ...nodes, [id]: { ...was, ...verify(was, was.content, check) } } };
        }
        const was = there(links[id]);
        return { links: { ...links, [id]: { ...was, ...verify(was, was.content, check) } } };
      }
      case "publish": {
        const { type, id } = change.item;
        if (type === "problem") {
          const was = there(problems[id]);
          return { problems: { ...problems, [id]: { ...was, ...publish(was, was.name) } } };
        }
        if (type === "node") {
          const was = there(nodes[id]);
          return { nodes: { ...nodes, [id]: { ...was, ...publish(was, was.content) } } };
        }
        const was = there(links[id]);
        return { links: { ...links, [id]: { ...was, ...publish(was, was.content) } } };
      }
      case "set_level": {
        const { type, id } = change.item;
        if (type === "problem") {
          const seen = { level: "internal" as const };
          return { problems: { ...problems, [id]: { ...there(problems[id]), visibility: seen } } };
        }
        if (type === "node") {
          const was = there(nodes[id]);
          const seen = visibility<NodeContent>(change.level, was.added.by);
          return { nodes: { ...nodes, [id]: { ...was, visibility: seen } } };
        }
        const was = there(links[id]);
        const seen = visibility<LinkContent>(change.level, was.added.by);
        return { links: { ...links, [id]: { ...was, visibility: seen } } };
      }
      case "propose": {
        const { type: _, confidence, rests_on, ...asked } = change;
        const written = asked.ops.flatMap((one) => (one.type === "write_paragraph" ? one.id : []));
        const proposal = {
          ...asked,
          campaign: record.campaign,
          actor,
          at,
          rewrites: written.filter((id) => paragraphs[id]),
          status: "pending" as const,
          ...(confidence ? { confidence } : {}),
          ...(rests_on?.length ? { rests_on } : {}),
        };
        return { proposals: { ...proposals, [asked.id]: proposal } };
      }
      case "decide_proposal": {
        const { decided: _, why_not: __, ...was } = there(proposals[change.id]);
        const { accepted, why, position } = change;
        const proposal = {
          ...was,
          status: accepted ? ("accepted" as const) : ("denied" as const),
          // Older records don't say where it was decided.
          ...(position ? { decided: { ...stamp, seq: position } } : {}),
          ...(typeof why === "string" ? { why_not: why } : {}),
        };
        return { proposals: { ...proposals, [was.id]: proposal } };
      }
      case "withdraw_proposal": {
        const was = there(proposals[change.id]);
        const proposal = { ...was, status: "withdrawn" as const, decided: stamp };
        return { proposals: { ...proposals, [was.id]: proposal } };
      }
      case "explain_no": {
        const { why_not: _, ...was } = there(proposals[change.id]);
        const { why } = change;
        const proposal = why === null ? was : { ...was, why_not: why };
        return { proposals: { ...proposals, [was.id]: proposal } };
      }
      case "write_paragraph": {
        const { type: _, base_seq, ...written } = change;
        const editor = paragraphs[written.id]?.edited_by ?? null;
        // Who writes the fixed sentence gives the paragraph back.
        const mine = (user: string) => (written.fixed === written.text ? null : user);
        const paragraph = {
          ...written,
          written_from: base_seq,
          edited_by: author.type === "person" ? mine(author.user) : editor,
          content_seq: seq,
        };
        return { paragraphs: { ...paragraphs, [written.id]: paragraph } };
      }
      case "remove_paragraph":
        return { paragraphs: without(paragraphs, (paragraph) => paragraph?.id === change.id) };
      default:
        throw new OutOfStep("only the server can undo");
    }
  }
}
