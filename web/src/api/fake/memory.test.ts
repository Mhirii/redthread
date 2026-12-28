import { expect, test } from "vitest";

import { detailOf, filesOf } from "../../board/detail";
import { text } from "../../text/en";
import type { Board } from "../../generated/board/Board";
import type { Op } from "../../generated/board/Op";
import type { BoardApi, CampaignBoard } from "../board";
import { checkoutStart } from "./checkout";
import { readDrawing } from "./files";
import { incidents } from "./incidents";
import { inMemory } from "./memory";

/** The same numbers every time. */
function random(seed: number) {
  let state = seed;
  return (most: number) => {
    state = (state * 1_103_515_245 + 12_345) % 2 ** 31;
    return Math.floor((state / 2 ** 31) * most);
  };
}

const cardNamed = ({ board }: CampaignBoard, title: string) => {
  const node = Object.values(board.nodes).find((one) => one?.content.title === title);
  if (!node) throw new Error(title);
  return node.id;
};

/** What a person sees of it. The place in the log always moves on, and so does who once checked. */
const seen = ({ nodes, links, problems }: Board) =>
  JSON.parse(
    JSON.stringify({ nodes, links, problems }, (key, value: unknown) =>
      key === "was_checked" ? undefined : value,
    ),
  ) as unknown;

/** Something the panel can do to a card. */
function anyChange(campaign: CampaignBoard, next: (most: number) => number): Op[] {
  const nodes = Object.values(campaign.board.nodes).flatMap((node) =>
    node && node.content.kind.type !== "evidence" ? [node] : [],
  );
  // A few of them, so that changes meet.
  const node = nodes[next(8)];
  if (!node) return [];
  const { id, content } = node;
  const item = { type: "node", id } as const;
  const { type } = content.kind;
  const open = detailOf(campaign, id)?.blocked === "unchecked";
  const confirmed = next(2) === 0;
  const choices: Op[][] = [
    [{ type: "edit_node", id, title: `Title ${next(1000)}`, body: null }],
    [{ type: "edit_node", id, title: null, body: `Text ${next(1000)}` }],
    [{ type: "set_level", item, level: "internal" }],
  ];
  if (open) choices.push([{ type: "verify", item }]);
  // As the panel does, only when nothing stands in the way.
  if (!detailOf(campaign, id)?.blocked) choices.push([{ type: "publish", item }]);
  if (type === "root_cause") choices.push([{ type: "set_cause", id, confirmed }]);
  if (type === "hypothesis") {
    const verdict = confirmed
      ? ({ type: "confirmed" } as const)
      : ({ type: "ruled_out", reason: "No sign of it" } as const);
    choices.push([
      { type: "set_hypothesis", id, verdict },
      { type: "verify", item },
    ]);
  }
  return choices[next(choices.length)] ?? [];
}

async function takeAll(step: BoardApi["undo"]): Promise<string> {
  const done = await step();
  return "refused" in done ? done.refused : takeAll(step);
}

/** Sixty changes in a row, some of which show something to the client. */
async function play(seed: number, publishes: boolean) {
  const next = random(seed);
  const api = inMemory(checkoutStart());
  let now = await api.load();
  const before = seen(now.board);
  let shown = 0;
  for (let count = 0; count < 60; count += 1) {
    const ops = anyChange(now, next);
    if (publishes || ops[0]?.type !== "publish") {
      // oxlint-disable-next-line no-await-in-loop -- one after the other
      now = await api.change(ops);
      if (ops[0]?.type === "publish") shown += 1;
    }
  }
  return { api, before, shown, after: seen(now.board) };
}
const boardOf = async (api: BoardApi) => seen((await api.load()).board);

test.each([1, 2, 3, 4, 5, 6, 7, 8])(
  "undoing and redoing any series of changes gives the same board (%i)",
  async (seed) => {
    const { api, before, after } = await play(seed, false);
    expect(await takeAll(api.undo)).toBe("nothing");
    expect(await boardOf(api)).toEqual(before);
    expect(await takeAll(api.redo)).toBe("nothing");
    expect(await boardOf(api)).toEqual(after);
  },
);

test.each([1, 2, 3, 4, 5, 6, 7, 8])(
  "also when some were shown to the client in between (%i)",
  async (seed) => {
    const { api, shown, after } = await play(seed, true);
    expect(shown).toBeGreaterThan(0);
    await takeAll(api.undo);
    await takeAll(api.redo);
    expect(await boardOf(api)).toEqual(after);
  },
);

test("showing a card to the client is passed over by undo", async () => {
  const api = inMemory(checkoutStart());
  const start = await api.load();
  const id = cardNamed(start, "Connection pool exhausted");
  const item = { type: "node", id } as const;
  await api.change([{ type: "edit_node", id, title: "Pool is full", body: null }]);
  await api.change([{ type: "verify", item }]);
  await api.change([{ type: "publish", item }]);
  // Only the check and the title are left to take back.
  await api.undo();
  const done = await api.undo();
  if (!("campaign" in done)) throw new Error("nothing was undone");
  const card = done.campaign.board.nodes[id];
  expect(card?.content.title).toBe("Connection pool exhausted");
  expect(card?.visibility).toMatchObject({ level: "public", shown: { title: "Pool is full" } });
});

test("undo on a card that the client sees leaves the check to what they see", async () => {
  const api = inMemory(checkoutStart());
  const start = await api.load();
  const id = cardNamed(start, "Connection pool exhausted");
  const item = { type: "node", id } as const;
  await api.change([{ type: "verify", item }]);
  await api.change([{ type: "publish", item }]);
  await api.change([{ type: "edit_node", id, title: "Pool is full", body: null }]);
  await api.change([{ type: "verify", item }]);
  const done = await api.undo();
  if (!("campaign" in done)) throw new Error("nothing was undone");
  // The client reads the new title, so nobody checked the old one.
  expect(done.campaign.board.nodes[id]).toMatchObject({
    content: { title: "Connection pool exhausted" },
    visibility: { shown: { title: "Pool is full" } },
    verified: null,
  });
});

test("undo doesn't change who sees a card that the client sees by now", async () => {
  const api = inMemory(checkoutStart());
  const id = cardNamed(await api.load(), "Connection pool exhausted");
  const item = { type: "node", id } as const;
  await api.change([{ type: "verify", item }]);
  await api.change([{ type: "set_level", item, level: "private" }]);
  await api.change([{ type: "set_level", item, level: "internal" }]);
  await api.change([{ type: "publish", item }]);
  expect(await api.undo()).toEqual({ refused: "public" });
});

test("a new change leaves nothing to redo", async () => {
  const api = inMemory(checkoutStart());
  const id = cardNamed(await api.load(), "Locks on the orders table");
  await api.change([{ type: "edit_node", id, title: "One", body: null }]);
  await api.undo();
  expect((await api.load()).canRedo).toBe(true);
  await api.change([{ type: "edit_node", id, title: "Two", body: null }]);
  expect((await api.load()).canRedo).toBe(false);
});

test("a drawing shows only values that are in its file", () => {
  const source = {
    type: "file" as const,
    file: "f",
    lines: [{ first: 1, last: 3 }],
    columns: [],
    window: null,
    highlight: [{ first: 3, last: 3 }],
  };
  const file = "name,s\nBefore,0.2\nAfter,0.4\nLater,9";
  expect(readDrawing("bars", source, file)).toEqual({
    type: "drawing",
    drawing: {
      kind: "bars",
      unit: "s",
      bars: [
        { name: "Before", value: 0.2, red: false },
        { name: "After", value: 0.4, red: true },
      ],
    },
  });
  const beyond = { ...source, lines: [{ first: 40, last: 60 }] };
  expect(readDrawing("bars", beyond, file)).toEqual({ type: "missing" });
  const partly = { ...source, lines: [{ first: 2, last: 40 }] };
  expect(readDrawing("bars", partly, file)).toEqual({ type: "missing" });
  // The unit stands in the first line, also when the evidence is further down.
  const last = { ...source, lines: [{ first: 4, last: 4 }], highlight: [] };
  expect(readDrawing("bars", last, file)).toEqual({
    type: "drawing",
    drawing: { kind: "bars", unit: "s", bars: [{ name: "Later", value: 9, red: false }] },
  });
  expect(readDrawing("bars", source, undefined)).toEqual({ type: "missing" });
});

test("every file of both boards can be read", async () => {
  const both = [checkoutStart(), { campaign: incidents() }].map(async (start) => {
    const api = inMemory(start);
    const evidence = Object.values(start.campaign.board.nodes).flatMap((node) =>
      node?.content.kind.type === "evidence" ? [node.id] : [],
    );
    expect(evidence.length).toBeGreaterThan(20);
    const readings = await Promise.all(evidence.map((id) => api.read(id)));
    for (const reading of readings) {
      expect(reading.type).toBe("drawing");
      expect(JSON.stringify(reading)).not.toContain("null,null");
    }
  });
  await Promise.all(both);
});

test("a card that waits for an answer says so, and the question too", () => {
  const { campaign } = checkoutStart();
  const link = Object.values(campaign.board.links).find((one) => one?.content.kind === "needs");
  if (!link) throw new Error("no card waits for an answer");
  const relation = (id: string, other: string) =>
    detailOf(campaign, id)?.neighbours.find(({ card }) => card === other)?.relation;
  expect(relation(link.from, link.to)).toBe(text.board.panel.relation.neededForThis);
  expect(relation(link.to, link.from)).toBe(text.board.panel.relation.needsThis);
});

test("every link of a card is a row in its panel", () => {
  for (const campaign of [checkoutStart().campaign, incidents()]) {
    const { nodes, links, proposals } = campaign.board;
    const waiting = Object.values(proposals).flatMap((proposal) =>
      proposal?.status === "pending"
        ? proposal.ops.flatMap((op) => (op.type === "add_link" ? [op] : []))
        : [],
    );
    const all = [...Object.values(links).flatMap((link) => link ?? []), ...waiting];
    for (const id of Object.keys(nodes)) {
      const detail = detailOf(campaign, id);
      if (!detail) continue;
      const rows = [
        ...detail.neighbours.map(({ card }) => card),
        ...filesOf(campaign, id).map((file) => file.id),
      ];
      const others = all.flatMap(({ from, to }) => (from === id ? [to] : to === id ? [from] : []));
      expect(rows.toSorted()).toEqual(others.toSorted());
    }
  }
});
