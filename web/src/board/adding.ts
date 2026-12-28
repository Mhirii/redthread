/* Which changes a form about a file leads to, and which files are loose. */
import type { CampaignBoard } from "../api/board";
import type { EvidenceContent } from "../generated/board/EvidenceContent";
import type { LinkKind } from "../generated/board/LinkKind";
import type { NodeKind } from "../generated/board/NodeKind";
import type { ObservedTime } from "../generated/board/ObservedTime";
import type { Board } from "../generated/board/Board";
import type { Op } from "../generated/board/Op";
import type { Side } from "../generated/board/Side";
import type { TimeWindow } from "../generated/board/TimeWindow";
import type { Stroke } from "../generated/board/Stroke";
import type { FileLook } from "./detail";
import { equal } from "./equal";
import { newId } from "./ids";
import { joins, seesLink } from "./links";

const MINUTE = 60_000;

const KINDS = {
  for: "supports",
  against: "contradicts",
  neither: "about",
} as const satisfies Record<Side, LinkKind>;

/** Null: nobody said it. The AI decides, where it reads files. */
export type ChosenSide = Side | null;

export type FileForm = {
  /** Null: none yet. The AI looks for one, where it reads files. */
  card: string | null;
  side: ChosenSide;
  body: string;
  time: ObservedTime | null;
  strokes: Stroke[];
};

/** Whether a file can lie under this kind of card. */
export const takesFiles = (kind: NodeKind["type"]) => joins("about", "evidence", kind);
export const takesSide = (kind: NodeKind["type"], side: Side) =>
  joins(KINDS[side], "evidence", kind);

export const isFile = ({ board }: CampaignBoard, id: string) =>
  board.nodes[id]?.content.kind.type === "evidence";

function linkTo({ board }: CampaignBoard, file: string, form: FileForm): Op[] {
  const { card, side, body } = form;
  const kind = card ? board.nodes[card]?.content.kind : undefined;
  if (!card || !kind) return [];
  const answers = kind.type === "open_question";
  const link: Op = {
    type: "add_link",
    id: newId(),
    from: file,
    to: card,
    level: "internal",
    content: {
      kind: answers ? "answers" : KINDS[side ?? "neither"],
      rationale: "",
      rationale_by: { type: "open" },
      side_by: { type: side === null && !answers ? "open" : "person" },
    },
  };
  return [link, ...answerOps(board, card, body)];
}

/** What a file on a question says is its answer, unless it has one. */
function answerOps(board: Board, card: string | undefined, text: string): Op[] {
  const kind = card ? board.nodes[card]?.content.kind : undefined;
  if (!card || kind?.type !== "open_question" || kind.answer || !text) return [];
  return [{ type: "answer_question", id: card, text }];
}

/** The one that a card is about. */
export function runOf({ board }: CampaignBoard, card: string | null): string | null {
  const kind = card ? board.nodes[card]?.content.kind : undefined;
  if (kind?.type === "symptom") return kind.run;
  if (kind?.type === "hypothesis" || kind?.type === "root_cause") return kind.runs[0] ?? null;
  return null;
}

const AROUND = 5 * MINUTE;

/** The time that a new curve under a card shows. Null: the whole run. `moment` is when the first
 *  symptom around the card started. */
export function timeAround(
  { board }: CampaignBoard,
  card: string,
  moment: number | null,
): TimeWindow | null {
  const kind = board.nodes[card]?.content.kind;
  const own = kind?.type === "symptom" ? kind.time?.window : null;
  const time = own ?? (moment === null ? null : { start: moment, end: moment });
  return time && { start: time.start - AROUND, end: time.end + AROUND };
}

/** `run` is only given when it isn't the one of the card. */
type New = { id: string; name: string; content: EvidenceContent; run?: string };

/** A file that isn't on the board yet. */
export function addOps(
  campaign: CampaignBoard,
  { id, name, content, run }: New,
  form: FileForm,
): Op[] {
  const { body, time, strokes, card } = form;
  const add: Op = {
    type: "add_node",
    id,
    home: null,
    level: null,
    content: {
      title: name,
      body,
      kind: {
        type: "evidence",
        run: run ?? runOf(campaign, card),
        time,
        content,
        strokes,
        body_by: { type: body ? "person" : "open" },
      },
      by_person: [],
    },
  };
  return [add, ...linkTo(campaign, id, form)];
}

/** Only what is different, because only that is then the person's. */
export function changeOps(
  campaign: CampaignBoard,
  id: string,
  file: FileLook | null,
  form: FileForm,
): Op[] {
  const content = campaign.board.nodes[id]?.content;
  if (content?.kind.type !== "evidence") return [];
  const { kind } = content;
  const { body, side, time, strokes } = form;
  const ops: Op[] = [];
  if (body !== content.body) ops.push({ type: "edit_node", id, title: null, body });
  if (!equal(time, kind.time)) ops.push({ type: "set_time", id, time });
  if (!equal(strokes, kind.strokes)) {
    ops.push({ type: "set_evidence", id, run: kind.run, content: kind.content, strokes });
  }
  if (!file) return [...ops, ...linkTo(campaign, id, form)];
  if (body !== content.body) ops.push(...answerOps(campaign.board, cardOf(campaign, file), body));
  if (side && side !== (file.side ?? "neither")) {
    ops.push({ type: "set_side", id: file.link, side });
  }
  return ops;
}

const cardOf = ({ board }: CampaignBoard, file: FileLook) => board.links[file.link]?.to;

/** Saves what was guessed as it is, which makes it the person's. */
export function rightOps(campaign: CampaignBoard, file: FileLook): Op[] {
  const { id, link, body, side, time, guessed } = file;
  const ops: Op[] = [];
  if (guessed.includes("body")) {
    ops.push({ type: "edit_node", id, title: null, body });
    ops.push(...answerOps(campaign.board, cardOf(campaign, file), body));
  }
  if (guessed.includes("side")) ops.push({ type: "set_side", id: link, side: side ?? "neither" });
  if (guessed.includes("time") && time) {
    ops.push({ type: "set_time", id, time: { ...time, source: "human" } });
  }
  return ops;
}

/** Takes a file from one card to another. What it says there is for the AI to look at again. */
export function moveFileOps(campaign: CampaignBoard, id: string, card: string): Op[] {
  const content = campaign.board.nodes[id]?.content;
  if (content?.kind.type !== "evidence") return [];
  const { time, strokes } = content.kind;
  const links = Object.values(campaign.board.links).filter((link) => link?.from === id);
  return [
    ...links.flatMap((link) => (link ? [{ type: "remove_link", id: link.id } as const] : [])),
    // Not an answer: nobody said that it is one.
    ...linkTo(campaign, id, { card, side: null, body: "", time, strokes }),
  ];
}

export type LooseFile = {
  id: string;
  name: string;
  time: ObservedTime | null;
  /** The card it may belong to. */
  maybe: { id: string; name: string } | null;
};

/** Evidence that nobody connected to anything, from the newest. */
export function looseFiles({ board, me, maybe }: CampaignBoard): LooseFile[] {
  const used = new Set(
    Object.values(board.links).flatMap((link) =>
      link && seesLink(board, me, link) ? [link.from, link.to] : [],
    ),
  );
  return Object.values(board.nodes)
    .flatMap((node) => (node && !used.has(node.id) ? [node] : []))
    .toSorted((a, b) => b.added.seq - a.added.seq)
    .flatMap(({ id, content }) => {
      if (content.kind.type !== "evidence") return [];
      const card = board.nodes[maybe[id] ?? ""];
      const name = card?.content.title || card?.content.body;
      return [
        {
          id,
          name: content.title,
          time: content.kind.time,
          maybe: card && name ? { id: card.id, name } : null,
        },
      ];
    });
}

/** The day that a time of a file on this card is about. */
function dayOf(campaign: CampaignBoard, card: string | null, known: ObservedTime | null): Date {
  if (known) return new Date(known.window.start);
  const run = campaign.runs.find(({ id }) => id === runOf(campaign, card));
  return run ? new Date(run.created_at) : new Date();
}

/** Undefined when it can't be read. */
export function typedTime(
  typed: string,
  about: { campaign: CampaignBoard; card: string | null; known: ObservedTime | null },
): ObservedTime | null | undefined {
  if (!typed.trim()) return null;
  const [, hour, minute] = (/^(\d{1,2})[:.h](\d\d)$/.exec(typed.trim()) ?? []).map(Number);
  if (hour === undefined || minute === undefined || hour > 23 || minute > 59) return undefined;
  const day = dayOf(about.campaign, about.card, about.known);
  const start = new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour, minute).getTime();
  return { window: { start, end: start + MINUTE }, source: "human" };
}
