/* A thread shows only when everything on its way is confirmed. */
import { expect, test } from "vitest";

import type { CampaignBoard } from "../api/board";
import { withNews } from "../api/boardApi";
import { checkout } from "../api/fake/checkout";
import { incidents } from "../api/fake/incidents";
import type { NodeKind } from "../generated/board/NodeKind";
import { detailOf } from "./detail";
import { flatPath, hanging, lengthOf, spotOf } from "./paths";
import { connectedTo, linksOf } from "./threads";

const titles = ({ board }: CampaignBoard, ids: string[]) =>
  ids.map((id) => board.nodes[id]?.content.title ?? "?");

function idOf({ board }: CampaignBoard, title: string): string {
  const node = Object.values(board.nodes).find((one) => one?.content.title === title);
  if (!node) throw new Error(`No card is called ${title}`);
  return node.id;
}

/** The same board, with one card changed. */
function changed(campaign: CampaignBoard, id: string, change: (kind: NodeKind) => NodeKind) {
  const node = campaign.board.nodes[id];
  if (!node) throw new Error("No such card");
  const content = { ...node.content, kind: change(node.content.kind) };
  const nodes = { ...campaign.board.nodes, [id]: { ...node, content } };
  return { ...campaign, board: { ...campaign.board, nodes } };
}

const reopened = (kind: NodeKind): NodeKind => {
  if (kind.type === "root_cause") return { ...kind, confirmed: null };
  return kind.type === "hypothesis" ? { ...kind, status: { type: "open" } } : kind;
};

const CAUSE = "Missing index on orders.customer_id";
const IDEA = "Connection pool exhausted";

test("a chain runs from the symptoms to the root cause", () => {
  const campaign = checkout();
  const { threads } = linksOf(campaign);
  const chain = threads.filter(({ cause, effect }) =>
    [cause, effect].includes(idOf(campaign, IDEA)),
  );
  expect(
    titles(
      campaign,
      chain.filter(({ step }) => step === 1).map(({ cause }) => cause),
    ),
  ).toEqual([CAUSE]);
  expect(chain.filter(({ step }) => step === 0)).toHaveLength(3);
});

test.each([CAUSE, IDEA])("without %s confirmed, nothing of the chain is red", (title) => {
  const before = checkout();
  const idea = idOf(before, IDEA);
  const after = linksOf(changed(before, idOf(before, title), reopened));
  expect(after.threads.filter(({ cause, effect }) => [cause, effect].includes(idea))).toEqual([]);
  // The links are still there, only quiet.
  expect(after.quiet).toHaveLength(
    linksOf(before).quiet.length + linksOf(before).threads.length - after.threads.length,
  );
});

test("everything on every thread is confirmed", () => {
  for (const campaign of [checkout(), incidents()]) {
    const { threads } = linksOf(campaign);
    for (const { cause, effect } of threads) {
      for (const id of [cause, effect]) {
        const kind = campaign.board.nodes[id]?.content.kind;
        const solid =
          kind?.type === "symptom" ||
          (kind?.type === "hypothesis" && kind.status.type === "confirmed") ||
          (kind?.type === "root_cause" && kind.confirmed !== null);
        expect(solid).toBe(true);
      }
    }
  }
});

test("the biggest board has its fifty threads", () => {
  expect(linksOf(incidents()).threads.length).toBeGreaterThanOrEqual(50);
});

test("a circle ends", () => {
  const campaign = checkout();
  const [idea, cause] = [idOf(campaign, IDEA), idOf(campaign, CAUSE)];
  const link = Object.values(campaign.board.links).find(
    (one) => one?.from === cause && one.to === idea,
  );
  if (!link) throw new Error("The cause has no link");
  // Not allowed for one person, but a private link can do it.
  const back = { ...link, id: "back", from: idea, to: idea };
  const links = { ...campaign.board.links, back };
  const { threads } = linksOf({ ...campaign, board: { ...campaign.board, links } });
  expect(threads.length).toBe(linksOf(campaign).threads.length + 1);
});

test("a client's threads come from the pairs beside the board", () => {
  const campaign = checkout();
  const [idea, cause] = [idOf(campaign, IDEA), idOf(campaign, CAUSE)];
  const board = { ...campaign.board, links: {}, proposals: {} };
  const symptom = linksOf(campaign).threads.find((thread) => thread.cause === idea)?.effect ?? "";
  // As if the idea between them was hidden.
  const client = { ...campaign, board, causes: [{ from: cause, to: symptom }] };
  expect(linksOf(client).threads).toMatchObject([{ cause, effect: symptom, step: 0 }]);
  expect(detailOf(client, cause)?.neighbours.map(({ card }) => card)).toEqual([symptom]);

  const nothing = { problems: {}, nodes: {}, links: {}, paragraphs: {}, proposals: {} };
  const news = {
    seq: 0,
    changes: nothing,
    causes: null,
    project: null,
    runs: null,
    people: null,
    can_undo: null,
    can_redo: null,
    talk: [],
    work: false,
  };
  expect(linksOf(withNews(client, news)).threads).toHaveLength(1);
  expect(linksOf(withNews(client, { ...news, causes: [] }))).toEqual({ threads: [], quiet: [] });
});

test("a suggested card has dashed links", () => {
  const { quiet } = linksOf(checkout());
  expect(quiet.some(({ line }) => line === "suggested")).toBe(true);
  expect(quiet.some(({ line }) => line === "ruled_out")).toBe(true);
});

test("a card is connected to its neighbours only", () => {
  const campaign = checkout();
  const beside = connectedTo(idOf(campaign, CAUSE), linksOf(campaign));
  expect(titles(campaign, [...beside])).toContain(IDEA);
  expect(titles(campaign, [...beside])).not.toContain("Garbage collection pauses");
});

const problem = { x: 0, y: 0, width: 1400, height: 900 };
const stand = (x: number, y: number) => ({
  box: { x, y },
  inProblem: { x, y },
  height: 120,
  problem,
});

test("threads go from the right edge of one card to the left edge of the next", () => {
  const [left, right] = [spotOf(stand(36, 178), null), spotOf(stand(392, 300), null)];
  const there = hanging(left, right);
  expect(there.sides).toEqual(["right", "left"]);
  expect(there.start.x).toBeLessThan(there.end.x);
  const back = hanging(right, left);
  expect([back.start, back.end]).toEqual([there.end, there.start]);
  // It is longer than the way, so it hangs.
  const way = Math.hypot(there.end.x - there.start.x, there.end.y - there.start.y);
  expect(lengthOf(there)).toBeGreaterThan(way + 10);
});

test("in one column both ends are on the same side", () => {
  const [above, below] = [spotOf(stand(36, 178), null), spotOf(stand(36, 400), null)];
  expect(hanging(above, below).sides).toEqual(["right", "right"]);
  expect(flatPath(above, below)).toMatch(/^M36\.0 238\.0C-14\.0/u);
});
