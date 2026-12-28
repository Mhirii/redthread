/* The same changes and the same links as in core, with core's answers. */
import { expect, test } from "vitest";

import { checkout } from "../api/fake/checkout";
import type { Board } from "../generated/board/Board";
import type { CausePair } from "../generated/board/CausePair";
import type { LinkKind } from "../generated/board/LinkKind";
import type { OpRecord } from "../generated/board/OpRecord";
import lines from "../generated/board-cases.jsonl?raw";
import threadLines from "../generated/thread-cases.jsonl?raw";
import { apply } from "./apply";
import { type LinkRefusal, refuseLink } from "./links";
import { linksOf } from "./threads";

type Items = "problems" | "nodes" | "links" | "paragraphs" | "proposals";
type Case =
  | { start: true }
  | { record: OpRecord; changed: Changed }
  | {
      link: {
        user: string;
        kind: LinkKind;
        from: string;
        to: string;
        answer: LinkRefusal | null;
      };
    };

const EMPTY: Board = { seq: 0, problems: {}, nodes: {}, links: {}, paragraphs: {}, proposals: {} };

type Changed = Partial<Record<Items, Record<string, unknown>>>;

/** What core says the board is after a change. */
function changedTo(board: Board, seq: number, changed: Changed) {
  const next: Record<string, unknown> = { ...board, seq };
  for (const [name, items] of Object.entries(changed)) {
    const all = Object.assign({}, next[name], items);
    next[name] = Object.fromEntries(Object.entries(all).filter(([, item]) => item !== null));
  }
  // oxlint-disable-next-line typescript/no-unsafe-type-assertion -- core wrote these from its own board
  return next as Board;
}

/** Every case, with the board it starts from. */
function* cases() {
  let board = EMPTY;
  for (const line of lines.trimEnd().split("\n")) {
    const one: Case = JSON.parse(line);
    if ("start" in one) board = EMPTY;
    else yield { one, board };
    if ("record" in one) board = changedTo(board, one.record.seq, one.changed);
  }
}

test("every change gives the board that core gives", () => {
  let changes = 0;
  for (const { one, board } of cases()) {
    if (!("record" in one)) continue;
    const { record, changed } = one;
    // An undo comes from the server.
    const undo = record.op.type === "restore";
    const expected = undo ? null : changedTo(board, record.seq, changed);
    expect({ op: record.op, board: apply(board, record) }).toEqual({
      op: record.op,
      board: expected,
    });
    changes += 1;
  }
  expect(changes).toBeGreaterThan(300);
});

test("every link is allowed or refused as in core", () => {
  let links = 0;
  for (const { one, board } of cases()) {
    if (!("link" in one)) continue;
    const { user, answer: _, ...link } = one.link;
    expect({ ...one.link, answer: refuseLink(board, user, link) }).toEqual(one.link);
    links += 1;
  }
  expect(links).toBeGreaterThan(1000);
});

type ThreadCase = {
  board: Board;
  me: string;
  /** Null when `me` is of the team. */
  causes: CausePair[] | null;
  threads: { cause: string; effect: string; step: number }[];
};

test("every board has the threads that it has in core", () => {
  const campaign = checkout();
  const found = { team: 0, client: 0 };
  for (const line of threadLines.trimEnd().split("\n")) {
    const { threads, ...one }: ThreadCase = JSON.parse(line);
    // Two private links can say the same.
    const drawn = new Set(
      linksOf({ ...campaign, ...one }).threads.map(
        ({ cause, effect, step }) => `${cause} ${effect} ${step}`,
      ),
    );
    expect([...drawn].toSorted()).toEqual(
      threads.map(({ cause, effect, step }) => `${cause} ${effect} ${step}`),
    );
    found[one.causes ? "client" : "team"] += threads.length;
  }
  expect(found.team).toBeGreaterThan(50);
  expect(found.client).toBeGreaterThan(30);
});
