/* A board in memory that takes changes, and takes them back. */
import { historyOf } from "./history";
import { apply } from "../../board/apply";
import { refuseLink } from "../../board/links";
import { asksInFull, isStale } from "../../board/proposals";
import type { Actor } from "../../generated/board/Actor";
import type { BatchKind } from "../../generated/board/BatchKind";
import type { Board } from "../../generated/board/Board";
import type { ItemId } from "../../generated/board/ItemId";
import type { Message } from "../../generated/board/Message";
import type { Op } from "../../generated/board/Op";
import type { OpRecord } from "../../generated/board/OpRecord";
import type { Side } from "../../generated/board/Side";
import type { Visibility } from "../../generated/board/Visibility";
import type { BoardApi, CampaignBoard, Question, Reconciled, Undone, Work } from "../board";
import { makeAgent, type Plan } from "./agent";
import { planToRead } from "./answers";
import { readDrawing, sampleFile } from "./files";
import { DEMO_MODEL, idOf } from "./ids";
import type { NewRun, Suggested } from "./stress2";

export type Guess = { card: string; side: Side; body: string };

export type Start = {
  campaign: CampaignBoard;
  /** What is in each file. */
  files?: Record<string, string>;
  talk?: Message[];
  /** What the AI makes of a file. */
  guesses?: Record<string, Guess>;
  log?: OpRecord[];
  /** A run whose files are there, and that nobody has reconciled yet. */
  next?: NewRun;
};

/** Reading takes a moment, and pretends to. */
const READING = 1600;
const assistant = (user: string): Actor => ({
  type: "agent",
  name: "assistant",
  model: DEMO_MODEL,
  on_behalf_of: user,
});
/** This backend has no AI, so it says so. */
const NOT_READ = "The demo doesn't read your own files. The AI would describe it here.";

const DETECTOR = { type: "algorithm", name: "sla", version: "1", started_by: null } as const;

/** What a batch turned into what. `decided` holds the suggestions it said yes or no to. */
type Done = { batch: string; was: Board; now: Board; decided: string[] };
/** An op, and the suggestion it comes from. */
type Entry = { op: Op; from: string | null };

const isPublic = (visibility: Visibility<unknown> | undefined) => visibility?.level === "public";

function itemOf(board: Board, { type, id }: ItemId) {
  if (type === "node") return board.nodes[id];
  return type === "link" ? board.links[id] : board.problems[id];
}

/** Undo passes over what the client could see before or after, as `core` does. */
const leavesNothing = (board: Board, op: Op) =>
  op.type === "publish" ||
  ((op.type === "verify" || op.type === "set_level") &&
    isPublic(itemOf(board, op.item)?.visibility));

type Item<T> = { visibility: Visibility<T>; verified: unknown; content_seq: number };
type Items<T> = { [id in string]?: T };

/** What the client sees stays checked, and a text counts as checked only if it is what they see. */
function giveBackCheck<T, I extends Item<T>>(
  back: I,
  { before, after, current }: { before: I; after: I; current: I },
  text: keyof I | undefined,
) {
  const { visibility } = current;
  if (visibility.level !== "public" || !text) return;
  if (before[text] === after[text]) back.verified = current.verified;
  else if (JSON.stringify(visibility.shown) !== JSON.stringify(before[text])) back.verified = null;
}

const isSame = (a: unknown, b: unknown) => a === b || JSON.stringify(a) === JSON.stringify(b);
const isGroup = (value: unknown): value is object => typeof value === "object" && value !== null;

/** A text and a measurement of one card are taken back apart. What changed again since stays. */
function backOf<V>(before: V, after: V, current: V): V {
  if (isSame(before, after)) return current;
  if (isSame(after, current)) return before;
  if (!isGroup(before) || !isGroup(after) || !isGroup(current)) return current;
  const [then, now] = [new Map(Object.entries(after)), new Map(Object.entries(current))];
  const own = Object.entries(before).filter(
    ([key, value]) => !isSame(value, then.get(key)) && isSame(then.get(key), now.get(key)),
  );
  return { ...current, ...Object.fromEntries(own) };
}

/** Someone changed the same thing since, so taking it back would overwrite that. */
function isOvertaken({ was, now }: Done, today: Board): boolean {
  return (["nodes", "links"] as const).some((kind) =>
    Object.keys(was[kind]).some((id) => {
      const [before, after, current] = [was[kind][id], now[kind][id], today[kind][id]];
      if (!before || !after || before === after) return false;
      if (!current) return true;
      const { content } = current;
      const back: unknown = backOf<unknown>(before.content, after.content, content);
      return !isSame(before.content, after.content) && isSame(back, content);
    }),
  );
}

/** Takes back the parts that a batch changed, and leaves the others as they are now. */
function giveBack<T, I extends Item<T>>(
  items: { was: Items<I>; now: Items<I>; today: Items<I> },
  parts: readonly (keyof I)[],
): { [id in string]: I } {
  const { was, now, today } = items;
  const result = new Map(Object.entries(today).flatMap(([id, item]) => (item ? [[id, item]] : [])));
  for (const id of new Set([...Object.keys(was), ...Object.keys(now)])) {
    const [before, after, current] = [was[id], now[id], today[id]];
    if (before === after) continue;
    if (!before) result.delete(id);
    else if (after && !current) continue;
    else if (!after || !current) {
      // Undo never makes anything public.
      const hidden = isPublic(before.visibility);
      result.set(id, hidden ? { ...before, visibility: { level: "internal" } } : before);
    } else {
      const back = { ...current };
      const [content] = parts;
      const isLast = !content || isSame(after[content], current[content]);
      for (const part of parts) {
        const checks = part === "verified" || part === "content_seq";
        if (!checks) back[part] = backOf(before[part], after[part], current[part]);
        else if (isLast && before[part] !== after[part]) back[part] = before[part];
      }
      giveBackCheck(back, { before, after, current }, parts[0]);
      const levels = [before.visibility, after.visibility, current.visibility];
      // Nor does it show anything to the client again.
      if (levels[0] !== levels[1] && !levels.some(isPublic)) {
        back.visibility = before.visibility;
      }
      result.set(id, back);
    }
  }
  return Object.fromEntries(result);
}

/** What was decided waits again. What came in since stays. */
function giveBackProposals({ was, now }: Done, today: Board): Board["proposals"] {
  const result = { ...today.proposals };
  for (const [id, before] of Object.entries(was.proposals)) {
    const current = result[id];
    const after = now.proposals[id];
    const same = before?.status === after?.status && before?.why_not === after?.why_not;
    if (before && current && !same) {
      const { decided: _, why_not: __, ...rest } = current;
      const { status, decided = null, why_not = null } = before;
      result[id] = {
        ...rest,
        status,
        ...(decided ? { decided } : {}),
        ...(why_not === null ? {} : { why_not }),
      };
    }
  }
  return result;
}

const changedIds = (was: Board, now: Board) =>
  (["nodes", "links", "problems"] as const).flatMap((kind) =>
    [...new Set([...Object.keys(was[kind]), ...Object.keys(now[kind])])].filter(
      (id) => was[kind][id] !== now[kind][id],
    ),
  );

/** Something that the client sees by now would disappear. */
const hidesPublic = ({ was, now }: Done, today: Board) =>
  (["nodes", "links"] as const).some((kind) =>
    Object.keys(now[kind]).some((id) => {
      const [before, after, current] = [was[kind][id], now[kind][id], today[kind][id]];
      if (!after || !current || !isPublic(current.visibility)) return false;
      if (!before) return true;
      const levels = [before.visibility, after.visibility];
      return levels[0] !== levels[1] && !levels.some(isPublic);
    }),
  );

function touches(op: Op, id: string): boolean {
  if (op.type === "propose") return op.ops.some((one) => touches(one, id));
  if (op.type === "add_link") return op.from === id || op.to === id;
  if ("item" in op) return op.item.id === id;
  return "id" in op && op.id === id;
}

/** The rules of the server that a new card or link could break. */
function refuse(board: Board, me: string, op: Op) {
  if (op.type === "add_link") {
    const { from, to, content } = op;
    const refusal = refuseLink(board, me, { kind: content.kind, from, to });
    if (refusal) throw new Error(refusal);
  }
  if (op.type === "propose") {
    // A request to show something to the client needs all four parts.
    if (!asksInFull(op)) {
      throw new Error("incomplete_publish_request");
    }
    if (op.rests_on?.some((id) => !board.nodes[id])) throw new Error("not_found");
  }
  if (op.type === "withdraw_proposal" && board.proposals[op.id]?.status !== "pending") {
    throw new Error("already_decided_proposal");
  }
  if (op.type === "explain_no") {
    const { status, decided } = board.proposals[op.id] ?? {};
    const mine = decided?.by.type === "person" && decided.by.user === me;
    if (status !== "denied" || !mine) throw new Error("not_allowed");
  }
  if (op.type !== "add_node") return;
  const { kind } = op.content;
  const seen = kind.type === "hypothesis" || kind.type === "root_cause";
  if (seen && kind.runs.length === 0) throw new Error("no_run");
}

const later = <T>(work: () => T): Promise<T> => Promise.resolve().then(work);

export function inMemory(given: Start): BoardApi {
  const { campaign, talk = [], log = [], guesses = {}, next } = given;
  const files = { ...given.files, ...next?.contents };
  let { runs } = campaign;
  let reconciled: Reconciled | null = null;
  /** Every suggestion of the last Reconcile, also those that aren't decided there. */
  let brought: string[] = [];
  /** The measurements of the last Reconcile. */
  let measured: Done | null = null;
  const pictures = new Map<string, File>();
  const { me } = campaign;
  const actor: Actor = { type: "person", user: me };
  const campaignId = campaign.runs[0]?.campaign ?? idOf(3);
  let { board } = campaign;
  const records = [...log];
  const said = [...talk];
  /** Which items an undo changed. */
  /** What an undo, a redo or a merge changed, and which cards it brought back. */
  const restored = new Map<number, { changed: string[]; came: string[] }>();
  const undos: Done[] = [];
  const redos: Done[] = [];
  let last = 5_000_000;
  const newId = () => {
    last += 1;
    return idOf(last);
  };

  const look = (): CampaignBoard => ({
    ...campaign,
    runs,
    board,
    canUndo: undos.length > 0,
    canRedo: redos.length > 0,
  });
  const record = (
    op: Op,
    batch: string,
    batch_kind: BatchKind,
    by: Actor = actor,
    from_proposal: string | null = null,
  ): OpRecord => ({
    format: 4,
    campaign: campaignId,
    seq: board.seq + 1,
    at: Date.now(),
    actor: by,
    batch,
    batch_kind,
    from_proposal,
    op,
  });

  /** All of it, or nothing. */
  function run(entries: readonly Entry[], by: Actor): { done: Done; kept: boolean } {
    const was = board;
    const batch = newId();
    let kept = false;
    const added: OpRecord[] = [];
    try {
      for (const { op: asked, from } of entries) {
        refuse(board, me, asked);
        const op: Op =
          asked.type === "decide_proposal" ? { ...asked, position: board.seq + 1 } : asked;
        kept ||= op.type !== "decide_proposal" && !leavesNothing(board, op);
        const entry = record(op, batch, { type: "change" }, by, from);
        const before = board;
        board = apply(board, entry) ?? board;
        if (op.type === "merge_problems") {
          restored.set(entry.seq, { changed: changedIds(before, board), came: [] });
        }
        added.push(entry);
      }
    } catch (error) {
      board = was;
      throw error;
    }
    records.push(...added);
    const decided = entries.flatMap(({ op }) => (op.type === "decide_proposal" ? [op.id] : []));
    return { done: { batch, was, now: board, decided }, kept };
  }
  function keep(done: Done) {
    undos.push(done);
    redos.length = 0;
  }

  /** What the AI filled in is taken back with the newest change of the same content, as in `core`. */
  function keepFill(done: Done) {
    const ids = changedIds(done.was, done.now);
    const changedContent = ({ was, now }: Done) =>
      ids.some((id) =>
        (["nodes", "links"] as const).some(
          (kind) => was[kind][id]?.content !== now[kind][id]?.content,
        ),
      );
    // Redo ends where it would put back what the AI just filled in.
    redos.splice(0, redos.findLastIndex(changedContent) + 1);
    const at = undos.findLastIndex(changedContent);
    const step = undos[at];
    if (!step) {
      undos.push(done);
      return;
    }
    const now = { ...step.now, nodes: { ...step.now.nodes }, links: { ...step.now.links } };
    for (const id of ids) {
      const [node, link] = [done.now.nodes[id], done.now.links[id]];
      if (node) now.nodes[id] = { ...(now.nodes[id] ?? node), content: node.content };
      if (link) now.links[id] = { ...(now.links[id] ?? link), content: link.content };
    }
    undos[at] = { ...step, now };
  }

  function propose({ reason, ops, confidence, rests_on }: Suggested): string {
    const id = newId();
    const { seq: base_seq } = board;
    const op: Op = {
      type: "propose",
      id,
      base_seq,
      ops,
      reason,
      publish_case: null,
      confidence,
      rests_on,
    };
    run([{ op, from: null }], assistant(me));
    return id;
  }
  /** It reads what changed since, and stands by what it suggested. */
  function readAgain() {
    const proposals = { ...board.proposals };
    for (const [id, proposal] of Object.entries(proposals)) {
      if (proposal?.status !== "pending" || proposal.actor.type !== "agent") continue;
      const now = { ...proposal, base_seq: board.seq };
      if (!isStale(board, now)) proposals[id] = now;
    }
    board = { ...board, proposals };
  }
  function planToReconcile({ files: names, run: added, ...found }: NewRun): Plan {
    const check = {
      says: "Checking every card against the new data",
      onDone: () => {
        readAgain();
        const { decisions, ideas } = found.suggest(board);
        const proposals = decisions.map(propose);
        brought = [...proposals, ...ideas.map(propose)];
        if (reconciled) reconciled = { ...reconciled, proposals };
      },
    };
    // It was stopped before it looked at the cards.
    if (reconciled) return { steps: [check], end: () => "" };
    return {
      steps: [
        { says: `Reading ${names.length} files`, alone: true },
        { says: `Looking for problems in ${added.name}`, alone: true },
        {
          says: `Comparing with the other ${campaign.runs.length} runs`,
          alone: true,
          onDone: () => {
            const { ops, facts } = found.measure(board);
            runs = [...campaign.runs, added];
            measured = run(
              ops.map((op) => ({ op, from: null })),
              DETECTOR,
            ).done;
            reconciled = { facts, proposals: [] };
          },
        },
        check,
      ],
      end: () => "",
    };
  }
  const agent = makeAgent(me, newId, (question) =>
    question.kind === "reconcile" && next ? planToReconcile(next) : planToReadAndSay(question),
  );
  /** What it found is also said where the card is discussed. */
  function planToReadAndSay(question: Question): Plan {
    const plan = planToRead(look, question);
    return {
      ...plan,
      end: () => {
        const body = plan.end();
        if (question.card) sayOn(question.card, body, assistant(me));
        return body;
      },
    };
  }
  function sayOn(card: string, body: string, by: Actor) {
    const target = { type: "node" as const, id: card };
    said.push({ id: newId(), target, actor: by, at: Date.now(), body });
  }
  const work = (): Work => ({
    connected: agent.connected(),
    listening: agent.connected(),
    last_call: null,
    jobs: agent.jobs(),
    at: Date.now(),
    seq: board.seq,
    news: next && !reconciled ? [next.run] : [],
    reconciled,
  });

  /** Only what is still open, and nothing that a person said. */
  function guessesFor(id: string): Op[] {
    const node = board.nodes[id];
    if (node?.content.kind.type !== "evidence") return [];
    const guess = guesses[id];
    const ops: Op[] = [];
    if (!node.content.body) {
      ops.push({ type: "edit_node", id, title: null, body: guess?.body ?? NOT_READ });
    }
    const link = Object.values(board.links).find((one) => one?.from === id);
    if (link) {
      const open = link.content.kind !== "answers" && link.content.side_by.type === "open";
      const side = guess?.card === link.to ? guess.side : "neither";
      if (open) ops.push({ type: "set_side", id: link.id, side });
    }
    return ops;
  }

  function takeBack(from: Done[], to: Done[], type: "undo" | "redo"): Undone {
    const done = from.at(-1);
    if (!done) return { refused: "nothing" };
    if (hidesPublic(done, board)) return { refused: "public" };
    from.pop();
    // The one before it can still be taken back.
    if (isOvertaken(done, board)) return { refused: "changed" };
    const { was, now, changed } = giveAllBack(done, type);
    to.push({ batch: now.batch, was, now: board, decided: done.decided });
    return { campaign: look(), changed };
  }

  function giveAllBack(done: Done, type: "undo" | "redo") {
    const was = board;
    const { nodes, links, problems } = {
      nodes: { was: done.was.nodes, now: done.now.nodes, today: board.nodes },
      links: { was: done.was.links, now: done.now.links, today: board.links },
      problems: { was: done.was.problems, now: done.now.problems, today: board.problems },
    };
    const batch = newId();
    const entry = record({ type: "restore" }, batch, { type, of: done.batch });
    board = {
      ...board,
      seq: entry.seq,
      nodes: giveBack(nodes, ["content", "verified", "content_seq", "home"]),
      links: giveBack(links, ["content", "verified", "content_seq"]),
      problems: giveBack(problems, ["name", "verified", "content_seq", "place"]),
      proposals: giveBackProposals(done, board),
    };
    records.push(entry);
    const changed = changedIds(was, board);
    restored.set(entry.seq, { changed, came: changed.filter((id) => !was.nodes[id]) });
    return { was, now: { batch }, changed };
  }

  return {
    load: () => later(look),
    change: (ops) =>
      later(() => {
        // A yes has its own action, which also makes the changes.
        if (ops.some((op) => op.type === "decide_proposal" && op.accepted)) {
          throw new Error("not_allowed");
        }
        const { done, kept } = run(
          ops.map((op) => ({ op, from: null })),
          actor,
        );
        if (kept || done.decided.length > 0) keep(done);
        return look();
      }),
    accept: (ids) =>
      later(() => {
        const entries = ids.flatMap((id): Entry[] => {
          const proposal = board.proposals[id];
          if (proposal?.status !== "pending") throw new Error("already_decided_proposal");
          if (!asksInFull(proposal)) throw new Error("incomplete_publish_request");
          if (isStale(board, proposal)) throw new Error("stale");
          const decision: Op = { type: "decide_proposal", id, accepted: true };
          return [...proposal.ops, decision].map((op) => ({ op, from: id }));
        });
        const { done, kept } = run(entries, actor);
        if (kept) keep(done);
        return look();
      }),
    work: () => later(work),
    ask: (question) =>
      later(() => {
        const { card, kind, prompt } = question;
        if (kind === "reconcile" && (!next || brought.length > 0)) return work();
        if (kind === "ask" && card) sayOn(card, prompt, actor);
        agent.ask(question);
        return work();
      }),
    stop: (request) =>
      later(() => {
        agent.stop(request);
        return work();
      }),
    connect: (connected) =>
      later(() => {
        agent.connect(connected);
        return work();
      }),
    takeBackReconcile: () =>
      later((): Undone => {
        const old = new Set(brought);
        const about = ({ decided }: Done) => decided.some((id) => old.has(id));
        const all = [...(measured ? [measured] : []), ...undos.filter(about)];
        if (all.length === 0) return { refused: "nothing" };
        if (all.some((done) => hidesPublic(done, board))) return { refused: "public" };
        for (const { request } of agent.jobs()) {
          if (request.kind === "reconcile") agent.stop(request.id);
        }
        const was = board;
        for (const done of all.toReversed()) giveAllBack(done, "undo");
        const left = undos.filter((done) => !about(done));
        undos.splice(0, undos.length, ...left);
        redos.length = 0;
        // Neither a yes nor a no.
        const left_open = brought.filter((id) => board.proposals[id]?.status === "pending");
        run(
          left_open.map((id) => ({ op: { type: "withdraw_proposal", id }, from: null })),
          { ...DETECTOR, started_by: me },
        );
        runs = campaign.runs;
        measured = null;
        reconciled = null;
        brought = [];
        return { campaign: look(), changed: changedIds(was, board) };
      }),
    undo: () => later(() => takeBack(undos, redos, "undo")),
    redo: () => later(() => takeBack(redos, undos, "redo")),
    read: (id) =>
      later(() => {
        const kind = board.nodes[id]?.content.kind;
        if (kind?.type !== "evidence") return { type: "missing" };
        const { content } = kind;
        if (content.type === "text") return content;
        if (content.type === "file") {
          const src = pictures.get(content.file);
          return src ? { type: "picture", src } : { type: "missing" };
        }
        const { source } = content;
        if (source.type !== "file") return { type: "missing" };
        const file = files[source.file];
        if (file !== undefined) return readDrawing(content.kind, source, file);
        // A made-up file is only as long as what is drawn.
        const start = new Date(2026, 8, 11, 14, 23).getTime();
        const whole = { ...source, lines: [] };
        return readDrawing(content.kind, whole, sampleFile(content.kind, id, start));
      }),
    // No made-up run has metrics.
    curves: async () => Promise.resolve([]),
    elements: async () => Promise.resolve([]),
    curve: async () => Promise.resolve({ type: "missing" }),
    upload: async (file) => {
      const id = newId();
      if (file.type.startsWith("image/")) pictures.set(id, file);
      else files[id] = (await file.text()).trimEnd();
      return id;
    },
    fillIn: async (id) => {
      await new Promise((done) => {
        setTimeout(done, READING);
      });
      const filled = guessesFor(id).map((op) => ({ op, from: null }));
      if (filled.length > 0) keepFill(run(filled, assistant(me)).done);
      const on = Object.values(board.links).find((link) => link?.from === id)?.to;
      const fits = guesses[id]?.card;
      return { campaign: look(), better: fits && fits !== on ? fits : null };
    },
    talk: (card) => later(() => said.filter(({ target }) => target.id === card)),
    say: (card, body) =>
      later(() => {
        sayOn(card, body, actor);
        return said.filter((message) => message.target.id === card);
      }),
    history: (card) =>
      later(() =>
        historyOf(
          records.filter(({ op, seq }) => {
            // A yes is seen in what it changed.
            const ends =
              (op.type === "decide_proposal" && !op.accepted) || op.type === "withdraw_proposal";
            const ended = ends && board.proposals[op.id];
            if (ended) return ended.ops.some((one) => touches(one, card));
            return touches(op, card) || restored.get(seq)?.changed.includes(card);
          }),
          board,
          ({ seq }) => restored.get(seq)?.came.includes(card) ?? false,
        ),
      ),
  };
}
