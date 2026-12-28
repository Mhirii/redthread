import { expect, test, vi } from "vitest";

import type { NodeContent } from "../../generated/board/NodeContent";
import type { Op } from "../../generated/board/Op";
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
  const { written, board, left } = await report.load();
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
  const { written } = await report.write();
  expect(written?.runs).toHaveLength(6);
  const repeated = measuredIn({ id: "", name: "", day: 0 }, 6, true);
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
  const { written } = await report.write();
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
  const written = await report.write();
  const said = JSON.stringify(written);
  expect(said).not.toContain("MARKER");
  for (const node of hidden) expect(said).not.toContain(node?.id);
});

test("a cause in someone's own words is told in those words", async () => {
  const { board, report } = start();
  const [id, body] = [idOf("c5"), "It keeps every token."];
  await board.change([{ type: "edit_node", id, title: "The token service is too small", body }]);
  const { written } = await report.write();
  const finding = written?.findings.find(({ card }) => card === id);
  expect(finding?.title).toBe("The token service is too small");
  expect(finding?.says.map((one) => written?.sentences[one]?.text)).toContain(body);
});

test("reopening a card marks every sentence that rests on it, and an update takes it out", async () => {
  const { board, report } = start();
  await report.write();
  await board.change([reopen]);
  const after = await report.load();
  const id = idOf("a10");
  const resting = sentencesOf(after).filter(({ rests_on }) => rests_on.includes(id));
  expect(resting.length).toBeGreaterThan(2);
  expect(sentencesOf(after).filter(({ changed }) => changed.includes(id))).toEqual(resting);
  expect(after.written?.findings[0]).toMatchObject({ card: id, reopened: true });
  expect(after.changed).toBeGreaterThan(0);

  const updated = await report.write();
  expect(updated.written?.findings.map(({ card }) => card)).not.toContain(id);
  expect(updated.changed).toBe(0);
  expect(sentencesOf(updated).flatMap(({ rests_on }) => rests_on)).not.toContain(id);
  // Its limits are broken all the same, and only the editor hears that nobody knows why.
  expect(updated.withoutCause.map(({ name }) => name)).toContain("Payment");
});

test("an update leaves someone's own words alone, and they stay marked until looked at", async () => {
  const { board, report } = start();
  await report.write();
  await report.edit("lead", "It is too slow.");
  await board.change([{ type: "edit_node", id: idOf("b1"), title: null, body: "Changed." }]);
  const { written } = await report.write();
  expect(written?.sentences["lead"]).toMatchObject({ text: "It is too slow.", edited: true });
  expect(written?.sentences["lead"]?.changed).toEqual([idOf("b1")]);
  const kept = await report.keep("lead");
  expect(kept.written?.sentences["lead"]?.changed).toEqual([]);
  const back = await report.edit("lead", null);
  expect(back.written?.sentences["lead"]?.edited).toBe(false);
  expect(back.written?.sentences["lead"]?.text).toContain("1,500 users");
});

test("only what a confirmed card says is left out of the numbers", async () => {
  const { board, report } = start();
  await board.change([{ type: "set_cause", id: idOf("d4"), confirmed: false }]);
  const { written } = await report.write();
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
  const home = { problem: Object.keys((await board.load()).board.problems)[0] ?? "", place: null };
  await board.change([
    { type: "add_node", id, home, level: "private", content: secret },
    { type: "set_cause", id, confirmed: true },
  ]);
  expect(JSON.stringify(await report.write())).not.toContain("SECRET");
});

test("own words about a cause stay marked after an update that no longer rests on it", async () => {
  const { board, report } = start();
  await report.write();
  await report.edit("lead", "A missing index makes checkout slow.");
  await board.change([{ type: "set_cause", id: idOf("a10"), confirmed: false }]);
  const { written } = await report.write();
  expect(written?.sentences["lead"]).toMatchObject({ edited: true, changed: [idOf("a10")] });
});

test("the sentences about the time that is left out rest on the card that says why", async () => {
  const { board, report } = start();
  await report.write();
  await board.change([{ type: "set_cause", id: idOf("d4"), confirmed: false }]);
  const { written } = await report.load();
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
  const { written } = await report.write();
  const texts = Object.values(written?.sentences ?? {}).map(({ text }) => text);
  expect(texts).toContain(body);
  expect(texts.some((text) => text.includes("All 50 were in use"))).toBe(false);
});

test("only what someone decided is told as fixed, and the app's own reminder changes no finding", async () => {
  const board = inMemory(checkoutStart());
  const report = reportOf(board.load);
  const tells = async () => {
    const { written } = await report.write();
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
