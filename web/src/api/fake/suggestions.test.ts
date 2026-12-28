import { afterEach, beforeEach, expect, test, vi } from "vitest";

import { detailOf } from "../../board/detail";
import { decisionsOf, tagsOf } from "../../board/jobs";
import { type Asked, askedBy, waitingOf } from "../../board/proposals";
import type { Board } from "../../generated/board/Board";
import type { BoardApi, CampaignBoard } from "../board";
import { checkoutStart } from "./checkout";
import { incidents } from "./incidents";
import { inMemory } from "./memory";

beforeEach(() => {
  vi.useFakeTimers();
});
afterEach(() => {
  vi.useRealTimers();
});

/** Longer than any job takes. */
const LONG = 30_000;
const RECONCILE = { kind: "reconcile", prompt: "", card: null } as const;

/** Where in the log something last changed always moves on. */
const seen = ({ nodes, links, problems }: Board) =>
  JSON.parse(
    JSON.stringify({ nodes, links, problems }, (key, value: unknown) =>
      key === "was_checked" ? undefined : value,
    ),
  ) as unknown;

const pick = (campaign: CampaignBoard, what: Asked["what"]) => {
  const found = waitingOf(campaign, []).find((asked) => asked.what === what);
  if (!found?.card) throw new Error(what);
  return { ...found, card: found.card };
};
const cardNamed = ({ board }: CampaignBoard, title: string) => {
  const node = Object.values(board.nodes).find((one) => one?.content.title === title);
  if (!node) throw new Error(title);
  return node.id;
};
const lastSaid = async (api: BoardApi, card: string) => (await api.talk(card)).at(-1)?.body ?? "";

async function reconciledBoard() {
  const api = inMemory(checkoutStart());
  await api.ask(RECONCILE);
  await vi.advanceTimersByTimeAsync(LONG);
  return { api, campaign: await api.load(), work: await api.work() };
}

test("an accepted idea is on the board as open, by the person, and one undo takes it back", async () => {
  const api = inMemory(checkoutStart());
  const start = await api.load();
  const ideas = waitingOf(start, []).filter(({ what }) => what === "idea");
  const now = await api.accept(ideas.map(({ id }) => id));
  for (const { card } of ideas) {
    if (!card) throw new Error("an idea is a card");
    const node = now.board.nodes[card];
    expect(node?.verified).toBeNull();
    expect(detailOf(now, card)).toMatchObject({ suggested: false, blocked: expect.any(String) });
    expect(detailOf(now, card)?.decision).not.toBe("decided");
  }
  const [first] = ideas;
  const history = await api.history(first?.card ?? "");
  const accepted = history.find(({ what }) => what.type === "accepted");
  expect(accepted?.who.type).toBe("person");
  const undone = await api.undo();
  if ("refused" in undone) throw new Error(undone.refused);
  expect(seen(undone.campaign.board)).toEqual(seen(start.board));
  expect(waitingOf(undone.campaign, [])).toHaveLength(waitingOf(start, []).length);
});

test("a denied idea is gone, and waits again after an undo", async () => {
  const api = inMemory(checkoutStart());
  const start = await api.load();
  const { id } = pick(start, "idea");
  const now = await api.change([{ type: "decide_proposal", id, accepted: false }]);
  expect(seen(now.board)).toEqual(seen(start.board));
  expect(waitingOf(now, []).some((asked) => asked.id === id)).toBe(false);
  await expect(api.accept([id])).rejects.toThrow("already_decided_proposal");
  const undone = await api.undo();
  expect("campaign" in undone && undone.campaign.board.proposals[id]?.status).toBe("pending");
});

test.each(["reason", "impact", "if_hidden"] as const)(
  "a request to show something is refused without its %s",
  async (part) => {
    const start = checkoutStart();
    const { id } = pick(start.campaign, "publish");
    const { proposals } = start.campaign.board;
    const proposal = proposals[id];
    if (!proposal?.publish_case) throw new Error("no publish request");
    const { reason, publish_case } = proposal;
    const cut = {
      ...proposal,
      reason: part === "reason" ? " " : reason,
      publish_case: part === "reason" ? publish_case : { ...publish_case, [part]: " " },
    };
    const board = { ...start.campaign.board, proposals: { ...proposals, [id]: cut } };
    const campaign = { ...start.campaign, board };
    expect(askedBy(campaign, id)).toBeNull();
    const api = inMemory({ ...start, campaign });
    await expect(api.accept([id])).rejects.toThrow("incomplete_publish_request");
    const { ops, base_seq } = cut;
    const op = { type: "propose", id: "new", base_seq, ops, reason: cut.reason } as const;
    await expect(api.change([{ ...op, publish_case: cut.publish_case }])).rejects.toThrow(
      "incomplete_publish_request",
    );
  },
);

test("what changed since the AI read it can only be denied", async () => {
  const api = inMemory(checkoutStart());
  const { id, card } = pick(await api.load(), "publish");
  const now = await api.change([{ type: "edit_node", id: card, title: "New", body: null }]);
  expect(askedBy(now, id)?.stale).toBe(true);
  await expect(api.accept([id])).rejects.toThrow("stale");
  const denied = await api.change([{ type: "decide_proposal", id, accepted: false }]);
  expect(denied.board.proposals[id]?.status).toBe("denied");
});

test("an answer cites files of the card, or says what it would need", async () => {
  const api = inMemory(checkoutStart());
  const campaign = await api.load();
  const known = cardNamed(campaign, "Search nodes short on CPU");
  await api.ask({ kind: "ask", prompt: "Which node?", card: known });
  await vi.advanceTimersByTimeAsync(LONG);
  expect(await lastSaid(api, known)).toMatch(/\[\d+\]/);
  const files = new Set(
    Object.values(campaign.board.links)
      .map((link) => link?.to)
      .filter(Boolean),
  );
  const bare = Object.values(campaign.board.nodes).find(
    (node) => node?.content.kind.type === "hypothesis" && !files.has(node.id),
  );
  if (!bare) return;
  await api.ask({ kind: "ask", prompt: "Sure?", card: bare.id });
  await vi.advanceTimersByTimeAsync(LONG);
  expect(await lastSaid(api, bare.id)).toContain("I would need");
});

test("without an AI a question waits, and is answered once one connects", async () => {
  const api = inMemory(checkoutStart());
  const card = cardNamed(await api.load(), "Search nodes short on CPU");
  await api.connect(false);
  await api.ask({ kind: "ask", prompt: "Which node?", card });
  await vi.advanceTimersByTimeAsync(LONG);
  const [job] = (await api.work()).jobs;
  expect(job).toMatchObject({ started: null, result: null, request: { status: "queued" } });
  expect(await lastSaid(api, card)).toBe("Which node?");
  await api.connect(true);
  await vi.advanceTimersByTimeAsync(LONG);
  expect((await api.work()).jobs[0]?.request.status).toBe("done");
});

test("the board can be changed while a job runs, and Stop ends it without a trace", async () => {
  const api = inMemory(checkoutStart());
  const card = cardNamed(await api.load(), "Search nodes short on CPU");
  const talk = await api.talk(card);
  await api.ask({ kind: "reverify", prompt: "", card });
  await vi.advanceTimersByTimeAsync(1500);
  const [job] = (await api.work()).jobs;
  expect(job?.steps.length).toBeGreaterThan(1);
  expect(tagsOf(await api.load(), await api.work()).get(card)?.reading).toBe(true);
  const changed = await api.change([{ type: "edit_node", id: card, title: "Mine", body: null }]);
  expect(changed.board.nodes[card]?.content.title).toBe("Mine");
  await api.stop(job?.request.id ?? "");
  await vi.advanceTimersByTimeAsync(LONG);
  expect((await api.work()).jobs).toEqual([]);
  expect(await api.talk(card)).toEqual(talk);
});

test("Reconcile brings all seven kinds, and what was measured without asking", async () => {
  const { campaign, work } = await reconciledBoard();
  const { waiting } = decisionsOf(campaign, work);
  expect(new Set(waiting.map(({ what }) => what))).toEqual(
    new Set(["worked", "weaker", "stronger", "connect", "merge", "file", "reminder"]),
  );
  expect(waiting.every(({ stale, change }) => !stale && change !== null)).toBe(true);
  expect(work.reconciled?.facts.map(({ type }) => type)).toEqual(["run", "gone", "again", "new"]);
  expect(campaign.runs.at(-1)?.name).toBe("Stress 2");
});

test("accepting the rest settles all of it, and taking it all back restores the board", async () => {
  const { api, campaign, work } = await reconciledBoard();
  const before = await inMemory(checkoutStart()).load();
  const { waiting } = decisionsOf(campaign, work);
  const [first, second, ...rest] = waiting;
  await api.accept([first?.id ?? ""]);
  await api.change([{ type: "decide_proposal", id: second?.id ?? "", accepted: false }]);
  const done = await api.accept(rest.map(({ id }) => id));
  expect(decisionsOf(done, await api.work()).waiting).toEqual([]);
  // A row says the same after its decision, although the board has moved on.
  const kinds = decisionsOf(done, await api.work()).all.map(({ what }) => what);
  expect(kinds).toEqual(decisionsOf(campaign, work).all.map(({ what }) => what));
  const back = await api.takeBackReconcile();
  if ("refused" in back) throw new Error(back.refused);
  expect(seen(back.campaign.board)).toEqual(seen(before.board));
  expect(back.campaign.runs).toEqual(before.runs);
  expect(waitingOf(back.campaign, []).map(({ id }) => id)).toEqual(
    waitingOf(before, []).map(({ id }) => id),
  );
  expect((await api.work()).news.map(({ name }) => name)).toEqual(["Stress 2"]);
  // Neither a yes nor a no.
  const { proposals } = back.campaign.board;
  expect(waiting.map(({ id }) => proposals[id]?.status)).toEqual(waiting.map(() => "withdrawn"));
  const { card } = waiting.find((one) => one.what === "worked") ?? {};
  expect((await api.history(card ?? "")).at(-1)?.what).toEqual({ type: "withdrawn" });
});

test("a Reconcile that was stopped after measuring can look at the cards later", async () => {
  const api = inMemory(checkoutStart());
  await api.ask(RECONCILE);
  await vi.advanceTimersByTimeAsync(4000);
  const [job] = (await api.work()).jobs;
  await api.stop(job?.request.id ?? "");
  await vi.advanceTimersByTimeAsync(LONG);
  expect(decisionsOf(await api.load(), await api.work()).all).toEqual([]);
  const { runs } = await api.load();
  await api.ask(RECONCILE);
  await vi.advanceTimersByTimeAsync(LONG);
  expect(decisionsOf(await api.load(), await api.work()).waiting).toHaveLength(8);
  expect((await api.load()).runs).toEqual(runs);
});

test("undo leaves what Reconcile measured, and taking that back leaves what was renamed since", async () => {
  const api = inMemory(checkoutStart());
  const start = await api.load();
  const id = cardNamed(start, "Checkout p90");
  await api.change([{ type: "edit_node", id, title: "Mine", body: null }]);
  await api.ask(RECONCILE);
  await vi.advanceTimersByTimeAsync(LONG);
  const measured = (await api.load()).board.nodes[id]?.content;
  const undone = await api.undo();
  if ("refused" in undone) throw new Error(undone.refused);
  expect(undone.campaign.board.nodes[id]?.content).toMatchObject({
    title: "Checkout p90",
    kind: measured?.kind,
  });
  await api.change([{ type: "edit_node", id, title: "Again", body: null }]);
  const back = await api.takeBackReconcile();
  if ("refused" in back) throw new Error(back.refused);
  expect(back.campaign.board.nodes[id]?.content).toMatchObject({
    title: "Again",
    kind: start.board.nodes[id]?.content.kind,
  });
});

test("what a card is about can't come back once Reconcile took the card away", async () => {
  const { api, campaign } = await reconciledBoard();
  const id = cardNamed(campaign, "Refund p90");
  await api.change([{ type: "edit_node", id, title: "Mine", body: null }]);
  await api.takeBackReconcile();
  expect(await api.undo()).toEqual({ refused: "changed" });
  expect((await api.load()).board.nodes[id]).toBeUndefined();
});

test("a denial is in the history of its card", async () => {
  const { api, campaign, work } = await reconciledBoard();
  const [first] = decisionsOf(campaign, work).waiting;
  const { id = "", card } = first ?? {};
  await api.change([{ type: "decide_proposal", id, accepted: false }]);
  expect((await api.history(card ?? "")).at(-1)?.what).toEqual({ type: "denied" });
});

test("nobody is asked to show what the client already sees", async () => {
  const api = inMemory(checkoutStart());
  const { id, card } = pick(await api.load(), "publish");
  const now = await api.change([{ type: "publish", item: { type: "node", id: card } }]);
  expect(askedBy(now, id)).toBeNull();
});

test("without an AI, Reconcile still measures", async () => {
  const api = inMemory(checkoutStart());
  await api.connect(false);
  await api.ask(RECONCILE);
  await vi.advanceTimersByTimeAsync(LONG);
  const work = await api.work();
  expect(work.reconciled?.facts).toHaveLength(4);
  expect(work.reconciled?.proposals).toEqual([]);
  expect(work.jobs[0]?.started).toBeNull();
});

test("every suggestion of both boards can be decided on", async () => {
  for (const start of [checkoutStart(), { campaign: incidents() }]) {
    const { campaign } = start;
    const waiting = waitingOf(campaign, []);
    expect(waiting).toHaveLength(
      Object.values(campaign.board.proposals).filter((one) => one?.status === "pending").length,
    );
    expect(waiting.filter(({ stale }) => stale)).toEqual([]);
    // oxlint-disable-next-line no-await-in-loop -- two boards, one after the other
    await inMemory(start).accept(waiting.map(({ id }) => id));
  }
});
