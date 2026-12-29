import { renderToStaticMarkup } from "react-dom/server";
import { expect, test } from "vitest";

import type { CampaignBoard } from "../api/board";
import { checkoutStart } from "../api/fake/checkout";
import { linksOf } from "../board/threads";
import { fill, text } from "../text/en";
import { chosenOf, comingAlong, hiddenCards, threadsToKnown } from "./hiddenCards";
import { showing } from "./showing";

const campaign = (): CampaignBoard => structuredClone(checkoutStart().campaign);

/** A confirmed cause with something on the way to it. */
function causeWithWay(board: CampaignBoard) {
  const cause = hiddenCards(board).find(
    ({ kind, brings, stays }) => kind === "root_cause" && brings.length + stays.length > 0,
  );
  if (!cause) throw new Error("no cause with a way to it");
  return cause;
}

test("root causes come first, then symptoms, and nothing private or public", () => {
  const board = campaign();
  const cards = hiddenCards(board);
  const kinds = cards.map(({ kind }) => kind);
  const lastCause = kinds.lastIndexOf("root_cause");
  expect(lastCause).toBeGreaterThanOrEqual(0);
  expect(kinds.slice(0, lastCause + 1).every((kind) => kind === "root_cause")).toBe(true);
  const symptoms = kinds.filter((kind) => kind === "symptom").length;
  expect(kinds.lastIndexOf("symptom")).toBe(lastCause + symptoms);
  for (const { id } of cards) {
    expect(board.board.nodes[id]?.visibility.level).toBe("internal");
    expect(board.board.nodes[id]?.content.kind.type).not.toBe("evidence");
  }
});

test("a cause brings the way to it, and a card that nobody checked stays", () => {
  const board = campaign();
  const cause = causeWithWay(board);
  const way = [...cause.brings, ...cause.stays];
  for (const id of way) {
    const node = board.board.nodes[id];
    if (node) node.verified = null;
  }
  const [first, ...rest] = way;
  const node = board.board.nodes[first ?? ""];
  const checked = board.board.nodes[cause.id]?.verified;
  if (!first || !node || !checked) throw new Error("no way");
  node.verified = checked;

  const cards = hiddenCards(board);
  const now = cards.find(({ id }) => id === cause.id);
  expect(now?.brings).toEqual([first]);
  expect(now?.stays.toSorted()).toEqual(rest.toSorted());
  const ticked = new Set([cause.id]);
  expect(chosenOf(cards, ticked).toSorted()).toEqual([cause.id, first].toSorted());
  expect(comingAlong(cards, ticked).get(first)?.id).toBe(cause.id);
});

test("a card that can't be shown is never chosen", () => {
  const cards = hiddenCards(campaign());
  const blocked = cards.filter((card) => card.blocked !== null);
  expect(blocked.length).toBeGreaterThan(0);
  const all = chosenOf(cards, new Set(cards.map(({ id }) => id)));
  for (const { id } of blocked) expect(all).not.toContain(id);
});

test("a red thread over a card that stays with the team is named", () => {
  const board = campaign();
  const { nodes } = board.board;
  const way = linksOf(board).threads;
  // A cause, something between, and what was seen.
  const found = way.flatMap(({ cause, effect }) => {
    const on = way.find((next) => next.cause === effect);
    return on && nodes[cause]?.content.kind.type === "root_cause"
      ? [{ cause, between: effect, seen: on.effect }]
      : [];
  })[0];
  const seen = nodes[found?.seen ?? ""];
  const checked = nodes[found?.cause ?? ""]?.verified;
  if (!found || !seen || !checked) throw new Error("no such way");
  expect(threadsToKnown(board, [found.cause])).toEqual([]);
  seen.visibility = { level: "public", shown: seen.content, verified: checked };
  expect(threadsToKnown(board, [found.cause])).toEqual([seen.id]);
  const { details } = showing(board, [{ shows: [found.cause] }], []);
  expect(renderToStaticMarkup(details)).toContain(
    renderToStaticMarkup(fill(text.board.panel.publish.thread, { card: seen.content.title })),
  );
});
