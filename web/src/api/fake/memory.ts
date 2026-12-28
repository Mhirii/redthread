/* A board in memory that takes changes, and takes them back. */
import { apply } from "../../board/apply";
import { refuseLink } from "../../board/links";
import type { Actor } from "../../generated/board/Actor";
import type { BatchKind } from "../../generated/board/BatchKind";
import type { Board } from "../../generated/board/Board";
import type { ItemId } from "../../generated/board/ItemId";
import type { Message } from "../../generated/board/Message";
import type { Op } from "../../generated/board/Op";
import type { OpRecord } from "../../generated/board/OpRecord";
import type { Side } from "../../generated/board/Side";
import type { Visibility } from "../../generated/board/Visibility";
import type { BoardApi, CampaignBoard, Undone } from "../board";
import { readDrawing, sampleFile } from "./files";
import { idOf } from "./ids";

export type Guess = { card: string; side: Side; body: string };

export type Start = {
  campaign: CampaignBoard;
  /** What is in each file. */
  files?: Record<string, string>;
  talk?: Message[];
  /** What the AI makes of a file. */
  guesses?: Record<string, Guess>;
  log?: OpRecord[];
};

/** Reading takes a moment, and pretends to. */
const READING = 1600;
const assistant = (user: string): Actor => ({
  type: "agent",
  name: "assistant",
  on_behalf_of: user,
});
/** This backend has no AI, so it says so. */
const NOT_READ = "The demo doesn't read your own files. The AI would describe it here.";

/** What a batch turned into what. */
type Done = { batch: string; was: Board; now: Board };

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
    else if (!after || !current) {
      // Undo never makes anything public.
      const hidden = isPublic(before.visibility);
      result.set(id, hidden ? { ...before, visibility: { level: "internal" } } : before);
    } else {
      const back = { ...current };
      for (const part of parts) if (before[part] !== after[part]) back[part] = before[part];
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
  if (op.type !== "add_node") return;
  const { kind } = op.content;
  const seen = kind.type === "hypothesis" || kind.type === "root_cause";
  if (seen && kind.runs.length === 0) throw new Error("no_run");
}

const later = <T>(work: () => T): Promise<T> => Promise.resolve().then(work);

export function inMemory(given: Start): BoardApi {
  const { campaign, talk = [], log = [], guesses = {} } = given;
  const files = { ...given.files };
  const pictures = new Map<string, string>();
  const { me } = campaign;
  const actor: Actor = { type: "person", user: me };
  const campaignId = campaign.runs[0]?.campaign ?? idOf(3);
  let { board } = campaign;
  const records = [...log];
  const said = [...talk];
  /** Which items an undo changed. */
  const restored = new Map<number, string[]>();
  const undos: Done[] = [];
  const redos: Done[] = [];
  let last = 5_000_000;
  const newId = () => {
    last += 1;
    return idOf(last);
  };

  const look = (): CampaignBoard => ({
    ...campaign,
    board,
    canUndo: undos.length > 0,
    canRedo: redos.length > 0,
  });
  const record = (op: Op, batch: string, batch_kind: BatchKind, by: Actor = actor): OpRecord => ({
    format: 1,
    campaign: campaignId,
    seq: board.seq + 1,
    at: Date.now(),
    actor: by,
    batch,
    batch_kind,
    from_proposal: null,
    op,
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
      proposals: done.was.proposals === done.now.proposals ? board.proposals : done.was.proposals,
    };
    records.push(entry);
    const changed = changedIds(was, board);
    restored.set(entry.seq, changed);
    to.push({ batch, was, now: board });
    return { campaign: look(), changed };
  }

  return {
    load: () => later(look),
    change: (ops) =>
      later(() => {
        const was = board;
        const batch = newId();
        let kept = false;
        const entries: OpRecord[] = [];
        try {
          for (const op of ops) {
            refuse(board, me, op);
            kept ||= !leavesNothing(board, op);
            const entry = record(op, batch, { type: "change" });
            board = apply(board, entry) ?? board;
            entries.push(entry);
          }
        } catch (error) {
          // All of it, or nothing.
          board = was;
          throw error;
        }
        records.push(...entries);
        if (kept) {
          undos.push({ batch, was, now: board });
          redos.length = 0;
        }
        return look();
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
    upload: async (file) => {
      const id = newId();
      if (file.type.startsWith("image/")) pictures.set(id, URL.createObjectURL(file));
      else files[id] = (await file.text()).trimEnd();
      return id;
    },
    fillIn: async (id) => {
      await new Promise((done) => {
        setTimeout(done, READING);
      });
      const batch = newId();
      for (const op of guessesFor(id)) {
        const entry = record(op, batch, { type: "change" }, assistant(me));
        board = apply(board, entry) ?? board;
        records.push(entry);
      }
      const on = Object.values(board.links).find((link) => link?.from === id)?.to;
      const fits = guesses[id]?.card;
      return { campaign: look(), better: fits && fits !== on ? fits : null };
    },
    talk: (card) => later(() => said.filter(({ target }) => target.id === card)),
    say: (card, body) =>
      later(() => {
        const target = { type: "node" as const, id: card };
        said.push({ id: newId(), target, actor, at: Date.now(), body });
        return said.filter((message) => message.target.id === card);
      }),
    history: (card) =>
      later(() =>
        records.filter(({ op, seq }) => touches(op, card) || restored.get(seq)?.includes(card)),
      ),
  };
}
