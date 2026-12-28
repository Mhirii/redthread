import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { expect, test, vi } from "vitest";

import type { NodeContent } from "../../generated/board/NodeContent";
import type { Op } from "../../generated/board/Op";
import { forClient } from "../../report/clientSees";
import { markdownOf } from "../../report/exported";
import { hiding, showing } from "../../report/showing";
import { slidesOf } from "../../report/slides";
import type { CampaignBoard } from "../board";
import type { RunReport, View } from "../report";
import { checkoutStart, storyCards } from "./checkout";
import { inMemory } from "./memory";
import { isLeftOut, measuredIn } from "./measurements";
import { reportOf } from "./report";

const idOf = (name: string) => storyCards().get(name)?.id ?? "";

function start() {
  const board = inMemory(checkoutStart());
  return { board, report: reportOf(board.load) };
}

const reopen: Op = { type: "set_cause", id: idOf("a10"), confirmed: false };
const sentencesOf = (report: Awaited<ReturnType<ReturnType<typeof start>["report"]["load"]>>) =>
  Object.values(report.written?.sentences ?? {});

test("nothing is written until someone asks for it", async () => {
  const { report } = start();
  const { written, board, left } = await report.load("internal");
  expect(written).toBeNull();
  expect(board).toEqual({ causes: 4, fixes: 4, runs: 6 });
  expect(left).toEqual({ ideas: 6, questions: 5, ruledOut: 7 });
});

function averagesOf({ lasts, leftOut }: RunReport, view: View) {
  const inside = view.at.flatMap((at, place) => (isLeftOut(at, leftOut) ? [] : [place]));
  const sum = (values: (place: number) => number) =>
    inside.reduce((all, place) => all + values(place), 0);
  const hits = sum((place) => view.hits[place] ?? 0);
  const seconds = (lasts - (leftOut ? leftOut.to - leftOut.from : 0)) / 1000;
  return {
    average: sum((place) => (view.time[place] ?? 0) * (view.hits[place] ?? 0)) / hits,
    requests: (hits / inside.length) * seconds,
    failed: sum((place) => view.errors[place] ?? 0) / hits,
  };
}

test("the averages of every chart are those of the table under it", async () => {
  const { report } = start();
  const { written } = await report.write("internal");
  expect(written?.runs).toHaveLength(6);
  const repeated = measuredIn({ id: "", name: "", day: 0 }, 6, true, "why");
  for (const run of [...(written?.runs ?? []), ...(repeated ? [repeated] : [])]) {
    expect(run.views).toHaveLength(5);
    for (const view of run.views) {
      const drawn = averagesOf(run, view);
      const table = view.rows.at(-1);
      const own = view.rows.filter(({ sum }) => !sum || view.scenario === null).slice(0, -1);
      expect(drawn.average).toBeCloseTo(table?.average ?? 0, 3);
      expect(drawn.requests / (table?.requests ?? 1)).toBeCloseTo(1, 6);
      expect(drawn.failed).toBeCloseTo(table?.failed ?? 0, 6);
      // The last row is really all the others together.
      const together = view.scenario === null ? own : view.rows.slice(0, -1);
      expect(together.reduce((all, { requests }) => all + requests, 0)).toBe(table?.requests);
    }
  }
});

test("only runs and actions over the SLA are said to be", async () => {
  const { report } = start();
  const { written } = await report.write("internal");
  expect(written?.runs.map(({ over }) => over)).toEqual([0, 0, 2, 5, 4, 0]);
  expect(written?.runs[3]?.leftOut).not.toBeNull();
  expect(written?.runs[3]?.views[0]?.verdict).toContain("14:50 to 15:02 is left out");
});

test("nothing that is open, ruled out or asked is found in a report", async () => {
  const { board, report } = start();
  const { board: before } = await board.load();
  const hidden = Object.values(before.nodes).filter((node) => {
    const kind = node?.content.kind;
    if (kind?.type === "hypothesis") return kind.status.type !== "confirmed";
    return kind?.type === "root_cause" ? !kind.confirmed : kind?.type === "open_question";
  });
  expect(hidden.length).toBeGreaterThan(15);
  await board.change(
    hidden.flatMap((node): Op[] =>
      node ? [{ type: "edit_node", id: node.id, title: `MARKER ${node.id}`, body: "MARKER" }] : [],
    ),
  );
  const written = await report.write("internal");
  const said = JSON.stringify(written);
  expect(said).not.toContain("MARKER");
  for (const node of hidden) expect(said).not.toContain(node?.id);
});

test("a cause in someone's own words is told in those words", async () => {
  const { board, report } = start();
  const [id, body] = [idOf("c5"), "It keeps every token."];
  await board.change([{ type: "edit_node", id, title: "The token service is too small", body }]);
  const { written } = await report.write("internal");
  const finding = written?.findings.find(({ card }) => card === id);
  expect(finding?.title).toBe("The token service is too small");
  expect(finding?.says.map((one) => written?.sentences[one]?.text)).toContain(body);
});

test("reopening a card marks every sentence that rests on it, and an update takes it out", async () => {
  const { board, report } = start();
  await report.write("internal");
  await board.change([reopen]);
  const after = await report.load("internal");
  const id = idOf("a10");
  const resting = sentencesOf(after).filter(({ rests_on }) => rests_on.includes(id));
  expect(resting.length).toBeGreaterThan(2);
  expect(sentencesOf(after).filter(({ changed }) => changed.includes(id))).toEqual(resting);
  expect(after.written?.findings[0]).toMatchObject({ card: id, reopened: true });
  expect(after.changed).toBeGreaterThan(0);

  const updated = await report.write("internal");
  expect(updated.written?.findings.map(({ card }) => card)).not.toContain(id);
  expect(updated.changed).toBe(0);
  expect(sentencesOf(updated).flatMap(({ rests_on }) => rests_on)).not.toContain(id);
  // Its limits are broken all the same, and only the editor hears that nobody knows why.
  expect(updated.withoutCause.map(({ name }) => name)).toContain("Payment");
});

test("an update leaves someone's own words alone, and they stay marked until looked at", async () => {
  const { board, report } = start();
  await report.write("internal");
  await report.edit("internal", "lead", "It is too slow.");
  await board.change([{ type: "edit_node", id: idOf("b1"), title: null, body: "Changed." }]);
  const { written } = await report.write("internal");
  expect(written?.sentences["lead"]).toMatchObject({ text: "It is too slow.", edited: true });
  expect(written?.sentences["lead"]?.changed).toEqual([idOf("b1")]);
  const kept = await report.keep("internal", "lead");
  expect(kept.written?.sentences["lead"]?.changed).toEqual([]);
  const back = await report.edit("internal", "lead", null);
  expect(back.written?.sentences["lead"]?.edited).toBe(false);
  expect(back.written?.sentences["lead"]?.text).toContain("1,500 users");
});

test("only what a confirmed card says is left out of the numbers", async () => {
  const { board, report } = start();
  await board.change([{ type: "set_cause", id: idOf("d4"), confirmed: false }]);
  const { written } = await report.write("internal");
  expect(written?.runs.every(({ leftOut }) => leftOut === null)).toBe(true);
  expect(JSON.stringify(written)).not.toContain("left out");
});

test("a private card never goes into a report", async () => {
  const { board, report } = start();
  const secret: NodeContent = {
    title: "SECRET",
    body: "SECRET",
    by_person: [],
    kind: {
      type: "root_cause",
      runs: [checkoutStart().campaign.runs[0]?.id ?? ""],
      confirmed: null,
      left_out: null,
    },
  };
  const id = "00000000-0000-4000-8000-00000000abcd";
  const home = {
    problem: Object.keys((await board.load()).board.problems)[0] ?? "",
    place: null,
  };
  await board.change([
    { type: "add_node", id, home, level: "private", content: secret },
    { type: "set_cause", id, confirmed: true },
  ]);
  expect(JSON.stringify(await report.write("internal"))).not.toContain("SECRET");
});

test("own words about a cause stay marked after an update that no longer rests on it", async () => {
  const { board, report } = start();
  await report.write("internal");
  await report.edit("internal", "lead", "A missing index makes checkout slow.");
  await board.change([{ type: "set_cause", id: idOf("a10"), confirmed: false }]);
  const { written } = await report.write("internal");
  expect(written?.sentences["lead"]).toMatchObject({ edited: true, changed: [idOf("a10")] });
});

test("the sentences about the time that is left out rest on the card that says why", async () => {
  const { board, report } = start();
  await report.write("internal");
  await board.change([{ type: "set_cause", id: idOf("d4"), confirmed: false }]);
  const { written } = await report.load("internal");
  const about = Object.values(written?.sentences ?? {}).filter(({ text }) =>
    text.includes("14:50 to 15:02"),
  );
  expect(about.length).toBeGreaterThan(5);
  expect(about.every(({ changed }) => changed.includes(idOf("d4")))).toBe(true);
});

test("a corrected card is told in its own words", async () => {
  const { board, report } = start();
  const body = "Only 40 of 50 connections were in use.";
  const id = idOf("a6");
  await board.change([
    { type: "edit_node", id, title: null, body },
    { type: "set_hypothesis", id, verdict: { type: "confirmed" } },
  ]);
  const { written } = await report.write("internal");
  const texts = Object.values(written?.sentences ?? {}).map(({ text }) => text);
  expect(texts).toContain(body);
  expect(texts.some((text) => text.includes("All 50 were in use"))).toBe(false);
});

const levelOf = (campaign: CampaignBoard, id: string) => campaign.board.nodes[id]?.visibility.level;

test("the client version shows no finding and no recommendation until someone shows them", async () => {
  const { report } = start();
  await report.write("internal");
  const { written, client } = await report.load("client");
  expect(written?.findings).toEqual([]);
  expect(written?.fixes).toEqual([]);
  expect(client?.choices.map(({ shown }) => shown)).not.toContain(true);
  expect(client?.choices.filter(({ checked }) => !checked).map(({ card }) => card)).toEqual([
    idOf("f5"),
  ]);
  // Only the editor is told what is missing.
  expect(client?.hidden.map(({ at }) => at)).toEqual(
    ["summary"].concat(Array(4).fill("findings"), Array(4).fill("fixes")),
  );
  expect(JSON.stringify(written)).not.toContain("load generator was down");
});

/** The symptom of the first finding, which only an algorithm has read. */
const checkCheckout = ({ board }: ReturnType<typeof start>) =>
  board.change([{ type: "verify", item: { type: "node", id: idOf("a1") } }]);

/** Shows a finding or a recommendation, with everything that the dialog lists. */
async function show({ board, report }: ReturnType<typeof start>, ...names: string[]) {
  const { client } = await report.load("client");
  const chosen = client?.choices.filter(({ card }) => names.map(idOf).includes(card)) ?? [];
  await board.change([...showing(await board.load(), chosen, client?.unsaid ?? []).ops]);
}

test("showing a finding shows the way to it, and hiding it takes that back", async () => {
  const both = start();
  await both.report.write("internal");
  await checkCheckout(both);
  await show(both, "a10", "a11");
  const { written, client } = await both.report.load("client");
  expect(written?.findings.map(({ card }) => card)).toEqual([idOf("a10")]);
  expect(written?.findings[0]?.chain.map(({ card }) => card)).toEqual(
    ["a1", "a6", "a10"].map(idOf),
  );
  expect(written?.fixes.map(({ card }) => card)).toEqual([idOf("a11")]);
  const cause = client?.choices.find(({ card }) => card === idOf("a10"));
  if (!client || !cause) throw new Error("it can't be chosen");
  await both.board.change(hiding(client.choices, cause));
  const campaign = await both.board.load();
  expect(["a1", "a6", "a10", "a11"].map((name) => levelOf(campaign, idOf(name)))).toEqual([
    "internal",
    "internal",
    "internal",
    "public",
  ]);
  const { doubts } = (await both.report.load("client")).client ?? {};
  expect(doubts).toContainEqual(expect.objectContaining({ type: "alone", card: idOf("a11") }));
});

test("nothing hidden is in the client version or in any preview of it", async () => {
  const both = start();
  await both.report.write("internal");
  await show(both, "a10", "a11", "c5");
  const { board } = await both.board.load();
  const hidden = Object.values(board.nodes).filter((node) => node?.visibility.level !== "public");
  await both.board.change(
    hidden.flatMap((node): Op[] =>
      node ? [{ type: "edit_node", id: node.id, title: `MARKER ${node.id}`, body: "MARKER" }] : [],
    ),
  );
  const told = await both.report.load("client");
  expect(told.written?.findings).toHaveLength(2);
  const campaign = forClient(await both.board.load());
  const previews = (["every", "few"] as const).flatMap((length) => [
    renderToStaticMarkup(
      createElement(
        "div",
        null,
        ...slidesOf(campaign, told, length).map(({ id, name, body }) =>
          createElement("div", { key: id }, name, body),
        ),
      ),
    ),
    told.written ? markdownOf(told.written, length, "client") : "",
  ]);
  for (const text of [JSON.stringify(told.written), JSON.stringify(campaign.board), ...previews]) {
    expect(text.length).toBeGreaterThan(1000);
    expect(text).not.toContain("MARKER");
    for (const node of hidden) expect(text).not.toContain(node?.id);
  }
  // Someone who confirms nothing any more has nothing in the client version either.
  await both.board.change([reopen]);
  const { written } = await both.report.load("client");
  expect(written?.findings.map(({ card }) => card)).toEqual([idOf("c5")]);
});

test("a gap that nothing explains is reported, until a sentence mentions it", async () => {
  const both = start();
  await both.report.write("internal");
  const gap = expect.objectContaining({ type: "gap", name: "Stress" });
  expect((await both.report.load("client")).client?.doubts).toContainEqual(gap);
  const { written, client } = await both.report.nameGap(true);
  expect(client?.doubts).toEqual([]);
  expect(written?.sentences["3.0.verdict"]?.text).toContain("14:50 to 15:02 is not part");
  // Own words in its place don't mention it, until it is added to them.
  const own = await both.report.edit("client", "3.0.verdict", "All was well.");
  expect(own.client?.doubts).toContainEqual(gap);
  const again = await both.report.nameGap(true);
  expect(again.client?.doubts).toEqual([]);
  expect(again.written?.sentences["3.0.verdict"]?.text).toMatch(/^All was well\. 14:50 to 15:02/u);
  expect((await both.report.nameGap(false)).client?.doubts).toContainEqual(gap);
  // The card that says why does the same.
  const other = start();
  await other.report.write("internal");
  await show(other, "d4");
  const told = await other.report.load("client");
  expect(told.client?.doubts).toEqual([]);
  expect(told.written?.sentences["3.0.verdict"]?.text).toContain("load generator was down");
});

test("own words stay in their version, and may not name what is hidden", async () => {
  const { report } = start();
  await report.write("internal");
  const words = "It comes from the missing index on orders.customer_id.";
  const { written, client } = await report.edit("client", "lead", words);
  expect(written?.sentences["lead"]).toMatchObject({ text: words, edited: true });
  expect(client?.doubts).toContainEqual(
    expect.objectContaining({ type: "named", sentence: "lead" }),
  );
  const internal = await report.load("internal");
  expect(internal.written?.sentences["lead"]?.edited).toBe(false);
});

test("the slides come in the order that the design gives", async () => {
  const { board, report } = start();
  const written = await report.write("internal");
  const campaign = await board.load();
  const names = (length: "every" | "few") =>
    slidesOf(campaign, written, length).map(({ id }) => id.replace(/^(run)-.*/, "$1"));
  const before = ["title", "content", "section-1", "summary", "section-2", "design"];
  expect(names("every").slice(0, 9)).toEqual([...before, "section-3", "overview", "run"]);
  // One divider for each run, then a chart and a table for the whole run and each scenario.
  expect(names("every").filter((id) => id === "run")).toHaveLength(6);
  expect(names("every").slice(9, 12)).toEqual(["0.0.chart", "0.0.table", "0.1.chart"]);
  const last = ["section-4", "conclusion", "conclusion-2", "fixes", "thanks"];
  const findings = written.written?.findings.map(({ card }) => card) ?? [];
  expect(names("every").slice(-10)).toEqual(["observations", ...findings, ...last]);
  expect(names("few")).toEqual([
    ...before,
    "section-3",
    "overview",
    ...[0, 1, 2, 3, 4].flatMap((view) => [`3.${view}.chart`, `3.${view}.table`]),
    "observations",
    ...findings,
    ...last,
  ]);
});

test("the client reads of every broken limit, and not that a cause is kept back", async () => {
  const both = start();
  await both.report.write("internal");
  const before = (await both.report.load("client")).written;
  if (!before) throw new Error("it isn't written");
  expect(before.unexplained).toEqual(["Login", "Search", "Checkout", "Payment", "Export"]);
  const file = markdownOf(before, "every", "client");
  expect(file).not.toMatch(/client|hidden|not shown|## Findings|## Recommendations/iu);
  await checkCheckout(both);
  await show(both, "a10");
  const after = await both.report.load("client");
  expect(after.written?.unexplained).not.toContain("Checkout");
});

test("hiding a finding also hides a card that changed since it was shown", async () => {
  const both = start();
  await both.report.write("internal");
  await show(both, "a10");
  await both.board.change([
    { type: "edit_node", id: idOf("a6"), title: null, body: "All 50 were busy." },
  ]);
  const { client } = await both.report.load("client");
  const cause = client?.choices.find(({ card }) => card === idOf("a10"));
  if (!client || !cause) throw new Error("it can't be chosen");
  await both.board.change(hiding(client.choices, cause));
  expect(levelOf(await both.board.load(), idOf("a6"))).toBe("internal");
});

test("own words about a card that is hidden later are reported, without its ID", async () => {
  const both = start();
  await both.report.write("internal");
  await show(both, "d4");
  await both.report.edit("client", "3.0.verdict", "Our own machine crashed.");
  await both.board.change([
    { type: "set_level", item: { type: "node", id: idOf("d4") }, level: "internal" },
  ]);
  const { written, client } = await both.report.load("client");
  expect(client?.doubts).toContainEqual(
    expect.objectContaining({ type: "named", sentence: "3.0.verdict" }),
  );
  expect(JSON.stringify(written)).not.toContain(idOf("d4"));
});

test("only what someone decided is told as fixed, and the app's own reminder changes no finding", async () => {
  const board = inMemory(checkoutStart());
  const report = reportOf(board.load);
  const tells = async () => {
    const { written } = await report.write("internal");
    return Object.values(written?.sentences ?? {})
      .map(({ text }) => text)
      .join("\n");
  };
  vi.useFakeTimers();
  await board.ask({ kind: "reconcile", prompt: "", card: null });
  await vi.advanceTimersByTimeAsync(120_000);
  vi.useRealTimers();
  const undecided = await tells();
  expect(undecided).not.toContain("With the index back");
  expect(undecided).not.toContain("The listener is gone");
  await board.accept((await board.work()).reconciled?.proposals ?? []);
  const decided = await tells();
  expect(decided).toContain("With the index back, the same test gave 1.2 s.");
  expect(decided).toContain("It happened again in Stress 2, for 38 s.");
  expect(decided).toContain("The listener is gone.");
});

test("the dialog lists every sentence that the client gets, in the words they get", async () => {
  const both = start();
  await both.report.write("internal");
  const saidIn = async () => {
    const { written } = await both.report.load("client");
    return Object.values(written?.sentences ?? {}).map(({ text }) => text);
  };
  const steps = [["c1"], ["a10"], ["a11"], ["d4", "c5"], ["f4", "i2", "d5", "c6"]];
  /* oxlint-disable no-await-in-loop -- each step builds on the one before */
  for (const names of steps) {
    const before = await saidIn();
    const { client } = await both.report.load("client");
    const chosen = client?.choices.filter(({ card }) => names.map(idOf).includes(card)) ?? [];
    const cards = new Set(chosen.flatMap(({ shows }) => shows));
    const listed = (client?.unsaid ?? []).flatMap(({ text, needs }) =>
      needs.every((card) => cards.has(card)) ? [text] : [],
    );
    await show(both, ...names);
    const { written } = await both.report.load("client");
    // A recommendation is in the dialog as its card.
    const onCard = new Set(
      written?.fixes.flatMap(({ says }) => says.map((id) => written.sentences[id]?.text)),
    );
    const added = (await saidIn()).filter((text) => !before.includes(text) && !onCard.has(text));
    expect(listed.toSorted()).toEqual(added.toSorted());
  }
  /* oxlint-enable no-await-in-loop */
});

test("a hidden card is neither told nor found by its numbers", async () => {
  const { report } = start();
  await report.write("internal");
  const { written } = await report.load("client");
  expect(JSON.stringify(written)).not.toContain("nobody could log in");
  expect(JSON.stringify(written)).toContain("Errors peaked at 14:44, for 40 s.");
  const mine = "The orders service grows by 240 MB an hour.";
  const { client } = await report.edit("client", "how", mine);
  expect(client?.doubts).toContainEqual(
    expect.objectContaining({ type: "named", sentence: "how" }),
  );
  const fine = await report.edit("client", "how", "Checkout took 4.2 s, and 1.0% may fail.");
  expect(fine.client?.doubts).not.toContainEqual(expect.objectContaining({ type: "named" }));
});

test("something shown that changed since is to be looked at", async () => {
  const both = start();
  await both.report.write("internal");
  await show(both, "a11");
  await both.board.change([{ type: "edit_node", id: idOf("a11"), title: null, body: "Done." }]);
  const { client } = await both.report.load("client");
  expect(client?.doubts).toContainEqual(
    expect.objectContaining({ type: "old", card: idOf("a11") }),
  );
});
