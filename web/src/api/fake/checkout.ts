/* The made-up "Checkout Q3" board of the design, built with the same changes as a real one. */
import { apply } from "../../board/apply";
import { joins, type Kind } from "../../board/links";
import type { Actor } from "../../generated/board/Actor";
import type { Amount } from "../../generated/board/Amount";
import type { BeforeAfter } from "../../generated/board/BeforeAfter";
import type { Board } from "../../generated/board/Board";
import type { DrawingKind } from "../../generated/board/DrawingKind";
import type { LinkKind } from "../../generated/board/LinkKind";
import type { NodeContent } from "../../generated/board/NodeContent";
import type { NodeKind } from "../../generated/board/NodeKind";
import type { ObservedTime } from "../../generated/board/ObservedTime";
import type { Message } from "../../generated/board/Message";
import type { Op } from "../../generated/board/Op";
import type { PhaseKind } from "../../generated/board/PhaseKind";
import type { OpRecord } from "../../generated/board/OpRecord";
import type { Side } from "../../generated/board/Side";
import type { Run } from "../../generated/Run";
import story from "./checkout.json";
import { type Curve, curveFile } from "./files";
import { DEMO_MODEL, idOf } from "./ids";
import type { Guess, Start } from "./memory";
import { stress2 } from "./stress2";

type StoryFile = {
  kind: DrawingKind;
  title: string;
  body: string;
  side: Side;
  /** What the file says, or the shape of its curve. */
  lines?: string[];
  curve?: Curve;
  /** The numbers of the lines in red. */
  red?: number[];
  /** The AI wrote it, and nobody has checked it. */
  guessed?: boolean;
  /** Someone drew around where it jumps. */
  circle?: boolean;
};
/** What someone has read again since. One recommendation is still missing. */
const CHECKED = new Set(
  ["a6", "a10", "a11", "c1", "c3", "c5", "c6"].concat(["f1", "f3", "f4", "d1", "d3", "d4", "d5"]),
);

type StoryCard = {
  id: string;
  kind: Exclude<Kind, "evidence">;
  title: string;
  body: string;
  /** Nobody named: a person. */
  by?: "ai" | "algorithm";
  state?: "confirmed" | "ruled_out" | "suggested";
  /** By their place in the list of runs. */
  runs?: number[];
  at?: string;
  measured?: { metric: string; value: Amount; limit: Amount | null; perRun: Amount[] };
  failed?: { name: string; samples: number }[];
  affected?: string[];
  phase?: { kind: PhaseKind; from: string; to: string };
  values?: BeforeAfter[];
  effort?: string;
  wouldSettle?: string;
  reason?: string;
  linked?: string[];
  files?: StoryFile[];
  filesBy?: "lena";
  talk?: { who: "me" | "lena" | "ai"; body: string }[];
  private?: boolean;
};
type LooseStory = StoryFile & { card: string; time?: { at: string; day: number } };
type Story = {
  loose: LooseStory[];
  runs: { name: string; day: number; kind: Run["kind"] }[];
  problems: { name: string; cards: StoryCard[] }[];
};

const ME = idOf(1);
const PROJECT = idOf(2);
const CAMPAIGN = idOf(3);
const MINUTE = 60_000;

const person: Actor = { type: "person", user: ME };
const LENA = idOf(4);
const lena: Actor = { type: "person", user: LENA };
const assistant: Actor = {
  type: "agent",
  name: "assistant",
  model: DEMO_MODEL,
  on_behalf_of: ME,
};
const detector: Actor = { type: "algorithm", name: "sla", version: "1", started_by: null };

const PERSON = { type: "person" } as const;

const SIDES: Record<Side, LinkKind> = { for: "supports", against: "contradicts", neither: "about" };

/** The link that fits between two cards, and which one it starts from. */
function linkBetween(a: StoryCard, b: StoryCard): [LinkKind, StoryCard, StoryCard] | null {
  // Two symptoms of the same run have no link between them.
  for (const kind of ["causes", "fixes", "affects", "needs"] as const) {
    if (joins(kind, a.kind, b.kind)) return [kind, a, b];
    if (joins(kind, b.kind, a.kind)) return [kind, b, a];
  }
  return null;
}

/** Numbers everything in the order it comes. */
function counter(first: number) {
  let last = first;
  return () => {
    last += 1;
    return idOf(last);
  };
}

/** Around the corner of a curve that jumps, in tenths of the drawing. */
const CIRCLE = Array.from({ length: 25 }, (_, step) => {
  const turn = (step / 22) * 2 * Math.PI - 2;
  const wobble = 1 + step / 180;
  return {
    x: Math.round(1580 + Math.cos(turn) * 200 * wobble),
    y: Math.round(330 + Math.sin(turn) * 130 * wobble),
  };
});

// oxlint-disable-next-line typescript/no-unsafe-type-assertion -- the file is ours, and TypeScript only sees strings in it
const wholeStory = story as unknown as Story;
const FIRST_ID = 1000;
/** Away from the others, which are counted. */
const DENIED = 900;

/** What the cards of the story are called on the board, always the same. */
export function storyCards() {
  const newId = counter(FIRST_ID);
  return new Map(
    wholeStory.problems
      .flatMap(({ cards }) => cards)
      .map(({ id, title, body }) => [id, { id: newId(), title, body }]),
  );
}

export function checkoutStart(): Start {
  const { runs: storyRuns, problems, loose } = wholeStory;
  const newId = counter(FIRST_ID);
  const runs: Run[] = storyRuns.map(({ name, kind, day }, index) => ({
    id: idOf(100 + index),
    campaign: CAMPAIGN,
    number: index + 1,
    name,
    kind,
    created_at: new Date(2026, 8, day, 9).toISOString(),
  }));
  const runId = (index: number) => runs[index]?.id ?? idOf(100);
  const all = problems.flatMap(({ cards }) => cards);
  const ids = new Map(all.map((card) => [card.id, newId()]));
  const idFor = (card: StoryCard) => ids.get(card.id) ?? newId();

  let board: Board = { seq: 0, problems: {}, nodes: {}, links: {}, paragraphs: {}, proposals: {} };
  const batch = newId();
  const log: OpRecord[] = [];
  const files: Record<string, string> = {};
  const talk: Message[] = [];
  const change = (op: Op, actor: Actor, from_proposal: string | null = null) => {
    const seq = board.seq + 1;
    const at = new Date(2026, 8, 21, 9).getTime() + seq * MINUTE;
    const batch_kind = { type: "change" as const };
    const who = { campaign: CAMPAIGN, at, actor, batch, batch_kind, from_proposal };
    const record: OpRecord = { format: 4, seq, op, ...who };
    log.push(record);
    board = apply(board, record) ?? board;
  };

  /** A time of the day on which its run was. */
  function timeIn({ runs: seen }: StoryCard, at: string | undefined): number | null {
    const day = storyRuns[seen?.at(0) ?? -1]?.day;
    if (at === undefined || day === undefined) return null;
    const [hour, minute] = at.split(":").map(Number);
    return new Date(2026, 8, day, hour, minute).getTime();
  }

  function timeOf(card: StoryCard): ObservedTime | null {
    const start = timeIn(card, card.at);
    if (start === null) return null;
    return { window: { start, end: start + 5 * MINUTE }, source: "data" };
  }

  function kindOf(card: StoryCard): NodeKind {
    const seen = (card.runs ?? []).map(runId);
    switch (card.kind) {
      case "symptom": {
        const { measured } = card;
        const consequences = (card.failed ?? []).map(({ name, samples }) => ({
          element: newId(),
          name,
          failed_samples: samples,
          via: [],
        }));
        const { phase, affected } = card;
        const [start, end] = [timeIn(card, phase?.from), timeIn(card, phase?.to)];
        const isTimed = phase && start !== null && end !== null;
        const per_run = (measured?.perRun ?? []).map((amount, index): [string, Amount] => [
          runId(index),
          amount,
        ]);
        return {
          type: "symptom",
          // In two runs it is the last one that shows it.
          run: seen.at(0) ?? runId(0),
          time: timeOf(card),
          measured: measured
            ? { metric: measured.metric, value: measured.value, limit: measured.limit, per_run }
            : null,
          consequences,
          ...(affected ? { affected } : {}),
          ...(isTimed ? { phases: [{ kind: phase.kind, window: { start, end } }] } : {}),
        };
      }
      case "hypothesis":
        return {
          type: "hypothesis",
          runs: seen,
          status: { type: "open" },
          would_settle: card.wouldSettle ?? "",
          left_out: null,
        };
      case "root_cause":
        return { type: "root_cause", runs: seen, confirmed: null, left_out: null };
      case "recommendation":
        return {
          type: "recommendation",
          status: "open",
          effort: card.effort ?? "",
          values: card.values ?? [],
        };
      case "change": {
        const after = card.runs?.at(0) ?? 0;
        const before = after > 0 ? runId(after - 1) : null;
        return { type: "change", after: runId(after), before, values: card.values ?? [] };
      }
      case "open_question":
        return { type: "open_question", impact: 50, answer: null };
      default:
        return { type: "note" };
    }
  }

  const contentOf = (card: StoryCard): NodeContent => ({
    title: card.title,
    body: card.body,
    kind: kindOf(card),
    by_person: [],
  });

  const open = { type: "open" } as const;
  function linkOp(kind: LinkKind, from: string, to: string): Op {
    const content = { kind, rationale: "", rationale_by: open, side_by: open };
    return { type: "add_link", id: newId(), from, to, level: "internal", content };
  }

  /** What a suggested card would be linked to. */
  function linksWith(card: StoryCard): Op[] {
    const others = all.filter(
      (other) =>
        other.state !== "suggested" &&
        (card.linked?.includes(other.id) || other.linked?.includes(card.id)),
    );
    return others.flatMap((other) => {
      const link = linkBetween(card, other);
      return link ? [linkOp(link[0], idFor(link[1]), idFor(link[2]))] : [];
    });
  }

  /** What an AI had read is on the board already. */
  const restsOn = (card: StoryCard) =>
    all.flatMap((other) => {
      const id = idFor(other);
      const linked = card.linked?.includes(other.id) || other.linked?.includes(card.id);
      return linked && board.nodes[id] ? [id] : [];
    });

  function add(card: StoryCard, problem: string) {
    const id = idFor(card);
    const home = { problem, place: null };
    const level = card.private ? "private" : "internal";
    const op: Op = { type: "add_node", id, home, level, content: contentOf(card) };
    if (card.by !== "ai") {
      change(op, card.by === "algorithm" ? detector : person);
      return;
    }
    // Whatever an AI finds is a suggestion first.
    const suggestion = newId();
    const { reason = "" } = card;
    const { seq: base_seq } = board;
    const ops = [op, ...(card.state === "suggested" ? linksWith(card) : [])];
    change(
      {
        type: "propose",
        id: suggestion,
        base_seq,
        ops,
        reason,
        publish_case: null,
        confidence: card.files ? "high" : "medium",
        rests_on: restsOn(card),
      },
      assistant,
    );
    if (card.state === "suggested") return;
    change(
      {
        type: "decide_proposal",
        id: suggestion,
        accepted: true,
        position: board.seq + 1,
      },
      person,
    );
    change(op, person, suggestion);
  }

  /** The curve of a file starts ten minutes before it matters. */
  function put(told: StoryFile, start: number, by: Actor, time: ObservedTime | null = null) {
    const { kind, title, lines, curve, red, circle, guessed } = told;
    const id = newId();
    const file = newId();
    files[file] = curve ? curveFile(title, curve, start - 10 * MINUTE) : (lines ?? []).join("\n");
    // Nobody wrote what a loose file shows.
    const body = "card" in told ? "" : told.body;
    const written = guessed ? ({ type: "ai", agent: "assistant" } as const) : PERSON;
    const content: NodeContent = {
      title,
      body,
      kind: {
        type: "evidence",
        run: null,
        time,
        content: {
          type: "drawing",
          kind,
          source: {
            type: "file",
            file,
            lines: [],
            columns: [],
            window: null,
            highlight: (red ?? []).map((line) => ({ first: line, last: line })),
          },
        },
        strokes: circle ? [CIRCLE] : [],
        body_by: body ? written : open,
      },
      by_person: [],
    };
    change({ type: "add_node", id, home: null, level: null, content }, by);
    return id;
  }

  function addFiles(card: StoryCard) {
    const by = card.filesBy === "lena" ? lena : person;
    const day = storyRuns[card.runs?.at(0) ?? 3]?.day;
    const start = timeOf(card)?.window.start ?? new Date(2026, 8, day, 14, 31).getTime();
    for (const file of card.files ?? []) {
      const id = put(file, start, by);
      change(linkOp(SIDES[file.side], id, idFor(card)), by);
    }
  }

  function discuss(card: StoryCard) {
    const actors = { me: person, lena, ai: assistant };
    for (const [index, { who, body }] of (card.talk ?? []).entries()) {
      const target = { type: "node" as const, id: idFor(card) };
      const at = new Date(2026, 8, 22, 14, 2 + index * 9).getTime();
      talk.push({ id: newId(), target, actor: actors[who], at, body });
    }
  }

  function decide(card: StoryCard) {
    const id = idFor(card);
    if (card.state === "ruled_out") {
      const verdict = { type: "ruled_out" as const, reason: card.body };
      change({ type: "set_hypothesis", id, verdict }, person);
    } else if (card.state === "confirmed" && card.kind === "root_cause") {
      change({ type: "set_cause", id, confirmed: true }, person);
    } else if (card.state === "confirmed") {
      change({ type: "set_hypothesis", id, verdict: { type: "confirmed" } }, person);
    }
    if (CHECKED.has(card.id)) change({ type: "verify", item: { type: "node", id } }, person);
  }

  for (const { name, cards } of problems) {
    const id = newId();
    change({ type: "add_problem", id, name, place: null }, person);
    for (const card of cards) add(card, id);
  }
  const onBoard = all.filter((card) => card.state !== "suggested");
  for (const card of onBoard) {
    addFiles(card);
    discuss(card);
    decide(card);
  }
  const byName = new Map(onBoard.map((card) => [card.id, card]));
  const linked = new Set<string>();
  for (const card of onBoard) {
    for (const other of (card.linked ?? []).flatMap((name) => byName.get(name) ?? [])) {
      const link = linkBetween(card, other);
      if (!link) continue;
      const [kind, from, to] = link;
      const pair = `${from.id} ${to.id}`;
      if (linked.has(pair)) continue;
      linked.add(pair);
      change(linkOp(kind, idFor(from), idFor(to)), person);
    }
  }
  const cause = all.find(({ id }) => id === "a10");
  if (cause) {
    const item = { type: "node" as const, id: idFor(cause) };
    const reason =
      "It explains why checkout is slow, and it is proven. Without it, the client only sees the symptom.";
    const publish_case = {
      impact:
        "Our side will look responsible. The index was dropped in July, and nobody noticed for two months.",
      if_hidden:
        "The report says that checkout is slow, but not why. The client may look for the reason in their own network.",
    };
    const { seq: base_seq } = board;
    const ops: Op[] = [{ type: "publish", item }];
    change(
      {
        type: "propose",
        id: newId(),
        base_seq,
        ops,
        reason,
        publish_case,
        confidence: "high",
        rests_on: restsOn(cause),
      },
      assistant,
    );
  }
  const looseIds = new Map<string, string>();
  const guesses: Record<string, Guess> = {};
  for (const file of loose) {
    const card = byName.get(file.card);
    if (!card) continue;
    const [hour, minute] = (file.time?.at ?? "14:30").split(":").map(Number);
    const start = new Date(2026, 8, file.time?.day ?? 11, hour, minute).getTime();
    const time = file.time
      ? ({ window: { start, end: start + MINUTE }, source: "ai" } as const)
      : null;
    const id = put(file, start, person, time);
    looseIds.set(file.title, id);
    guesses[id] = { card: idFor(card), side: file.side, body: file.body };
  }
  const locks = byName.get("a9");
  if (locks) {
    // One that someone said no to, and why.
    const id = idOf(DENIED);
    const verdict = { type: "confirmed" as const };
    change(
      {
        type: "propose",
        id,
        base_seq: board.seq,
        ops: [{ type: "set_hypothesis", id: idFor(locks), verdict }],
        reason: "The longest lock wait falls into the same minute as the climb.",
        publish_case: null,
        confidence: "low",
        rests_on: restsOn(locks),
      },
      assistant,
    );
    const why = "310 ms of waiting can't explain two seconds.";
    change({ type: "decide_proposal", id, accepted: false, why, position: board.seq + 1 }, person);
  }
  return {
    campaign: {
      project: {
        id: PROJECT,
        name: "Checkout Q3",
        role: "edit",
        workspace: null,
        campaigns: 1,
        last_run: null,
      },
      runs,
      board,
      causes: null,
      me: ME,
      people: { [LENA]: "Lena" },
      maybe: Object.fromEntries(Object.entries(guesses).map(([id, { card }]) => [id, card])),
      canUndo: false,
      canRedo: false,
    },
    files,
    talk,
    log,
    guesses,
    next: stress2({
      campaign: CAMPAIGN,
      runs: runs.length,
      idFor: (name) => ids.get(name) ?? looseIds.get(name) ?? "",
    }),
  };
}

/** Only the board. */
export const checkout = () => checkoutStart().campaign;
