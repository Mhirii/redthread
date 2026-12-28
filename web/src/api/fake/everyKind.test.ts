/* A suggestion with any change can be read and decided on, and its history says where it came from. */
import { expect, test } from "vitest";

import { eventsOf } from "../../board/history";
import { askedBy, isStale, waitingOf } from "../../board/proposals";
import type { Board } from "../../generated/board/Board";
import type { Node } from "../../generated/board/Node";
import type { NodeKind } from "../../generated/board/NodeKind";
import type { Op } from "../../generated/board/Op";
import type { Proposal } from "../../generated/board/Proposal";
import { text } from "../../text/en";
import { checkoutStart } from "./checkout";
import { DEMO_MODEL } from "./ids";
import { inMemory } from "./memory";

/** These are never part of a suggestion. */
type Alone =
  | "verify"
  | "propose"
  | "decide_proposal"
  | "withdraw_proposal"
  | "explain_no"
  | "restore";
type Kind = Exclude<Op["type"], Alone>;

const start = checkoutStart();
const { board } = start.campaign;
const [problem, into] = Object.values(board.problems);
if (!problem || !into) throw new Error("two problems");
const nodes = Object.values(board.nodes).filter((node) => node !== undefined);
const links = Object.values(board.links).filter((link) => link !== undefined);
const [run, later] = start.campaign.runs;
if (!run || !later) throw new Error("two runs");

function one(type: NodeKind["type"], fits: (node: Node) => boolean = () => true): Node {
  const node = nodes.find((some) => some.content.kind.type === type && fits(some));
  if (!node) throw new Error(type);
  return node;
}
function first<T>(items: readonly T[], fits: (item: T) => boolean): T {
  const item = items.find(fits);
  if (!item) throw new Error("not on this board");
  return item;
}

const cause = one("root_cause");
const guess = one("hypothesis", ({ content: { kind } }) =>
  kind.type === "hypothesis" ? kind.status.type === "open" : false,
);
const symptom = one("symptom");
const file = first(nodes, ({ id, content: { kind } }) =>
  kind.type === "evidence" ? links.some(({ from }) => from === id) : false,
);
const window = { start: 1_790_000_000_000, end: 1_790_000_060_000 };
const NEW = "new";
const note = { title: "New", body: "", by_person: [] };
const open = { type: "open" } as const;
const sentence = { rationale: "", rationale_by: open, side_by: open };
const shown = file.content.kind;
if (shown.type !== "evidence") throw new Error("no file");

const EACH: Record<Kind, Op> = {
  add_problem: { type: "add_problem", id: NEW, name: "New", place: null },
  rename_problem: { type: "rename_problem", id: problem.id, name: "New" },
  place_problem: { type: "place_problem", id: problem.id, place: { x: 1, y: 1 } },
  merge_problems: { type: "merge_problems", from: problem.id, into: into.id },
  add_node: {
    type: "add_node",
    id: NEW,
    home: { problem: problem.id, place: null },
    level: null,
    content: { ...note, kind: { type: "open_question", impact: 50, answer: null, run: run.id } },
  },
  edit_node: { type: "edit_node", id: symptom.id, title: "New", body: null },
  move_node: { type: "move_node", id: symptom.id, home: { problem: into.id, place: null } },
  remove_node: { type: "remove_node", id: guess.id },
  set_hypothesis: { type: "set_hypothesis", id: guess.id, verdict: { type: "confirmed" } },
  set_cause: { type: "set_cause", id: cause.id, confirmed: false },
  set_role: { type: "set_role", id: guess.id, role: "root_cause" },
  set_runs: { type: "set_runs", id: guess.id, runs: [run.id] },
  set_would_settle: { type: "set_would_settle", id: guess.id, text: "A log" },
  set_left_out: { type: "set_left_out", id: guess.id, left_out: { run: run.id, window } },
  set_time: { type: "set_time", id: symptom.id, time: { window, source: "ai" } },
  set_findings: {
    type: "set_findings",
    id: symptom.id,
    measured: null,
    consequences: [],
    phases: [{ kind: "steady", window }],
    affected: ["Pay"],
  },
  set_evidence: { ...shown, type: "set_evidence", id: file.id, run: later.id },
  set_recommendation: {
    type: "set_recommendation",
    id: one("recommendation").id,
    status: "open",
    effort: "A day",
    values: [],
  },
  set_change: {
    type: "set_change",
    id: one("change").id,
    before: run.id,
    after: later.id,
    values: [],
  },
  answer_question: { type: "answer_question", id: one("open_question").id, text: "50" },
  add_link: {
    type: "add_link",
    id: NEW,
    from: symptom.id,
    to: one("open_question").id,
    level: "internal",
    content: { kind: "needs", ...sentence },
  },
  edit_link: { type: "edit_link", id: first(links, () => true).id, rationale: "Because" },
  set_side: {
    type: "set_side",
    id: first(links, ({ content: { kind } }) => kind === "supports").id,
    side: "against",
  },
  remove_link: { type: "remove_link", id: first(links, () => true).id },
  publish: {
    type: "publish",
    item: { type: "link", id: first(links, ({ verified }) => verified !== null).id },
  },
  set_level: { type: "set_level", item: { type: "node", id: symptom.id }, level: "internal" },
  write_paragraph: {
    type: "write_paragraph",
    id: NEW,
    base_seq: board.seq,
    version: "internal",
    section: { type: "finding", cause: cause.id },
    order: 1,
    text: "It was the index.",
    rests_on: [cause.id],
  },
  remove_paragraph: { type: "remove_paragraph", id: "paragraph" },
};

const paragraph: Board["paragraphs"][string] = {
  id: "paragraph",
  version: "internal",
  section: { type: "summary" },
  order: 1,
  text: "It was slow.",
  rests_on: [],
  written_from: 1,
  edited_by: null,
  content_seq: 1,
};

function asking(ops: Op[]) {
  const proposal: Proposal = {
    id: "asked",
    campaign: run?.campaign ?? "",
    actor: { type: "agent", name: "assistant", on_behalf_of: start.campaign.me },
    at: 1,
    base_seq: board.seq,
    ops,
    reason: "Because",
    publish_case: { impact: "None", if_hidden: "Nothing" },
    rewrites: [],
    status: "pending",
  };
  const proposals = { ...board.proposals, asked: proposal };
  const campaign = {
    ...start.campaign,
    board: { ...board, proposals, paragraphs: { paragraph } },
  };
  return { campaign, api: inMemory({ ...start, campaign }) };
}

test.each(Object.values(EACH))("a suggestion to $type can be read and accepted", async (op) => {
  const { campaign, api } = asking([op]);
  const asked = waitingOf(campaign, []).find(({ id }) => id === "asked");
  if (!asked) throw new Error("nobody could decide on it");
  expect(asked).toMatchObject({ stale: false, why: "Because", unchecked: false });
  expect(asked.title).not.toBe("");
  const { change } = asked;
  // A new card is on the board to read.
  const sentences = asked.what === "idea" ? asked.title : JSON.stringify(change?.after);
  expect(sentences).toMatch(/\w/);
  expect(JSON.stringify(change)).not.toMatch(/undefined|\{\w+\}/);
  const now = await api.accept(["asked"]);
  expect(now.board.proposals.asked?.status).toBe("accepted");
  expect(now.board.proposals.asked?.decided?.seq).toBe(now.board.seq);
});

const says = (op: Op) => askedBy(asking([op]).campaign, "asked");

test("the sentences say what changes", () => {
  const { states } = text.board;
  expect(says(EACH.set_hypothesis)).toMatchObject({
    what: "confirm",
    change: { before: { line: states.open }, after: { line: states.confirmed } },
  });
  expect(says({ type: "set_cause", id: cause.id, confirmed: true })?.what).toBe("confirm");
  expect(says(EACH.answer_question)).toMatchObject({
    what: "answer",
    change: { before: { line: states.needsAnswer }, after: { line: "Answer: 50" } },
  });
  expect(says(EACH.remove_node)).toMatchObject({ what: "remove", card: guess.id });
});

test("a paragraph that someone removed isn't written again", () => {
  const { campaign } = asking([EACH.write_paragraph]);
  const { asked } = campaign.board.proposals;
  if (!asked) throw new Error("no suggestion");
  expect(isStale(campaign.board, asked)).toBe(false);
  expect(isStale(campaign.board, { ...asked, rewrites: [NEW] })).toBe(true);
});

test("the history says which model it was, how sure, what led to it, and why not", async () => {
  const denied = Object.values(board.proposals).find((some) => some?.status === "denied");
  const [op] = denied?.ops ?? [];
  if (op?.type !== "set_hypothesis") throw new Error("no denied suggestion in the demo");
  const api = inMemory(checkoutStart());
  const events = eventsOf(await api.load(), await api.history(op.id));
  const { history } = text.board.panel;
  const [no, suggested] = events;
  expect(no).toMatchObject({ what: history.denied });
  expect(no?.facts).toEqual([`Why not: ${denied?.why_not}`]);
  expect(suggested?.facts).toEqual([
    `Model: ${DEMO_MODEL}`,
    history.sure.low,
    expect.stringMatching(/^Because of ".+"/),
  ]);
});

test("a reason after a no is kept, and goes again with one undo", async () => {
  const api = inMemory(checkoutStart());
  const [asked] = waitingOf(await api.load(), []);
  const { id = "", card } = asked ?? {};
  const explain: Op = { type: "explain_no", id, why: "It is fixed" };
  await expect(api.change([explain])).rejects.toThrow("not_allowed");
  await api.change([{ type: "decide_proposal", id, accepted: false }]);
  await api.change([explain]);
  expect((await api.history(card ?? "")).at(-1)).toMatchObject({
    what: { type: "denied" },
    why_not: "It is fixed",
  });
  await api.undo();
  const { proposals } = (await api.load()).board;
  expect(proposals[id]?.status).toBe("denied");
  expect(proposals[id]?.why_not).toBeUndefined();
});
