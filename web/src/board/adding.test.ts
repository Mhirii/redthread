import { expect, test } from "vitest";

import { checkoutStart } from "../api/fake/checkout";
import { inMemory } from "../api/fake/memory";
import { addOps, changeOps, looseFiles, moveFileOps, rightOps, typedTime } from "./adding";
import { detailOf } from "./detail";
import { newId } from "./ids";
import { lookAt, newlyAgainst } from "./look";
import { timeInName } from "./newFile";

const named = (campaign: ReturnType<typeof checkoutStart>["campaign"], title: string) => {
  const node = Object.values(campaign.board.nodes).find((one) => one?.content.title === title);
  if (!node) throw new Error(`nothing is called ${title}`);
  return node.id;
};
const open = { card: null, side: null, body: "", time: null, strokes: [] };
const words = { type: "text", text: "It says so." } as const;

test("a time is read from the name of a file, and only a real one", () => {
  const found = timeInName("Screenshot 2026-09-21 at 16.42.10.png");
  expect(found?.source).toBe("file_name");
  expect(found?.window.start).toBe(new Date(2026, 8, 21, 16, 42).getTime());
  expect(timeInName("heap_2026-09-11_05-52.png")?.window.start).toBe(
    new Date(2026, 8, 11, 5, 52).getTime(),
  );
  expect(timeInName("report 2026-13-41 at 10.00.png")).toBeNull();
  expect(timeInName("heap-08h.png")).toBeNull();
});

test("a typed time is on the day of the run, and nonsense isn't taken", () => {
  const { campaign } = checkoutStart();
  const card = named(campaign, "Checkout p90");
  const about = { campaign, card, known: null };
  const day = new Date(campaign.runs.find(({ name }) => name === "Stress")?.created_at ?? 0);
  const found = typedTime("14:38", about);
  expect(found?.window.start).toBe(
    new Date(day.getFullYear(), day.getMonth(), day.getDate(), 14, 38).getTime(),
  );
  expect(typedTime("", about)).toBeNull();
  expect(typedTime("25:00", about)).toBeUndefined();
  expect(typedTime("noon", about)).toBeUndefined();
});

test("adding a file with nothing filled in is one step, and the AI fills the rest", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "Locks on the orders table");
  const id = newId();
  const form = { ...open, card };
  await api.change(addOps(before, { id, name: "waits.txt", content: words }, form));
  const { campaign } = await api.fillIn(id);
  const file = detailOf(campaign, card)?.files.find((one) => one.id === id);
  expect(file?.body).not.toBe("");
  expect(file?.guessed).toEqual(["body", "side"]);

  // Someone checks it.
  const checked = await api.change(file ? rightOps(campaign, file) : []);
  expect(detailOf(checked, card)?.files.find((one) => one.id === id)?.guessed).toEqual([]);
  await api.undo();
  const undone = await api.undo();
  expect("campaign" in undone && undone.campaign.board.nodes[id]).toBeUndefined();
});

test("what the AI fills in is undone with the change it belongs to, and comes back with it", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "Locks on the orders table");
  const id = newId();
  await api.change(addOps(before, { id, name: "waits.txt", content: words }, { ...open, card }));
  const { campaign: filled } = await api.fillIn(id);
  const taken = await api.undo();
  expect(taken).toMatchObject({ campaign: { canUndo: false, canRedo: true } });
  expect("campaign" in taken && taken.campaign.board.nodes[id]).toBeUndefined();
  const back = await api.redo();
  const node = "campaign" in back ? back.campaign.board.nodes[id] : undefined;
  expect(node?.content).toEqual(filled.board.nodes[id]?.content);
});

test("what the AI fills in ends the redo of what it touched", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "Locks on the orders table");
  const id = newId();
  await api.change(addOps(before, { id, name: "waits.txt", content: words }, { ...open, card }));
  await api.change([{ type: "edit_node", id, title: "Waits", body: null }]);
  await api.undo();
  const { campaign } = await api.fillIn(id);
  expect(campaign).toMatchObject({ canUndo: true, canRedo: false });
});

test("what a person said is never replaced by the AI", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "Locks on the orders table");
  const id = newId();
  const form = { ...open, card, side: "against" as const, body: "No waits at all" };
  await api.change(addOps(before, { id, name: "waits.txt", content: words }, form));
  const { campaign } = await api.fillIn(id);
  const file = detailOf(campaign, card)?.files.find((one) => one.id === id);
  expect(file).toMatchObject({ body: "No waits at all", side: "against", guessed: [] });
});

test("a loose file goes to a card, and to a better one", async () => {
  const api = inMemory(checkoutStart());
  const start = await api.load();
  const loose = looseFiles(start);
  expect(loose.map(({ name }) => name)).toContain("search-nodes.png");
  const file = loose.find(({ name }) => name === "search-nodes.png");
  if (!file?.maybe) throw new Error("it has no guess");
  const wrong = named(start, "Locks on the orders table");
  await api.change(changeOps(start, file.id, null, { ...open, card: wrong, time: file.time }));
  const { campaign, better } = await api.fillIn(file.id);
  expect(looseFiles(campaign).map(({ id }) => id)).not.toContain(file.id);
  expect(better).toBe(file.maybe.id);
  const moved = await api.change(moveFileOps(campaign, file.id, file.maybe.id));
  expect(detailOf(moved, wrong)?.files.map(({ id }) => id)).not.toContain(file.id);
  expect(detailOf(moved, file.maybe.id)?.files.map(({ id }) => id)).toContain(file.id);
});

test("only a file that is newer than the confirmation asks to check again", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "Connection pool exhausted");
  // It has one against it that was known.
  expect(newlyAgainst(before.board, card)).toBeNull();
  const form = { ...open, card, side: "against" as const, body: "Free connections all day" };
  const added = await api.change(
    addOps(before, { id: newId(), name: "pool.txt", content: words }, form),
  );
  expect(newlyAgainst(added.board, card)).toBe("pool.txt");
  expect(added.board.nodes[card]?.content.kind).toMatchObject({ status: { type: "confirmed" } });
  const again = await api.change([
    { type: "set_hypothesis", id: card, verdict: { type: "confirmed" } },
  ]);
  expect(newlyAgainst(again.board, card)).toBeNull();
});

test("a file with an answer answers the question in the same step", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "How many search nodes does production have?");
  const form = { ...open, card, body: "Eight" };
  const now = await api.change(
    addOps(before, { id: newId(), name: "nodes.txt", content: words }, form),
  );
  expect(now.board.nodes[card]?.content.kind).toMatchObject({ answer: { text: "Eight" } });
});

test("the AI only says where a loose file fits, and a person puts it there", async () => {
  const api = inMemory(checkoutStart());
  const file = looseFiles(await api.load()).find(({ name }) => name === "heap-08h.png");
  if (!file?.maybe) throw new Error("it has no guess");
  const { campaign, better } = await api.fillIn(file.id);
  expect(better).toBe(file.maybe.id);
  expect(looseFiles(campaign).map(({ id }) => id)).toContain(file.id);
});

test("checking a file doesn't ask again about a card that was confirmed since", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "Connection pool exhausted");
  const id = newId();
  const form = { ...open, card, side: "against" as const };
  await api.change(addOps(before, { id, name: "pool.txt", content: words }, form));
  await api.fillIn(id);
  const now = await api.change([
    { type: "set_hypothesis", id: card, verdict: { type: "confirmed" } },
  ]);
  const file = detailOf(now, card)?.files.find((one) => one.id === id);
  const checked = await api.change(file ? rightOps(now, file) : []);
  expect(newlyAgainst(checked.board, card)).toBeNull();
});

test("what a file says answers its question, once a person said it or checked it", async () => {
  const api = inMemory(checkoutStart());
  const before = await api.load();
  const card = named(before, "How many search nodes does production have?");
  const id = newId();
  const form = { ...open, card };
  await api.change(addOps(before, { id, name: "nodes.txt", content: words }, form));
  const { campaign } = await api.fillIn(id);
  expect(campaign.board.nodes[card]?.content.kind).toMatchObject({ answer: null });
  const file = detailOf(campaign, card)?.files.find((one) => one.id === id);
  if (!file) throw new Error("the file isn't there");
  const answered = await api.change(changeOps(campaign, id, file, { ...form, body: "Eight" }));
  expect(answered.board.nodes[card]?.content.kind).toMatchObject({ answer: { text: "Eight" } });
  await api.undo();
  const checked = await api.change(rightOps(campaign, file));
  expect(checked.board.nodes[card]?.content.kind).toMatchObject({ answer: { text: file.body } });
});

test("undoing a merge puts the problem back where it was", async () => {
  const api = inMemory(checkoutStart());
  const names = async () => lookAt(await api.load()).map(({ name }) => name);
  const before = await names();
  const [first, second] = lookAt(await api.load());
  if (!first || !second) throw new Error("the board is empty");
  await api.change([{ type: "merge_problems", from: first.id, into: second.id }]);
  expect(await names()).not.toEqual(before);
  await api.undo();
  expect(await names()).toEqual(before);
});
